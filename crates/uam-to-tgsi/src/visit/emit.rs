// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_tgsi::{Opcode, mask};
use uam_types::{BaseType, Type};

use super::{Immediate, Visitor, type_size};
use crate::Error;
use crate::inst::{Instruction, has_resource};
use crate::limits::{MAX_INSTRUCTIONS, MAX_TEMPORARIES};
use crate::reg::{Dst, File, Src, Swizzle};

/// The address register for `reladdr` of a resource.
pub const RESOURCE_ADDRESS: i32 = 2;

/// The opcode for a type of a generic operation, in the order float, signed, unsigned, `double`,
/// signed 64-bit, unsigned 64-bit. `None` if there is no such operation.
type Variants = [Option<Opcode>; 6];

fn variants(op: Opcode) -> Option<Variants> {
    use Opcode::*;
    let all = |ops: [Opcode; 6]| Some(ops.map(Some));
    let floats = |float, double| Some([Some(float), None, None, Some(double), None, None]);
    let integers = |signed, unsigned| Some([None, Some(signed), Some(unsigned), None, None, None]);
    let mads = |float, double| {
        Some([
            Some(float),
            Some(Umad),
            Some(Umad),
            Some(double),
            None,
            None,
        ])
    };
    match op {
        Add => all([Add, Uadd, Uadd, Dadd, U64add, U64add]),
        Div => all([Div, Idiv, Udiv, Ddiv, I64div, U64div]),
        Mul => all([Mul, Umul, Umul, Dmul, U64mul, U64mul]),
        Max => all([Max, Imax, Umax, Dmax, I64max, U64max]),
        Min => all([Min, Imin, Umin, Dmin, I64min, U64min]),
        Ssg => all([Ssg, Issg, Issg, Dssg, I64ssg, I64ssg]),
        Seq => all([Fseq, Useq, Useq, Dseq, U64seq, U64seq]),
        Sne => all([Fsne, Usne, Usne, Dsne, U64sne, U64sne]),
        Sge => all([Fsge, Isge, Usge, Dsge, I64sge, U64sge]),
        Slt => all([Fslt, Islt, Uslt, Dslt, I64slt, U64slt]),
        Ceil => floats(Ceil, Dceil),
        Flr => floats(Flr, Dflr),
        Frc => floats(Frc, Dfrac),
        Rcp => floats(Rcp, Drcp),
        Round => floats(Round, Dround),
        Rsq => floats(Rsq, Drsq),
        Sqrt => floats(Sqrt, Dsqrt),
        Trunc => floats(Trunc, Dtrunc),
        Fma => mads(Fma, Dfma),
        Mad => mads(Mad, Dmad),
        Mod => Some([
            None,
            Some(Mod),
            Some(Umod),
            None,
            Some(I64mod),
            Some(U64mod),
        ]),
        Shl => Some([None, Some(Shl), Some(Shl), None, Some(U64shl), Some(U64shl)]),
        Ishr => Some([
            None,
            Some(Ishr),
            Some(Ushr),
            None,
            Some(I64shr),
            Some(U64shr),
        ]),
        Ibfe => integers(Ibfe, Ubfe),
        Imsb => integers(Imsb, Umsb),
        ImulHi => integers(ImulHi, UmulHi),
        Atomimax => integers(Atomimax, Atomumax),
        Atomimin => integers(Atomimin, Atomumin),
        Atomuadd => Some([
            Some(Atomfadd),
            Some(Atomuadd),
            Some(Atomuadd),
            None,
            None,
            None,
        ]),
        _ => None,
    }
}

/// The opcode that does `op` with the type of the operands.
#[doc(alias = "get_opcode")]
fn typed_opcode(op: Opcode, src0: &Src, src1: &Src) -> Result<Opcode, Error> {
    let Some(variants) = variants(op) else {
        return Ok(op);
    };
    let either = |ty| src0.ty == ty || src1.ty == ty;
    let ty = if has_resource(op) {
        src1.ty
    } else if let Some(ty) = [
        BaseType::Int64,
        BaseType::Uint64,
        BaseType::Double,
        BaseType::Float,
    ]
    .into_iter()
    .find(|&ty| either(ty))
    {
        ty
    } else if src0.ty == BaseType::Bool {
        BaseType::Int
    } else {
        src0.ty
    };
    let compares = matches!(op, Opcode::Seq | Opcode::Sne | Opcode::Sge | Opcode::Slt);
    let variant = match ty {
        BaseType::Int => 1,
        BaseType::Subroutine if compares => 1,
        BaseType::Uint => 2,
        BaseType::Double => 3,
        BaseType::Int64 => 4,
        BaseType::Uint64 => 5,
        _ => 0,
    };
    variants[variant].ok_or(Error::Invalid(op.name()))
}

