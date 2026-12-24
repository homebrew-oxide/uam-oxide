// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_types::text::{Cursor, Error, Item, List as TextList, Result, Writer, hex, number, parse};
use uam_types::{
    BaseType, DepthLayout, InterpMode, MatrixLayout, Precision, Stage, Type, TypeReader, TypeWriter,
};

use crate::*;

/// A value of [`VarData`] or [`Shader`] that is written as a number.
trait Plain: Copy {
    fn number(self) -> i64;
    fn from_number(number: i64) -> Option<Self>;
}

macro_rules! plain_integers {
    ($($ty:ident),*) => {
        $(impl Plain for $ty {
            fn number(self) -> i64 {
                self.into()
            }

            fn from_number(number: i64) -> Option<Self> {
                number.try_into().ok()
            }
        })*
    };
}

macro_rules! plain_enums {
    ($($ty:ident),*) => {
        $(impl Plain for $ty {
            fn number(self) -> i64 {
                self as i64
            }

            fn from_number(number: i64) -> Option<Self> {
                Self::from_number(number.try_into().ok()?)
            }
        })*
    };
}

plain_integers!(u8, i16, u16, i32, u32);
plain_enums!(Declared, InterpMode, MatrixLayout, Precision, DepthLayout);

impl Plain for bool {
    fn number(self) -> i64 {
        self.into()
    }

    fn from_number(number: i64) -> Option<Self> {
        Some(number != 0)
    }
}

fn read_plain<T: Plain>(list: &TextList<'_>, key: &str, default: i64) -> Result<T> {
    let number = list.attr(key, default)?;
    T::from_number(number).ok_or_else(|| Error::new(format_args!("bad value {key}={number}")))
}

/// Calls a macro with the fields of [`VarData`] and their defaults, in the order of the text.
macro_rules! var_fields {
    ($do:ident) => {
        $do! {
            read_only 0, centroid 0, sample 0, patch 0, explicit_invariant 0, invariant 0,
            precise 0, used 0, assigned 0, always_active_io 0, how_declared 0, interpolation 0,
            origin_upper_left 0, pixel_center_integer 0, explicit_location 0, explicit_index 0,
            explicit_binding 0, explicit_component 0, has_initializer 0,
            is_unmatched_generic_inout 0, is_xfb_only 0, explicit_xfb_buffer 0,
            explicit_xfb_offset 0, explicit_xfb_stride 0, location_frac 0, matrix_layout 0,
            from_named_ifc_block 0, must_be_shader_input 0, index 0, precision 0, depth_layout 0,
            memory_read_only 0, memory_write_only 0, memory_coherent 0, memory_volatile 0,
            memory_restrict 0, from_ssbo_unsized_array 0, implicit_sized_array 0,
            fb_fetch_output 0, bindless 0, bound 0, warn_extension_index 0, image_format 0,
            binding 0, location -1, param_index 0, stream 0, offset 0, max_array_access -1,
            xfb_buffer 0, xfb_stride 0
        }
    };
}

/// The same for [`Shader`], with the names of the text.
macro_rules! shader_fields {
    ($do:ident) => {
        $do! {
            blend_support "BlendSupport",
            early_fragment_tests "EarlyFragmentTests",
            arb_fragment_coord_conventions_enable "ARB_fragment_coord_conventions_enable",
            redeclares_gl_fragcoord "redeclares_gl_fragcoord",
            uses_gl_fragcoord "uses_gl_fragcoord",
            post_depth_coverage "PostDepthCoverage",
            pixel_interlock_ordered "PixelInterlockOrdered",
            pixel_interlock_unordered "PixelInterlockUnordered",
            sample_interlock_ordered "SampleInterlockOrdered",
            sample_interlock_unordered "SampleInterlockUnordered",
            inner_coverage "InnerCoverage",
            origin_upper_left "origin_upper_left",
            pixel_center_integer "pixel_center_integer",
            bindless_sampler "bindless_sampler",
            bindless_image "bindless_image",
            bound_sampler "bound_sampler",
            bound_image "bound_image",
            redeclares_gl_layer "redeclares_gl_layer",
            layer_viewport_relative "layer_viewport_relative"
        }
    };
}

