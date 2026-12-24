// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use uam_types::text::{Cursor, Error, Item, List, Result, Writer, hex, number, parse};
use uam_types::types::intern;
use uam_types::{
    BaseType, DepthLayout, Precision, Stage, TessSpacing, TypeReader, TypeWriter, enum_attr,
};

use crate::*;

/// Fields of the state that are written as `name=value`.
macro_rules! plain_fields {
    ($do:ident) => {
        $do! {
            fs_redeclares_gl_fragcoord, fs_origin_upper_left, fs_pixel_center_integer,
            fs_redeclares_gl_fragcoord_with_no_layout_qualifiers, gs_input_prim_type_specified,
            tcs_output_vertices_specified, cs_input_local_size_specified,
            cs_input_local_size_variable_specified;
            bindless_sampler_specified, bindless_image_specified, bound_sampler_specified,
            bound_image_specified, all_invariant, fs_uses_gl_fragcoord, gs_input_size,
            fs_early_fragment_tests, fs_inner_coverage, fs_post_depth_coverage,
            fs_pixel_interlock_ordered, fs_pixel_interlock_unordered, fs_sample_interlock_ordered,
            fs_sample_interlock_unordered, fs_blend_support, tcs_output_size, redeclares_gl_layer,
            layer_viewport_relative, clip_dist_size, cull_dist_size
        }
    };
}

/// Writes everything that the next part of the compiler needs.
pub fn write(state: &State) -> String {
    let mut out = AstWriter {
        w: Writer::new(2),
        types: TypeWriter::default(),
    };
    out.state(state);
    out.w.depth = 1;
    out.w.line().open("unit");
    out.block(&state.translation_unit);
    out.w.close();
    format!("(ast\n {}\n {})\n", out.types.table(), out.w.out)
}

struct AstWriter {
    w: Writer,
    types: TypeWriter,
}

impl AstWriter {
    fn state(&mut self, state: &State) {
        let w = &mut self.w;
        w.open("state")
            .attr("error", state.error)
            .attr("stage", state.stage as u32)
            .attr("version", state.language_version)
            .attr("es", state.es_shader)
            .attr("compat", state.compat_shader)
            .attr("gl_version", state.gl_version)
            .attr("warnings_enabled", state.warnings_enabled);
        macro_rules! write {
            ($($front:ident),*; $($back:ident),*) => {
                $(w.attr(stringify!($front), state.$front);)*
                for (i, size) in state.cs_input_local_size.into_iter().enumerate() {
                    w.attr(&format!("cs_input_local_size{i}"), size);
                }
                $(w.attr(stringify!($back), state.$back);)*
            };
        }
        plain_fields!(write);
        w.open("extensions");
        for &extension in Extension::ALL {
            let name = extension.name();
            match (
                state.extensions.has(extension),
                state.extensions.warns(extension),
            ) {
                (true, false) => w.atom(name),
                (true, true) => w.atom(format_args!("{name}=warn")),
                (false, true) => w.atom(format_args!("{name}=off_warn")),
                (false, false) => continue,
            };
        }
        w.close();
        for (name, qualifier) in [
            ("default_uniform", &state.default_uniform_qualifier),
            (
                "default_shader_storage",
                &state.default_shader_storage_qualifier,
            ),
            ("in", &state.in_qualifier),
            ("out", &state.out_qualifier),
        ] {
            self.w.line().open(name);
            self.qualifier(qualifier);
            self.w.close();
        }
        let w = &mut self.w;
        w.line()
            .open("info_log")
            .string(&state.info_log)
            .close()
            .close();
    }

    fn open(&mut self, kind: &str, loc: Loc) {
        self.w.open(kind).atom(format_args!(
            "@{}:{}:{}:{}:{}",
            loc.source, loc.first_line, loc.first_column, loc.last_line, loc.last_column
        ));
    }