impl Visitor<'_> {
    fn push(&mut self, instruction: Instruction) -> Result<usize, Error> {
        if self.code.instructions.len() >= MAX_INSTRUCTIONS {
            return Err(Error::TooLarge);
        }
        self.code.instructions.push(instruction);
        Ok(self.code.instructions.len() - 1)
    }

    /// Adds an instruction, and one for each number if they have 64 bits. Returns the index of the
    /// last one.
    #[doc(alias = "emit_asm")]
    pub(super) fn emit<const N: usize>(
        &mut self,
        op: Opcode,
        dst: Dst,
        sources: [Src; N],
    ) -> Result<usize, Error> {
        let mut sources = sources.into_iter();
        let mut src = [(); 4].map(|()| sources.next().unwrap_or_else(Src::undefined));
        let op = typed_opcode(op, &src[0], &src[1])?;

        // There is only one pair of address registers. All operands but the last one that needs
        // it are copied.
        let mut indirect = usize::from(dst.is_indirect());
        indirect += src.iter().filter(|s| s.is_indirect()).count();
        for src in src.iter_mut().rev() {
            if src.is_indirect() {
                self.load_addresses(src.reladdr.as_deref(), src.reladdr2.as_deref())?;
                if indirect != 1 {
                    let temp = self.temporary(Type::instance(src.ty, 4, 1, 0, false))?;
                    self.emit(Opcode::Mov, temp.clone().into(), [src.clone()])?;
                    *src = temp;
                }
                indirect -= 1;
            }
        }
        self.load_addresses(dst.reladdr.as_deref(), dst.reladdr2.as_deref())?;
        self.code.indirect_constants |= if dst.is_indirect() {
            dst.file.is_parameter()
        } else {
            src.iter()
                .any(|s| s.reladdr.is_some() && s.file.is_parameter())
        };

        let output_type = || {
            let decl = self.code.outputs.iter();
            let mut decl = decl.filter(|d| d.array_id != 0 && d.array_id == dst.array_id);
            decl.next().map_or(BaseType::Error, |d| d.base)
        };
        let dst_64bit = dst.ty.is_64bit()
            || dst.file == File::Output && dst.ty == BaseType::Array && output_type().is_64bit();
        let instruction = Instruction::new(op, dst, src, self.precise);
        if dst_64bit || instruction.src[0].ty.is_64bit() {
            self.emit_64bit(instruction, dst_64bit)
        } else {
            self.push(instruction)
        }
    }

    /// Adds a copy of the instruction for each component that it writes.
    fn emit_64bit(&mut self, original: Instruction, dst_64bit: bool) -> Result<usize, Error> {
        let mut first = original.clone();
        let mut address = None;
        let mut last = Err(Error::Invalid("64-bit instruction without a result"));
        for i in (0..4).filter(|i| original.dst.write_mask & 1 << i != 0) {
            let accesses_memory = matches!(original.op, Opcode::Load | Opcode::Store);
            if i > 1 && accesses_memory && address.is_none() {
                let temp = self.temporary(Type::UINT)?;
                let offset = self.int(16)?;
                let base = first.src[0].clone();
                self.emit(Opcode::Uadd, temp.clone().into(), [base, offset])?;
                address = Some(temp);
            }
            let mut inst = first.clone();
            inst.is_64bit_expanded = true;
            if dst_64bit {
                inst.dst.write_mask = if i % 2 == 1 {
                    mask::Z | mask::W
                } else {
                    mask::XY
                };
                if i > 1 {
                    if let Some(address) = &address {
                        inst.src[0] = address.clone();
                    }
                    if original.op != Opcode::Store {
                        inst.dst.index += 1;
                    }
                }
            } else {
                inst.dst.write_mask = 1 << i;
            }
            let splats = matches!(
                original.op,
                Opcode::F2d
                    | Opcode::U2d
                    | Opcode::I2d
                    | Opcode::I2i64
                    | Opcode::U2i64
                    | Opcode::Dldexp
                    | Opcode::Ldexp
            ) || original.op == Opcode::Ucmp && dst_64bit;
            for (src, original) in inst.src.iter_mut().zip(&original.src) {
                let component = original.swizzle.get(i);
                if src.ty.is_64bit() {
                    src.index = original.index;
                    if component > 1 {
                        src.double_reg2 = true;
                        src.index += 1;
                    }
                    src.swizzle = if component % 2 == 1 {
                        Swizzle::ZWZW
                    } else {
                        Swizzle::XYXY
                    };
                } else if splats {
                    src.swizzle = Swizzle::splat(component);
                }
            }
            // The original keeps changing the first instruction and makes copies of it.
            if !first.is_64bit_expanded {
                first = inst.clone();
            }
            last = Ok(self.push(inst)?);
        }
        last
    }

    /// Emits one instruction for each different number in the operands. For operations that only
    /// work on one number.
    pub(super) fn emit_scalar(
        &mut self,
        op: Opcode,
        dst: &Dst,
        src0: &Src,
        src1: Option<&Src>,
    ) -> Result<(), Error> {
        let undefined = Src::undefined().swizzled(Swizzle::X);
        let src1 = src1.unwrap_or(&undefined);
        let numbers = |i| (src0.swizzle.get(i), src1.swizzle.get(i));
        let mut left = dst.write_mask;
        for i in 0..4 {
            if left & 1 << i == 0 {
                continue;
            }
            let same = (i..4).filter(|&j| left & 1 << j != 0 && numbers(j) == numbers(i));
            let write_mask = same.fold(0, |mask, j| mask | 1 << j);
            let src0 = src0.clone().swizzled(src0.swizzle.scalar(i));
            let src1 = src1.clone().swizzled(src1.swizzle.scalar(i));
            self.emit(op, dst.clone().masked(write_mask), [src0, src1])?;
            left &= !write_mask;
        }
        Ok(())
    }

    fn load_addresses(
        &mut self,
        reladdr: Option<&Src>,
        reladdr2: Option<&Src>,
    ) -> Result<(), Error> {
        for (register, address) in [reladdr, reladdr2].into_iter().enumerate() {
            if let Some(address) = address {
                self.emit_address(register as i32, address.clone())?;
            }
        }
        Ok(())
    }

    #[doc(alias = "emit_arl")]
    pub(super) fn emit_address(&mut self, register: i32, src: Src) -> Result<(), Error> {
        let op = match src.ty {
            BaseType::Int | BaseType::Uint => Opcode::Uarl,
            _ => Opcode::Arl,
        };
        let registers = &mut self.code.address_registers;
        *registers = (*registers).max(register as usize + 1);
        self.emit(op, Dst::address(register), [src])?;
        Ok(())
    }

    #[doc(alias = "get_temp")]
    pub(super) fn temporary(&mut self, ty: Type) -> Result<Src, Error> {
        let size = type_size(ty);
        let mut src = if has_array_or_matrix(ty) {
            self.code.array_sizes.push(size);
            Src {
                array_id: self.code.array_sizes.len() as u32,
                ..Src::new(File::Array, 0, ty.base)
            }
        } else {
            let index = self.code.next_temp;
            self.code.next_temp = index.saturating_add(size);
            Src::new(File::Temporary, index as i32, ty.base)
        };
        if size > MAX_TEMPORARIES || self.code.next_temp > MAX_TEMPORARIES {
            return Err(Error::TooLarge);
        }
        if !ty.is_array() && !ty.is_record() {
            src.swizzle = Swizzle::for_size(ty.vector_elements.into());
        }
        Ok(src)
    }

    /// Finds or adds an immediate. 64-bit numbers take two words each.
    #[doc(alias = "add_constant")]
    pub(super) fn immediate(&mut self, words: &[u32], ty: BaseType) -> Result<i32, Error> {
        let slots = || words.chunks(4);
        let count = slots().count();
        let mut places = self.code.immediates.windows(count);
        let found = places.position(|place| {
            place
                .iter()
                .zip(slots())
                .all(|(immediate, words)| immediate.ty == ty && immediate.words == words)
        });
        let index = found.unwrap_or_else(|| {
            let index = self.code.immediates.len();
            self.code.immediates.extend(slots().map(|words| Immediate {
                ty,
                words: words.to_vec(),
            }));
            index
        });
        Ok(index as i32)
    }

    #[doc(alias = "st_src_reg_for_float")]
    pub(super) fn float(&mut self, value: f32) -> Result<Src, Error> {
        let index = self.immediate(&[value.to_bits()], BaseType::Float)?;
        Ok(Src::new(File::Immediate, index, BaseType::Float))
    }

    #[doc(alias = "st_src_reg_for_int")]
    pub(super) fn int(&mut self, value: i32) -> Result<Src, Error> {
        let index = self.immediate(&[value as u32], BaseType::Int)?;
        Ok(Src::new(File::Immediate, index, BaseType::Int))
    }

    /// The number 0 with 64 bits.
    #[doc(alias = "st_src_reg_for_double")]
    #[doc(alias = "st_src_reg_for_int64")]
    pub(super) fn zero_64bit(&mut self, ty: BaseType) -> Result<Src, Error> {
        let index = self.immediate(&[0; 2], BaseType::Double)?;
        Ok(Src::new(File::Immediate, index, ty).swizzled(Swizzle::XYXY))
    }
}

#[doc(alias = "type_has_array_or_matrix")]
fn has_array_or_matrix(ty: Type) -> bool {
    ty.is_array()
        || ty.is_matrix()
        || ty.is_record() && ty.members().iter().any(|m| has_array_or_matrix(m.ty))
}