/// Writes the global instructions of an [`Ir`] with everything that they refer to, and the
/// information about the shader if there is any.
pub fn write(ir: &Ir, shader: Option<&Shader>) -> String {
    let mut body = IrWriter {
        ir,
        w: Writer::new(1),
        types: TypeWriter::default(),
        vars: HashMap::new(),
        var_table: Vec::new(),
        sigs: HashMap::new(),
        sig_order: Vec::new(),
        defined: Vec::new(),
    };
    body.w.open("body");
    body.list(ir.body);
    body.w.close();
    let instructions = std::mem::replace(&mut body.w, Writer::new(2)).out;
    body.w.open("extern");
    let mut next = 0;
    while let Some(&sig) = body.sig_order.get(next) {
        next += 1;
        if !body.defined.contains(&sig) {
            body.w.line().open("function").string(ir.function_name(sig));
            body.signature(sig);
            body.w.close();
        }
    }
    body.w.close();
    let mut out = "(ir".to_owned();
    if let Some(shader) = shader {
        out += "\n ";
        out += &write_shader(shader);
    }
    out += "\n ";
    out += &body.types.table();
    out += "\n (vars";
    for var in &body.var_table {
        out += "\n  ";
        out += var;
    }
    format!("{out})\n {}\n {instructions})\n", body.w.out)
}

fn write_shader(shader: &Shader) -> String {
    let mut w = Writer::default();
    w.open("shader")
        .attr("stage", shader.stage as u32)
        .attr("version", shader.version)
        .attr("es", shader.is_es);
    macro_rules! write {
        ($($field:ident $name:literal),*) => {
            $(w.attr($name, shader.$field);)*
        };
    }
    shader_fields!(write);
    for (i, stride) in shader
        .transform_feedback_buffer_stride
        .into_iter()
        .enumerate()
    {
        w.attr(&format!("xfb_stride{i}"), stride);
    }
    match &shader.info {
        StageInfo::None => {}
        StageInfo::TessCtrl { vertices_out } => {
            w.atom(format_args!("vertices_out={vertices_out}"));
        }
        StageInfo::TessEval {
            primitive_mode,
            spacing,
            vertex_order,
            point_mode,
        } => {
            w.atom(format_args!(
                "primitive_mode={primitive_mode} spacing={spacing} vertex_order={vertex_order} \
                 point_mode={point_mode}"
            ));
        }
        StageInfo::Geometry {
            vertices_out,
            invocations,
            input_type,
            output_type,
        } => {
            w.atom(format_args!(
                "vertices_out={vertices_out} invocations={invocations} input_type={input_type} \
                 output_type={output_type}"
            ));
        }
        StageInfo::Compute {
            local_size: [x, y, z],
            local_size_variable,
        } => {
            w.atom(format_args!(
                "local_size={x},{y},{z} local_size_variable={}",
                u32::from(*local_size_variable)
            ));
        }
    }
    w.string(&shader.info_log).close();
    w.out
}

struct IrWriter<'a> {
    ir: &'a Ir,
    w: Writer,
    types: TypeWriter,
    vars: HashMap<VarId, usize>,
    var_table: Vec<String>,
    sigs: HashMap<SigId, usize>,
    sig_order: Vec<SigId>,
    defined: Vec<SigId>,
}

