// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Structures and interface blocks.

use uam_ast::{
    BlockKind, DeclaratorList, Expr, Flags, InterfaceBlock, Loc, Node, Qualifier, StructSpecifier,
    TypeSpecifier,
};
use uam_ir::visit::{At, Flow, Visitor, visit_list};
use uam_ir::{Declared, Inst, Ir, List, Rvalue, VarId, VarMode, Variable};
use uam_types::slots::varying_slot;
use uam_types::{BaseType, MatrixLayout, Packing, Precision, Stage, StructField, Type};

use crate::Hir;

/// What a structure or block says about all of its members.
struct Members<'q> {
    layout: Option<&'q Qualifier>,
    is_interface: bool,
    matrix_layout: MatrixLayout,
    allow_reserved_names: bool,
    mode: VarMode,
    stream: u32,
    xfb_buffer: u32,
    xfb_offset: u32,
    location: i32,
    align: u32,
}

/// The first byte behind the members up to now, for `offset` and for `xfb_offset`, and the next
/// location.
struct Next {
    offset: u32,
    xfb_offset: u32,
    location: i32,
}

fn align(offset: u32, alignment: u32) -> u32 {
    offset.wrapping_add(alignment - 1) & !(alignment - 1)
}

/// The type if [`Hir::type_specifier`] can set its default precision.
fn takes_default_precision(ty: Type) -> bool {
    match ty.base {
        BaseType::Int | BaseType::Float => ty.is_scalar(),
        BaseType::Sampler | BaseType::Image | BaseType::AtomicUint => true,
        _ => false,
    }
}

/// Whether something reads or writes a member of a block.
#[doc(alias = "interface_block_usage_visitor")]
pub(crate) fn is_block_used(ir: &Ir, mode: VarMode, block: Type) -> bool {
    struct Usage {
        mode: VarMode,
        block: Type,
    }

    impl Visitor for Usage {
        fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
            let is_member = value.as_var().is_some_and(|var| {
                ir[var].data.mode == self.mode && ir[var].interface_type() == Some(self.block)
            });
            if is_member {
                Flow::Stop
            } else {
                Flow::Continue
            }
        }
    }

    visit_list(&mut Usage { mode, block }, ir, ir.body) == Flow::Stop
}

fn apply_memory_qualifiers(var: &mut Variable, member: &StructField) {
    var.data.memory_read_only = member.memory_read_only;
    var.data.memory_write_only = member.memory_write_only;
    var.data.memory_coherent = member.memory_coherent;
    var.data.memory_volatile = member.memory_volatile;
    var.data.memory_restrict = member.memory_restrict;
}

