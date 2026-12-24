// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

//! Numbers of the inputs, outputs and system values.

/// Inputs of the vertex shader.
pub mod vert_attrib {
    pub const POS: i32 = 0;
    pub const NORMAL: i32 = 1;
    pub const COLOR0: i32 = 2;
    pub const COLOR1: i32 = 3;
    pub const FOG: i32 = 4;
    pub const COLOR_INDEX: i32 = 5;
    pub const EDGEFLAG: i32 = 6;
    pub const TEX0: i32 = 7;
    pub const TEX1: i32 = 8;
    pub const TEX2: i32 = 9;
    pub const TEX3: i32 = 10;
    pub const TEX4: i32 = 11;
    pub const TEX5: i32 = 12;
    pub const TEX6: i32 = 13;
    pub const TEX7: i32 = 14;
    pub const POINT_SIZE: i32 = 15;
    pub const GENERIC0: i32 = 16;
    pub const GENERIC1: i32 = 17;
    pub const GENERIC2: i32 = 18;
    pub const GENERIC3: i32 = 19;
    pub const GENERIC4: i32 = 20;
    pub const GENERIC5: i32 = 21;
    pub const GENERIC6: i32 = 22;
    pub const GENERIC7: i32 = 23;
    pub const GENERIC8: i32 = 24;
    pub const GENERIC9: i32 = 25;
    pub const GENERIC10: i32 = 26;
    pub const GENERIC11: i32 = 27;
    pub const GENERIC12: i32 = 28;
    pub const GENERIC13: i32 = 29;
    pub const GENERIC14: i32 = 30;
    pub const GENERIC15: i32 = 31;
    pub const MAX: i32 = 32;
}

/// Values that go from one stage to the next.
pub mod varying_slot {
    pub const POS: i32 = 0;
    pub const COL0: i32 = 1;
    pub const COL1: i32 = 2;
    pub const FOGC: i32 = 3;
    pub const TEX0: i32 = 4;
    pub const TEX1: i32 = 5;
    pub const TEX2: i32 = 6;
    pub const TEX3: i32 = 7;
    pub const TEX4: i32 = 8;
    pub const TEX5: i32 = 9;
    pub const TEX6: i32 = 10;
    pub const TEX7: i32 = 11;
    pub const PSIZ: i32 = 12;
    pub const BFC0: i32 = 13;
    pub const BFC1: i32 = 14;
    pub const EDGE: i32 = 15;
    pub const CLIP_VERTEX: i32 = 16;
    pub const CLIP_DIST0: i32 = 17;
    pub const CLIP_DIST1: i32 = 18;
    pub const CULL_DIST0: i32 = 19;
    pub const CULL_DIST1: i32 = 20;
    pub const PRIMITIVE_ID: i32 = 21;
    pub const LAYER: i32 = 22;
    pub const VIEWPORT: i32 = 23;
    pub const FACE: i32 = 24;
    pub const PNTC: i32 = 25;
    pub const TESS_LEVEL_OUTER: i32 = 26;
    pub const TESS_LEVEL_INNER: i32 = 27;
    pub const BOUNDING_BOX0: i32 = 28;
    pub const BOUNDING_BOX1: i32 = 29;
    pub const VIEW_INDEX: i32 = 30;
    pub const VIEWPORT_MASK: i32 = 31;
    pub const VAR0: i32 = 32;
    pub const VAR1: i32 = 33;
    pub const VAR2: i32 = 34;
    pub const VAR3: i32 = 35;
    pub const VAR4: i32 = 36;
    pub const VAR5: i32 = 37;
    pub const VAR6: i32 = 38;
    pub const VAR7: i32 = 39;
    pub const VAR8: i32 = 40;
    pub const VAR9: i32 = 41;
    pub const VAR10: i32 = 42;
    pub const VAR11: i32 = 43;
    pub const VAR12: i32 = 44;
    pub const VAR13: i32 = 45;
    pub const VAR14: i32 = 46;
    pub const VAR15: i32 = 47;
    pub const VAR16: i32 = 48;
    pub const VAR17: i32 = 49;
    pub const VAR18: i32 = 50;
    pub const VAR19: i32 = 51;
    pub const VAR20: i32 = 52;
    pub const VAR21: i32 = 53;
    pub const VAR22: i32 = 54;
    pub const VAR23: i32 = 55;
    pub const VAR24: i32 = 56;
    pub const VAR25: i32 = 57;
    pub const VAR26: i32 = 58;
    pub const VAR27: i32 = 59;
    pub const VAR28: i32 = 60;
    pub const VAR29: i32 = 61;
    pub const VAR30: i32 = 62;
    pub const VAR31: i32 = 63;
    pub const MAX_VARYING: i32 = 32;
    pub const MAX: i32 = VAR0 + MAX_VARYING;
    pub const PATCH0: i32 = MAX;
    pub const TESS_MAX: i32 = PATCH0 + MAX_VARYING;
}

