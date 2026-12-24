// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Constructors and the lists in braces that initialize something.

use uam_ast::{Expr, Loc, TypeSpecifier};
use uam_ir::build::Emitter;
use uam_ir::{Assign, Constant, Inst, List, Op, Rvalue};
use uam_types::{BaseType, Type};

use crate::Hir;
use crate::convert::{convert_component, fold};
use crate::expr::set_is_lhs;

/// All values as constants, if they are.
fn constants(values: &[Rvalue]) -> Option<Vec<Constant>> {
    values.iter().map(|v| v.as_constant().cloned()).collect()
}

/// A component of a value, counted through all columns.
fn dereference_component(value: Rvalue, component: usize) -> Rvalue {
    let ty = value.ty();
    if let Some(constant) = value.as_constant() {
        return constant.component(component).into();
    }
    if ty.is_scalar() {
        return value;
    }
    if !ty.is_matrix() {
        return Rvalue::swizzle(value, [component as u8, 0, 0, 0], 1);
    }
    let rows = usize::from(ty.vector_elements);
    let column = Rvalue::index(value, (component / rows) as i32);
    dereference_component(column, component % rows)
}

impl Hir<'_> {
    /// Evaluates arguments. Those that are known already become constants.
    #[doc(alias = "process_parameters")]
    pub(crate) fn arguments(&mut self, to: List, args: &[Expr]) -> Vec<Rvalue> {
        args.iter()
            .map(|arg| {
                set_is_lhs(arg);
                let value = self.expr(to, arg);
                fold(&self.ir, value)
            })
            .collect()
    }

    /// Converts a value to a base type if the language does that without being asked.
    fn implicitly_convert_component(&self, value: &mut Rvalue, base: BaseType) {
        let ty = value.ty();
        let mut result = std::mem::replace(value, Rvalue::Error);
        if base != ty.base {
            let desired = Type::numeric(base, ty.vector_elements.into(), ty.matrix_columns.into());
            if ty.can_implicitly_convert_to(desired, Some(self.state.conversion_rules())) {
                result = convert_component(&self.ir, result, desired);
            }
        }
        *value = fold(&self.ir, result);
    }

    fn vec_mat_from_list(&mut self, to: List, ty: Type, loc: Loc, items: &[Expr]) -> Rvalue {
        if ty.vector_elements <= 1 {
            self.error(
                loc,
                "aggregates can only initialize vectors, matrices, arrays, and structs",
            );
            return Rvalue::Error;
        }
        let mut values = self.arguments(to, items);
        let count = if ty.is_matrix() {
            ty.matrix_columns
        } else {
            ty.vector_elements
        };
        let kind = if ty.is_matrix() { "matrix" } else { "vector" };
        if values.len() != usize::from(count) {
            self.error(
                loc,
                format_args!(
                    "{kind} constructor must have {} parameters",
                    ty.vector_elements
                ),
            );
            return Rvalue::Error;
        }
        let element = if ty.is_matrix() {
            ty.column_type()
        } else {
            ty.scalar_type()
        };
        for value in &mut values {
            self.implicitly_convert_component(value, ty.base);
            if value.ty() != element {
                self.error(
                    loc,
                    format_args!(
                        "type error in {kind} constructor: expected: {}, found {}",
                        element.name,
                        value.ty().name
                    ),
                );
                return Rvalue::Error;
            }
        }
        if let Some(constants) = constants(&values) {
            return Constant::from_values(ty, constants).into();
        }
        let mut to = Emitter::end(&mut self.ir, to);
        let result = to.temp(ty);
        for (i, value) in values.into_iter().enumerate() {
            let assign = if ty.is_matrix() {
                Assign::new(Rvalue::index(result, i as i32), value, None)
            } else {
                Assign::with_mask(result, value, None, 1 << i)
            };
            to.emit(Inst::Assign(assign));
        }
        result.into()
    }

    fn array_constructor(&mut self, to: List, mut ty: Type, loc: Loc, args: &[Expr]) -> Rvalue {
        let mut values = self.arguments(to, args);
        let Some(element) = ty.element() else {
            return Rvalue::Error;
        };
        let count = values.len() as u32;
        let is_unsized = ty.is_unsized_array();
        if count == 0 || !is_unsized && ty.length != count {
            let least = if is_unsized { 1 } else { ty.length };
            self.error(
                loc,
                format_args!(
                    "array constructor must have {} {least} parameter{}",
                    if is_unsized { "at least" } else { "exactly" },
                    if least <= 1 { "" } else { "s" }
                ),
            );
            return Rvalue::Error;
        }
        // An element without a size gets the one of the first value.
        let mut expected = element;
        for value in &mut values {
            self.implicitly_convert_component(value, expected.base);
            if expected.is_unsized_array() {
                expected = value.ty();
            } else if value.ty() != expected {
                self.error(
                    loc,
                    format_args!(
                        "type error in array constructor: expected: {}, found {}",
                        expected.name,
                        value.ty().name
                    ),
                );
                return Rvalue::Error;
            }
        }
        ty = Type::array(expected, count);
        if let Some(constants) = constants(&values) {
            return Constant::from_values(ty, constants).into();
        }
        let mut to = Emitter::end(&mut self.ir, to);
        let result = to.temp(ty);
        for (i, value) in values.into_iter().enumerate() {
            let element = Rvalue::index(result, i as i32);
            to.emit(Inst::Assign(Assign::new(element, value, None)));
        }
        result.into()
    }

    fn record_constructor(&mut self, to: List, ty: Type, loc: Loc, args: &[Expr]) -> Rvalue {
        let mut values = self.arguments(to, args);
        let members = ty.members();
        if values.len() != members.len() {
            let count = if values.len() > members.len() {
                "too many"
            } else {
                "insufficient"
            };
            self.error(
                loc,
                format_args!("{count} parameters in constructor for `{}'", ty.name),
            );
            return Rvalue::Error;
        }
        for (value, member) in values.iter_mut().zip(members) {
            self.implicitly_convert_component(value, member.ty.base);
            if value.ty() != member.ty {
                self.error(
                    loc,
                    format_args!(
                        "parameter type mismatch in constructor for `{}.{}' ({} vs {})",
                        ty.name,
                        member.name,
                        value.ty().name,
                        member.ty.name
                    ),
                );
                return Rvalue::Error;
            }
        }
        if let Some(constants) = constants(&values) {
            return Constant::from_values(ty, constants).into();
        }
        let mut to = Emitter::end(&mut self.ir, to);
        let result = to.temp(ty);
        for (value, member) in values.into_iter().zip(members) {
            let field = Rvalue::field(result, member.name);
            to.emit(Inst::Assign(Assign::new(field, value, None)));
        }
        result.into()
    }

    /// The value of a list in braces.
    #[doc(alias = "ast_aggregate_initializer")]
    pub(crate) fn aggregate(
        &mut self,
        to: List,
        e: &Expr,
        items: &[Expr],
        ty: Option<Type>,
    ) -> Rvalue {
        let Some(ty) = ty else {
            self.error(e.loc, "type of C-style initializer unknown");
            return Rvalue::Error;
        };
        if !self.state.has_420pack() {
            self.error(
                e.loc,
                "C-style initialization requires the GL_ARB_shading_language_420pack extension",
            );
            return Rvalue::Error;
        }
        if ty.is_array() {
            self.array_constructor(to, ty, e.loc, items)
        } else if ty.is_record() {
            self.record_constructor(to, ty, e.loc, items)
        } else {
            self.vec_mat_from_list(to, ty, e.loc, items)
        }
    }

    fn is_valid_constructor(&self, ty: Type) -> bool {
        ty.is_numeric()
            || ty.is_boolean()
            || self.state.has_bindless() && (ty.is_sampler() || ty.is_image())
    }

    pub(crate) fn constructor(
        &mut self,
        to: List,
        specifier: &TypeSpecifier,
        args: &[Expr],
    ) -> Rvalue {
        let loc = specifier.loc;
        let Some(ty) = self.specifier_type(specifier) else {
            self.error(
                loc,
                format_args!(
                    "unknown type `{}' (structure name may be shadowed by a variable with the \
                     same name)",
                    specifier.name.unwrap_or_default()
                ),
            );
            return Rvalue::Error;
        };
        let has_bindless = self.state.has_bindless();
        if ty.contains_atomic() || !has_bindless && ty.contains_opaque() {
            let kind = if has_bindless { "atomic" } else { "opaque" };
            self.error(
                loc,
                format_args!("cannot construct {kind} type `{}'", ty.name),
            );
            return Rvalue::Error;
        }
        if ty.is_subroutine() {
            self.error(
                loc,
                format_args!("subroutine name cannot be a constructor `{}'", ty.name),
            );
            return Rvalue::Error;
        }
        if ty.is_array() {
            if !self
                .state
                .check_version(120, 300, loc, "array constructors forbidden")
            {
                return Rvalue::Error;
            }
            return self.array_constructor(to, ty, loc, args);
        }
        if ty.is_record() {
            return self.record_constructor(to, ty, loc, args);
        }
        if !self.is_valid_constructor(ty) {
            return Rvalue::Error;
        }
        let Some(values) = self.constructor_arguments(to, ty, loc, args) else {
            return Rvalue::Error;
        };
        if let Some(constants) = constants(&values) {
            return Constant::from_values(ty, constants).into();
        }
        let mut to = Emitter::end(&mut self.ir, to);
        if ty.is_matrix() {
            matrix_constructor(&mut to, ty, values)
        } else if ty.is_vector() {
            vector_constructor(&mut to, ty, values)
        } else {
            values
                .into_iter()
                .next()
                .map_or(Rvalue::Error, |first| dereference_component(first, 0))
        }
    }

    /// The arguments of a constructor for a scalar, a vector or a matrix, with the right base
    /// type.
    fn constructor_arguments(
        &mut self,
        to: List,
        ty: Type,
        loc: Loc,
        args: &[Expr],
    ) -> Option<Vec<Rvalue>> {
        let mut values = Vec::with_capacity(args.len());
        let mut components = 0;
        let mut matrices = 0;
        for arg in args {
            let value = self.expr(to, arg);
            if components >= ty.components() {
                self.error(
                    loc,
                    format_args!("too many parameters to `{}' constructor", ty.name),
                );
                return None;
            }
            if !self.is_valid_constructor(value.ty()) {
                self.error(
                    loc,
                    format_args!(
                        "cannot construct `{}' from a non-numeric data type",
                        ty.name
                    ),
                );
                return None;
            }
            matrices += usize::from(value.ty().is_matrix());
            components += value.ty().components();
            values.push(value);
        }
        if matrices > 0 && ty.is_matrix() {
            let problem = format_args!("cannot construct `{}' from a matrix", ty.name);
            if !self.state.check_version(120, 100, loc, problem) {
                return None;
            }
            if values.len() > 1 {
                self.error(
                    loc,
                    format_args!(
                        "for matrix `{}' constructor, matrix must be only parameter",
                        ty.name
                    ),
                );
                return None;
            }
        }
        if components < ty.components() && components != 1 && matrices == 0 {
            self.error(
                loc,
                format_args!("too few components to construct `{}'", ty.name),
            );
            return None;
        }
        if !ty.is_matrix() && matrices > 0 {
            values = self.split_matrices(to, values);
        }
        for value in &mut values {
            let from = value.ty();
            let is_handle = |ty: Type| ty.is_sampler() || ty.is_image();
            let desired = if is_handle(from) {
                if ty != Type::UVEC2 {
                    self.error(
                        loc,
                        "sampler and image types can only be converted to a pair of 32-bit \
                         unsigned integers",
                    );
                }
                Type::UVEC2
            } else if is_handle(ty) {
                if from != Type::UVEC2 {
                    self.error(
                        loc,
                        "sampler and image types can only be converted from a pair of 32-bit \
                         unsigned integers",
                    );
                    // The type is right, so there are no more messages about this value.
                    let pack = if ty.is_sampler() {
                        Op::PackSampler2x32
                    } else {
                        Op::PackImage2x32
                    };
                    let old = std::mem::replace(value, Rvalue::Error);
                    *value = Rvalue::expr(pack, ty, vec![old]);
                    continue;
                }
                ty
            } else {
                Type::numeric(
                    ty.base,
                    from.vector_elements.into(),
                    from.matrix_columns.into(),
                )
            };
            let old = std::mem::replace(value, Rvalue::Error);
            *value = fold(&self.ir, convert_component(&self.ir, old, desired));
        }
        Some(values)
    }

    /// Puts the columns of a matrix in the place of each matrix.
    fn split_matrices(&mut self, to: List, values: Vec<Rvalue>) -> Vec<Rvalue> {
        let mut split = Vec::with_capacity(values.len());
        for value in values {
            let ty = value.ty();
            if !ty.is_matrix() {
                split.push(value);
                continue;
            }
            let constant = value.evaluate(&self.ir);
            let mut to = Emitter::end(&mut self.ir, to);
            let matrix = to.temp(ty);
            to.emit(Inst::Assign(Assign::new(matrix, value, None)));
            to.ir[matrix.var].constant_value = constant;
            split.extend((0..i32::from(ty.matrix_columns)).map(|i| Rvalue::index(matrix, i)));
        }
        split
    }
}

