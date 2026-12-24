// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::ops::{Index, IndexMut};

use uam_types::types::intern;
use uam_types::{
    DepthLayout, InterpMode, MatrixLayout, Packing, Precision, Type, named_enum, numbered_enum,
};

use crate::{Constant, Deref, Intrinsic, Rvalue};

macro_rules! ids {
    ($($(#[$meta:meta])* $name:ident),*) => {
        $($(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u32);)*
    };
}

ids! {
    /// A variable of an [`Ir`].
    VarId,
    /// A signature of a function of an [`Ir`].
    SigId,
    /// A function of an [`Ir`].
    FuncId,
    /// A place for an instruction of an [`Ir`].
    NodeId,
    /// A list of instructions of an [`Ir`]. Nodes stand in no more than one list.
    #[doc(alias = "exec_list")]
    List
}

named_enum! {
    #[doc(alias = "ir_variable_mode")]
    pub enum VarMode {
        /// A global or local variable.
        Auto = "auto",
        Uniform = "uniform",
        ShaderStorage = "shader_storage",
        ShaderShared = "shader_shared",
        ShaderIn = "shader_in",
        ShaderOut = "shader_out",
        FunctionIn = "function_in",
        FunctionOut = "function_out",
        FunctionInout = "function_inout",
        /// An `in` parameter that has to be a constant expression.
        ConstIn = "const_in",
        SystemValue = "system_value",
        Temporary = "temporary",
    }
}

numbered_enum! {
    #[doc(alias = "ir_var_declaration_type")]
    #[derive(Default)]
    pub enum Declared {
        #[default]
        Normally,
        InBlock,
        /// Built-in variables that the shader does not declare.
        Implicitly,
        /// Made by the compiler, not visible outside.
        Hidden,
    }
}

/// Everything about a variable that can be copied to another one as a whole.
#[doc(alias = "ir_variable_data")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VarData {
    pub mode: VarMode,
    pub read_only: bool,
    pub centroid: bool,
    pub sample: bool,
    pub patch: bool,
    pub explicit_invariant: bool,
    pub invariant: bool,
    pub precise: bool,
    pub used: bool,
    pub assigned: bool,
    pub always_active_io: bool,
    pub how_declared: Declared,
    pub interpolation: InterpMode,
    pub origin_upper_left: bool,
    pub pixel_center_integer: bool,
    pub explicit_location: bool,
    pub explicit_index: bool,
    pub explicit_binding: bool,
    pub explicit_component: bool,
    pub has_initializer: bool,
    pub is_unmatched_generic_inout: bool,
    pub is_xfb_only: bool,
    pub explicit_xfb_buffer: bool,
    pub explicit_xfb_offset: bool,
    pub explicit_xfb_stride: bool,
    /// The first component of the location that the variable uses.
    pub location_frac: u8,
    pub matrix_layout: MatrixLayout,
    pub from_named_ifc_block: bool,
    pub must_be_shader_input: bool,
    /// The input of the blend unit for a second color.
    pub index: u8,
    pub precision: Precision,
    pub depth_layout: DepthLayout,
    pub memory_read_only: bool,
    pub memory_write_only: bool,
    pub memory_coherent: bool,
    pub memory_volatile: bool,
    pub memory_restrict: bool,
    pub from_ssbo_unsized_array: bool,
    pub implicit_sized_array: bool,
    pub fb_fetch_output: bool,
    pub bindless: bool,
    pub bound: bool,
    /// The extension that a use of the variable gives a warning for, see
    /// [`VarData::extension_warning`].
    pub warn_extension_index: u8,
    /// OpenGL number of the format of an image.
    pub image_format: u16,
    pub binding: i16,
    /// A number of [`uam_types::slots`] for inputs and outputs, -1 while there is none.
    pub location: i32,
    pub param_index: i32,
    pub stream: u32,
    pub offset: u32,
    /// The highest index that the shader uses, -1 if there is none.
    pub max_array_access: i32,
    pub xfb_buffer: u32,
    pub xfb_stride: u32,
}

const WARN_EXTENSIONS: [&str; 3] = [
    "",
    "GL_ARB_shader_stencil_export",
    "GL_AMD_shader_stencil_export",
];

impl VarData {
    pub fn new(mode: VarMode) -> Self {
        Self {
            mode,
            read_only: false,
            centroid: false,
            sample: false,
            patch: false,
            explicit_invariant: false,
            invariant: false,
            precise: false,
            used: false,
            assigned: false,
            always_active_io: false,
            how_declared: Declared::Normally,
            interpolation: InterpMode::None,
            origin_upper_left: false,
            pixel_center_integer: false,
            explicit_location: false,
            explicit_index: false,
            explicit_binding: false,
            explicit_component: false,
            has_initializer: false,
            is_unmatched_generic_inout: false,
            is_xfb_only: false,
            explicit_xfb_buffer: false,
            explicit_xfb_offset: false,
            explicit_xfb_stride: false,
            location_frac: 0,
            matrix_layout: MatrixLayout::Inherited,
            from_named_ifc_block: false,
            must_be_shader_input: false,
            index: 0,
            precision: Precision::None,
            depth_layout: DepthLayout::None,
            memory_read_only: false,
            memory_write_only: false,
            memory_coherent: false,
            memory_volatile: false,
            memory_restrict: false,
            from_ssbo_unsized_array: false,
            implicit_sized_array: false,
            fb_fetch_output: false,
            bindless: false,
            bound: false,
            warn_extension_index: 0,
            image_format: 0,
            binding: 0,
            location: -1,
            param_index: 0,
            stream: 0,
            offset: 0,
            max_array_access: -1,
            xfb_buffer: 0,
            xfb_stride: 0,
        }
    }

    /// Makes a use of the variable give a warning for an extension.
    pub fn enable_extension_warning(&mut self, extension: &str) {
        let index = WARN_EXTENSIONS.iter().position(|&e| e == extension);
        self.warn_extension_index = index.unwrap_or(0) as u8;
    }
}

/// A piece of the state of OpenGL that a built-in uniform stands for.
#[doc(alias = "ir_state_slot")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateSlot {
    pub tokens: [i16; 5],
    pub swizzle: i32,
}