/// Values that the hardware gives to a shader.
pub mod system_value {
    pub const SUBGROUP_SIZE: i32 = 0;
    pub const SUBGROUP_INVOCATION: i32 = 1;
    pub const SUBGROUP_EQ_MASK: i32 = 2;
    pub const SUBGROUP_GE_MASK: i32 = 3;
    pub const SUBGROUP_GT_MASK: i32 = 4;
    pub const SUBGROUP_LE_MASK: i32 = 5;
    pub const SUBGROUP_LT_MASK: i32 = 6;
    pub const NUM_SUBGROUPS: i32 = 7;
    pub const SUBGROUP_ID: i32 = 8;
    pub const VERTEX_ID: i32 = 9;
    pub const INSTANCE_ID: i32 = 10;
    pub const INSTANCE_INDEX: i32 = 11;
    pub const VERTEX_ID_ZERO_BASE: i32 = 12;
    pub const BASE_VERTEX: i32 = 13;
    pub const FIRST_VERTEX: i32 = 14;
    pub const IS_INDEXED_DRAW: i32 = 15;
    pub const BASE_INSTANCE: i32 = 16;
    pub const DRAW_ID: i32 = 17;
    pub const INVOCATION_ID: i32 = 18;
    pub const FRAG_COORD: i32 = 19;
    pub const FRONT_FACE: i32 = 20;
    pub const SAMPLE_ID: i32 = 21;
    pub const SAMPLE_POS: i32 = 22;
    pub const SAMPLE_MASK_IN: i32 = 23;
    pub const HELPER_INVOCATION: i32 = 24;
    pub const TESS_COORD: i32 = 25;
    pub const VERTICES_IN: i32 = 26;
    pub const PRIMITIVE_ID: i32 = 27;
    pub const TESS_LEVEL_OUTER: i32 = 28;
    pub const TESS_LEVEL_INNER: i32 = 29;
    pub const LOCAL_INVOCATION_ID: i32 = 30;
    pub const LOCAL_INVOCATION_INDEX: i32 = 31;
    pub const GLOBAL_INVOCATION_ID: i32 = 32;
    pub const WORK_GROUP_ID: i32 = 33;
    pub const NUM_WORK_GROUPS: i32 = 34;
    pub const LOCAL_GROUP_SIZE: i32 = 35;
    pub const GLOBAL_GROUP_SIZE: i32 = 36;
    pub const WORK_DIM: i32 = 37;
    pub const DEVICE_INDEX: i32 = 38;
    pub const VIEW_INDEX: i32 = 39;
    pub const VERTEX_CNT: i32 = 40;
    pub const VARYING_COORD: i32 = 41;
    pub const MAX: i32 = 42;
}

/// Outputs of the fragment shader.
pub mod frag_result {
    pub const DEPTH: i32 = 0;
    pub const STENCIL: i32 = 1;
    pub const COLOR: i32 = 2;
    pub const SAMPLE_MASK: i32 = 3;
    pub const DATA0: i32 = 4;
    pub const DATA1: i32 = 5;
    pub const DATA2: i32 = 6;
    pub const DATA3: i32 = 7;
    pub const DATA4: i32 = 8;
    pub const DATA5: i32 = 9;
    pub const DATA6: i32 = 10;
    pub const DATA7: i32 = 11;
    pub const MAX: i32 = DATA0 + 8;
}