fn is_single_scalar(values: &[Rvalue]) -> bool {
    matches!(values, [value] if value.ty().is_scalar())
}

#[doc(alias = "emit_inline_vector_constructor")]
fn vector_constructor(to: &mut Emitter<'_>, ty: Type, values: Vec<Rvalue>) -> Rvalue {
    let result = to.temp(ty);
    let size = ty.components();
    if is_single_scalar(&values) {
        for value in values {
            let value = Rvalue::swizzle(value, [0; 4], size);
            to.set_masked(result, value, (1 << size) - 1);
        }
        return result.into();
    }

    // The first component of each value in the result, and how many of them fit.
    let mut next = 0;
    let places: Vec<_> = values
        .iter()
        .map(|value| {
            let first = next;
            let count = value.ty().components().min(size - first);
            next += count;
            (first, count)
        })
        .collect();

    let mut data = Constant::zero(Type::numeric(ty.base, 4, 1));
    let mut mask = 0;
    let mut constant_count = 0;
    for (value, &(first, count)) in values.iter().zip(&places) {
        if let Some(constant) = value.as_constant() {
            for i in 0..count {
                data.set_from((constant_count + i) as usize, constant, i as usize);
            }
            constant_count += count;
            mask |= ((1 << count) - 1) << first;
        }
    }
    if mask != 0 {
        data.ty = Type::numeric(ty.base, constant_count, 1);
        to.set_masked(result, data, mask);
    }
    for (value, (first, count)) in values.into_iter().zip(places) {
        if count == 0 {
            break;
        }
        if value.as_constant().is_none() {
            let value = Rvalue::swizzle(value, [0, 1, 2, 3], count);
            to.set_masked(result, value, ((1 << count) - 1) << first);
        }
    }
    result.into()
}