impl IrWriter<'_> {
    fn ty(&mut self, ty: Type) {
        let name = self.types.name(ty);
        self.w.atom(name);
    }

    fn var(&mut self, id: VarId) -> usize {
        if let Some(&number) = self.vars.get(&id) {
            return number;
        }
        let number = self.var_table.len();
        self.vars.insert(id, number);
        self.var_table.push(String::new());
        let ir = self.ir;
        let var = &ir[id];
        let outer = std::mem::take(&mut self.w);
        self.w.open("v").atom(format_args!("${number}"));
        self.ty(var.ty);
        match var.given_name {
            Some(name) => self.w.string(name),
            None => self.w.atom("tmp"),
        };
        self.w.atom(var.data.mode.name());
        macro_rules! write {
            ($($field:ident $default:literal),*) => {
                $(self.w.attr_unless(stringify!($field), var.data.$field.number(), $default);)*
            };
        }
        var_fields!(write);
        if let Some(ty) = var.interface_type() {
            self.w.open("ifc");
            self.ty(ty);
            self.w.close();
        }
        if var.is_interface_instance() {
            if let Some(highest) = &var.max_ifc_array_access {
                self.w.open("ifc_access");
                for index in highest {
                    self.w.atom(index);
                }
                self.w.close();
            }
        } else if !var.state_slots.is_empty() {
            self.w.open("slots");
            for slot in &var.state_slots {
                self.w.open("s");
                for token in slot.tokens {
                    self.w.atom(token);
                }
                self.w.atom(slot.swizzle).close();
            }
            self.w.close();
        }
        for (name, constant) in [
            ("value", &var.constant_value),
            ("init", &var.constant_initializer),
        ] {
            if let Some(constant) = constant {
                self.w.open(name);
                self.constant(constant);
                self.w.close();
            }
        }
        self.w.close();
        self.var_table[number] = std::mem::replace(&mut self.w, outer).out;
        number
    }

    fn var_atom(&mut self, id: VarId) {
        let number = self.var(id);
        self.w.atom(format_args!("${number}"));
    }

    fn sig(&mut self, id: SigId) -> usize {
        let next = self.sig_order.len();
        *self.sigs.entry(id).or_insert_with(|| {
            self.sig_order.push(id);
            next
        })
    }

    fn constant(&mut self, c: &Constant) {
        self.w.open("c");
        self.ty(c.ty);
        if c.ty.is_array() || c.ty.is_record() {
            for element in &c.elements {
                self.constant(element);
            }
        } else {
            for i in 0..c.ty.components() as usize {
                match c.ty.base {
                    BaseType::Int => self.w.atom(c.i32(i)),
                    BaseType::Float => self.w.atom(format_args!("{:#010x}", c.u32(i))),
                    BaseType::Double => self.w.atom(format_args!("{:#018x}", c.u64(i))),
                    BaseType::Int64 => self.w.atom(c.i64(i)),
                    _ => self.w.atom(c.u64(i)),
                };
            }
        }
        self.w.close();
    }

    fn option(&mut self, value: Option<&Rvalue>) {
        match value {
            Some(value) => self.value(value),
            None => {
                self.w.atom("nil");
            }
        }
    }

    fn value(&mut self, value: &Rvalue) {
        match value {
            Rvalue::Error => {
                self.w.open("unknown").atom(20);
            }
            Rvalue::Constant(c) => return self.constant(c),
            Rvalue::Var(d) => {
                let number = self.var(d.var);
                if d.ty == self.ir[d.var].ty {
                    self.w.atom(format_args!("${number}"));
                    return;
                }
                self.w.open("ref");
                self.ty(d.ty);
                self.w.atom(format_args!("${number}"));
            }
            Rvalue::Index(i) => {
                self.w.open("idx");
                self.ty(i.ty);
                self.value(&i.array);
                self.value(&i.index);
            }
            Rvalue::Field(f) => {
                self.w.open("fld");
                self.ty(f.ty);
                self.value(&f.record);
                self.w.atom(f.field);
            }
            Rvalue::Expr(e) => {
                self.w.open("e").atom(e.op.name());
                self.ty(e.ty);
                for operand in &e.operands {
                    self.value(operand);
                }
            }
            Rvalue::Swizzle(s) => {
                let mask: String = s.mask.used().iter().map(|&c| component(c)).collect();
                self.w.open("swiz").atom(mask);
                self.ty(s.ty);
                self.value(&s.value);
            }
            Rvalue::Texture(t) => {
                self.w.open("tex").atom(t.op.name());
                self.ty(t.ty);
                self.value(&t.sampler);
                self.option(t.coordinate.as_ref());
                self.option(t.projector.as_ref());
                self.option(t.shadow_comparator.as_ref());
                self.option(t.offset.as_ref());
                match &t.lod_info {
                    LodInfo::None if t.op.has_lod() => self.option(None),
                    LodInfo::None => {}
                    LodInfo::Lod(lod) => self.value(lod),
                    LodInfo::Grad(x, y) => {
                        self.value(x);
                        self.value(y);
                    }
                }
            }
        }
        self.w.close();
    }

    fn list(&mut self, list: List) {
        self.w.depth += 1;
        for node in self.ir.nodes(list) {
            self.w.line();
            self.inst(&self.ir[node]);
        }
        self.w.depth -= 1;
    }

    fn signature(&mut self, id: SigId) {
        let ir = self.ir;
        let sig = &ir[id];
        self.defined.push(id);
        let number = self.sig(id);
        self.w.open("sig").atom(format_args!("@{number}"));
        self.ty(sig.return_type);
        self.w
            .attr("defined", sig.is_defined)
            .attr("intrinsic", sig.intrinsic as u32)
            .attr("builtin", sig.is_builtin);
        if let Some(origin) = sig.origin {
            let number = self.sig(origin);
            self.w.atom(format_args!("origin=@{number}"));
        }
        self.w.open("params");
        for &parameter in &sig.parameters {
            self.var_atom(parameter);
        }
        self.w.close().open("body");
        self.list(sig.body);
        self.w.close().close();
    }

    fn inst(&mut self, inst: &Inst) {
        match inst {
            Inst::Variable(var) => {
                self.w.open("var");
                self.var_atom(*var);
            }
            Inst::Assign(a) => {
                let mask: String = (0..4)
                    .filter(|c| a.write_mask & 1 << c != 0)
                    .map(component)
                    .collect();
                self.w
                    .open("=")
                    .atom(if mask.is_empty() { "-" } else { &mask });
                self.value(&a.lhs);
                self.value(&a.rhs);
                if let Some(condition) = &a.condition {
                    self.w.open("when");
                    self.value(condition);
                    self.w.close();
                }
            }
            Inst::Call(c) => {
                let number = self.sig(c.callee);
                self.w.open("call").atom(format_args!("@{number}"));
                self.option(c.return_deref.as_ref());
                self.w.open("args");
                for arg in &c.args {
                    self.value(arg);
                }
                self.w.close();
                if let Some((var, index)) = &c.sub_var {
                    self.w.open("sub");
                    self.var_atom(*var);
                    self.option(index.as_ref());
                    self.w.close();
                }
            }
            Inst::Function(id) => {
                let ir = self.ir;
                let function = &ir[*id];
                self.w
                    .open("function")
                    .string(function.name)
                    .attr("is_subroutine", function.is_subroutine)
                    .attr_unless("subroutine_index", function.subroutine_index, -1);
                if !function.subroutine_types.is_empty() {
                    self.w.open("subroutine_types");
                    for &ty in &function.subroutine_types {
                        self.ty(ty);
                    }
                    self.w.close();
                }
                self.w.depth += 1;
                for &sig in &function.signatures {
                    self.w.line();
                    self.signature(sig);
                }
                self.w.depth -= 1;
            }
            Inst::If(condition, then, otherwise) => {
                self.w.open("if");
                self.value(condition);
                for (name, list) in [("then", then), ("else", otherwise)] {
                    self.w.open(name);
                    self.list(*list);
                    self.w.close();
                }
            }
            Inst::Loop(body) => {
                self.w.open("loop");
                self.list(*body);
            }
            Inst::Break => {
                self.w.open("break");
            }
            Inst::Continue => {
                self.w.open("continue");
            }
            Inst::Return(value) => {
                self.w.open("return");
                self.option(value.as_ref());
            }
            Inst::Discard(condition) => {
                self.w.open("discard");
                self.option(condition.as_ref());
            }
            Inst::EmitVertex(stream) => {
                self.w.open("emit_vertex");
                self.value(stream);
            }
            Inst::EndPrimitive(stream) => {
                self.w.open("end_primitive");
                self.value(stream);
            }
            Inst::Barrier => {
                self.w.open("barrier");
            }
        }
        self.w.close();
    }
}