impl Hir<'_> {
    /// Declares a structure or sets a default precision. `qualifier` is the one in front of the
    /// type.
    #[doc(alias = "ast_type_specifier")]
    pub(crate) fn type_specifier(
        &mut self,
        specifier: &TypeSpecifier,
        qualifier: Option<&Qualifier>,
    ) {
        if specifier.default_precision == Precision::None {
            if let Some(structure) = &specifier.structure
                && structure.is_declaration
            {
                self.structure(structure, qualifier.filter(|_| structure.has_layout));
            }
            return;
        }
        let loc = specifier.loc;
        if !self.state.check_precision_qualifiers_allowed(loc) {
            return;
        }
        if specifier.structure.is_some() {
            self.error(loc, "precision qualifiers do not apply to structures");
            return;
        }
        if specifier.array.is_some() {
            self.error(loc, "default precision statements do not apply to arrays");
            return;
        }
        let name = specifier.name.unwrap_or_default();
        if !self.symbols.ty(name).is_some_and(takes_default_precision) {
            self.error(
                loc,
                "default precision statements apply only to float, int, and opaque types",
            );
            return;
        }
        if self.state.es_shader {
            self.symbols
                .set_default_precision(name, specifier.default_precision);
        }
    }

    #[doc(alias = "ast_struct_specifier")]
    fn structure(&mut self, structure: &StructSpecifier, layout: Option<&Qualifier>) {
        let loc = structure.loc;
        let mut location = 0;
        if let Some(layout) = layout.filter(|layout| layout.has(Flags::EXPLICIT_LOCATION)) {
            let value = layout.location.as_deref();
            let Some(value) = self.qualifier_constant(loc, "location", value) else {
                return;
            };
            location = varying_slot::VAR0.wrapping_add_unsigned(value);
        }
        let members = self.members(
            &structure.declarations,
            &Members {
                layout,
                is_interface: false,
                matrix_layout: MatrixLayout::Inherited,
                allow_reserved_names: false,
                mode: VarMode::Auto,
                stream: 0,
                xfb_buffer: 0,
                xfb_offset: 0,
                location,
                align: 0,
            },
        );
        let name = structure.name.unwrap_or_default();
        self.validate_identifier(name, loc);
        let ty = Type::record_instance(&members, name);
        structure.ty.set(Some(ty));
        if ty.is_anonymous() || self.symbols.add_type(name, ty) {
            return;
        }
        let is_same = self.state.is_version(130, 0)
            && self
                .symbols
                .ty(name)
                .is_some_and(|earlier| earlier.same_record(ty, false));
        let message = format!("struct `{name}' previously defined");
        if is_same {
            self.warning(loc, message);
        } else {
            self.error(loc, message);
        }
    }

    #[doc(alias = "ast_process_struct_or_iface_block_members")]
    fn members(&mut self, declarations: &[Node], outer: &Members<'_>) -> Vec<StructField> {
        let mut members = Vec::new();
        let mut next = Next {
            offset: 0,
            xfb_offset: outer.xfb_offset,
            location: outer.location,
        };
        let mut first_has_location = None;
        for node in declarations {
            let Node::Declarators(list) = node else {
                continue;
            };
            self.member_list(
                list,
                outer,
                &mut next,
                &mut first_has_location,
                &mut members,
            );
        }
        members
    }

    /// Checks what is the same for all members that stand in one declaration.
    fn check_member_qualifiers(
        &mut self,
        loc: Loc,
        ty: Type,
        qual: &Qualifier,
        outer: &Members<'_>,
        first_has_location: &mut Option<bool>,
    ) {
        let has_bindless = self.state.has_bindless();
        let has_atomic = ty.contains_atomic();
        if outer.is_interface {
            if has_atomic || !has_bindless && ty.contains_opaque() {
                let kind = if has_bindless { "atomic" } else { "opaque" };
                self.error(
                    loc,
                    format_args!(
                        "uniform/buffer in non-default interface block contains {kind} variable"
                    ),
                );
            }
        } else {
            if has_atomic {
                self.error(loc, "atomic counter in structure");
            }
            if !has_bindless && ty.contains_image() {
                self.error(loc, "image in structure");
            }
        }
        if qual.has(Flags::EXPLICIT_BINDING) {
            self.error(
                loc,
                "binding layout qualifier cannot be applied to struct or interface block members",
            );
        }
        if outer.is_interface {
            let has_location = qual.has(Flags::EXPLICIT_LOCATION);
            let block_has_location = outer
                .layout
                .is_some_and(|layout| layout.has(Flags::EXPLICIT_LOCATION));
            if *first_has_location.get_or_insert(has_location) != has_location
                && !block_has_location
            {
                self.error(
                    loc,
                    "when block-level location layout qualifier is not supplied either all \
                     members must have a location layout qualifier or all members must not have a \
                     location layout qualifier",
                );
            }
        }
        if qual.has(Flags::STD140 | Flags::STD430 | Flags::PACKED | Flags::SHARED) {
            self.error(
                loc,
                "uniform/shader storage block layout qualifiers std140, std430, packed, and \
                 shared can only be applied to uniform/shader storage blocks, not members",
            );
        }
        if qual.has(Flags::CONSTANT) {
            self.error(
                loc,
                "const storage qualifier cannot be applied to struct or interface block members",
            );
        }
        self.validate_memory(loc, qual, ty);
        self.validate_image_format(loc, qual, ty);
        if qual.has(Flags::EXPLICIT_STREAM)
            && let Some(stream) = self.qualifier_constant(loc, "stream", qual.stream.as_deref())
            && stream != outer.stream
        {
            self.error(
                loc,
                format_args!(
                    "stream layout qualifier on interface block member does not match the \
                     interface block ({stream} vs {})",
                    outer.stream
                ),
            );
        }
    }

    fn check_member_layout(&mut self, loc: Loc, ty: Type, qual: &Qualifier, outer: &Members<'_>) {
        let is_uniform = qual.has(Flags::UNIFORM);
        if is_uniform && qual.has_interpolation() {
            self.error(
                loc,
                "interpolation qualifiers cannot be used with uniform interface blocks",
            );
        }
        if (is_uniform || !outer.is_interface) && qual.has_auxiliary_storage() {
            self.error(
                loc,
                "auxiliary storage qualifiers cannot be used in uniform blocks or structures.",
            );
        }
        if qual.has(Flags::ROW_MAJOR | Flags::COLUMN_MAJOR) {
            if is_uniform || qual.has(Flags::BUFFER) {
                self.validate_matrix_layout(loc, ty, None);
            } else {
                self.error(
                    loc,
                    "row_major and column_major can only be applied to interface blocks",
                );
            }
        }
    }

    /// Adds the members that stand in one declaration.
    fn member_list(
        &mut self,
        list: &DeclaratorList,
        outer: &Members<'_>,
        next: &mut Next,
        first_has_location: &mut Option<bool>,
        members: &mut Vec<StructField>,
    ) {
        let loc = list.loc;
        let Some(full) = &list.ty else { return };
        let qual = &full.qualifier;
        if let Some(specifier) = &full.specifier {
            self.type_specifier(specifier, Some(qual));
            if self.state.language_version != 110 && specifier.structure.is_some() {
                self.error(loc, "embedded structure declarations are not allowed");
            }
        }
        let ty = self.full_type(full).0.unwrap_or(Type::ERROR);
        self.check_member_qualifiers(loc, ty, qual, outer, first_has_location);

        let mut shared = StructField::new(ty, "");
        shared.xfb_buffer = outer.xfb_buffer as i32;
        shared.explicit_xfb_buffer = outer
            .layout
            .is_some_and(|layout| layout.has(Flags::EXPLICIT_XFB_BUFFER));
        if qual.has(Flags::EXPLICIT_XFB_BUFFER)
            && let Some(buffer) =
                self.qualifier_constant(loc, "xfb_buffer", qual.xfb_buffer.as_deref())
        {
            shared.explicit_xfb_buffer = true;
            shared.xfb_buffer = buffer as i32;
            if buffer != outer.xfb_buffer {
                self.error(
                    loc,
                    format_args!(
                        "xfb_buffer layout qualifier on interface block member does not match the \
                         interface block ({buffer} vs {})",
                        outer.xfb_buffer
                    ),
                );
            }
        }
        shared.xfb_stride = -1;
        if qual.has(Flags::EXPLICIT_XFB_STRIDE)
            && let Some(stride) =
                self.qualifier_constant(loc, "xfb_stride", qual.xfb_stride.as_deref())
        {
            shared.xfb_stride = stride as i32;
        }
        self.check_member_layout(loc, ty, qual, outer);
        shared.centroid = qual.has(Flags::CENTROID);
        shared.sample = qual.has(Flags::SAMPLE);
        shared.patch = qual.has(Flags::PATCH);
        shared.precision = qual.precision;

        for declaration in &list.declarations {
            let loc = declaration.loc;
            if !outer.allow_reserved_names {
                self.validate_identifier(declaration.identifier, loc);
            }
            let ty = self.array_type(loc, ty, declaration.array.as_deref());
            self.validate_array_dimensions(ty, loc);
            let mut member = StructField {
                ty,
                name: declaration.identifier,
                interpolation: self.interpolation(qual, ty, outer.mode, loc),
                offset: -1,
                ..shared
            };
            self.set_member_location(loc, &mut member, qual, outer, next);
            self.set_member_offset(loc, &mut member, qual, outer, next);
            self.set_member_xfb_offset(loc, &mut member, qual, outer, next);
            self.set_member_memory(loc, &mut member, qual, outer);
            members.push(member);
        }
    }

    fn set_member_location(
        &mut self,
        loc: Loc,
        member: &mut StructField,
        qual: &Qualifier,
        outer: &Members<'_>,
        next: &mut Next,
    ) {
        let slots = member.ty.count_attribute_slots(false);
        if qual.has(Flags::EXPLICIT_LOCATION) {
            if let Some(location) =
                self.qualifier_constant(loc, "location", qual.location.as_deref())
            {
                let first = if member.patch {
                    varying_slot::PATCH0
                } else {
                    varying_slot::VAR0
                };
                member.location = first.wrapping_add_unsigned(location);
                next.location = member.location.wrapping_add_unsigned(slots);
            }
        } else if outer
            .layout
            .is_some_and(|layout| layout.has(Flags::EXPLICIT_LOCATION))
        {
            member.location = next.location;
            next.location = next.location.wrapping_add_unsigned(slots);
        }
    }

    /// Handles `offset` and `align`.
    fn set_member_offset(
        &mut self,
        loc: Loc,
        member: &mut StructField,
        qual: &Qualifier,
        outer: &Members<'_>,
        next: &mut Next,
    ) {
        let ty = member.ty;
        let row_major = qual.has(Flags::ROW_MAJOR) || outer.matrix_layout == MatrixLayout::RowMajor;
        let (base, size) = match outer.layout {
            Some(layout) if layout.has(Flags::STD140) => (
                ty.std140_base_alignment(row_major),
                ty.std140_size(row_major),
            ),
            Some(layout) if layout.has(Flags::STD430) => (
                ty.std430_base_alignment(row_major),
                ty.std430_size(row_major),
            ),
            _ => (0, 0),
        };
        let has_layout = base != 0 && size != 0;
        if qual.has(Flags::EXPLICIT_OFFSET)
            && let Some(offset) = self.qualifier_constant(loc, "offset", qual.offset.as_deref())
        {
            if has_layout {
                if next.offset > offset {
                    self.error(loc, "layout qualifier offset overlaps previous member");
                }
                if !offset.is_multiple_of(base) {
                    self.error(
                        loc,
                        format_args!(
                            "layout qualifier offset must be a multiple of the base alignment of \
                             {}",
                            ty.name
                        ),
                    );
                }
                member.offset = offset as i32;
                next.offset = offset.wrapping_add(size);
            } else {
                self.error(
                    loc,
                    "offset can only be used with std430 and std140 layouts",
                );
            }
        }
        if !qual.has(Flags::EXPLICIT_ALIGN) && outer.align == 0 {
            if !qual.has(Flags::EXPLICIT_OFFSET) && has_layout {
                next.offset = align(next.offset, base).wrapping_add(size);
            }
            return;
        }
        if !has_layout {
            self.error(loc, "align can only be used with std430 and std140 layouts");
            return;
        }
        let mut alignment = outer.align;
        if qual.has(Flags::EXPLICIT_ALIGN) {
            let Some(value) = self.qualifier_constant(loc, "align", qual.align.as_deref()) else {
                return;
            };
            if !value.is_power_of_two() {
                self.error(loc, "align layout qualifier is not a power of 2");
                return;
            }
            alignment = value;
        }
        let offset = if member.offset == -1 {
            next.offset
        } else {
            member.offset as u32
        };
        let offset = align(offset, alignment);
        member.offset = offset as i32;
        next.offset = offset.wrapping_add(size);
    }

    fn set_member_xfb_offset(
        &mut self,
        loc: Loc,
        member: &mut StructField,
        qual: &Qualifier,
        outer: &Members<'_>,
        next: &mut Next,
    ) {
        let size = member.ty.component_slots().wrapping_mul(4);
        if qual.has(Flags::EXPLICIT_XFB_OFFSET) {
            if let Some(offset) = self.qualifier_constant(loc, "xfb_offset", qual.offset.as_deref())
            {
                member.offset = offset as i32;
                next.xfb_offset = offset.wrapping_add(size);
            }
        } else if outer
            .layout
            .is_some_and(|layout| layout.has(Flags::EXPLICIT_XFB_OFFSET))
        {
            let alignment = if member.ty.is_64bit() { 8 } else { 4 };
            member.offset = align(next.xfb_offset, alignment) as i32;
            next.xfb_offset = next.xfb_offset.wrapping_add(size);
        }
    }

    /// Handles the order of matrices, qualifiers for memory, and formats of images.
    fn set_member_memory(
        &mut self,
        loc: Loc,
        member: &mut StructField,
        qual: &Qualifier,
        outer: &Members<'_>,
    ) {
        let base = member.ty.without_array();
        if outer.is_interface
            && outer
                .layout
                .is_some_and(|layout| layout.has(Flags::UNIFORM | Flags::BUFFER))
            && (base.is_matrix() || base.is_record())
        {
            member.matrix_layout = if qual.has(Flags::ROW_MAJOR) {
                MatrixLayout::RowMajor
            } else if qual.has(Flags::COLUMN_MAJOR) {
                MatrixLayout::ColumnMajor
            } else {
                outer.matrix_layout
            };
        }
        if outer.mode != VarMode::ShaderStorage && !base.is_image() {
            return;
        }
        let block = outer.layout.map_or(Flags::NONE, |layout| layout.flags);
        let access = if qual.has(Flags::READ_ONLY | Flags::WRITE_ONLY) {
            qual.flags
        } else {
            block
        };
        let flags = qual.flags | block;
        member.memory_read_only = access.has(Flags::READ_ONLY);
        member.memory_write_only = access.has(Flags::WRITE_ONLY);
        member.memory_coherent = flags.has(Flags::COHERENT);
        member.memory_volatile = flags.has(Flags::VOLATILE);
        member.memory_restrict = flags.has(Flags::RESTRICT);
        if !base.is_image() {
            return;
        }
        if qual.has(Flags::EXPLICIT_IMAGE_FORMAT) {
            if qual.image_base_type != base.sampled {
                self.error(
                    loc,
                    "format qualifier doesn't match the base data type of the image",
                );
            }
            member.image_format = qual.image_format as u16;
        } else if !qual.has(Flags::WRITE_ONLY) {
            self.error(
                loc,
                "image not qualified with `writeonly' must have a format layout qualifier",
            );
        }
    }

    /// The qualifiers that a block can have.
    fn allowed_block_qualifiers(&self, layout: &Qualifier) -> Flags {
        let stage = self.state.stage;
        if layout.has(Flags::BUFFER | Flags::UNIFORM) {
            let allowed = Flags::SHARED
                | Flags::PACKED
                | Flags::STD140
                | Flags::ROW_MAJOR
                | Flags::COLUMN_MAJOR
                | Flags::EXPLICIT_ALIGN
                | Flags::EXPLICIT_BINDING;
            return if layout.has(Flags::BUFFER) {
                allowed
                    | Flags::BUFFER
                    | Flags::STD430
                    | Flags::COHERENT
                    | Flags::VOLATILE
                    | Flags::RESTRICT
                    | Flags::READ_ONLY
                    | Flags::WRITE_ONLY
            } else {
                allowed | Flags::UNIFORM
            };
        }
        if !layout.has(Flags::OUT) {
            let patch = if stage == Stage::TessEval {
                Flags::PATCH
            } else {
                Flags::NONE
            };
            return Flags::EXPLICIT_LOCATION | Flags::IN | patch;
        }
        let mut allowed = Flags::EXPLICIT_LOCATION | Flags::OUT;
        if stage <= Stage::Geometry {
            allowed |= Flags::EXPLICIT_XFB_OFFSET
                | Flags::EXPLICIT_XFB_BUFFER
                | Flags::XFB_BUFFER
                | Flags::EXPLICIT_XFB_STRIDE
                | Flags::XFB_STRIDE;
        }
        match stage {
            Stage::Geometry => allowed |= Flags::STREAM | Flags::EXPLICIT_STREAM,
            Stage::TessCtrl => allowed |= Flags::PATCH,
            _ => {}
        }
        allowed
    }

    /// Reads the numbers in the layout of a block. Gives nothing if there is an error about them.
    fn block_layout<'q>(
        &mut self,
        loc: Loc,
        layout: &'q Qualifier,
        mode: VarMode,
    ) -> Option<Members<'q>> {
        let stream = self.qualifier_constant(loc, "stream", layout.stream.as_deref())?;
        if !self.validate_stream(loc, stream) {
            return None;
        }
        let xfb_buffer =
            self.qualifier_constant(loc, "xfb_buffer", layout.xfb_buffer.as_deref())?;
        if !self.validate_xfb_buffer(loc, xfb_buffer) {
            return None;
        }
        let mut value = |flag, name, value: Option<&Expr>| {
            if layout.has(flag) {
                self.qualifier_constant(loc, name, value)
            } else {
                Some(0)
            }
        };
        let xfb_offset = value(
            Flags::EXPLICIT_XFB_OFFSET,
            "xfb_offset",
            layout.offset.as_deref(),
        )?;
        value(
            Flags::EXPLICIT_XFB_STRIDE,
            "xfb_stride",
            layout.xfb_stride.as_deref(),
        )?;
        let location = value(
            Flags::EXPLICIT_LOCATION,
            "location",
            layout.location.as_deref(),
        )?;
        let align = value(Flags::EXPLICIT_ALIGN, "align", layout.align.as_deref())?;
        if layout.has(Flags::EXPLICIT_ALIGN) && !align.is_power_of_two() {
            self.error(loc, "align layout qualifier is not a power of 2.");
            return None;
        }
        let first_location = if layout.has(Flags::PATCH) {
            varying_slot::PATCH0
        } else {
            varying_slot::VAR0
        };
        Some(Members {
            layout: Some(layout),
            is_interface: true,
            matrix_layout: if layout.has(Flags::ROW_MAJOR) {
                MatrixLayout::RowMajor
            } else if layout.has(Flags::COLUMN_MAJOR) {
                MatrixLayout::ColumnMajor
            } else {
                MatrixLayout::Inherited
            },
            allow_reserved_names: false,
            mode,
            stream,
            xfb_buffer,
            xfb_offset,
            location: first_location.wrapping_add_unsigned(location),
            align,
        })
    }

    /// The block `gl_PerVertex` that a declaration of it replaces.
    fn earlier_per_vertex(&mut self, block: &InterfaceBlock, mode: VarMode) -> Option<Type> {
        let loc = block.loc;
        let stage = self.state.stage;
        let block_of = |hir: &Self, name| {
            let var = *hir.symbols.variable(name)?;
            Some(hir.ir[var].interface_type())
        };
        let (earlier, word) = match mode {
            VarMode::ShaderIn => (block_of(self, "gl_in"), "input"),
            VarMode::ShaderOut => (
                block_of(self, "gl_Position").or_else(|| block_of(self, "gl_out")),
                "output",
            ),
            _ => {
                self.error(
                    loc,
                    "gl_PerVertex must be declared as an input or an output",
                );
                return None;
            }
        };
        if earlier.is_none() {
            self.error(
                loc,
                format_args!(
                    "redeclaration of gl_PerVertex {word} not allowed in the {} shader",
                    stage.name()
                ),
            );
        }
        let is_named = |name| block.instance_name == Some(name);
        if mode == VarMode::ShaderIn {
            let is_single = block
                .array
                .as_ref()
                .is_some_and(|array| array.dimensions.len() == 1);
            if !is_named("gl_in") || !is_single {
                self.error(loc, "gl_PerVertex input must be redeclared as gl_in[]");
            }
        } else if stage == Stage::TessCtrl {
            if !is_named("gl_out") || block.array.is_none() {
                self.error(loc, "gl_PerVertex output must be redeclared as gl_out[]");
            }
        } else if block.instance_name.is_some() {
            self.error(
                loc,
                "gl_PerVertex output may not be redeclared with an instance name",
            );
        }
        earlier.flatten()
    }

    /// Gives the members of a new `gl_PerVertex` everything that the built-in ones have.
    fn redeclare_per_vertex(
        &mut self,
        block: &InterfaceBlock,
        mode: VarMode,
        earlier: Type,
        members: &mut [StructField],
    ) {
        for member in members {
            let Some(index) = earlier.field_index(member.name) else {
                self.error(
                    block.loc,
                    "redeclaration of gl_PerVertex must be a subset of the built-in members of \
                     gl_PerVertex",
                );
                continue;
            };
            let builtin = earlier.members()[index];
            *member = StructField {
                ty: member.ty,
                name: member.name,
                matrix_layout: member.matrix_layout,
                memory_read_only: member.memory_read_only,
                memory_write_only: member.memory_write_only,
                memory_coherent: member.memory_coherent,
                memory_volatile: member.memory_volatile,
                memory_restrict: member.memory_restrict,
                image_format: member.image_format,
                implicit_sized_array: member.implicit_sized_array,
                ..builtin
            };
        }
        if is_block_used(&self.ir, mode, earlier) {
            self.error(
                block.loc,
                "redeclaration of a built-in interface block must appear before any use of any \
                 member of the interface block",
            );
        }
    }

    #[doc(alias = "ast_interface_block")]
    pub(crate) fn interface_block(&mut self, to: List, block: &InterfaceBlock) {
        let loc = block.loc;
        let layout = &block.layout;
        let name = block.block_name;
        let stage = self.state.stage;
        if self.current_function.is_some() {
            self.error(
                loc,
                format_args!("Interface block `{name}' must be declared at global scope"),
            );
        }
        let allowed = self.allowed_block_qualifiers(layout);
        self.validate_flags(
            loc,
            layout.flags,
            allowed,
            "invalid qualifier for block",
            name,
        );
        let packing = if layout.has(Flags::STD140) {
            Packing::Std140
        } else if layout.has(Flags::PACKED) {
            Packing::Packed
        } else if layout.has(Flags::STD430) {
            Packing::Std430
        } else {
            Packing::Shared
        };
        let (mode, kind, kind_name) = if layout.has(Flags::IN) {
            (VarMode::ShaderIn, BlockKind::ShaderIn, "in")
        } else if layout.has(Flags::OUT) {
            (VarMode::ShaderOut, BlockKind::ShaderOut, "out")
        } else if layout.has(Flags::UNIFORM) {
            (VarMode::Uniform, BlockKind::Uniform, "uniform")
        } else {
            (VarMode::ShaderStorage, BlockKind::ShaderStorage, "buffer")
        };
        let is_per_vertex = name == "gl_PerVertex";
        if layout.has(Flags::READ_ONLY) && layout.has(Flags::WRITE_ONLY) {
            self.error(loc, "Interface block sets both readonly and writeonly");
        }
        let Some(mut outer) = self.block_layout(loc, layout, mode) else {
            return;
        };
        outer.allow_reserved_names = is_per_vertex;
        let mut members = self.members(&block.declarations, &outer);

        let mut earlier_per_vertex = None;
        if is_per_vertex {
            earlier_per_vertex = self.earlier_per_vertex(block, mode);
            let Some(earlier) = earlier_per_vertex else {
                return;
            };
            self.redeclare_per_vertex(block, mode, earlier, &mut members);
        } else {
            self.validate_identifier(name, loc);
            if let Some(&var) = self.symbols.variable(name)
                && !self.ir[var].ty.is_interface()
            {
                self.error(
                    loc,
                    format_args!("Block name `{name}' is already used in the scope."),
                );
            }
        }
        let is_row_major = outer.matrix_layout == MatrixLayout::RowMajor;
        let ty = Type::interface_instance(&members, packing, is_row_major, name);
        let component_size = if ty.contains_double() { 8 } else { 4 };
        let xfb_offset = if layout.has(Flags::EXPLICIT_XFB_OFFSET) {
            outer.xfb_offset as i32
        } else {
            -1
        };
        self.validate_xfb_offset(loc, xfb_offset, ty, component_size);
        if !self.symbols.add_block(ty.name(), ty, kind) {
            self.error(
                loc,
                format_args!(
                    "interface block `{name}' with type `{kind_name}' already taken in the \
                     current scope"
                ),
            );
        }
        let is_patch = layout.has(Flags::PATCH);
        let problem = match (stage, mode) {
            _ if block.array.is_some() => None,
            (Stage::Geometry, VarMode::ShaderIn) => Some("geometry shader inputs must be arrays"),
            _ if is_patch => None,
            (Stage::TessCtrl | Stage::TessEval, VarMode::ShaderIn) => {
                Some("per-vertex tessellation shader inputs must be arrays")
            }
            (Stage::TessCtrl, VarMode::ShaderOut) => {
                Some("tessellation control shader outputs must be arrays")
            }
            _ => None,
        };
        if let Some(problem) = problem {
            self.error(loc, problem);
        }
        match block.instance_name {
            Some(instance) => {
                self.block_instance(to, block, instance, ty, &outer);
            }
            None => self.block_members(to, block, ty, &outer, earlier_per_vertex),
        }
    }

    /// The type of the variable for a block with a name.
    fn block_array_type(&mut self, block: &InterfaceBlock, ty: Type) -> Type {
        let loc = block.loc;
        let stage = self.state.stage;
        if block.array.is_none() {
            return ty;
        }
        let ty = self.array_type(loc, ty, block.array.as_deref());
        if ty.is_unsized_array() {
            let (is_allowed, kind) = if block.layout.has(Flags::IN) {
                let has_vertices = (Stage::TessCtrl..=Stage::Geometry).contains(&stage);
                (has_vertices, "input")
            } else if block.layout.has(Flags::OUT) {
                (stage == Stage::TessCtrl, "output")
            } else {
                (false, "uniform")
            };
            if !is_allowed {
                self.error(
                    loc,
                    format_args!(
                        "unsized {kind} block arrays not allowed in {} shader",
                        stage.name()
                    ),
                );
            }
        }
        if self.state.es_shader && ty.is_array_of_arrays() {
            self.error(loc, "arrays of arrays interface blocks are not allowed");
        }
        ty
    }

    /// Declares the variable for a block with a name.
    fn block_instance(
        &mut self,
        to: List,
        block: &InterfaceBlock,
        name: &'static str,
        ty: Type,
        outer: &Members<'_>,
    ) {
        let loc = block.loc;
        let layout = &block.layout;
        let stage = self.state.stage;
        let mode = outer.mode;
        let is_per_vertex = outer.allow_reserved_names;
        if is_per_vertex {
            for member in ty.members() {
                if member.ty.is_array() {
                    self.check_builtin_array_size(member.name, member.ty.length, loc);
                }
            }
        } else {
            self.validate_identifier(name, loc);
        }
        let array_ty = self.block_array_type(block, ty);
        let var = self.ir.new_var(array_ty, name, mode);
        let data = &mut self.ir[var].data;
        data.matrix_layout = match outer.matrix_layout {
            MatrixLayout::Inherited => MatrixLayout::ColumnMajor,
            layout => layout,
        };
        data.read_only = matches!(mode, VarMode::ShaderIn | VarMode::Uniform);
        data.patch = layout.has(Flags::PATCH);
        match (stage, mode) {
            (Stage::Geometry, VarMode::ShaderIn) => self.declare_geometry_input(loc, var),
            (Stage::TessCtrl | Stage::TessEval, VarMode::ShaderIn) => {
                self.declare_tess_input(loc, var);
            }
            (Stage::TessCtrl, VarMode::ShaderOut) => self.declare_tess_ctrl_output(loc, var),
            _ => {}
        }
        if mode == VarMode::ShaderStorage
            && let Some(last) = ty.members().last()
        {
            apply_memory_qualifiers(&mut self.ir[var], last);
        }
        if let Some(&earlier) = self.symbols.variable(name) {
            if !is_per_vertex {
                self.error(loc, format_args!("`{name}' redeclared"));
            }
            let array_ty = self.ir[var].ty;
            let earlier = &mut self.ir[earlier];
            earlier.data.how_declared = Declared::Normally;
            earlier.ty = array_ty;
            earlier.reinit_interface_type(ty);
            return;
        }
        if layout.has(Flags::EXPLICIT_BINDING) {
            self.apply_binding(loc, var, self.ir[var].ty, layout);
        }
        self.ir[var].data.stream = outer.stream;
        if layout.has(Flags::EXPLICIT_LOCATION) {
            self.ir[var].data.location = outer.location;
            self.ir[var].data.explicit_location = true;
        }
        self.symbols.add_variable(name, var);
        self.ir.declare(to, var);
    }

    /// The variable for one member of a block without a name.
    fn block_member(
        &mut self,
        block: &InterfaceBlock,
        ty: Type,
        member: &StructField,
        outer: &Members<'_>,
    ) -> VarId {
        let mode = outer.mode;
        let var = self.ir.new_var(member.ty, member.name, mode);
        self.ir[var].init_interface_type(ty);
        let precision = if self.state.es_shader {
            self.select_precision(member.precision, member.ty, block.loc)
        } else {
            Precision::None
        };
        let data = &mut self.ir[var].data;
        data.interpolation = member.interpolation;
        data.centroid = member.centroid;
        data.sample = member.sample;
        data.patch = member.patch;
        data.stream = outer.stream;
        data.location = member.location;
        data.explicit_location = member.location != -1;
        data.explicit_xfb_buffer = member.explicit_xfb_buffer;
        data.xfb_buffer = member.xfb_buffer as u32;
        data.explicit_xfb_offset = member.offset != -1;
        data.offset = member.offset as u32;
        data.read_only = matches!(mode, VarMode::ShaderIn | VarMode::Uniform);
        data.precision = precision;
        data.matrix_layout = match (member.matrix_layout, outer.matrix_layout) {
            (MatrixLayout::Inherited, MatrixLayout::Inherited) => MatrixLayout::ColumnMajor,
            (MatrixLayout::Inherited, layout) | (layout, _) => layout,
        };
        if mode == VarMode::ShaderStorage {
            apply_memory_qualifiers(&mut self.ir[var], member);
        }
        var
    }

    fn redeclare_per_vertex_member(&mut self, var: VarId, block: Type, loc: Loc) {
        let is_builtin_name = self.ir[var].name().starts_with("gl_");
        let (var, is_redeclaration) = self.redeclared(var, loc, true);
        if !is_builtin_name || !is_redeclaration {
            self.error(
                loc,
                "redeclaration of gl_PerVertex can only include built-in variables",
            );
        } else if self.ir[var].data.how_declared == Declared::Normally {
            let name = self.ir[var].name();
            self.error(loc, format_args!("`{name}' has already been redeclared"));
        } else {
            self.ir[var].data.how_declared = Declared::InBlock;
            self.ir[var].reinit_interface_type(block);
        }
    }

    /// Declares the members of a block without a name.
    fn block_members(
        &mut self,
        to: List,
        block: &InterfaceBlock,
        ty: Type,
        outer: &Members<'_>,
        earlier_per_vertex: Option<Type>,
    ) {
        let loc = block.loc;
        for (i, member) in ty.members().iter().enumerate() {
            let var = self.block_member(block, ty, member, outer);
            if earlier_per_vertex.is_some() {
                self.redeclare_per_vertex_member(var, ty, loc);
                continue;
            }
            let name = member.name;
            if self.symbols.variable(name).is_some() {
                self.error(loc, format_args!("`{name}' redeclared"));
            }
            if block.layout.has(Flags::EXPLICIT_BINDING) {
                self.apply_binding(loc, var, ty, &block.layout);
            }
            if member.ty.is_unsized_array() {
                let is_last = i + 1 == ty.members().len();
                if outer.mode == VarMode::ShaderStorage && is_last {
                    self.ir[var].data.from_ssbo_unsized_array = true;
                } else if self.state.es_shader {
                    self.error(
                        loc,
                        format_args!(
                            "unsized array `{name}' definition: only last member of a shader \
                             storage block can be defined as unsized array"
                        ),
                    );
                }
            }
            self.symbols.add_variable(name, var);
            self.ir.declare(to, var);
        }
        if let Some(earlier) = earlier_per_vertex.filter(|&earlier| earlier != ty) {
            for node in self.ir.nodes(to) {
                let Inst::Variable(var) = self.ir[node] else {
                    continue;
                };
                if self.ir[var].interface_type() != Some(earlier)
                    || self.ir[var].data.mode != outer.mode
                {
                    continue;
                }
                let name = self.ir[var].name();
                if self.ir[var].data.how_declared == Declared::Normally {
                    self.error(
                        loc,
                        format_args!(
                            "redeclaration of gl_PerVertex cannot follow a redeclaration of \
                             `{name}'"
                        ),
                    );
                }
                self.symbols.disable_variable(name);
                self.ir.remove(node);
            }
        }
    }
}