    fn option<T>(&mut self, value: Option<T>, write: impl FnOnce(&mut Self, T)) {
        match value {
            Some(value) => write(self, value),
            None => {
                self.w.atom("nil");
            }
        }
    }

    fn block(&mut self, nodes: &[Node]) {
        self.w.depth += 1;
        for node in nodes {
            self.w.line();
            self.node(node);
        }
        self.w.depth -= 1;
    }

    fn expr(&mut self, expr: &Expr) {
        let kind = match &expr.kind {
            ExprKind::Op(op, _) => op.name(),
            ExprKind::Field(..) => "field_selection",
            ExprKind::Call(..) => "function_call",
            ExprKind::Identifier(_) => "identifier",
            ExprKind::Int(_) => "int_constant",
            ExprKind::Uint(_) => "uint_constant",
            ExprKind::Float(_) => "float_constant",
            ExprKind::Bool(_) => "bool_constant",
            ExprKind::Double(_) => "double_constant",
            ExprKind::Int64(_) => "int64_constant",
            ExprKind::Uint64(_) => "uint64_constant",
            ExprKind::Sequence(_) => "sequence",
            ExprKind::Aggregate { .. } => "aggregate",
            ExprKind::UnsizedDim => "unsized_array_dim",
        };
        self.open(kind, expr.loc);
        match &expr.kind {
            ExprKind::Op(_, items)
            | ExprKind::Sequence(items)
            | ExprKind::Aggregate { items, .. } => self.exprs(items),
            ExprKind::Field(record, name) => {
                self.expr(record);
                self.w.string(name);
            }
            ExprKind::Call(callee, args) => {
                match callee {
                    Callee::Type(ty) => self.specifier(ty),
                    Callee::Expr(expr) => self.expr(expr),
                }
                self.exprs(args);
            }
            ExprKind::Identifier(name) => {
                self.w.string(name);
            }
            ExprKind::Int(value) => {
                self.w.atom(value);
            }
            ExprKind::Uint(value) => {
                self.w.atom(value);
            }
            ExprKind::Float(bits) => {
                self.w.atom(format_args!("{bits:#010x}"));
            }
            ExprKind::Bool(value) => {
                self.w.atom(u32::from(*value));
            }
            ExprKind::Double(bits) => {
                self.w.atom(format_args!("{bits:#018x}"));
            }
            ExprKind::Int64(value) => {
                self.w.atom(value);
            }
            ExprKind::Uint64(value) => {
                self.w.atom(value);
            }
            ExprKind::UnsizedDim => {}
        }
        self.w.close();
    }

    fn exprs(&mut self, exprs: &[Expr]) {
        for expr in exprs {
            self.expr(expr);
        }
    }

    fn layout(&mut self, layout: &LayoutExpr) {
        self.open("layout", layout.loc);
        for value in layout.values.borrow().iter() {
            self.expr(value);
        }
        self.w.close();
    }

    fn array(&mut self, array: Option<&Rc<ArraySpecifier>>) {
        self.option(array, |s, array| {
            s.open("dims", array.loc);
            s.exprs(&array.dimensions);
            s.w.close();
        });
    }

