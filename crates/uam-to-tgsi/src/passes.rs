// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

//! Passes over the list of instructions.

use uam_tgsi::{Opcode, mask};
use uam_types::Stage;

use crate::inst::Instruction;
use crate::reg::{File, Src, Swizzle};
use crate::visit::Code;

/// What a pass knows about each component of each temporary, as the index of an instruction and the
/// number of `if` around it.
struct Components {
    entries: Vec<Option<Entry>>,
    /// The components with an entry. Some may have lost it.
    live: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Entry {
    instruction: usize,
    level: u32,
}

impl Components {
    fn new(registers: usize) -> Self {
        Self {
            entries: vec![None; registers * 4],
            live: Vec::new(),
        }
    }

    fn set(&mut self, component: usize, entry: Entry) {
        if self.entries[component].replace(entry).is_none() {
            self.live.push(component);
        }
    }

    fn clear(&mut self) {
        for component in self.live.drain(..) {
            self.entries[component] = None;
        }
    }

    /// Keeps the entries for which `keep` is true. It can change them.
    fn retain(&mut self, mut keep: impl FnMut(usize, &mut Entry) -> bool) {
        let entries = &mut self.entries;
        self.live.retain(|&component| {
            let entry = &mut entries[component];
            if entry.as_mut().is_some_and(|e| keep(component, e)) {
                return true;
            }
            *entry = None;
            false
        });
    }
}

impl Code {
    /// The number of temporaries. The second half of a 64-bit vector can stand behind the last
    /// one that was asked for.
    pub fn registers(&self) -> usize {
        let written = self.instructions.iter().map(|inst| &inst.dst);
        let written = written
            .filter(|dst| dst.file == File::Temporary)
            .map(|dst| dst.index);
        let read = self.instructions.iter().flat_map(|inst| {
            let sources = inst.src.iter().chain(&inst.offsets);
            sources.chain([&inst.resource])
        });
        let read = read
            .filter(|src| src.file == File::Temporary)
            .map(|src| src.index);
        written
            .chain(read)
            .max()
            .map_or(0, |last| last as usize + 1)
            .max(self.next_temp as usize)
    }

    /// Reads the origin of a copy instead of the copy.
    pub fn copy_propagate(&mut self, stage: Stage) {
        let mut copies = Components::new(self.registers());
        let mut level = 0;
        for index in 0..self.instructions.len() {
            for operand in 0..3 {
                if let Some(origin) = self.origin(&self.instructions[index].src[operand], &copies) {
                    self.instructions[index].src[operand] = origin;
                }
            }

            let inst = &self.instructions[index];
            match inst.op {
                Opcode::Bgnloop | Opcode::Endloop => copies.clear(),
                Opcode::If | Opcode::Uif => level += 1,
                Opcode::Endif | Opcode::Else => {
                    copies.retain(|_, copy| copy.level < level);
                    if inst.op == Opcode::Endif {
                        level -= 1;
                    }
                }
                _ => self.forget_copies(inst, &mut copies),
            }

            let (dst, src) = (&inst.dst, &inst.src[0]);
            if inst.op == Opcode::Mov
                && dst.file == File::Temporary
                && (dst.file, dst.index) != (src.file, src.index)
                && !dst.is_indirect()
                && !inst.saturate
                && src.file != File::Array
                && (src.file != File::Output || stage != Stage::TessCtrl)
                && !src.is_indirect()
                && !src.negate
                && !src.abs
            {
                for i in (0..4).filter(|i| dst.write_mask & 1 << i != 0) {
                    let copy = Entry {
                        instruction: index,
                        level,
                    };
                    copies.set(4 * dst.index as usize + i, copy);
                }
            }
        }
    }

    /// What an operand is a copy of, if all its components come from the same register.
    fn origin(&self, src: &Src, copies: &Components) -> Option<Src> {
        if src.file != File::Temporary || src.is_indirect() {
            return None;
        }
        let base = 4 * src.index as usize;
        let copy_of = |component: u8| {
            let copy = copies.entries[base + usize::from(component)]?;
            Some(&self.instructions[copy.instruction].src[0])
        };
        let place = |src: &Src| {
            (
                src.file,
                src.index,
                src.double_reg2,
                src.index2.unwrap_or(0),
            )
        };
        let first = copy_of(src.swizzle.get(0))?;
        let mut swizzle = [0; 4];
        for (i, component) in swizzle.iter_mut().enumerate() {
            let read = src.swizzle.get(i);
            let origin = copy_of(read)?;
            if place(origin) != place(first) {
                return None;
            }
            *component = origin.swizzle.get(read.into());
        }
        Some(Src {
            file: first.file,
            index: first.index,
            index2: first.index2,
            double_reg2: first.double_reg2,
            array_id: first.array_id,
            swizzle: Swizzle(swizzle),
            ..src.clone()
        })
    }

