// SPDX-License-Identifier: MIT
// Copyright © 2013 Intel Corporation

//! Functions that write memory, use images, or work together with other invocations. Most of them
//! call an intrinsic function, which the back end knows.

use uam_ir::build::neg;
use uam_ir::{Call, Inst, Intrinsic, SigId};
use uam_types::{BaseType, SamplerDim, Type};

use super::Maker;
use super::available::*;

/// Operations on images and buffers with their names in GLSL behind `atomic` and `imageAtomic`.
const ATOMICS: [(&str, &str, Intrinsic, Intrinsic, Intrinsic); 8] = {
    use Intrinsic::*;
    [
        (
            "Add",
            "add",
            GenericAtomicAdd,
            AtomicCounterAdd,
            ImageAtomicAdd,
        ),
        (
            "Min",
            "min",
            GenericAtomicMin,
            AtomicCounterMin,
            ImageAtomicMin,
        ),
        (
            "Max",
            "max",
            GenericAtomicMax,
            AtomicCounterMax,
            ImageAtomicMax,
        ),
        (
            "And",
            "and",
            GenericAtomicAnd,
            AtomicCounterAnd,
            ImageAtomicAnd,
        ),
        ("Or", "or", GenericAtomicOr, AtomicCounterOr, ImageAtomicOr),
        (
            "Xor",
            "xor",
            GenericAtomicXor,
            AtomicCounterXor,
            ImageAtomicXor,
        ),
        (
            "Exchange",
            "exchange",
            GenericAtomicExchange,
            AtomicCounterExchange,
            ImageAtomicExchange,
        ),
        (
            "CompSwap",
            "comp_swap",
            GenericAtomicCompSwap,
            AtomicCounterCompSwap,
            ImageAtomicCompSwap,
        ),
    ]
};

const IMAGE_SHAPES: [(SamplerDim, bool); 11] = [
    (SamplerDim::D1, false),
    (SamplerDim::D2, false),
    (SamplerDim::D3, false),
    (SamplerDim::Rect, false),
    (SamplerDim::Cube, false),
    (SamplerDim::Buf, false),
    (SamplerDim::D1, true),
    (SamplerDim::D2, true),
    (SamplerDim::Cube, true),
    (SamplerDim::Ms, false),
    (SamplerDim::Ms, true),
];

/// What a signature does.
#[derive(Clone, Copy)]
enum Body<'a> {
    Intrinsic(Intrinsic),
    /// Calls the intrinsic function with this name.
    Call(&'a str),
}

#[derive(Clone, Copy, PartialEq)]
enum ImageOp {
    Load,
    Store,
    /// With the number of values.
    Atomic(usize),
    Exchange,
    Size,
    Samples,
}