    fn qualifier(&mut self, q: &Qualifier) {
        self.w.open("q");
        for &(flag, name) in Flags::NAMES {
            if Flags::LOCAL_SIZE.has(flag) {
                if flag == Flags::LOCAL_SIZE_X {
                    let bits = [
                        Flags::LOCAL_SIZE_X,
                        Flags::LOCAL_SIZE_Y,
                        Flags::LOCAL_SIZE_Z,
                    ];
                    let mask = (0..3).map(|i| u32::from(q.has(bits[i])) << i).sum::<u32>();
                    self.w.attr("local_size", mask);
                }
            } else if q.has(flag) {
                self.w.atom(name);
            }
        }
        self.w.attr("precision", q.precision as u32);
        for (flag, key, value) in [
            (Flags::DEPTH_TYPE, "depth_type", q.depth_type as u32),
            (Flags::PRIM_TYPE, "prim_type", q.prim_type),
            (
                Flags::VERTEX_SPACING,
                "vertex_spacing",
                q.vertex_spacing as u32,
            ),
            (Flags::ORDERING, "ordering", q.ordering),
            (Flags::POINT_MODE, "point_mode", q.point_mode.into()),
            (Flags::EXPLICIT_IMAGE_FORMAT, "image_format", q.image_format),
            (
                Flags::EXPLICIT_IMAGE_FORMAT,
                "image_base_type",
                q.image_base_type as u32,
            ),
        ] {
            if q.has(flag) {
                self.w.atom(format_args!("{key}={value}"));
            }
        }
        self.key("align", &q.align);
        self.layout_key("invocations", &q.invocations);
        self.key("location", &q.location);
        self.key("index", &q.index);
        self.key("component", &q.component);
        self.layout_key("max_vertices", &q.max_vertices);
        self.key("stream", &q.stream);
        self.key("xfb_buffer", &q.xfb_buffer);
        self.key("xfb_stride", &q.xfb_stride);
        self.layout_keys("out_xfb_stride", &q.out_xfb_stride);
        self.key("binding", &q.binding);
        self.key("offset", &q.offset);
        self.layout_keys("local_size", &q.local_size);
        self.layout_key("vertices", &q.vertices);
        if let Some(list) = &q.subroutine_list {
            self.open("subroutine_list", list.loc);
            self.declarations(&list.declarations);
            self.w.close();
        }
        self.w.close();
    }

    fn key(&mut self, name: &str, value: &Option<Rc<Expr>>) {
        if let Some(value) = value {
            self.w.open(name);
            self.expr(value);
            self.w.close();
        }
    }

    fn layout_key(&mut self, name: &str, value: &Option<Rc<LayoutExpr>>) {
        if let Some(value) = value {
            self.w.open(name);
            self.layout(value);
            self.w.close();
        }
    }

    fn layout_keys(&mut self, name: &str, values: &[Option<Rc<LayoutExpr>>]) {
        for (i, value) in values.iter().enumerate() {
            if let Some(value) = value {
                self.w.open(name).atom(i);
                self.layout(value);
                self.w.close();
            }
        }
    }

    fn structure(&mut self, s: &StructSpecifier) {
        self.open("struct", s.loc);
        self.w
            .string_or_nil(s.name)
            .attr("is_declaration", s.is_declaration);
        if let Some(ty) = s.ty.get() {
            let name = self.types.name(ty);
            self.w.atom(format_args!("type={name}"));
        }
        self.w.attr("layout", s.has_layout);
        self.block(&s.declarations);
        self.w.close();
    }

    fn specifier(&mut self, t: &TypeSpecifier) {
        self.open("spec", t.loc);
        self.w.string_or_nil(t.name);
        if let Some(ty) = t.ty {
            let name = self.types.name(ty);
            self.w.atom(format_args!("type={name}"));
        }
        self.w.attr("default_precision", t.default_precision as u32);
        self.option(t.structure.as_ref(), |s, structure| s.structure(structure));
        self.array(t.array.as_ref());
        self.w.close();
    }

    fn full_type(&mut self, ty: Option<&FullType>) {
        self.option(ty, |s, ty| {
            s.open("type", ty.loc);
            s.qualifier(&ty.qualifier);
            s.option(ty.specifier.as_ref(), |s, specifier| s.specifier(specifier));
            s.w.close();
        });
    }

    fn declarations(&mut self, declarations: &[Declaration]) {
        for d in declarations {
            self.open("decl", d.loc);
            self.w.string(d.identifier);
            self.array(d.array.as_ref());
            self.option(d.initializer.as_ref(), Self::expr);
            self.w.close();
        }
    }