fn component(index: u8) -> char {
    ['x', 'y', 'z', 'w'][usize::from(index)]
}

impl TextureOp {
    /// Whether [`LodInfo::Lod`] belongs to it.
    fn has_lod(self) -> bool {
        matches!(
            self,
            Self::Txb | Self::Txl | Self::Txf | Self::TxfMs | Self::Txs | Self::Tg4
        )
    }
}

/// Reads what [`write`] wrote. A text without information about the shader belongs to a shader
/// of the given stage.
pub fn read(text: &str, stage: Stage) -> Result<Shader> {
    let root = parse(text)?;
    let mut reader = IrReader {
        ir: Ir::default(),
        types: TypeReader::new(root.expect("types")?)?,
        vars: HashMap::new(),
        sigs: HashMap::new(),
        // Signatures belong to it until their function is read.
        nowhere: FuncId(0),
    };
    reader.nowhere = reader.ir.add_function(Function::new(""));
    for var in root.expect("vars")?.lists() {
        reader.var(var)?;
    }
    for function in root.expect("extern")?.lists() {
        let id = reader
            .ir
            .add_function(Function::new(function.cursor().string()?));
        for sig in function.lists() {
            reader.signature(id, sig)?;
        }
    }
    reader.list(reader.ir.body, root.expect("body")?.cursor())?;
    let nowhere = reader.nowhere;
    reader.ir[nowhere].signatures.clear();
    match root.find("shader") {
        Some(list) => read_shader(list, reader.ir),
        None => Ok(Shader::new(stage, reader.ir)),
    }
}

