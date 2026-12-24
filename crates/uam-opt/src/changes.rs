// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_ir::{List, VarId};

/// The components of variables that a list writes, and whether it can write everything.
pub type Writes = (HashMap<VarId, u32>, bool);

/// Loops inside more loops than this are left as they are. The original visits them 2^64 times, so
/// there is no result of it that could differ.
pub const MAX_NESTED_LOOPS: u32 = 64;

/// Counts the changes of a pass that visits the body of a loop twice, first without what is known
/// in front of the loop. The first visit depends on nothing but the body, so it is not repeated
/// until something changes. Otherwise the time would double with each level of nested loops.
#[derive(Default)]
pub struct Changes {
    pub count: u64,
    /// The number of loops around the current list.
    pub loops: u32,
    settled: HashMap<List, (u64, Writes)>,
}

impl Changes {
    /// What the first visit of `body` returns if it would change nothing.
    pub fn settled(&self, body: List) -> Option<Writes> {
        let (count, writes) = self.settled.get(&body)?;
        (*count == self.count).then(|| writes.clone())
    }

    /// Remembers the result of a first visit that began when there were `before` changes.
    pub fn settle(&mut self, body: List, before: u64, writes: &Writes) {
        if before == self.count {
            self.settled.insert(body, (before, writes.clone()));
        }
    }
}