    fn function(&mut self, f: &Function) {
        self.open("function", f.loc);
        self.w.string(f.identifier);
        self.full_type(f.return_type.as_ref());
        self.w.attr("is_definition", f.is_definition);
        for p in &f.parameters {
            self.open("param", p.loc);
            self.w
                .string_or_nil(p.identifier)
                .attr("formal", p.formal)
                .attr("is_void", p.is_void);
            self.full_type(p.ty.as_ref());
            self.array(p.array.as_ref());
            self.w.close();
        }
        self.w.close();
    }

    fn compound(&mut self, c: &Compound) {
        self.open("block", c.loc);
        self.w.attr("new_scope", c.new_scope);
        self.block(&c.statements);
        self.w.close();
    }

    fn boxed(&mut self, node: &Option<Box<Node>>) {
        self.option(node.as_ref(), |s, node| s.node(node));
    }

    fn node(&mut self, node: &Node) {
        match node {
            Node::Expr(expr) => return self.expr(expr),
            Node::Compound(compound) => return self.compound(compound),
            Node::TypeSpecifier(specifier) => return self.specifier(specifier),
            Node::Function(function) => return self.function(function),
            Node::ExprStatement(loc, expr) => {
                self.open("expr", *loc);
                self.option(expr.as_ref(), Self::expr);
            }
            Node::Declarators(list) => {
                self.open("declarators", list.loc);
                self.w
                    .attr("invariant", list.invariant)
                    .attr("precise", list.precise);
                self.full_type(list.ty.as_ref());
                self.declarations(&list.declarations);
            }
            Node::Definition(loc, prototype, body) => {
                self.open("define", *loc);
                self.function(prototype);
                self.compound(body);
            }
            Node::Interface(block) => {
                self.open("interface", block.loc);
                self.w
                    .string(block.block_name)
                    .string_or_nil(block.instance_name);
                self.array(block.array.as_ref());
                self.qualifier(&block.default_layout);
                self.qualifier(&block.layout);
                self.block(&block.declarations);
            }
            Node::If(loc, condition, then, otherwise) => {
                self.open("if", *loc);
                self.expr(condition);
                self.boxed(then);
                self.boxed(otherwise);
            }
            Node::Switch(switch) => {
                self.open("switch", switch.loc);
                self.expr(&switch.test);
                self.open("body", switch.body_loc);
                self.option(switch.cases.as_ref(), Self::cases);
                self.w.close();
            }
            Node::Loop(l) => {
                self.open(l.mode.name(), l.loc);
                self.boxed(&l.init);
                self.boxed(&l.condition);
                self.option(l.rest.as_ref(), Self::expr);
                self.boxed(&l.body);
            }
            Node::Jump(loc, mode, value) => {
                self.open(mode.name(), *loc);
                self.option(value.as_ref(), Self::expr);
            }
            Node::TcsOutputLayout(loc) => self.open("tcs_output_layout", *loc),
            Node::GsInputLayout(loc, prim_type) => {
                self.open("gs_input_layout", *loc);
                self.w.atom(prim_type);
            }
            Node::CsInputLayout(loc, local_size) => {
                self.open("cs_input_layout", *loc);
                for size in local_size {
                    self.option(size.as_ref(), |s, size| s.layout(size));
                }
            }
            Node::Warnings(loc, enable) => {
                self.open("warnings", *loc);
                self.w.atom(u32::from(*enable));
            }
        }
        self.w.close();
    }

    fn cases(&mut self, cases: &Cases) {
        self.open("cases", cases.loc);
        self.w.depth += 1;
        for case in &cases.cases {
            self.w.line();
            self.open("case", case.loc);
            self.open("labels", case.labels_loc);
            for label in &case.labels {
                self.open("label", label.loc);
                self.option(label.value.as_ref(), Self::expr);
                self.w.close();
            }
            self.w.close();
            self.block(&case.statements);
            self.w.close();
        }
        self.w.depth -= 1;
        self.w.close();
    }
}

