// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_types::numbered_enum;

numbered_enum! {
    /// Functions that no IR stands for. The back end knows what they do.
    #[doc(alias = "ir_intrinsic_id")]
    #[derive(Default)]
    pub enum Intrinsic {
        /// Any other function.
        #[default]
        Invalid,
        GenericLoad,
        GenericStore,
        GenericAtomicAdd,
        GenericAtomicAnd,
        GenericAtomicOr,
        GenericAtomicXor,
        GenericAtomicMin,
        GenericAtomicMax,
        GenericAtomicExchange,
        GenericAtomicCompSwap,
        AtomicCounterRead,
        AtomicCounterIncrement,
        AtomicCounterPredecrement,
        AtomicCounterAdd,
        AtomicCounterAnd,
        AtomicCounterOr,
        AtomicCounterXor,
        AtomicCounterMin,
        AtomicCounterMax,
        AtomicCounterExchange,
        AtomicCounterCompSwap,
        ImageLoad,
        ImageStore,
        ImageAtomicAdd,
        ImageAtomicAnd,
        ImageAtomicOr,
        ImageAtomicXor,
        ImageAtomicMin,
        ImageAtomicMax,
        ImageAtomicExchange,
        ImageAtomicCompSwap,
        ImageSize,
        ImageSamples,
        SsboLoad,
        SsboStore,
        SsboAtomicAdd,
        SsboAtomicAnd,
        SsboAtomicOr,
        SsboAtomicXor,
        SsboAtomicMin,
        SsboAtomicMax,
        SsboAtomicExchange,
        SsboAtomicCompSwap,
        MemoryBarrier,
        ShaderClock,
        GroupMemoryBarrier,
        MemoryBarrierAtomicCounter,
        MemoryBarrierBuffer,
        MemoryBarrierImage,
        MemoryBarrierShared,
        BeginInvocationInterlock,
        EndInvocationInterlock,
        VoteAll,
        VoteAny,
        VoteEq,
        Ballot,
        ReadInvocation,
        ReadFirstInvocation,
        SharedLoad,
        SharedStore,
        SharedAtomicAdd,
        SharedAtomicAnd,
        SharedAtomicOr,
        SharedAtomicXor,
        SharedAtomicMin,
        SharedAtomicMax,
        SharedAtomicExchange,
        SharedAtomicCompSwap,
    }
}

impl Intrinsic {
    /// The operation on a kind of memory that a generic one stands for. `load` is the first
    /// intrinsic of this kind of memory.
    #[doc(alias = "MAP_INTRINSIC_TO_TYPE")]
    pub fn for_memory(self, load: Self) -> Option<Self> {
        let offset = (self as u32).checked_sub(Self::GenericLoad as u32)?;
        Self::from_number(load as u32 + offset)
    }
}