fn read_shader(list: &TextList<'_>, ir: Ir) -> Result<Shader> {
    let stage = Stage::from_number(list.attr("stage", 0)?)
        .ok_or_else(|| Error::new("unknown kind of shader"))?;
    let mut shader = Shader::new(stage, ir);
    shader.version = list.attr("version", 0)?;
    shader.is_es = list.flag("es")?;
    macro_rules! read {
        ($($field:ident $name:literal),*) => {
            $(shader.$field = read_plain(list, $name, 0)?;)*
        };
    }
    shader_fields!(read);
    for (i, stride) in shader
        .transform_feedback_buffer_stride
        .iter_mut()
        .enumerate()
    {
        *stride = list.attr(&format!("xfb_stride{i}"), 0)?;
    }
    shader.info = match stage {
        Stage::Vertex | Stage::Fragment => StageInfo::None,
        Stage::TessCtrl => StageInfo::TessCtrl {
            vertices_out: list.attr("vertices_out", 0)?,
        },
        Stage::TessEval => StageInfo::TessEval {
            primitive_mode: list.attr("primitive_mode", 0)?,
            spacing: list.attr("spacing", 0)?,
            vertex_order: list.attr("vertex_order", 0)?,
            point_mode: list.attr("point_mode", 0)?,
        },
        Stage::Geometry => StageInfo::Geometry {
            vertices_out: list.attr("vertices_out", 0)?,
            invocations: list.attr("invocations", 0)?,
            input_type: list.attr("input_type", 0)?,
            output_type: list.attr("output_type", 0)?,
        },
        Stage::Compute => {
            let mut local_size = [0; 3];
            let text = list.text("local_size").unwrap_or("0,0,0");
            for (size, text) in local_size.iter_mut().zip(text.split(',')) {
                *size = number(text)?;
            }
            StageInfo::Compute {
                local_size,
                local_size_variable: list.flag("local_size_variable")?,
            }
        }
    };
    shader.info_log = list.cursor().string()?.to_owned();
    Ok(shader)
}

struct IrReader {
    ir: Ir,
    types: TypeReader,
    vars: HashMap<String, VarId>,
    sigs: HashMap<String, SigId>,
    nowhere: FuncId,
}

impl IrReader {
    fn ty(&self, items: &mut Cursor<'_, '_>) -> Result<Type> {
        self.types.get(items.atom()?)
    }

    fn var(&mut self, list: &TextList<'_>) -> Result<()> {
        let mut items = list.cursor();
        let id = items.atom()?.to_owned();
        let ty = self.ty(&mut items)?;
        let name = items.item()?;
        let mode = items.atom()?;
        let mode = VarMode::from_name(mode)
            .ok_or_else(|| Error::new(format_args!("unknown kind of variable {mode}")))?;
        let mut var = Variable::new(ty, "", mode);
        var.given_name = match name {
            Item::String(name) => Some(uam_types::types::intern(name)),
            _ => None,
        };
        macro_rules! read {
            ($($field:ident $default:literal),*) => {
                $(var.data.$field = read_plain(list, stringify!($field), $default)?;)*
            };
        }
        var_fields!(read);
        let interface = list.find("ifc").map(|l| self.ty(&mut l.cursor()));
        var.change_interface_type(interface.transpose()?);
        var.max_ifc_array_access = list
            .find("ifc_access")
            .map(|l| l.atoms().map(number).collect())
            .transpose()?;
        if let Some(slots) = list.find("slots") {
            for slot in slots.lists() {
                let mut items = slot.cursor();
                let mut token = || items.number();
                var.state_slots.push(StateSlot {
                    tokens: [token()?, token()?, token()?, token()?, token()?],
                    swizzle: items.number()?,
                });
            }
        }
        let constant = |name| {
            let list = list.find(name).map(|l| self.constant(l.cursor().list()?));
            list.transpose()
        };
        var.constant_value = constant("value")?;
        var.constant_initializer = constant("init")?;
        let var = self.ir.add_var(var);
        self.vars.insert(id, var);
        Ok(())
    }