/// Reads what [`write`] wrote.
pub fn read(text: &str) -> Result<State> {
    let ast = parse(text)?;
    let reader = AstReader(TypeReader::new(ast.expect("types")?)?);
    let mut state = reader.state(ast.expect("state")?)?;
    state.translation_unit = reader.nodes(ast.expect("unit")?.cursor())?;
    Ok(state)
}

struct AstReader(TypeReader);

impl AstReader {
    fn state(&self, list: &List<'_>) -> Result<State> {
        let mut state = State::new(enum_attr(list, "stage", Stage::from_number)?);
        state.error = list.flag("error")?;
        state.language_version = list.attr("version", 0)?;
        state.es_shader = list.flag("es")?;
        state.compat_shader = list.flag("compat")?;
        state.gl_version = list.attr("gl_version", 0)?;
        state.warnings_enabled = list.flag("warnings_enabled")?;
        macro_rules! read {
            ($($front:ident),*; $($back:ident),*) => {
                $(state.$front = Plain::read(list, stringify!($front))?;)*
                $(state.$back = Plain::read(list, stringify!($back))?;)*
            };
        }
        plain_fields!(read);
        for (i, size) in state.cs_input_local_size.iter_mut().enumerate() {
            *size = list.attr(&format!("cs_input_local_size{i}"), 0)?;
        }
        state.extensions = Extensions::default();
        for atom in list.expect("extensions")?.atoms() {
            let (name, how) = atom.split_once('=').unwrap_or((atom, ""));
            let extension = Extension::from_name(name)
                .ok_or_else(|| Error::new(format_args!("unknown extension {name}")))?;
            state
                .extensions
                .set(extension, how != "off_warn", !how.is_empty());
        }
        for (name, qualifier) in [
            ("default_uniform", &mut state.default_uniform_qualifier),
            (
                "default_shader_storage",
                &mut state.default_shader_storage_qualifier,
            ),
            ("in", &mut state.in_qualifier),
            ("out", &mut state.out_qualifier),
        ] {
            *qualifier = self.qualifier(list.expect(name)?.cursor().list()?)?;
        }
        state.info_log = list.expect("info_log")?.cursor().string()?.to_owned();
        Ok(state)
    }

    fn nodes(&self, items: Cursor<'_, '_>) -> Result<Vec<Node>> {
        items.map(|item| self.node(item)).collect()
    }

    fn exprs(&self, items: Cursor<'_, '_>) -> Result<Vec<Expr>> {
        items.map(|item| self.expr(item)).collect()
    }

    fn expr(&self, item: &Item<'_>) -> Result<Expr> {
        let list = item.list()?;
        let (loc, mut items) = open(list)?;
        let kind = match list.kind {
            "field_selection" => {
                let record = Box::new(self.expr(items.item()?)?);
                ExprKind::Field(record, intern(items.string()?))
            }
            "function_call" => {
                let callee = items.item()?;
                let callee = if callee.list()?.kind == "spec" {
                    Callee::Type(Box::new(self.specifier(callee)?))
                } else {
                    Callee::Expr(Box::new(self.expr(callee)?))
                };
                ExprKind::Call(callee, self.exprs(items)?)
            }
            "identifier" => ExprKind::Identifier(intern(items.string()?)),
            "int_constant" => ExprKind::Int(items.number()?),
            "uint_constant" => ExprKind::Uint(items.number()?),
            "float_constant" => ExprKind::Float(hex(items.atom()?)? as u32),
            "bool_constant" => ExprKind::Bool(items.number::<u32>()? != 0),
            "double_constant" => ExprKind::Double(hex(items.atom()?)?),
            "int64_constant" => ExprKind::Int64(items.number()?),
            "uint64_constant" => ExprKind::Uint64(items.number()?),
            "sequence" => ExprKind::Sequence(self.exprs(items)?),
            "aggregate" => ExprKind::Aggregate {
                items: self.exprs(items)?,
                constructor_type: Cell::new(None),
            },
            "unsized_array_dim" => ExprKind::UnsizedDim,
            other => {
                let op = Op::from_name(other)
                    .ok_or_else(|| Error::new(format_args!("unknown expression {other}")))?;
                let operands = self.exprs(items)?;
                if operands.len() != op.operands() {
                    return Err(Error::new(format_args!("wrong operands of {other}")));
                }
                ExprKind::Op(op, operands)
            }
        };
        Ok(Expr::new(loc, kind))
    }