#[doc(alias = "ir_variable")]
#[derive(Clone, Debug)]
pub struct Variable {
    pub ty: Type,
    /// `None` for temporaries of the compiler, see [`Variable::name`].
    pub given_name: Option<&'static str>,
    pub data: VarData,
    interface: Option<Type>,
    /// The highest index into each member that is an array, for an instance of a block.
    pub max_ifc_array_access: Option<Vec<i32>>,
    pub state_slots: Vec<StateSlot>,
    pub constant_value: Option<Constant>,
    pub constant_initializer: Option<Constant>,
    /// The declaration in a list of instructions. Parameters of functions have none.
    pub node: Option<NodeId>,
}

impl Variable {
    /// Temporaries lose their name.
    pub fn new(ty: Type, name: &str, mode: VarMode) -> Self {
        let mut var = Self {
            ty,
            given_name: (mode != VarMode::Temporary).then(|| intern(name)),
            data: VarData::new(mode),
            interface: None,
            max_ifc_array_access: None,
            state_slots: Vec::new(),
            constant_value: None,
            constant_initializer: None,
            node: None,
        };
        if ty.without_array().is_interface() {
            var.init_interface_type(ty.without_array());
        }
        var
    }

    pub fn name(&self) -> &'static str {
        self.given_name.unwrap_or("compiler_temp")
    }

    /// The type of the block that the variable is or that it is a member of.
    #[doc(alias = "get_interface_type")]
    pub fn interface_type(&self) -> Option<Type> {
        self.interface
    }

    #[doc(alias = "get_interface_type_packing")]
    pub fn interface_packing(&self) -> Option<Packing> {
        self.interface.map(|ty| ty.packing)
    }

    pub fn init_interface_type(&mut self, ty: Type) {
        self.interface = Some(ty);
        if self.is_interface_instance() {
            self.max_ifc_array_access = Some(vec![-1; ty.length as usize]);
        }
    }

    /// Changes the type of the block and keeps what is known about its members.
    pub fn change_interface_type(&mut self, ty: Option<Type>) {
        self.interface = ty;
    }

    pub fn reinit_interface_type(&mut self, ty: Type) {
        self.max_ifc_array_access = None;
        self.init_interface_type(ty);
    }

    pub fn is_interface_instance(&self) -> bool {
        self.interface == Some(self.ty.without_array())
    }

    pub fn is_in_buffer_block(&self) -> bool {
        matches!(self.data.mode, VarMode::Uniform | VarMode::ShaderStorage)
            && self.interface.is_some()
    }

    pub fn is_in_shader_storage_block(&self) -> bool {
        self.data.mode == VarMode::ShaderStorage && self.interface.is_some()
    }

    pub fn contains_bindless(&self) -> bool {
        (self.ty.contains_sampler() || self.ty.contains_image())
            && (self.data.bindless || self.data.mode != VarMode::Uniform)
    }

    /// What kind of variable it is, for messages.
    pub fn mode_string(&self) -> &'static str {
        match self.data.mode {
            VarMode::Auto if self.data.read_only => "global constant",
            VarMode::Auto => "global variable",
            VarMode::Uniform => "uniform",
            VarMode::ShaderStorage => "buffer",
            VarMode::ShaderIn | VarMode::SystemValue => "shader input",
            VarMode::ShaderOut => "shader output",
            VarMode::FunctionIn | VarMode::ConstIn => "function input",
            VarMode::FunctionOut => "function output",
            VarMode::FunctionInout => "function inout",
            VarMode::Temporary => "compiler temporary",
            VarMode::ShaderShared => "invalid variable",
        }
    }
}

