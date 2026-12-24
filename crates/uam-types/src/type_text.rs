// SPDX-License-Identifier: MIT

//! The table of types in front of a text.

use std::collections::HashMap;

use crate::enums::{InterpMode, MatrixLayout, Packing, Precision};
use crate::text::{Error, List, Result, Writer, number};
use crate::types::{BaseType, FunctionParam, StructField, Type, builtins, intern};

/// Gives each type a name: its own for built-in types, `#N` in the order of use for the others.
pub struct TypeWriter {
    names: HashMap<Type, String>,
    made: usize,
    table: String,
}

impl Default for TypeWriter {
    fn default() -> Self {
        let names = builtins().map(|(name, ty)| (ty, name.to_owned())).collect();
        Self {
            names,
            made: 0,
            table: String::new(),
        }
    }
}

impl TypeWriter {
    pub fn name(&mut self, ty: Type) -> String {
        if let Some(name) = self.names.get(&ty) {
            return name.clone();
        }
        let mut w = Writer::default();
        match ty.base {
            BaseType::Array => {
                let element = ty.element().map_or_else(|| "nil".into(), |e| self.name(e));
                w.open("array")
                    .atom(element)
                    .atom(ty.length)
                    .attr("stride", ty.explicit_stride)
                    .close();
            }
            BaseType::Struct | BaseType::Interface => {
                let types: Vec<_> = ty.members().iter().map(|f| self.name(f.ty)).collect();
                if ty.is_record() {
                    w.open("struct").string(ty.name());
                } else {
                    w.open("interface").string(ty.name());
                    w.attr("packing", ty.packing as u32)
                        .attr("row_major", ty.row_major);
                }
                for (f, name) in ty.members().iter().zip(types) {
                    w.open("f").atom(name).string(f.name);
                    w.attr_unless("location", f.location, -1)
                        .attr_unless("offset", f.offset, -1);
                    w.attr_unless("xfb_buffer", f.xfb_buffer, -1).attr_unless(
                        "xfb_stride",
                        f.xfb_stride,
                        -1,
                    );
                    w.attr("interpolation", f.interpolation as u32);
                    w.attr("centroid", f.centroid).attr("sample", f.sample);
                    w.attr("matrix_layout", f.matrix_layout as u32);
                    w.attr("patch", f.patch)
                        .attr("precision", f.precision as u32);
                    w.attr("memory_read_only", f.memory_read_only);
                    w.attr("memory_write_only", f.memory_write_only);
                    w.attr("memory_coherent", f.memory_coherent);
                    w.attr("memory_volatile", f.memory_volatile);
                    w.attr("memory_restrict", f.memory_restrict);
                    w.attr("image_format", f.image_format);
                    w.attr("explicit_xfb_buffer", f.explicit_xfb_buffer);
                    w.attr("implicit_sized_array", f.implicit_sized_array)
                        .close();
                }
                w.close();
            }
            BaseType::Function => {
                let types: Vec<_> = ty.params().iter().map(|p| self.name(p.ty)).collect();
                w.open("function");
                for (p, name) in ty.params().iter().zip(types) {
                    w.open("p")
                        .atom(name)
                        .attr("in", p.is_in)
                        .attr("out", p.is_out)
                        .close();
                }
                w.close();
            }
            _ => {
                w.open("subroutine").string(ty.name()).close();
            }
        }
        let name = format!("#{}", self.made);
        self.made += 1;
        self.table += &format!("\n  (type {name} {})", w.out);
        self.names.insert(ty, name.clone());
        name
    }

    /// The table of all types that got a number.
    pub fn table(&self) -> String {
        format!("(types{})", self.table)
    }
}

/// Finds types by the names that a [`TypeWriter`] gave them.
pub struct TypeReader(HashMap<String, Type>);

impl TypeReader {
    pub fn new(table: &List<'_>) -> Result<Self> {
        let mut types = Self(builtins().map(|(name, ty)| (name.to_owned(), ty)).collect());
        for entry in table.lists() {
            let ty = types.read(entry.get(1)?.list()?)?;
            types.0.insert(entry.get(0)?.atom()?.to_owned(), ty);
        }
        Ok(types)
    }