    fn layout(&self, item: &Item<'_>) -> Result<Rc<LayoutExpr>> {
        let (loc, items) = open(item.list()?)?;
        let values = items
            .map(|item| Ok(Rc::new(self.expr(item)?)))
            .collect::<Result<_>>()?;
        Ok(Rc::new(LayoutExpr {
            loc,
            values: RefCell::new(values),
        }))
    }

    fn array(&self, item: &Item<'_>) -> Result<Rc<ArraySpecifier>> {
        let (loc, items) = open(item.list()?)?;
        Ok(Rc::new(ArraySpecifier {
            loc,
            dimensions: self.exprs(items)?,
        }))
    }

    fn qualifier(&self, list: &List<'_>) -> Result<Qualifier> {
        let mut q = Qualifier::default();
        for atom in list.atoms().filter(|a| !a.contains('=')) {
            let flag = Flags::NAMES.iter().find(|(_, name)| *name == atom);
            q.flags |= flag
                .ok_or_else(|| Error::new(format_args!("unknown qualifier {atom}")))?
                .0;
        }
        let local_size: u32 = list.attr("local_size", 0)?;
        q.flags.set(Flags::LOCAL_SIZE_X, local_size & 1 != 0);
        q.flags.set(Flags::LOCAL_SIZE_Y, local_size & 2 != 0);
        q.flags.set(Flags::LOCAL_SIZE_Z, local_size & 4 != 0);
        q.precision = enum_attr(list, "precision", Precision::from_number)?;
        q.depth_type = enum_attr(list, "depth_type", DepthLayout::from_number)?;
        q.prim_type = list.attr("prim_type", 0)?;
        q.vertex_spacing = enum_attr(list, "vertex_spacing", TessSpacing::from_number)?;
        q.ordering = list.attr("ordering", 0)?;
        q.point_mode = list.flag("point_mode")?;
        q.image_format = list.attr("image_format", 0)?;
        q.image_base_type = enum_attr(list, "image_base_type", BaseType::from_number)?;
        for entry in list.lists() {
            let mut items = entry.cursor();
            let expr = |item| self.expr(item).map(|e| Some(Rc::new(e)));
            let layout = |item| self.layout(item).map(Some);
            match entry.kind {
                "align" => q.align = expr(items.item()?)?,
                "invocations" => q.invocations = layout(items.item()?)?,
                "location" => q.location = expr(items.item()?)?,
                "index" => q.index = expr(items.item()?)?,
                "component" => q.component = expr(items.item()?)?,
                "max_vertices" => q.max_vertices = layout(items.item()?)?,
                "stream" => q.stream = expr(items.item()?)?,
                "xfb_buffer" => q.xfb_buffer = expr(items.item()?)?,
                "xfb_stride" => q.xfb_stride = expr(items.item()?)?,
                "binding" => q.binding = expr(items.item()?)?,
                "offset" => q.offset = expr(items.item()?)?,
                "vertices" => q.vertices = layout(items.item()?)?,
                "out_xfb_stride" => {
                    let index = items.number()?;
                    *slot(&mut q.out_xfb_stride, index)? = layout(items.item()?)?;
                }
                "local_size" => {
                    let index = items.number()?;
                    *slot(&mut q.local_size, index)? = layout(items.item()?)?;
                }
                "subroutine_list" => {
                    let (loc, items) = open(entry)?;
                    q.subroutine_list = Some(Rc::new(SubroutineList {
                        loc,
                        declarations: self.declarations(items)?,
                    }));
                }
                other => return Err(Error::new(format_args!("unknown layout key {other}"))),
            }
        }
        Ok(q)
    }