#[doc(alias = "ir_function_signature")]
#[derive(Clone, Debug)]
pub struct Signature {
    pub function: FuncId,
    pub return_type: Type,
    pub parameters: Vec<VarId>,
    pub is_defined: bool,
    pub is_builtin: bool,
    pub intrinsic: Intrinsic,
    pub body: List,
    /// The signature that this one is a copy of.
    pub origin: Option<SigId>,
}

#[doc(alias = "ir_function")]
#[derive(Clone, Debug)]
pub struct Function {
    pub name: &'static str,
    pub signatures: Vec<SigId>,
    pub is_subroutine: bool,
    pub subroutine_types: Vec<Type>,
    pub subroutine_index: i32,
}

impl Function {
    pub fn new(name: &str) -> Self {
        Self {
            name: intern(name),
            signatures: Vec::new(),
            is_subroutine: false,
            subroutine_types: Vec::new(),
            subroutine_index: -1,
        }
    }
}

#[doc(alias = "ir_assignment")]
#[derive(Clone, Debug)]
pub struct Assign {
    pub lhs: Rvalue,
    pub rhs: Rvalue,
    pub condition: Option<Rvalue>,
    /// The components of a scalar or vector that are written, 0 for other types.
    pub write_mask: u32,
}

impl Assign {
    /// Writes all components of `lhs`, which may be a swizzle.
    pub fn new(lhs: impl Into<Rvalue>, rhs: impl Into<Rvalue>, condition: Option<Rvalue>) -> Self {
        let rhs = rhs.into();
        let ty = rhs.ty();
        let write_mask = if ty.is_scalar() || ty.is_vector() {
            (1 << ty.vector_elements) - 1
        } else {
            0
        };
        let mut assign = Self::with_mask(Rvalue::Error, rhs, condition, write_mask);
        assign.set_lhs(lhs.into());
        assign
    }

    /// `rhs` has one component for each bit of the mask.
    pub fn with_mask(
        lhs: impl Into<Rvalue>,
        rhs: impl Into<Rvalue>,
        condition: Option<Rvalue>,
        write_mask: u32,
    ) -> Self {
        Self {
            lhs: lhs.into(),
            rhs: rhs.into(),
            condition,
            write_mask,
        }
    }

