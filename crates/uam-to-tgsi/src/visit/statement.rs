// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_ir::{Assign, Constant, Inst, List, Op, Rvalue, VarId, VarMode};
use uam_tgsi::{Opcode, mask};
use uam_types::slots::frag_result;
use uam_types::{BaseType, Stage, Type};

use super::{Storage, Visitor, type_size};
use crate::Error;
use crate::limits::MAX_DEPTH;
use crate::reg::{Dst, File, Src, Swizzle};

/// A value that decides between the old and the new value of something.
struct Condition {
    src: Src,
    /// The new value is taken if the condition is false.
    inverted: bool,
}

impl Visitor<'_> {
    pub(super) fn list(&mut self, list: List) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        let ir = self.ir;
        for node in ir.iter(list) {
            self.statement(&ir[node])?;
        }
        self.depth -= 1;
        Ok(())
    }

    fn statement(&mut self, inst: &Inst) -> Result<(), Error> {
        let ir = self.ir;
        match inst {
            Inst::Variable(var) => self.declare(*var)?,
            Inst::Function(function) => {
                if ir[*function].name == "main" {
                    let signatures = &ir[*function].signatures;
                    let main = signatures.iter().find(|&&s| ir[s].parameters.is_empty());
                    self.list(ir[*main.ok_or(Error::Invalid("main"))?].body)?;
                }
            }
            Inst::Assign(assign) => self.assign(assign)?,
            Inst::Call(call) => self.call(call)?,
            Inst::If(condition, then, otherwise) => {
                let condition = self.value(condition)?;
                self.emit(Opcode::Uif, Dst::undefined(), [condition])?;
                self.list(*then)?;
                if !ir.is_empty(*otherwise) {
                    self.bare(Opcode::Else)?;
                    self.list(*otherwise)?;
                }
                self.bare(Opcode::Endif)?;
            }
            Inst::Loop(body) => {
                self.bare(Opcode::Bgnloop)?;
                self.list(*body)?;
                self.bare(Opcode::Endloop)?;
            }
            Inst::Break => self.bare(Opcode::Brk)?,
            Inst::Continue => self.bare(Opcode::Cont)?,
            Inst::Return(None) => self.bare(Opcode::Ret)?,
            Inst::Return(Some(_)) => return Err(Error::Invalid("return")),
            Inst::Discard(Some(condition)) => {
                let ty = condition.ty();
                let condition = self.value(condition)?;
                let float = self.temporary(ty)?;
                let one = self.float(1.0)?;
                self.emit(Opcode::And, float.clone().into(), [condition, one])?;
                self.emit(Opcode::KillIf, Dst::undefined(), [float.negated()])?;
            }
            Inst::Discard(None) => self.bare(Opcode::Kill)?,
            Inst::EmitVertex(stream) => {
                let stream = self.value(stream)?;
                self.emit(Opcode::Emit, Dst::undefined(), [stream])?;
            }
            Inst::EndPrimitive(stream) => {
                let stream = self.value(stream)?;
                self.emit(Opcode::Endprim, Dst::undefined(), [stream])?;
            }
            Inst::Barrier => self.bare(Opcode::Barrier)?,
        }
        Ok(())
    }

    fn bare(&mut self, op: Opcode) -> Result<(), Error> {
        self.emit(op, Dst::undefined(), []).map(|_| ())
    }

    /// Loads the state of OpenGL that a built-in uniform stands for.
    fn declare(&mut self, id: VarId) -> Result<(), Error> {
        let var = &self.ir[id];
        if var.data.mode != VarMode::Uniform || !var.name().starts_with("gl_") {
            return Ok(());
        }
        // XYZW in the numbers of the original, 3 bits for each component.
        let whole = |slot: &uam_ir::StateSlot| slot.swizzle == 0o3210;
        if var.state_slots.iter().all(whole) {
            let mut first = None;
            for slot in &var.state_slots {
                let index = self.code.params.state(slot.tokens)?;
                first.get_or_insert(index);
            }
            let storage = Storage {
                file: File::StateVar,
                index: first.map_or(-1, |i| i as i32),
                component: 0,
                array_id: 0,
            };
            self.variables.insert(id, storage);
            return Ok(());
        }
        let temp = self.temporary(var.ty)?;
        let storage = Storage {
            file: temp.file,
            index: temp.index,
            component: 0,
            array_id: temp.array_id,
        };
        self.variables.insert(id, storage);
        let mut dst = Dst::from(temp);
        for slot in &var.state_slots {
            let index = self.code.params.state(slot.tokens)?;
            let swizzle = [0, 3, 6, 9].map(|shift| (slot.swizzle >> shift & 7) as u8);
            let src = Src::new(File::StateVar, index as i32, BaseType::Float);
            self.emit(Opcode::Mov, dst.clone(), [src.swizzled(Swizzle(swizzle))])?;
            dst.index += 1;
        }
        Ok(())
    }

    fn assign(&mut self, assign: &Assign) -> Result<(), Error> {
        let ir = self.ir;
        let var = assign.lhs.variable_referenced();
        let var = var.map(|var| ir[var].data);
        self.precise = var.is_some_and(|v| v.precise || v.invariant);

        let mut r = self.value(&assign.rhs)?;
        let rhs_tail = self.own_tail.filter(|_| assign.rhs.as_expr().is_some());
        let l = self.value(&assign.lhs)?;
        let first_component = l.swizzle.get(0);
        let mut l = Dst::from(l);

        let output = var.filter(|v| self.stage == Stage::Fragment && v.mode == VarMode::ShaderOut);
        let ty = assign.lhs.ty();
        l.write_mask = match output.map(|v| v.location) {
            Some(frag_result::DEPTH) => mask::Z,
            Some(frag_result::STENCIL) => mask::Y,
            _ if assign.write_mask != 0 => assign.write_mask as u8 & mask::XYZW,
            _ => match ty.without_array().vector_elements {
                0 => mask::XYZW,
                n => (1 << n) - 1,
            },
        };

        // The components of the right side stand behind each other, and those that are not written
        // repeat the first one.
        let written = |mask: u8, i: usize| mask & 1 << i != 0;
        let first = (0..4).find(|&i| written(l.write_mask, i));
        let first = first.map_or(0, |i| r.swizzle.get(i));
        l.write_mask = l.write_mask << first_component & mask::XYZW;
        let mut next = 0;
        r.swizzle = Swizzle([0, 1, 2, 3].map(|i| {
            if written(l.write_mask, i) {
                next += 1;
                r.swizzle.get(next - 1)
            } else {
                first
            }
        }));

        if let Some(condition) = &assign.condition {
            let condition = self.condition(condition)?;
            self.move_block(ty, &mut l, &mut r, Some(&condition))?;
        } else if let Some(tail) = rhs_tail.filter(|&tail| {
            let last = self.code.instructions.len() - 1;
            let inst = &self.code.instructions[tail];
            tail == last
                && !inst.is_64bit_expanded
                && type_size(ty) == 1
                && l.write_mask == inst.dst.write_mask
        }) {
            // Do the operation again with the variable as its result.
            let inst = self.code.instructions[tail].clone();
            let index = self.emit(inst.op, l, inst.src)?;
            let new = &mut self.code.instructions[index];
            new.saturate = inst.saturate;
            new.resource = inst.resource;
            self.code.instructions[tail].dead_mask = inst.dst.write_mask;
        } else {
            self.move_block(assign.rhs.ty(), &mut l, &mut r, None)?;
        }
        self.precise = false;
        Ok(())
    }

    /// Visits a condition. Comparisons of an integer with zero become the integer.
    #[doc(alias = "process_move_condition")]
    fn condition(&mut self, condition: &Rvalue) -> Result<Condition, Error> {
        let mut value = condition;
        let mut inverted = false;
        if let Rvalue::Expr(expr) = condition
            && let [a, b] = expr.operands.as_slice()
            && matches!(expr.op, Op::Equal | Op::Nequal)
            && matches!(a.ty().base, BaseType::Int | BaseType::Uint | BaseType::Bool)
        {
            let other = if a.is_zero() {
                Some(b)
            } else if b.is_zero() {
                Some(a)
            } else {
                None
            };
            if let Some(other) = other {
                value = other;
                inverted = expr.op == Op::Equal;
            }
        }
        let src = self.value(value)?;
        Ok(Condition { src, inverted })
    }

    /// Copies a value of any type, register by register.
    #[doc(alias = "emit_block_mov")]
    fn move_block(
        &mut self,
        ty: Type,
        l: &mut Dst,
        r: &mut Src,
        condition: Option<&Condition>,
    ) -> Result<(), Error> {
        if ty.is_record() {
            for member in ty.members() {
                self.move_block(member.ty, l, r, condition)?;
            }
            return Ok(());
        }
        if let Some(element) = ty.element() {
            for _ in 0..ty.length {
                self.move_block(element, l, r, condition)?;
            }
            return Ok(());
        }
        if ty.is_matrix() {
            let base = if ty.is_double() {
                BaseType::Double
            } else {
                BaseType::Float
            };
            let column = Type::numeric(base, ty.vector_elements.into(), 1);
            for _ in 0..ty.matrix_columns {
                self.move_block(column, l, r, condition)?;
            }
            return Ok(());
        }

        l.ty = ty.base;
        r.ty = ty.base;
        if let Some(Condition { src, inverted }) = condition {
            let mut old = Src::from(l.clone());
            if old.file == File::Output
                && self.stage == Stage::Fragment
                && matches!(old.index, frag_result::DEPTH | frag_result::STENCIL)
            {
                old.swizzle = Swizzle::X;
            }
            let (yes, no) = if *inverted {
                (old, r.clone())
            } else {
                (r.clone(), old)
            };
            self.emit(Opcode::Ucmp, l.clone(), [src.clone(), yes, no])?;
        } else {
            self.emit(Opcode::Mov, l.clone(), [r.clone()])?;
        }
        l.index += 1;
        r.index += 1;
        if ty.is_dual_slot() {
            l.index += 1;
            if !r.is_double_vertex_input {
                r.index += 1;
            }
        }
        Ok(())
    }

    pub(super) fn constant(&mut self, constant: &Constant) -> Result<Src, Error> {
        let ty = constant.ty;
        if ty.is_record() || ty.is_array() {
            let base = self.temporary(ty)?;
            let mut dst = Dst::from(base.clone());
            let in_array = self.in_array;
            self.in_array |= ty.is_array();
            for element in &constant.elements {
                let mut src = self.constant(element)?;
                for _ in 0..type_size(element.ty) {
                    self.emit(Opcode::Mov, dst.clone(), [src.clone()])?;
                    src.index += 1;
                    dst.index += 1;
                }
            }
            self.in_array = in_array;
            return Ok(base);
        }
        if ty.is_matrix() {
            return self.constant_matrix(constant);
        }
        let count = usize::from(ty.vector_elements);
        let values = &constant.values[..count];
        let words = |values: &[u64]| -> Vec<u32> {
            let split = values.iter().flat_map(|v| [*v as u32, (v >> 32) as u32]);
            split.collect()
        };
        let (words, base) = match ty.base {
            BaseType::Double | BaseType::Int64 | BaseType::Uint64 => (words(values), ty.base),
            BaseType::Float | BaseType::Int | BaseType::Uint => {
                (values.iter().map(|&v| v as u32).collect(), ty.base)
            }
            BaseType::Bool => {
                let words = values.iter().map(|&v| if v != 0 { !0 } else { 0 });
                (words.collect(), ty.base)
            }
            BaseType::Sampler | BaseType::Image => (words(&values[..1]), BaseType::Uint),
            _ => return Err(Error::Invalid("constant")),
        };
        let size = if base == ty.base { count } else { 2 };
        let src = Src::with_type(File::Immediate, 0, ty, 0, 0);
        self.constant_vector(src, &words, size, base)
    }

    /// Finds a place for a constant. Inside of an array it gets only the first `size` words, also
    /// if the numbers have 64 bits.
    fn constant_vector(
        &mut self,
        src: Src,
        words: &[u32],
        size: usize,
        base: BaseType,
    ) -> Result<Src, Error> {
        if !self.in_array {
            let index = self.immediate(words, base)?;
            return Ok(Src { index, ..src });
        }
        let (index, swizzle) = self.code.params.constant(&words[..size], base)?;
        Ok(Src {
            file: File::Constant,
            index: index as i32,
            swizzle,
            ..src
        })
    }

    fn constant_matrix(&mut self, constant: &Constant) -> Result<Src, Error> {
        let ty = constant.ty;
        let matrix = self.temporary(ty)?;
        let mut dst = Dst::from(matrix.clone());
        let rows = usize::from(ty.vector_elements);
        for column in 0..usize::from(ty.matrix_columns) {
            let values = &constant.values[column * rows..][..rows];
            let src = Src::new(File::Immediate, 0, ty.base);
            if ty.is_double() {
                let words = values.iter().flat_map(|v| [*v as u32, (v >> 32) as u32]);
                let words: Vec<_> = words.collect();
                let mut src = self.constant_vector(src, &words, rows, ty.base)?;
                dst.write_mask = mask::XY;
                src.swizzle = Swizzle::XYXY;
                self.emit(Opcode::Mov, dst.clone(), [src.clone()])?;
                src.index += 1;
                if rows == 4 {
                    dst.write_mask = mask::Z | mask::W;
                    self.emit(Opcode::Mov, dst.clone(), [src])?;
                    dst.index += 1;
                } else if rows == 3 {
                    dst.write_mask = mask::Z;
                    src.swizzle = Swizzle::Y;
                    self.emit(Opcode::Mov, dst.clone(), [src])?;
                    dst.index += 1;
                }
            } else {
                let words: Vec<_> = values.iter().map(|&v| v as u32).collect();
                let src = self.constant_vector(src, &words, rows, ty.base)?;
                self.emit(Opcode::Mov, dst.clone(), [src])?;
            }
            dst.index += 1;
        }
        Ok(matrix)
    }
}