    fn var_id(&self, atom: &str) -> Result<VarId> {
        self.vars
            .get(atom)
            .copied()
            .ok_or_else(|| Error::new(format_args!("unknown variable {atom}")))
    }

    fn sig_id(&mut self, atom: &str) -> SigId {
        if let Some(&id) = self.sigs.get(atom) {
            return id;
        }
        let id = self.ir.add_signature(self.nowhere, Type::VOID);
        self.sigs.insert(atom.to_owned(), id);
        id
    }

    fn constant(&self, list: &TextList<'_>) -> Result<Constant> {
        let mut items = list.cursor();
        let ty = self.ty(&mut items)?;
        if ty.is_array() || ty.is_record() {
            let elements = items.map(|item| self.constant(item.list()?));
            return Ok(Constant::aggregate(ty, elements.collect::<Result<_>>()?));
        }
        let mut constant = Constant::zero(ty);
        for (value, item) in constant.values.iter_mut().zip(items) {
            let atom = item.atom()?;
            *value = match ty.base {
                BaseType::Float | BaseType::Double => hex(atom)?,
                BaseType::Int => (number::<i32>(atom)? as u32).into(),
                BaseType::Int64 => number::<i64>(atom)? as u64,
                _ => number(atom)?,
            };
        }
        Ok(constant)
    }

    fn values(&self, items: Cursor<'_, '_>) -> Result<Vec<Rvalue>> {
        items.map(|item| self.value(item)).collect()
    }

    fn value(&self, item: &Item<'_>) -> Result<Rvalue> {
        let list = match item {
            Item::Atom(atom) => return Ok(self.ir.deref(self.var_id(atom)?).into()),
            _ => item.list()?,
        };
        let mut items = list.cursor();
        let boxed = |item| self.value(item).map(Box::new);
        Ok(match list.kind {
            "unknown" => Rvalue::Error,
            "c" => Rvalue::Constant(Box::new(self.constant(list)?)),
            "ref" => Rvalue::Var(Deref {
                ty: self.ty(&mut items)?,
                var: self.var_id(items.atom()?)?,
            }),
            "idx" => Rvalue::Index(Index {
                ty: self.ty(&mut items)?,
                array: boxed(items.item()?)?,
                index: boxed(items.item()?)?,
            }),
            "fld" => Rvalue::Field(Field {
                ty: self.ty(&mut items)?,
                record: boxed(items.item()?)?,
                field: items.number()?,
            }),
            "e" => {
                let name = items.atom()?;
                let op = Op::from_name(name)
                    .ok_or_else(|| Error::new(format_args!("unknown operation {name}")))?;
                let ty = self.ty(&mut items)?;
                let operands = self.values(items)?;
                let count = match op {
                    Op::Vector => usize::from(ty.vector_elements),
                    _ => op.operands(),
                };
                if operands.len() != count {
                    return Err(Error::new(format_args!("wrong operands of {name}")));
                }
                Rvalue::expr(op, ty, operands)
            }
            "swiz" => {
                let mask = read_mask(items.atom()?)?;
                Rvalue::Swizzle(Swizzle {
                    ty: self.ty(&mut items)?,
                    mask,
                    value: boxed(items.item()?)?,
                })
            }
            "tex" => {
                let name = items.atom()?;
                let op = TextureOp::from_name(name)
                    .ok_or_else(|| Error::new(format_args!("unknown texture operation {name}")))?;
                let value = |item| self.value(item);
                Rvalue::Texture(Box::new(Texture {
                    op,
                    ty: self.ty(&mut items)?,
                    sampler: value(items.item()?)?,
                    coordinate: items.some(value)?,
                    projector: items.some(value)?,
                    shadow_comparator: items.some(value)?,
                    offset: items.some(value)?,
                    lod_info: if op == TextureOp::Txd {
                        LodInfo::Grad(value(items.item()?)?, value(items.item()?)?)
                    } else if op.has_lod() {
                        items.some(value)?.map_or(LodInfo::None, LodInfo::Lod)
                    } else {
                        LodInfo::None
                    },
                }))
            }
            other => return Err(Error::new(format_args!("unknown value {other}"))),
        })
    }

