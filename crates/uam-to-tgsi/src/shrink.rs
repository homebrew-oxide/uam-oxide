// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_link::Slots;
use uam_types::slots::varying_slot::PATCH0;

use crate::visit::InOut;

pub fn inputs(slots: &mut Slots, inputs: &mut [InOut]) {
    let (used, patches) = (&mut slots.inputs_read, &mut slots.patch_inputs_read);
    shrink(inputs, used, slots.dual_slot_inputs, patches);
}

pub fn outputs(slots: &mut Slots, outputs: &mut [InOut]) {
    let (used, patches) = (&mut slots.outputs_written, &mut slots.patch_outputs_written);
    shrink(outputs, used, 0, patches);
}

/// Removes the unused ends of arrays. All that is left counts as used.
#[doc(alias = "shrink_array_declarations")]
fn shrink(declarations: &mut [InOut], used: &mut u64, dual_slots: u64, patches: &mut u32) {
    let bit = |slot: u32| 1_u64.wrapping_shl(slot);
    let patch0 = PATCH0 as u32;
    for decl in declarations.iter_mut().filter(|d| d.array_id != 0) {
        let is_used = |slot: u32| {
            if decl.location >= patch0 {
                u64::from(*patches) & bit(slot - patch0) != 0
            } else {
                (*used & bit(slot)) | (dual_slots & bit(slot.wrapping_sub(1))) != 0
            }
        };
        let mut slots = decl.location..decl.location + decl.size;
        while slots.start < slots.end && !is_used(slots.start) {
            slots.start += 1;
        }
        while slots.start < slots.end && !is_used(slots.end - 1) {
            slots.end -= 1;
        }
        decl.location = slots.start;
        decl.size = slots.len() as u32;
        for slot in slots.skip(1) {
            if decl.location >= patch0 {
                *patches |= bit(slot - patch0) as u32;
            } else {
                *used |= bit(slot);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use uam_tgsi::InterpolateLoc;
    use uam_types::{BaseType, InterpMode};

    use super::*;

    fn array(location: u32, size: u32) -> InOut {
        InOut {
            location,
            array_id: 1,
            size,
            interpolate_location: InterpolateLoc::Center,
            interpolation: InterpMode::None,
            streams: 0,
            base: BaseType::Float,
            usage_mask: 0xf,
            invariant: false,
        }
    }

    #[test]
    fn arrays_lose_unused_ends() {
        let mut slots = Slots {
            outputs_written: 0b1010 << 32,
            patch_outputs_written: 0b10,
            ..Slots::default()
        };
        let mut outputs = [array(32, 6), array(PATCH0 as u32, 3), array(40, 2)];
        super::outputs(&mut slots, &mut outputs);
        let ranges = outputs.map(|o| (o.location, o.size));
        assert_eq!(ranges, [(33, 3), (PATCH0 as u32 + 1, 1), (42, 0)]);
        assert_eq!(slots.outputs_written, 0b1110 << 32);
        assert_eq!(slots.patch_outputs_written, 0b10);
    }
}