#[doc(alias = "emit_inline_matrix_constructor")]
fn matrix_constructor(to: &mut Emitter<'_>, ty: Type, mut values: Vec<Rvalue>) -> Rvalue {
    let result = to.temp(ty);
    let columns = u32::from(ty.matrix_columns);
    let rows = u32::from(ty.vector_elements);
    let column = |i: u32| Rvalue::index(result, i);
    let is_matrix = values[0].ty().is_matrix();
    if is_single_scalar(&values) {
        // The diagonal gets the scalar, the rest zero.
        let scalar = values.remove(0);
        let vec4 = Type::numeric(scalar.ty().base, 4, 1);
        let source = to.temp(vec4);
        to.emit(Inst::Assign(Assign::new(
            source,
            Constant::zero(vec4),
            None,
        )));
        to.set_masked(source, scalar, 1);
        for i in 0..columns {
            let mut components = [1; 4];
            if let Some(diagonal) = components.get_mut(i as usize).filter(|_| i < rows) {
                *diagonal = 0;
            }
            let value = Rvalue::swizzle(source, components, rows);
            to.emit(Inst::Assign(Assign::new(column(i), value, None)));
        }
    } else if is_matrix {
        let source = values.remove(0);
        let from = source.ty();
        let from_columns = u32::from(from.matrix_columns);
        let from_rows = u32::from(from.vector_elements);
        if from_columns < columns || from_rows < rows {
            // What the source does not have comes from the identity matrix.
            let first = if from_rows < rows { 0 } else { from_columns };
            let column_ty = ty.column_type();
            for i in first..columns {
                let mut identity = Constant::zero(column_ty);
                // The original writes the one behind the last row if there is no such row.
                if i < rows {
                    identity.set_from(i as usize, &1f32.into(), 0);
                }
                to.emit(Inst::Assign(Assign::new(column(i), identity, None)));
            }
        }
        let copy = to.temp(from);
        to.emit(Inst::Assign(Assign::new(copy, source, None)));
        let common_rows = rows.min(from_rows);
        for i in 0..columns.min(from_columns) {
            let mut value = Rvalue::index(copy, i);
            if rows != from_rows {
                value = Rvalue::swizzle(value, [0, 1, 2, 3], common_rows);
            }
            to.set_masked(column(i), value, (1 << common_rows) - 1);
        }
    } else {
        let mut remaining = rows * columns;
        let (mut row, mut at) = (0, 0);
        for value in values {
            if remaining == 0 {
                break;
            }
            let components = value.ty().components();
            let copy = to.temp(value.ty());
            to.emit(Inst::Assign(Assign::new(copy, value, None)));
            let mut used = 0;
            while remaining > 0 && used < components {
                let count = (rows - row).min(components - used);
                let mut part = Rvalue::from(copy);
                if count < copy.ty.vector_elements.into() {
                    let first = used as u8;
                    part = Rvalue::swizzle(part, [first, first + 1, first + 2, first + 3], count);
                }
                to.set_masked(column(at), part, ((1 << count) - 1) << row);
                used += count;
                row += count;
                remaining -= count;
                if row >= rows {
                    row = 0;
                    at += 1;
                }
            }
        }
    }
    result.into()
}