    fn structure(&self, item: &Item<'_>) -> Result<Box<StructSpecifier>> {
        let list = item.list()?;
        let (loc, mut items) = open(list)?;
        Ok(Box::new(StructSpecifier {
            loc,
            name: items.some(name)?,
            declarations: self.nodes(items)?,
            is_declaration: list.flag("is_declaration")?,
            has_layout: list.flag("layout")?,
            ty: Cell::new(list.text("type").map(|t| self.0.get(t)).transpose()?),
        }))
    }

    fn specifier(&self, item: &Item<'_>) -> Result<TypeSpecifier> {
        let list = item.list()?;
        let (loc, mut items) = open(list)?;
        Ok(TypeSpecifier {
            loc,
            ty: list.text("type").map(|t| self.0.get(t)).transpose()?,
            name: items.some(name)?,
            structure: items.some(|item| self.structure(item))?,
            array: items.some(|item| self.array(item))?,
            default_precision: enum_attr(list, "default_precision", Precision::from_number)?,
        })
    }

    fn full_type(&self, item: &Item<'_>) -> Result<FullType> {
        let (loc, mut items) = open(item.list()?)?;
        Ok(FullType {
            loc,
            qualifier: self.qualifier(items.list()?)?,
            specifier: items.some(|item| self.specifier(item).map(Box::new))?,
        })
    }

    fn declarations(&self, items: Cursor<'_, '_>) -> Result<Vec<Declaration>> {
        let read = |item: &Item<'_>| {
            let (loc, mut items) = open(item.list()?)?;
            Ok(Declaration {
                loc,
                identifier: intern(items.string()?),
                array: items.some(|item| self.array(item))?,
                initializer: items.some(|item| self.expr(item))?,
            })
        };
        items.map(read).collect()
    }

    fn function(&self, list: &List<'_>) -> Result<Function> {
        let (loc, mut items) = open(list)?;
        let parameter = |item: &Item<'_>| {
            let list = item.list()?;
            let (loc, mut items) = open(list)?;
            Ok(Parameter {
                loc,
                identifier: items.some(name)?,
                ty: items.some(|item| self.full_type(item))?,
                array: items.some(|item| self.array(item))?,
                formal: list.flag("formal")?,
                is_void: list.flag("is_void")?,
            })
        };
        Ok(Function {
            loc,
            identifier: intern(items.string()?),
            return_type: items.some(|item| self.full_type(item))?,
            parameters: items.map(parameter).collect::<Result<_>>()?,
            is_definition: list.flag("is_definition")?,
        })
    }

    fn compound(&self, list: &List<'_>) -> Result<Compound> {
        let (loc, items) = open(list)?;
        Ok(Compound {
            loc,
            new_scope: list.flag("new_scope")?,
            statements: self.nodes(items)?,
        })
    }

    fn cases(&self, item: &Item<'_>) -> Result<Cases> {
        let (loc, items) = open(item.list()?)?;
        let label = |item: &Item<'_>| {
            let (loc, mut items) = open(item.list()?)?;
            let value = items.some(|item| self.expr(item))?;
            Ok(CaseLabel { loc, value })
        };
        let case = |item: &Item<'_>| {
            let (loc, mut items) = open(item.list()?)?;
            let (labels_loc, labels) = open(items.list()?)?;
            Ok(Case {
                loc,
                labels_loc,
                labels: labels.map(label).collect::<Result<_>>()?,
                statements: self.nodes(items)?,
            })
        };
        let cases = items.map(case).collect::<Result<_>>()?;
        Ok(Cases { loc, cases })
    }

    fn node(&self, item: &Item<'_>) -> Result<Node> {
        let list = item.list()?;
        let (loc, mut items) = open(list)?;
        let boxed = |item| self.node(item).map(Box::new);
        let expr = |item| self.expr(item);
        Ok(match list.kind {
            "expr" => Node::ExprStatement(loc, items.some(expr)?),
            "block" => Node::Compound(self.compound(list)?),
            "declarators" => Node::Declarators(DeclaratorList {
                loc,
                ty: items.some(|item| self.full_type(item))?,
                declarations: self.declarations(items)?,
                invariant: list.flag("invariant")?,
                precise: list.flag("precise")?,
            }),
            "spec" => Node::TypeSpecifier(self.specifier(item)?),
            "function" => Node::Function(self.function(list)?),
            "define" => {
                let prototype = self.function(items.list()?)?;
                Node::Definition(loc, prototype, self.compound(items.list()?)?)
            }
            "interface" => Node::Interface(Box::new(InterfaceBlock {
                loc,
                block_name: intern(items.string()?),
                instance_name: items.some(name)?,
                array: items.some(|item| self.array(item))?,
                default_layout: self.qualifier(items.list()?)?,
                layout: self.qualifier(items.list()?)?,
                declarations: self.nodes(items)?,
            })),
            "if" => Node::If(
                loc,
                expr(items.item()?)?,
                items.some(boxed)?,
                items.some(boxed)?,
            ),
            "switch" => {
                let test = expr(items.item()?)?;
                let (body_loc, mut body) = open(items.list()?)?;
                Node::Switch(Box::new(Switch {
                    loc,
                    test,
                    body_loc,
                    cases: body.some(|item| self.cases(item))?,
                }))
            }
            "tcs_output_layout" => Node::TcsOutputLayout(loc),
            "gs_input_layout" => Node::GsInputLayout(loc, items.number()?),
            "cs_input_layout" => {
                let mut size = || items.some(|item| self.layout(item));
                Node::CsInputLayout(loc, [size()?, size()?, size()?])
            }
            "warnings" => Node::Warnings(loc, items.number::<u32>()? != 0),
            kind => {
                if let Some(mode) = LoopMode::from_name(kind) {
                    Node::Loop(Loop {
                        loc,
                        mode,
                        init: items.some(boxed)?,
                        condition: items.some(boxed)?,
                        rest: items.some(expr)?,
                        body: items.some(boxed)?,
                    })
                } else if let Some(mode) = JumpMode::from_name(kind) {
                    Node::Jump(loc, mode, items.some(expr)?)
                } else {
                    Node::Expr(self.expr(item)?)
                }
            }
        })
    }
}