    fn list(&mut self, to: List, items: Cursor<'_, '_>) -> Result<()> {
        for item in items {
            let inst = self.inst(item.list()?)?;
            self.ir.emit(to, inst);
        }
        Ok(())
    }

    fn new_list(&mut self, list: &TextList<'_>) -> Result<List> {
        let id = self.ir.new_list();
        self.list(id, list.cursor())?;
        Ok(id)
    }

    fn signature(&mut self, function: FuncId, list: &TextList<'_>) -> Result<()> {
        let mut items = list.cursor();
        let id = self.sig_id(items.atom()?);
        self.ir[function].signatures.push(id);
        let return_type = self.ty(&mut items)?;
        let origin = list.text("origin").map(|atom| self.sig_id(atom));
        let parameters = items.list()?.atoms().map(|a| self.var_id(a));
        let parameters = parameters.collect::<Result<_>>()?;
        let body = self.new_list(items.list()?)?;
        let intrinsic = list.attr("intrinsic", 0)?;
        self.ir[id] = Signature {
            function,
            return_type,
            parameters,
            is_defined: list.flag("defined")?,
            is_builtin: list.flag("builtin")?,
            intrinsic: Intrinsic::from_number(intrinsic)
                .ok_or_else(|| Error::new(format_args!("unknown intrinsic {intrinsic}")))?,
            body,
            origin,
        };
        Ok(())
    }

    fn inst(&mut self, list: &TextList<'_>) -> Result<Inst> {
        let mut items = list.cursor();
        Ok(match list.kind {
            "var" => Inst::Variable(self.var_id(items.atom()?)?),
            "=" => {
                let mask = items.atom()?;
                let mask = if mask == "-" { "" } else { mask };
                let mask = read_mask(mask)?.used().iter().fold(0, |m, c| m | 1 << c);
                Inst::Assign(Assign {
                    write_mask: mask,
                    lhs: self.value(items.item()?)?,
                    rhs: self.value(items.item()?)?,
                    condition: list
                        .find("when")
                        .map(|l| self.value(l.cursor().item()?))
                        .transpose()?,
                })
            }
            "call" => Inst::Call(Call {
                callee: self.sig_id(items.atom()?),
                return_deref: items.some(|item| self.value(item))?,
                args: self.values(items.list()?.cursor())?,
                sub_var: match list.find("sub") {
                    Some(sub) => {
                        let mut items = sub.cursor();
                        let var = self.var_id(items.atom()?)?;
                        Some((var, items.some(|item| self.value(item))?))
                    }
                    None => None,
                },
            }),
            "function" => {
                let mut function = Function::new(items.string()?);
                function.is_subroutine = list.flag("is_subroutine")?;
                function.subroutine_index = list.attr("subroutine_index", -1)?;
                if let Some(types) = list.find("subroutine_types") {
                    let types = types.atoms().map(|name| self.types.get(name));
                    function.subroutine_types = types.collect::<Result<_>>()?;
                }
                let id = self.ir.add_function(function);
                for sig in list.lists().filter(|l| l.kind == "sig") {
                    self.signature(id, sig)?;
                }
                Inst::Function(id)
            }
            "if" => {
                let condition = self.value(items.item()?)?;
                let then = self.new_list(items.list()?)?;
                Inst::If(condition, then, self.new_list(items.list()?)?)
            }
            "loop" => Inst::Loop(self.new_list(list)?),
            "break" => Inst::Break,
            "continue" => Inst::Continue,
            "return" => Inst::Return(items.some(|item| self.value(item))?),
            "discard" => Inst::Discard(items.some(|item| self.value(item))?),
            "emit_vertex" => Inst::EmitVertex(self.value(items.item()?)?),
            "end_primitive" => Inst::EndPrimitive(self.value(items.item()?)?),
            "barrier" => Inst::Barrier,
            other => return Err(Error::new(format_args!("unknown instruction {other}"))),
        })
    }
}

fn read_mask(text: &str) -> Result<Mask> {
    let mut components = [0; 4];
    if text.len() > 4 {
        return Err(Error::new(format_args!("bad mask {text}")));
    }
    for (component, c) in components.iter_mut().zip(text.chars()) {
        let index = "xyzw".find(c);
        *component = index.ok_or_else(|| Error::new(format_args!("bad mask {text}")))? as u8;
    }
    Ok(Mask {
        components,
        count: text.len() as u8,
    })
}