    /// Sets what is written. Swizzles become a part of the mask and of the right side.
    pub fn set_lhs(&mut self, mut lhs: Rvalue) {
        let mut swizzled = false;
        while let Rvalue::Swizzle(swizzle) = lhs {
            let mut write_mask = 0;
            let mut components = [0; 4];
            for (i, &c) in swizzle.mask.used().iter().enumerate() {
                write_mask |= (self.write_mask >> i & 1) << c;
                components[usize::from(c)] = i as u8;
            }
            self.write_mask = write_mask;
            lhs = *swizzle.value;
            let mask = crate::Mask {
                components,
                count: lhs.ty().vector_elements,
            };
            self.wrap_rhs(mask);
            swizzled = true;
        }
        if swizzled {
            let mut components = [0; 4];
            let mut count = 0;
            for i in (0..4).filter(|i| self.write_mask & 1 << i != 0) {
                components[count] = i;
                count += 1;
            }
            let count = count as u8;
            self.wrap_rhs(crate::Mask { components, count });
        }
        self.lhs = lhs;
    }

    fn wrap_rhs(&mut self, mask: crate::Mask) {
        let rhs = std::mem::replace(&mut self.rhs, Rvalue::Error);
        self.rhs = Rvalue::masked(rhs, mask);
    }

    /// The variable if all of it is written.
    pub fn whole_variable_written(&self, ir: &Ir) -> Option<VarId> {
        let var = self.lhs.whole_variable()?;
        let ty = ir[var].ty;
        let all = (1 << ty.vector_elements) - 1;
        (ty.is_scalar() || !ty.is_vector() || self.write_mask == all).then_some(var)
    }
}

#[doc(alias = "ir_call")]
#[derive(Clone, Debug)]
pub struct Call {
    pub callee: SigId,
    /// The variable that gets the result.
    pub return_deref: Option<Rvalue>,
    pub args: Vec<Rvalue>,
    /// The subroutine uniform that the function is called through, with the index into it if it is
    /// an array.
    pub sub_var: Option<(VarId, Option<Rvalue>)>,
}

#[doc(alias = "ir_instruction")]
#[derive(Clone, Debug)]
pub enum Inst {
    /// The declaration of a variable.
    Variable(VarId),
    Function(FuncId),
    Assign(Assign),
    Call(Call),
    #[doc(alias = "ir_if")]
    If(Rvalue, List, List),
    #[doc(alias = "ir_loop")]
    Loop(List),
    Break,
    Continue,
    #[doc(alias = "ir_return")]
    Return(Option<Rvalue>),
    #[doc(alias = "ir_discard")]
    Discard(Option<Rvalue>),
    #[doc(alias = "ir_emit_vertex")]
    EmitVertex(Rvalue),
    #[doc(alias = "ir_end_primitive")]
    EndPrimitive(Rvalue),
    #[doc(alias = "ir_barrier")]
    Barrier,
}

impl Inst {
    /// Whether what stands behind it in the same list is not reached.
    pub fn is_jump(&self) -> bool {
        matches!(
            self,
            Self::Break | Self::Continue | Self::Return(_) | Self::Discard(_)
        )
    }