    pub fn get(&self, name: &str) -> Result<Type> {
        self.0
            .get(name)
            .copied()
            .ok_or_else(|| Error::new(format_args!("unknown type {name}")))
    }

    fn read(&self, list: &List<'_>) -> Result<Type> {
        match list.kind {
            "array" => {
                let element = self.get(list.get(0)?.atom()?)?;
                Ok(Type::array_instance(
                    element,
                    number(list.get(1)?.atom()?)?,
                    list.attr("stride", 0)?,
                ))
            }
            "struct" => Ok(Type::record_instance(
                &self.fields(list)?,
                list.get(0)?.string()?,
            )),
            "interface" => {
                let packing = enum_attr(list, "packing", Packing::from_number)?;
                let name = list.get(0)?.string()?;
                Ok(Type::interface_instance(
                    &self.fields(list)?,
                    packing,
                    list.flag("row_major")?,
                    name,
                ))
            }
            "function" => {
                let mut params = list
                    .lists()
                    .map(|p| {
                        Ok(FunctionParam {
                            ty: self.get(p.get(0)?.atom()?)?,
                            is_in: p.flag("in")?,
                            is_out: p.flag("out")?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                if params.is_empty() {
                    return Err(Error::new("function type without a result"));
                }
                let result = params.remove(0);
                Ok(Type::function_instance(result.ty, &params))
            }
            "subroutine" => Ok(Type::subroutine_instance(list.get(0)?.string()?)),
            other => Err(Error::new(format_args!("unknown kind of type {other}"))),
        }
    }

    fn fields(&self, list: &List<'_>) -> Result<Vec<StructField>> {
        let field = |f: &List<'_>| {
            Ok(StructField {
                ty: self.get(f.get(0)?.atom()?)?,
                name: intern(f.get(1)?.string()?),
                location: f.attr("location", -1)?,
                offset: f.attr("offset", -1)?,
                xfb_buffer: f.attr("xfb_buffer", -1)?,
                xfb_stride: f.attr("xfb_stride", -1)?,
                interpolation: enum_attr(f, "interpolation", InterpMode::from_number)?,
                centroid: f.flag("centroid")?,
                sample: f.flag("sample")?,
                matrix_layout: enum_attr(f, "matrix_layout", MatrixLayout::from_number)?,
                patch: f.flag("patch")?,
                precision: enum_attr(f, "precision", Precision::from_number)?,
                memory_read_only: f.flag("memory_read_only")?,
                memory_write_only: f.flag("memory_write_only")?,
                memory_coherent: f.flag("memory_coherent")?,
                memory_volatile: f.flag("memory_volatile")?,
                memory_restrict: f.flag("memory_restrict")?,
                image_format: f.attr("image_format", 0)?,
                explicit_xfb_buffer: f.flag("explicit_xfb_buffer")?,
                implicit_sized_array: f.flag("implicit_sized_array")?,
            })
        };
        list.lists().map(field).collect()
    }
}

/// Reads `key=N` as a value of an enum that counts from 0.
pub fn enum_attr<T>(list: &List<'_>, key: &str, from_number: fn(u32) -> Option<T>) -> Result<T> {
    let number = list.attr(key, 0)?;
    from_number(number).ok_or_else(|| Error::new(format_args!("bad value {key}={number}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::parse;

    #[test]
    fn table_round_trip() {
        let mut fields = vec![
            StructField::new(Type::VEC3, "a"),
            StructField::new(Type::array(Type::MAT2, 4), "b"),
        ];
        fields[0].location = 2;
        fields[1].matrix_layout = MatrixLayout::RowMajor;
        let record = Type::record_instance(&fields, "S");
        let block =
            Type::interface_instance(&[StructField::new(record, "s")], Packing::Std430, true, "B");
        let function = Type::function_instance(
            record,
            &[FunctionParam {
                ty: block,
                is_in: true,
                is_out: false,
            }],
        );
        let mut writer = TypeWriter::default();
        let name = writer.name(function);
        assert_eq!(writer.name(Type::DVEC2), "dvec2");
        let table = writer.table();
        let reader = TypeReader::new(&parse(&table).unwrap()).unwrap();
        assert_eq!(reader.get(&name).unwrap(), function);
        assert!(reader.get("#9").is_err());
    }
}