impl Maker<'_> {
    fn with_body(
        &mut self,
        available: Available,
        result: Type,
        parameters: &[(Type, &str)],
        body: Body<'_>,
    ) -> SigId {
        let sig = self.signature(available, result, parameters);
        self.finish(sig, body);
        sig
    }

    fn finish(&mut self, sig: SigId, body: Body<'_>) {
        match body {
            Body::Intrinsic(intrinsic) => self.ir[sig].intrinsic = intrinsic,
            Body::Call(name) => self.call_intrinsic(sig, name),
        }
    }

    /// Adds the signatures of a function about memory, images or invocations. Returns `false` if
    /// there is none with this name.
    pub(super) fn memory(&mut self, name: &str) -> bool {
        let own = match name.strip_prefix("__intrinsic_") {
            Some(name) => self.atomic_intrinsic(name) || self.image(name, true),
            None => {
                self.atomic(name)
                    || self.atomic_counter(name)
                    || self.image(name, false)
                    || self.vertices(name)
            }
        };
        own || self.barrier(name) || self.invocations(name)
    }

    fn atomic_intrinsic(&mut self, name: &str) -> bool {
        let counter = (Type::ATOMIC_UINT, "counter");
        let uint = Type::UINT;
        if let Some(intrinsic) = match name {
            "atomic_read" => Some(Intrinsic::AtomicCounterRead),
            "atomic_increment" => Some(Intrinsic::AtomicCounterIncrement),
            "atomic_predecrement" => Some(Intrinsic::AtomicCounterPredecrement),
            _ => None,
        } {
            let body = Body::Intrinsic(intrinsic);
            self.with_body(shader_atomic_counters, uint, &[counter], body);
            return true;
        }
        let Some((_, _, generic, on_counter, _)) = name
            .strip_prefix("atomic_")
            .and_then(|name| ATOMICS.iter().find(|(_, op, ..)| *op == name))
        else {
            return false;
        };
        let swap = name == "atomic_comp_swap";
        for ty in [Type::UINT, Type::INT] {
            let parameters: &[_] = if swap {
                &[(ty, "atomic"), (ty, "data1"), (ty, "data2")]
            } else {
                &[(ty, "atomic"), (ty, "data")]
            };
            let body = Body::Intrinsic(*generic);
            self.with_body(buffer_atomics_supported, ty, parameters, body);
        }
        let parameters: &[_] = if swap {
            &[counter, (uint, "compare"), (uint, "data")]
        } else {
            &[counter, (uint, "data")]
        };
        self.with_body(
            shader_atomic_counter_ops_or_v460_desktop,
            uint,
            parameters,
            Body::Intrinsic(*on_counter),
        );
        true
    }

    /// Atomic operations on a member of a buffer or on a shared variable.
    fn atomic(&mut self, name: &str) -> bool {
        let Some((_, op, ..)) = name
            .strip_prefix("atomic")
            .and_then(|name| ATOMICS.iter().find(|(op, ..)| *op == name))
        else {
            return false;
        };
        for ty in [Type::UINT, Type::INT] {
            let parameters: &[_] = if *op == "comp_swap" {
                &[
                    (ty, "atomic_var"),
                    (ty, "atomic_data1"),
                    (ty, "atomic_data2"),
                ]
            } else {
                &[(ty, "atomic_var"), (ty, "atomic_data")]
            };
            let body = format!("__intrinsic_atomic_{op}");
            self.with_body(buffer_atomics_supported, ty, parameters, Body::Call(&body));
        }
        true
    }

    fn atomic_counter(&mut self, name: &str) -> bool {
        let Some(name) = name.strip_prefix("atomicCounter") else {
            return false;
        };
        let counter = (Type::ATOMIC_UINT, "atomic_counter");
        let uint = Type::UINT;
        if let Some(op) = match name {
            "" => Some("read"),
            "Increment" => Some("increment"),
            "Decrement" => Some("predecrement"),
            _ => None,
        } {
            let body = format!("__intrinsic_atomic_{op}");
            let body = Body::Call(&body);
            self.with_body(shader_atomic_counters, uint, &[counter], body);
            return true;
        }
        let (name, available): (_, Available) = match name.strip_suffix("ARB") {
            Some(name) => (name, shader_atomic_counter_ops),
            None => (name, v460_desktop),
        };
        if name == "Subtract" {
            let sig = self.signature(available, uint, &[counter, (uint, "data")]);
            let [counter, data] = [0, 1].map(|i| self.ir.deref(self.ir[sig].parameters[i]));
            let callee = self.intrinsic("__intrinsic_atomic_add", &[counter.into(), data.into()]);
            let mut to = self.body(sig);
            let result = to.temp(uint);
            let negative = to.temp_with(neg(data));
            to.emit(Inst::Call(Call {
                callee,
                return_deref: Some(result.into()),
                args: vec![counter.into(), negative.into()],
                sub_var: None,
            }));
            to.emit(Inst::Return(Some(result.into())));
            return true;
        }
        let Some((_, op, ..)) = ATOMICS.iter().find(|(op, ..)| *op == name) else {
            return false;
        };
        let parameters: &[_] = if *op == "comp_swap" {
            &[counter, (uint, "compare"), (uint, "data")]
        } else {
            &[counter, (uint, "data")]
        };
        let body = format!("__intrinsic_atomic_{op}");
        self.with_body(available, uint, parameters, Body::Call(&body));
        true
    }

    #[doc(alias = "add_image_function")]
    fn image(&mut self, name: &str, intrinsic: bool) -> bool {
        let Some(name) = name.strip_prefix(if intrinsic { "image_" } else { "image" }) else {
            return false;
        };
        let simple = [
            ("Load", "load", ImageOp::Load, Intrinsic::ImageLoad),
            ("Store", "store", ImageOp::Store, Intrinsic::ImageStore),
            ("Size", "size", ImageOp::Size, Intrinsic::ImageSize),
            (
                "Samples",
                "samples",
                ImageOp::Samples,
                Intrinsic::ImageSamples,
            ),
        ];
        let atomic = |glsl: &str, name: &str| match glsl {
            "Exchange" => ImageOp::Exchange,
            _ => ImageOp::Atomic(if name == "comp_swap" { 2 } else { 1 }),
        };
        let atomics = ATOMICS.iter().map(|&(glsl, name, .., id)| {
            let op = atomic(glsl, name);
            (format!("Atomic{glsl}"), format!("atomic_{name}"), op, id)
        });
        let Some((_, name, op, id)) = simple
            .into_iter()
            .map(|(glsl, name, op, id)| (glsl.to_owned(), name.to_owned(), op, id))
            .chain(atomics)
            .find(|(glsl, op, ..)| name == if intrinsic { op } else { glsl })
        else {
            return false;
        };
        let callee = format!("__intrinsic_image_{name}");
        let body = if intrinsic {
            Body::Intrinsic(id)
        } else {
            Body::Call(&callee)
        };
        let floats = !matches!(op, ImageOp::Atomic(_));
        for sampled in [BaseType::Float, BaseType::Int, BaseType::Uint] {
            for (dim, array) in IMAGE_SHAPES {
                if (sampled == BaseType::Float && !floats)
                    || (op == ImageOp::Samples && dim != SamplerDim::Ms)
                {
                    continue;
                }
                let image = Type::image_instance(dim, array, sampled);
                self.image_overload(op, image, body);
            }
        }
        true
    }

    fn image_overload(&mut self, op: ImageOp, image: Type, body: Body<'_>) {
        let coordinates = image.coordinate_components();
        let numbers = |components| Type::instance(BaseType::Int, components, 1, 0, false);
        let is_float = image.sampled == BaseType::Float;
        let (available, components, values): (Available, _, _) = match op {
            ImageOp::Load => (shader_image_load_store, 4, 0),
            ImageOp::Store => (shader_image_load_store, 4, 1),
            ImageOp::Exchange if is_float => (shader_image_atomic_exchange_float, 1, 1),
            ImageOp::Exchange => (shader_image_atomic, 1, 1),
            ImageOp::Atomic(values) => (shader_image_atomic, 1, values),
            ImageOp::Size => (shader_image_size, 0, 0),
            ImageOp::Samples => (shader_samples, 0, 0),
        };
        let mut parameters = vec![(image, "image")];
        let result = match op {
            ImageOp::Size if image.sampler_dim == SamplerDim::Cube && !image.sampler_array => {
                numbers(2)
            }
            ImageOp::Size => numbers(coordinates),
            ImageOp::Samples => Type::INT,
            _ => {
                let data = Type::instance(image.sampled, components, 1, 0, false);
                parameters.push((numbers(coordinates), "coord"));
                if image.sampler_dim == SamplerDim::Ms {
                    parameters.push((Type::INT, "sample"));
                }
                parameters.extend([(data, "arg0"), (data, "arg1")].into_iter().take(values));
                if op == ImageOp::Store {
                    Type::VOID
                } else {
                    data
                }
            }
        };
        let sig = self.signature(available, result, &parameters);
        let image = self.ir[sig].parameters[0];
        let data = &mut self.ir[image].data;
        let asks = matches!(op, ImageOp::Size | ImageOp::Samples);
        data.memory_read_only = asks || op == ImageOp::Load;
        data.memory_write_only = asks || op == ImageOp::Store;
        data.memory_coherent = true;
        data.memory_volatile = true;
        data.memory_restrict = true;
        self.finish(sig, body);
    }

    fn barrier(&mut self, name: &str) -> bool {
        use Intrinsic::*;
        #[rustfmt::skip]
        let barriers: [(_, _, _, Available); 6] = [
            ("memoryBarrier", "memory_barrier", MemoryBarrier, shader_image_load_store),
            ("groupMemoryBarrier", "group_memory_barrier", GroupMemoryBarrier, compute_shader),
            (
                "memoryBarrierAtomicCounter", "memory_barrier_atomic_counter",
                MemoryBarrierAtomicCounter, compute_shader_supported,
            ),
            (
                "memoryBarrierBuffer", "memory_barrier_buffer",
                MemoryBarrierBuffer, compute_shader_supported,
            ),
            (
                "memoryBarrierImage", "memory_barrier_image",
                MemoryBarrierImage, compute_shader_supported,
            ),
            ("memoryBarrierShared", "memory_barrier_shared", MemoryBarrierShared, compute_shader),
        ];
        for (glsl, intrinsic, id, available) in barriers {
            let intrinsic = format!("__intrinsic_{intrinsic}");
            let body = if name == glsl {
                Body::Call(&intrinsic)
            } else if name == intrinsic {
                Body::Intrinsic(id)
            } else {
                continue;
            };
            self.with_body(available, Type::VOID, &[], body);
            return true;
        }
        if name == "barrier" {
            self.define(barrier_supported, Type::VOID, [], |to, []| {
                to.emit(Inst::Barrier);
            });
            return true;
        }
        false
    }

    /// Functions that look at a group of invocations.
    fn invocations(&mut self, name: &str) -> bool {
        use Body::{Call, Intrinsic as Id};
        let either: Available = vote_or_v460_desktop;
        let (available, body) = match name {
            "__intrinsic_vote_all" => (either, Id(Intrinsic::VoteAll)),
            "__intrinsic_vote_any" => (either, Id(Intrinsic::VoteAny)),
            "__intrinsic_vote_eq" => (either, Id(Intrinsic::VoteEq)),
            "anyInvocationARB" => (vote as Available, Call("__intrinsic_vote_any")),
            "allInvocationsARB" => (vote as Available, Call("__intrinsic_vote_all")),
            "allInvocationsEqualARB" => (vote as Available, Call("__intrinsic_vote_eq")),
            "anyInvocation" => (v460_desktop as Available, Call("__intrinsic_vote_any")),
            "allInvocations" => (v460_desktop as Available, Call("__intrinsic_vote_all")),
            "allInvocationsEqual" => (v460_desktop as Available, Call("__intrinsic_vote_eq")),
            _ => return self.ballot(name),
        };
        self.with_body(available, Type::BOOL, &[(Type::BOOL, "value")], body);
        true
    }

    fn ballot(&mut self, name: &str) -> bool {
        use Body::{Call, Intrinsic as Id};
        let body = match name {
            "__intrinsic_ballot" => Id(Intrinsic::Ballot),
            "ballotARB" => Call("__intrinsic_ballot"),
            "__intrinsic_read_invocation" => Id(Intrinsic::ReadInvocation),
            "readInvocationARB" => Call("__intrinsic_read_invocation"),
            "__intrinsic_read_first_invocation" => Id(Intrinsic::ReadFirstInvocation),
            "readFirstInvocationARB" => Call("__intrinsic_read_first_invocation"),
            _ => return false,
        };
        if name.contains("ballot") {
            let parameters = [(Type::BOOL, "value")];
            self.with_body(shader_ballot, Type::UINT64_T, &parameters, body);
            return true;
        }
        let first = name.contains("irst");
        for base in [BaseType::Float, BaseType::Int, BaseType::Uint] {
            for components in 1..=4 {
                let ty = Type::instance(base, components, 1, 0, false);
                let parameters = [(ty, "value"), (Type::UINT, "invocation")];
                let parameters = &parameters[..if first { 1 } else { 2 }];
                self.with_body(shader_ballot, ty, parameters, body);
            }
        }
        true
    }

    /// Functions of geometry shaders.
    fn vertices(&mut self, name: &str) -> bool {
        let make = match name {
            "EmitVertex" | "EmitStreamVertex" => Inst::EmitVertex,
            "EndPrimitive" | "EndStreamPrimitive" => Inst::EndPrimitive,
            _ => return false,
        };
        if name.contains("Stream") {
            for ty in [Type::UINT, Type::INT] {
                let parameters = [(ty, "const stream")];
                self.define(gs_streams, Type::VOID, parameters, |to, [stream]| {
                    to.emit(make(stream.into()));
                });
            }
        } else {
            self.define(gs_only, Type::VOID, [], |to, []| {
                to.emit(make(0.into()));
            });
        }
        true
    }
}