/// Reads the location that each node starts with.
fn open<'l, 'a>(list: &'l List<'a>) -> Result<(Loc, Cursor<'l, 'a>)> {
    let mut items = list.cursor();
    let text = items.atom()?;
    let numbers: Vec<u32> = text
        .strip_prefix('@')
        .ok_or_else(|| Error::new(format_args!("expected a location, found {text:?}")))?
        .split(':')
        .map(number)
        .collect::<Result<_>>()?;
    let &[source, first_line, first_column, last_line, last_column] = numbers.as_slice() else {
        return Err(Error::new(format_args!("bad location {text:?}")));
    };
    let loc = Loc {
        source,
        first_line,
        first_column,
        last_line,
        last_column,
    };
    Ok((loc, items))
}

fn name(item: &Item<'_>) -> Result<&'static str> {
    item.string().map(intern)
}

fn slot<T>(slots: &mut [T], index: usize) -> Result<&mut T> {
    slots
        .get_mut(index)
        .ok_or_else(|| Error::new(format_args!("index {index} is too high")))
}

/// A field that is written as `name=number`.
trait Plain: Sized {
    fn read(list: &List<'_>, key: &str) -> Result<Self>;
}

impl Plain for bool {
    fn read(list: &List<'_>, key: &str) -> Result<Self> {
        list.flag(key)
    }
}

impl Plain for u32 {
    fn read(list: &List<'_>, key: &str) -> Result<Self> {
        list.attr(key, 0)
    }
}
