// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_nv50::{BitSet, DataFile, Program, Storage};

/// The registers that are taken while one value looks for a free one.
///
/// Registers are counted in units: 4 bytes in the file for general purpose, a whole register in
/// the others.
#[doc(alias = "RegisterSet")]
pub struct Registers {
    files: [File; DataFile::LAST_REGISTER_FILE as usize + 1],
}

struct File {
    taken: BitSet,
    /// The last register that was ever given away, -1 for none.
    #[doc(alias = "fill")]
    max: i32,
}

impl Registers {
    pub fn new(prog: &Program) -> Self {
        let files = [
            DataFile::Null,
            DataFile::Gpr,
            DataFile::Predicate,
            DataFile::Flags,
            DataFile::Address,
        ];
        Self {
            files: files.map(|file| File {
                taken: BitSet::new(prog.file_size(file)),
                max: -1,
            }),
        }
    }

    pub fn size(&self, file: DataFile) -> u32 {
        self.files[file as usize].taken.size()
    }

    #[doc(alias = "getMaxAssigned")]
    pub fn max(&self, file: DataFile) -> i32 {
        self.files[file as usize].max
    }

    #[doc(alias = "reset")]
    pub fn free_all(&mut self, file: DataFile) {
        self.files[file as usize].taken.fill(0);
    }

    pub fn forget_max(&mut self, file: DataFile) {
        self.files[file as usize].max = -1;
    }

    /// Takes free registers below `end`.
    pub fn assign(&mut self, file: DataFile, count: u32, end: u32) -> Option<i32> {
        let file = &mut self.files[file as usize];
        let reg = file.taken.find_free_range(count, end)? as i32;
        file.max = file.max.max(reg + count as i32 - 1);
        Some(reg)
    }

    pub fn occupy(&mut self, file: DataFile, reg: i32, count: u32) {
        let file = &mut self.files[file as usize];
        file.taken.set_range(reg as u32, count);
        file.max = file.max.max(reg + count as i32 - 1);
    }

    /// Takes the registers behind `reg` with a bit in the mask.
    pub fn occupy_mask(&mut self, file: DataFile, reg: i32, mask: u8) {
        let file = &mut self.files[file as usize];
        file.taken
            .set_mask(reg as u32 & !31, u32::from(mask) << (reg % 32));
    }

    /// Takes these registers if they are free.
    #[doc(alias = "testOccupy")]
    pub fn try_occupy(&mut self, file: DataFile, reg: i32, count: u32) -> bool {
        let free = !self.files[file as usize]
            .taken
            .test_range(reg as u32, count);
        if free {
            self.occupy(file, reg, count);
        }
        free
    }
}

/// The number of units of a value.
pub fn units(reg: &Storage) -> u32 {
    u32::from(reg.size) >> reg.file.unit()
}

/// Registers with at least 4 bytes are counted in words, smaller ones in units.
#[doc(alias = "idToBytes")]
pub fn id_to_bytes(reg: &Storage) -> u32 {
    reg.u32().wrapping_mul(reg.size.min(4).into())
}

#[doc(alias = "idToUnits")]
pub fn id_to_units(reg: &Storage) -> i32 {
    (id_to_bytes(reg) >> reg.file.unit()) as i32
}

#[doc(alias = "bytesToId")]
pub fn bytes_to_id(reg: &Storage, bytes: u32) -> i32 {
    let shift = if reg.size < 4 { reg.file.unit() } else { 2 };
    (bytes >> shift) as i32
}

#[doc(alias = "unitsToId")]
pub fn units_to_id(reg: &Storage, unit: i32) -> i32 {
    if reg.size < 4 {
        unit
    } else {
        (unit << reg.file.unit()) / 4
    }
}