    /// Forgets the copies that an instruction overwrites and the ones whose origin it overwrites.
    fn forget_copies(&self, inst: &Instruction, copies: &mut Components) {
        let dst = &inst.dst;
        let is_output = dst.file == File::Output;
        if dst.file != File::Temporary && !is_output {
            return;
        }
        if dst.reladdr.is_some() {
            if is_output {
                copies.retain(|_, copy| {
                    self.instructions[copy.instruction].src[0].file != File::Output
                });
            } else {
                copies.clear();
            }
            return;
        }
        copies.retain(|place, copy| {
            let component = place % 4;
            if !is_output && place / 4 == dst.index as usize && dst.write_mask & 1 << component != 0
            {
                return false;
            }
            let origin = &self.instructions[copy.instruction].src[0];
            let read = origin.swizzle.get(component);
            (origin.file, origin.index) != (dst.file, dst.index) || dst.write_mask & 1 << read == 0
        });
    }

    /// Removes instructions whose result is not read, and returns how many there were. The results
    /// of others get smaller.
    pub fn eliminate_dead_code(&mut self) -> usize {
        // The writes that nothing read yet.
        let mut writes = Components::new(self.registers());
        let mut dead: Vec<u8> = self.instructions.iter().map(|i| i.dead_mask).collect();
        let mut level = 0;
        for (index, inst) in self.instructions.iter().enumerate() {
            match inst.op {
                Opcode::Bgnloop | Opcode::Endloop | Opcode::Cont | Opcode::Brk => writes.clear(),
                Opcode::Endif | Opcode::Else => {
                    writes.retain(|_, write| {
                        if write.level == level {
                            write.level = level.wrapping_sub(1);
                        }
                        true
                    });
                    if inst.op == Opcode::Endif {
                        level = level.wrapping_sub(1);
                    }
                }
                op => {
                    if matches!(op, Opcode::If | Opcode::Uif) {
                        level += 1;
                    }
                    let sources = inst.src.iter().chain(&inst.offsets);
                    for src in sources.chain([&inst.resource]) {
                        read(&mut writes, src);
                    }
                    for address in inst.dst.addresses() {
                        read_address(&mut writes, address);
                    }
                }
            }

            let dst = &inst.dst;
            if dst.file != File::Temporary || dst.reladdr.is_some() {
                continue;
            }
            for i in (0..4).filter(|i| dst.write_mask & 1 << i != 0) {
                let component = 4 * dst.index as usize + i;
                if let Some(old) = writes.entries[component] {
                    if old.level < level {
                        continue;
                    }
                    dead[old.instruction] |= 1 << i;
                }
                let write = Entry {
                    instruction: index,
                    level,
                };
                writes.set(component, write);
            }
        }
        writes.retain(|component, write| {
            dead[write.instruction] |= 1 << (component % 4);
            true
        });

        let before = self.instructions.len();
        let mut dead = dead.into_iter();
        self.instructions.retain_mut(|inst| {
            inst.dead_mask = dead.next().unwrap_or(0);
            let written = inst.dst.write_mask;
            if inst.dead_mask == 0 || written == 0 || inst.op.info().is_store {
                return true;
            }
            if written & !inst.dead_mask == 0 {
                return false;
            }
            // Only whole 64-bit numbers can go away.
            if !inst.dst.ty.is_64bit() || matches!(inst.dead_mask, mask::XY | 0b1100) {
                inst.dst.write_mask &= !inst.dead_mask;
            }
            true
        });
        before - self.instructions.len()
    }

    /// Gives the temporaries that are written new numbers without gaps, in the old order.
    pub fn renumber_registers(&mut self) {
        let mut numbers = vec![None; self.registers()];
        for inst in &self.instructions {
            if inst.has_dst() && inst.dst.file == File::Temporary {
                numbers[inst.dst.index as usize] = Some(0);
            }
        }
        let mut count = 0;
        for number in numbers.iter_mut().flatten() {
            *number = count;
            count += 1;
        }
        let renumber = |index: &mut i32| {
            if let Some(number) = numbers[*index as usize] {
                *index = number;
            }
        };
        for inst in &mut self.instructions {
            inst.for_each_source(|src| {
                if src.file == File::Temporary {
                    renumber(&mut src.index);
                }
            });
            if inst.has_dst() && inst.dst.file == File::Temporary {
                renumber(&mut inst.dst.index);
            }
        }
        self.next_temp = count as u32;
    }
}

fn read(writes: &mut Components, src: &Src) {
    if src.file == File::Temporary {
        for component in src.swizzle.0 {
            writes.entries[4 * src.index as usize + usize::from(component)] = None;
        }
    }
    for address in src.addresses() {
        read_address(writes, address);
    }
}

#[doc(alias = "dead_code_handle_reladdr")]
fn read_address(writes: &mut Components, address: &Src) {
    if address.file == File::Temporary {
        let component = usize::from(address.swizzle.get(0));
        writes.entries[4 * address.index as usize + component] = None;
    }
}