    /// The values that stand directly in it, in the order in which the original visits them.
    pub fn values(&self) -> Vec<&Rvalue> {
        match self {
            Self::Assign(a) => [&a.lhs, &a.rhs].into_iter().chain(&a.condition).collect(),
            Self::Call(c) => c.return_deref.iter().chain(&c.args).collect(),
            Self::If(value, ..) | Self::EmitVertex(value) | Self::EndPrimitive(value) => {
                vec![value]
            }
            Self::Return(value) | Self::Discard(value) => value.iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Like [`Inst::values`], to change them.
    pub fn values_mut(&mut self) -> Vec<&mut Rvalue> {
        match self {
            Self::Assign(a) => [&mut a.lhs, &mut a.rhs]
                .into_iter()
                .chain(&mut a.condition)
                .collect(),
            Self::Call(c) => c.return_deref.iter_mut().chain(&mut c.args).collect(),
            Self::If(value, ..) | Self::EmitVertex(value) | Self::EndPrimitive(value) => {
                vec![value]
            }
            Self::Return(value) | Self::Discard(value) => value.iter_mut().collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
enum Slot {
    /// The two ends of a list.
    Sentinel,
    Inst(Inst),
    /// Someone is working on the instruction, see [`Ir::take`].
    Taken,
}

#[derive(Clone, Debug)]
struct Node {
    slot: Slot,
    prev: u32,
    next: u32,
}

/// Owns all variables, functions and instructions of a shader. The parts refer to each other by
/// numbers. Nothing is ever freed before the whole shader, so numbers stay valid.
#[derive(Clone, Debug)]
pub struct Ir {
    vars: Vec<Variable>,
    sigs: Vec<Signature>,
    funcs: Vec<Function>,
    nodes: Vec<Node>,
    /// The size of the values in instructions from [`Ir::new_copy`], see [`Ir::is_too_large`].
    copied_values: usize,
    /// Global variables and functions.
    pub body: List,
}

impl Default for Ir {
    fn default() -> Self {
        let mut ir = Self {
            vars: Vec::new(),
            sigs: Vec::new(),
            funcs: Vec::new(),
            nodes: Vec::new(),
            copied_values: 0,
            body: List(0),
        };
        ir.body = ir.new_list();
        ir
    }
}

macro_rules! index {
    ($($id:ident $field:ident $item:ident),*) => {
        $(impl Index<$id> for Ir {
            type Output = $item;

            fn index(&self, id: $id) -> &$item {
                &self.$field[id.0 as usize]
            }
        }

        impl IndexMut<$id> for Ir {
            fn index_mut(&mut self, id: $id) -> &mut $item {
                &mut self.$field[id.0 as usize]
            }
        })*
    };
}

index!(VarId vars Variable, SigId sigs Signature, FuncId funcs Function);

/// The instruction must not be taken.
impl Index<NodeId> for Ir {
    type Output = Inst;

    fn index(&self, id: NodeId) -> &Inst {
        match &self.nodes[id.0 as usize].slot {
            Slot::Inst(inst) => inst,
            other => panic!("node {} is {other:?}", id.0),
        }
    }
}

impl IndexMut<NodeId> for Ir {
    fn index_mut(&mut self, id: NodeId) -> &mut Inst {
        match &mut self.nodes[id.0 as usize].slot {
            Slot::Inst(inst) => inst,
            other => panic!("node {} is {other:?}", id.0),
        }
    }
}

impl Ir {
    /// Whether the shader has grown so much that it would fill the memory. The original needs more
    /// than a gigabyte then. Passes stop making copies, so the result is of no use any more.
    pub fn is_too_large(&self) -> bool {
        // In units of about 64 bytes.
        2 * self.nodes.len() + 8 * self.vars.len() + self.copied_values > 22 << 20
    }

    pub fn add_var(&mut self, var: Variable) -> VarId {
        self.vars.push(var);
        VarId(self.vars.len() as u32 - 1)
    }

    pub fn new_var(&mut self, ty: Type, name: &str, mode: VarMode) -> VarId {
        self.add_var(Variable::new(ty, name, mode))
    }

    /// Reads or writes a variable with the type that it has now.
    pub fn deref(&self, var: VarId) -> Deref {
        Deref {
            ty: self[var].ty,
            var,
        }
    }

    pub fn add_function(&mut self, function: Function) -> FuncId {
        self.funcs.push(function);
        FuncId(self.funcs.len() as u32 - 1)
    }

    /// Adds a signature without parameters and body to a function.
    pub fn add_signature(&mut self, function: FuncId, return_type: Type) -> SigId {
        let body = self.new_list();
        self.sigs.push(Signature {
            function,
            return_type,
            parameters: Vec::new(),
            is_defined: false,
            is_builtin: false,
            intrinsic: Intrinsic::Invalid,
            body,
            origin: None,
        });
        let sig = SigId(self.sigs.len() as u32 - 1);
        self[function].signatures.push(sig);
        sig
    }

    pub fn function_name(&self, sig: SigId) -> &'static str {
        self[self[sig].function].name
    }

    fn add_node(&mut self, slot: Slot) -> u32 {
        let id = self.nodes.len() as u32;
        self.nodes.push(Node {
            slot,
            prev: id,
            next: id,
        });
        id
    }

    pub fn new_list(&mut self) -> List {
        List(self.add_node(Slot::Sentinel))
    }

    /// A node that stands in no list yet.
    pub fn new_node(&mut self, inst: Inst) -> NodeId {
        let var = match inst {
            Inst::Variable(var) => Some(var),
            _ => None,
        };
        let node = NodeId(self.add_node(Slot::Inst(inst)));
        if let Some(var) = var {
            self[var].node = Some(node);
        }
        node
    }

    /// Like [`Ir::new_node`] where one instruction can become any number of them. The values count
    /// for [`Ir::is_too_large`] too.
    pub fn new_copy(&mut self, inst: Inst) -> NodeId {
        self.copied_values += inst.values().into_iter().map(Rvalue::size).sum::<usize>();
        self.new_node(inst)
    }

    /// Takes the instruction out of its node to work on it while the rest can change too.
    /// [`Ir::put`] brings it back.
    pub fn take(&mut self, node: NodeId) -> Inst {
        match std::mem::replace(&mut self.nodes[node.0 as usize].slot, Slot::Taken) {
            Slot::Inst(inst) => inst,
            other => panic!("node {} is {other:?}", node.0),
        }
    }

    pub fn put(&mut self, node: NodeId, inst: Inst) {
        self.nodes[node.0 as usize].slot = Slot::Inst(inst);
    }

    fn neighbor(&self, id: u32) -> Option<NodeId> {
        let sentinel = matches!(self.nodes[id as usize].slot, Slot::Sentinel);
        (!sentinel).then_some(NodeId(id))
    }

    pub fn first(&self, list: List) -> Option<NodeId> {
        self.neighbor(self.nodes[list.0 as usize].next)
    }

    pub fn last(&self, list: List) -> Option<NodeId> {
        self.neighbor(self.nodes[list.0 as usize].prev)
    }

    /// `None` at the end of the list, and for a node that is in no list.
    pub fn next(&self, node: NodeId) -> Option<NodeId> {
        self.neighbor(self.nodes[node.0 as usize].next)
            .filter(|&next| next != node)
    }

    /// `None` at the start of the list, and for a node that is in no list.
    pub fn prev(&self, node: NodeId) -> Option<NodeId> {
        self.neighbor(self.nodes[node.0 as usize].prev)
            .filter(|&prev| prev != node)
    }

    pub fn is_empty(&self, list: List) -> bool {
        self.first(list).is_none()
    }

    /// The nodes of a list. To change the list on the way, use [`Ir::first`] and [`Ir::next`].
    pub fn iter(&self, list: List) -> impl Iterator<Item = NodeId> {
        std::iter::successors(self.first(list), |&node| self.next(node))
    }

    /// The nodes that are in the list now.
    pub fn nodes(&self, list: List) -> Vec<NodeId> {
        self.iter(list).collect()
    }

    fn link(&mut self, prev: u32, node: u32, next: u32) {
        self.nodes[prev as usize].next = node;
        self.nodes[node as usize].prev = prev;
        self.nodes[node as usize].next = next;
        self.nodes[next as usize].prev = node;
    }

    pub fn push_tail(&mut self, list: List, node: NodeId) {
        let prev = self.nodes[list.0 as usize].prev;
        self.link(prev, node.0, list.0);
    }

    pub fn push_head(&mut self, list: List, node: NodeId) {
        let next = self.nodes[list.0 as usize].next;
        self.link(list.0, node.0, next);
    }

    pub fn insert_before(&mut self, at: NodeId, node: NodeId) {
        let prev = self.nodes[at.0 as usize].prev;
        self.link(prev, node.0, at.0);
    }

    pub fn insert_after(&mut self, at: NodeId, node: NodeId) {
        let next = self.nodes[at.0 as usize].next;
        self.link(at.0, node.0, next);
    }

    /// Adds an instruction at the end of a list.
    pub fn emit(&mut self, list: List, inst: Inst) -> NodeId {
        let node = self.new_node(inst);
        self.push_tail(list, node);
        node
    }

    /// Adds the declaration of a variable at the end of a list.
    pub fn declare(&mut self, list: List, var: VarId) -> NodeId {
        self.emit(list, Inst::Variable(var))
    }

    /// Takes the node out of its list. It can be put into another one.
    pub fn remove(&mut self, node: NodeId) {
        let Node { prev, next, .. } = self.nodes[node.0 as usize];
        self.nodes[prev as usize].next = next;
        self.nodes[next as usize].prev = prev;
        self.nodes[node.0 as usize].prev = node.0;
        self.nodes[node.0 as usize].next = node.0;
    }

    /// Puts `node` in the place of `old`, which is in no list then.
    pub fn replace_with(&mut self, old: NodeId, node: NodeId) {
        self.insert_before(old, node);
        self.remove(old);
    }

    /// Moves all nodes of `from` between two neighbors.
    fn splice(&mut self, prev: u32, from: List, next: u32) {
        let Node {
            prev: last,
            next: first,
            ..
        } = self.nodes[from.0 as usize];
        if first == from.0 {
            return;
        }
        self.nodes[prev as usize].next = first;
        self.nodes[first as usize].prev = prev;
        self.nodes[last as usize].next = next;
        self.nodes[next as usize].prev = last;
        self.nodes[from.0 as usize].prev = from.0;
        self.nodes[from.0 as usize].next = from.0;
    }

    /// Moves all nodes of `from` to the end of `to`.
    pub fn append_list(&mut self, to: List, from: List) {
        let last = self.nodes[to.0 as usize].prev;
        self.splice(last, from, to.0);
    }

    /// Moves all nodes of `from` to the start of `to`.
    pub fn prepend_list(&mut self, to: List, from: List) {
        let first = self.nodes[to.0 as usize].next;
        self.splice(to.0, from, first);
    }

    /// Moves all nodes of `from` in front of a node.
    pub fn insert_list_before(&mut self, at: NodeId, from: List) {
        let prev = self.nodes[at.0 as usize].prev;
        self.splice(prev, from, at.0);
    }

    /// Moves `first` and everything behind it to the end of another list.
    pub fn move_tail(&mut self, first: NodeId, to: List) {
        let mut next = Some(first);
        while let Some(node) = next {
            next = self.next(node);
            self.remove(node);
            self.push_tail(to, node);
        }
    }

    /// Forgets all nodes of a list.
    pub fn clear(&mut self, list: List) {
        self.nodes[list.0 as usize].prev = list.0;
        self.nodes[list.0 as usize].next = list.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists() {
        let mut ir = Ir::default();
        let (a, b) = (ir.new_list(), ir.new_list());
        let one = ir.emit(a, Inst::Break);
        let two = ir.emit(a, Inst::Continue);
        let three = ir.emit(b, Inst::Barrier);
        ir.insert_list_before(two, b);
        assert_eq!(ir.nodes(a), [one, three, two]);
        assert!(ir.is_empty(b));
        ir.move_tail(three, b);
        assert_eq!(ir.nodes(b), [three, two]);
        ir.append_list(a, b);
        ir.remove(one);
        assert_eq!((ir.next(one), ir.prev(one)), (None, None));
        ir.push_tail(a, one);
        assert_eq!(ir.nodes(a), [three, two, one]);
        assert_eq!(ir.prev(three), None);
        ir.append_list(b, a);
        ir.append_list(b, a);
        assert_eq!(ir.last(b), Some(one));
    }

    #[test]
    fn swizzled_assignment() {
        let mut ir = Ir::default();
        let x = ir.new_var(Type::VEC4, "x", VarMode::Auto);
        let y = ir.new_var(Type::VEC2, "y", VarMode::Auto);
        let lhs = Rvalue::swizzle(ir.deref(x), [3, 1, 0, 0], 2);
        let assign = Assign::new(lhs, ir.deref(y), None);
        assert_eq!(assign.write_mask, 0b1010);
        assert_eq!(assign.lhs.as_var(), Some(x));
        assert_eq!(assign.rhs.ty(), Type::VEC2);
        assert_eq!(assign.whole_variable_written(&ir), None);
    }
}
