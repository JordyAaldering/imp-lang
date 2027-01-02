//! # LLVM code generation (`codegen::llvm`)
//!
//! Emits the LLVM IR of a module: an internal body per UDF, an external thunk per exported UDF,
//! an internal dispatch wrapper per family that some call reaches through `Callee::Wrapper`, and
//! the internal `.dry` clones that dry runs need. The module carries the target's
//! triple and data layout and declares the runtime it calls: `imp_rt_fail`,
//! `imp_rt_debug_print`, `imp_rt_free_vec` and, with `ctx.stats`, `imp_rt_count` (all in
//! `imp::rt`) and libc `malloc`/`calloc`/`free`. It reaches `malloc` and `calloc` through one
//! internal helper, `imp.alloc`. A second one, `imp.desc`, allocates the descriptor of an array,
//! and a third, `imp.release`, gives up a reference to one.
//!
//! **Runs:** after `refcount`, before `codegen::object`. **Input:**
//! `Program<Counted>`; names from `link_names`.
//! **Output:** the verified module as IR text.
//!
//! ## Examples
//!
//! ```llvm
//! ; fn id(i32 x) -> i32 { x }
//! define i32 @IMP_id__i32_0(i32 %0) { ... call fastcc i32 @IMP_id__i32_0.body(i32 %0) ... }
//! define internal fastcc i32 @IMP_id__i32_0.body(i32 %0) { ... }
//! ; fn s(i32[d:t] a) -> usize[d] { @shapeA(a) }
//! define ptr @IMP_s__i32_d0_t(ptr %a) { ... }
//! define internal fastcc %ImpArray @IMP_s__i32_d0_t.body(%ImpArray %a) { ... }
//! ```
//!
//! ## Edge cases
//!
//! - Intrinsic bodies: an intrinsic declaration's `.body` is one `Expr::Intrinsic`: a `call` of
//!   the resolved LLVM intrinsic (`call double @llvm.sqrt.f64`) or one instruction
//!   (`codegen::llvm_op::build_instr`), on its scalar parameters. `typecheck::validate_intrinsics`
//!   has validated it, so `resolve` cannot fail here.
//! - A UDF that the module does not export has only a `.body`, so LLVM drops it when nothing
//!   calls it, or inlines it into its only caller.
//! - Host ABI: scalars by value, `bool` as `i1 zeroext` in the thunk and a plain `i1` in the
//!   body, and likewise `u8` and `u16` as `zeroext` and `i8` and `i16` as `signext`; arrays as pointers to `imp`'s descriptors, as parameter and as result (also a
//!   result that may be a scalar, `T[d:s]`). A tuple result goes through an out-pointer, the
//!   first parameter, to the family's `#[repr(C)]` tuple struct (`link_names`): a field is a
//!   descriptor pointer unless every UDF of the family returns a scalar there, and a `bool`
//!   field is one byte.
//! - A value that is surely a scalar is an LLVM scalar, any other an `%ImpArray` by value
//!   (length, rank, shape, data and descriptor; the shape lies inside the descriptor), and a
//!   tuple an LLVM struct of its elements. Where the two meet (call arguments and
//!   results, `Cond` branches, the fundef's result, array primitive operands, tuple elements
//!   and projections, the fields of a tuple struct), the scalar is boxed into a fresh rank-0
//!   array or the array unboxed; typing proves its rank is 0.
//! - An index vector `iv` has its descriptor on the stack, except where it may be the
//!   comprehension's result (`tensor.rs`).
//! - `bool` array elements are one byte, like Rust's `bool`.
//! - An array literal of `k` elements that are not all surely scalars has the shape `[k] ++`
//!   the first element's shape, and each element's data is copied (a scalar is boxed first);
//!   an element count that overflows fails with `ShapeOverflow`.
//! - With `ctx.checks`: a selection or `@setVxAxS` whose index length is not the rank or lies
//!   outside the shape fails with `OutOfBounds`, and so does a `@takeSxV`/`@dropSxV` count
//!   above the vector's length; `@reshapeVxA` to another element count fails with `ReshapeCount`;
//!   an array literal element whose shape is not the first element's fails with `CellShape`
//!   (skipped when both are AKS). All at the `Let`'s `<file>:<line>`. Without, all four are
//!   undefined.
//! - Allocation (`imp.alloc`) is always checked: a byte count that overflows fails with
//!   `AllocOverflow`, a null from `malloc`/`calloc` with `AllocFailed`. It never asks for 0
//!   bytes, so `[]` gets a valid buffer.
//! - `retain p;` adds 1 to the count of the descriptor of the place `p`, and `release p;` calls
//!   `imp.release`, which frees the data buffer and the descriptor at count 0: a `Vec`'s buffer
//!   with `imp_rt_free_vec`, any other with `free`.
//! - The statements handle all variables. Codegen itself releases only what has none: an array
//!   unboxed where its reference is consumed, a box that a callee does not take, a call's result
//!   that is unboxed, a comprehension's or dry run's cell, the operand of `@setVxAxS` after a
//!   copy, and in a thunk or wrapper an argument that the called UDF does not take. It also frees
//!   the buffers that belong to no array: a frame shape, a closed cell's shape and a run-time
//!   length `iv`.
//! - A surely-scalar operand that is only read (by an array primitive, a bound, a fold or an
//!   array literal) is not boxed: a view holds it in a stack slot, with a null `desc`.
//! - With `ctx.stats`, every new descriptor and every other buffer from `imp.alloc` is counted by
//!   `imp_rt_count` (`imp::rt`), which is declared only then, and so is every one that
//!   `imp.release` frees. A stack descriptor is not counted.
//! - `@setVxAxS` overwrites its array's data if the count is 1, and otherwise updates a copy.
//! - `@reshapeVxA` copies its array's data, so the result never shares a buffer with it;
//!   `@shapeA` copies the shape, and `@takeSxV`/`@dropSxV` copy their elements.
//! - Integer arithmetic wraps; `/` and `%` truncate; division by zero is not guarded (UB);
//!   float comparisons with NaN are `false` except `!=`, so `x != 0.0` is `true` for NaN.
//!   Conversions are intrinsics (`sitofp`, `llvm.fptosi.sat`, ...), not primitives.
//! - `typecheck::type_infer` does not yet reject some ill-typed scalar primitives; each panics as
//!   an invariant violation (`fundef.rs`, `check_operands`): an operand that is not surely a
//!   scalar, a binary primitive whose operands differ in base type, `@andSxS`/`@orSxS`/`@notS` on a
//!   non-`bool`, and arithmetic (`@addSxS` ... `@modSxS`, `@negS`) on a `bool`.
//! - `ctx.target` is a Rust triple (`None` is the host), mapped to LLVM's by `llvm_target`:
//!   RISC-V ISA letters (`riscv64gc` is `riscv64` with `+m,+a,+f,+d,+c` and a `target-abi`
//!   module flag `lp64d`) and `armv7`'s FPU features. Other triples pass through. A triple that
//!   LLVM does not know is an error "LLVM does not know target `<t>`", reported at the start of
//!   the source, as there is no better position.
//! - A module that fails `Module::verify` is a compiler bug: it panics with the verifier's
//!   message and the IR.
//! - `debug_print` (only with `ctx.debug_print`, which `lower` applies) calls
//!   `imp_rt_debug_print` with `<file>:<line>` and one value per tuple element; a scalar is
//!   passed as a rank-0 array whose data is a stack slot. An array is passed without its
//!   descriptor. The runtime formats the entry.
//! - Comprehensions (`tensor.rs`): partitions in reverse source order, zero-fill unless one
//!   partition without `lb`, extents clamped to 0, `iv < []` running once. The bound checks
//!   (`BoundRank`, `BoundLength`, `PartitionLength`) are always on, unless the types show
//!   them; a result whose element count overflows fails with `ShapeOverflow`. A non-scalar
//!   cell is copied into the result, which is allocated up front when the cell type is
//!   closed (its shape follows from pattern variables) and else by the first body that runs;
//!   with `ctx.checks`, a cell whose type is not AKS is compared with the result's cell shape
//!   (`CellShape`). An empty space whose cell is not closed gets the cell shape from a dry
//!   run of the first partition's body, zero-filled.
//! - Dry mode (`clone.rs`): a selection outside the array yields zero without a load and is
//!   not checked, `debug_print` emits nothing, and a call goes to the callee's `.dry` clone.
//!   All other checks and aborts stay, so a dry run can abort.
//! - A dispatch wrapper calls the first UDF of its `dispatch_plan` whose tests pass, else fails
//!   with `NoMatchingUdf` at the call site. A family reached only through `Callee::Udf` gets
//!   no wrapper. A wrapper's parameters and result are scalars where every UDF of the family
//!   has a scalar (`scalar_positions`), so only mixed positions are boxed; a tuple result is a
//!   struct following the same rule per element. A value occurrence reads the argument's data
//!   after its rank test: the scalar, `data[0]` of a boxed scalar, or a vector's elements. A sum
//!   of measures that overflows fails its test.
//! - Folds (`fold.rs`): one flat loop over the frame, the closure's body inlined per cell
//!   (no call); a non-scalar cell is a copy of its part of the array, not a view, so it may
//!   escape. Unless the neutral is surely a scalar or `rules::fold_cells` proves the split, the
//!   split is checked before the loop, also for an empty frame, and fails with `FoldSplit`. A
//!   frame or cell length that overflows fails with `ShapeOverflow`.
//! - Whiles (`while_.rs`): one loop over the lhs slot, which holds the state; `cond` and
//!   `update` are inlined, not called. The `update` result is converted to the state's
//!   representation. A `while` that never stops hangs.
//!
//! ## Implementation
//!
//! Every UDF and every wrapper that `Reached` finds is declared first (`fundef::declare_udf`,
//! `dispatch::declare_wrapper`), so a body can call any of them, then emitted
//! (`fundef::emit_udf`, `dispatch::emit_wrapper`). `FunGen` emits one body with an alloca per
//! `VarId`; O2 promotes them. A clone is declared when a call in dry mode first asks for it
//! and queued; `clone::emit_pending` then drains the queue, which emitting a clone may grow.
//! Submodules: `fundef.rs` (thunks, bodies, Let, Block, Cond, Call, Const, array literals,
//! the scalar and array primitives), `tensor.rs` (comprehensions), `fold.rs` (folds),
//! `while_.rs` (whiles), `dispatch.rs` (dispatch wrappers), `clone.rs` (dry runs and clones),
//! `rt.rs` (the runtime declarations, `%ImpArray`, the descriptor's layout, `imp.alloc`,
//! `imp.desc` and `imp.release`).
//!
//! `target_machine` is shared with `codegen::object`, so both agree on the target. It initialises
//! every LLVM target once, so cross targets work. The machine uses the generic CPU with the
//! features of `llvm_target`, position-independent code and the default code model.
//!
//! ## Limitations
//!
//! - A fold over a comprehension builds the comprehension first.

use std::sync::Once;

use inkwell::{
    OptimizationLevel,
    context::Context,
    module::FlagBehavior,
    targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple},
};

use crate::codegen::{Reached, link_names};
use crate::prelude::*;

mod clone;
mod dispatch;
mod fold;
mod fundef;
mod rt;
mod tensor;
#[cfg(test)]
pub mod test_jit;
mod while_;

pub fn codegen(p: &Program<Counted>, ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let machine = target_machine(ctx).map_err(|d| vec![d])?;
    let context = Context::create();
    let module = context.create_module(&ctx.module_name);
    module.set_triple(&machine.get_triple());
    if let Some(abi) = ctx.target.as_deref().and_then(|t| llvm_target(t).abi) {
        module.add_metadata_flag(
            "target-abi",
            FlagBehavior::Error,
            context.metadata_string(abi),
        );
    }
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    let usize_t = context.ptr_sized_int_type(&machine.get_target_data(), None);
    rt::declare_runtime(&context, &module, usize_t, ctx.stats);
    let cx = fundef::Cx {
        context: &context,
        module: &module,
        ctx,
        program: p,
        usize_t,
        array_t: rt::array_type(&context, usize_t),
    };
    let names = link_names(p);
    let udfs = (p.fundefs.iter_enumerated())
        .map(|(id, f)| fundef::declare_udf(&cx, f, &names.udfs[id]))
        .collect();
    let reached = Reached::families(p);
    let wrappers = (0..p.families.len())
        .map(FamilyId::new)
        .map(|fam| (reached.contains(&fam)).then(|| dispatch::declare_wrapper(&cx, p, &names, fam)))
        .collect();
    let callees = fundef::Callees {
        udfs,
        wrappers,
        clones: Default::default(),
    };
    // The tuple struct of each UDF's family, for the thunk of a tuple result.
    let mut tuples = vec![None; p.fundefs.len()];
    for (members, t) in p.families.values().zip(names.tuples.iter()) {
        for &id in members {
            tuples[id.index()] = t.as_ref();
        }
    }
    for (id, f) in p.fundefs.iter_enumerated() {
        fundef::emit_udf(&cx, &callees, f, callees.udfs[id], tuples[id.index()]);
    }
    for &fam in &reached {
        let function = callees.wrappers[fam].as_ref().unwrap().function;
        dispatch::emit_wrapper(&cx, &callees, p, fam, function, false);
    }
    clone::emit_pending(&cx, &callees, p);
    if let Err(msg) = module.verify() {
        panic!(
            "codegen::llvm emitted an invalid module: {}\n{}",
            msg.to_string(),
            module.print_to_string().to_string()
        );
    }
    Ok(module.print_to_string().to_string())
}

/// The target machine for `ctx.target` (the host when `None`), shared by `codegen::llvm` and
/// `codegen::object`. A Rust triple is mapped to LLVM's first (`llvm_target`). An error if LLVM
/// does not know the target, reported at the start of the source, as there is no better position.
pub fn target_machine(ctx: &Ctx) -> Result<TargetMachine, Diagnostic> {
    static INIT: Once = Once::new();
    INIT.call_once(|| Target::initialize_all(&InitializationConfig::default()));
    let t = match &ctx.target {
        Some(t) => llvm_target(t),
        None => LlvmTarget {
            triple: TargetMachine::get_default_triple()
                .as_str()
                .to_string_lossy()
                .into_owned(),
            features: String::new(),
            abi: None,
        },
    };
    let shown = ctx.target.as_deref().unwrap_or(&t.triple);
    let triple = TargetTriple::create(&t.triple);
    let target = Target::from_triple(&triple).map_err(|e| {
        Diagnostic::error(
            Span::default(),
            format!("LLVM does not know target `{shown}`: {}", e.to_string()),
        )
    })?;
    target
        .create_target_machine(
            &triple,
            "generic",
            &t.features,
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or_else(|| {
            Diagnostic::error(
                Span::default(),
                format!("LLVM cannot create a target machine for `{shown}`"),
            )
        })
}

/// A Rust target triple as LLVM wants it: `triple`, CPU `features` and the `target-abi` module
/// flag, if not LLVM's default.
#[derive(Debug, PartialEq, Eq)]
pub struct LlvmTarget {
    pub triple: String,
    pub features: String,
    pub abi: Option<&'static str>,
}

/// Maps a Rust target triple to LLVM's, following rustc's target specs. Most triples are the
/// same; the mismatches are RISC-V, whose arch carries the ISA extensions (`riscv64gc` is
/// `riscv64` with `+m,+a,+f,+d,+c` and the `lp64d` ABI), and `thumbv7neon`, which is `armv7`
/// with NEON. The hard-float `armv7` triples get rustc's FPU features; these follow rustc's
/// Linux-style triples, so a bare-metal hard-float triple (`thumbv7em-none-eabihf`) passes
/// through without FPU features. Anything else (including an unknown RISC-V extension) passes
/// through unchanged.
pub fn llvm_target(rust: &str) -> LlvmTarget {
    let (arch, rest) = rust.split_once('-').unwrap_or((rust, ""));
    let unchanged = || LlvmTarget {
        triple: rust.to_owned(),
        features: String::new(),
        abi: None,
    };
    let with_arch = |arch: &str, features: &str, abi| LlvmTarget {
        triple: if rest.is_empty() {
            arch.to_owned()
        } else {
            format!("{arch}-{rest}")
        },
        features: features.to_owned(),
        abi,
    };
    let hard_float = rest.ends_with("eabihf");
    if let Some((bits, isa)) = (arch.strip_prefix("riscv32").map(|isa| ("32", isa)))
        .or_else(|| arch.strip_prefix("riscv64").map(|isa| ("64", isa)))
    {
        let isa = isa.replace('g', "imafd");
        let mut letters = isa.chars();
        let base = match letters.next() {
            Some('i') => "",
            Some('e') => "+e",
            _ => return unchanged(),
        };
        let mut features: Vec<String> = (!base.is_empty())
            .then(|| base.to_owned())
            .into_iter()
            .collect();
        for c in letters {
            if !"mafdc".contains(c) {
                return unchanged();
            }
            features.push(format!("+{c}"));
        }
        // The float ABI follows the widest float extension, as in rustc's specs.
        let abi = match (bits, isa.contains('d'), isa.contains('f'), base == "+e") {
            ("32", true, _, _) => Some("ilp32d"),
            ("64", true, _, _) => Some("lp64d"),
            ("32", _, true, _) => Some("ilp32f"),
            ("64", _, true, _) => Some("lp64f"),
            ("32", _, _, true) => Some("ilp32e"),
            ("64", _, _, true) => Some("lp64e"),
            _ => None,
        };
        return with_arch(&format!("riscv{bits}"), &features.join(","), abi);
    }
    match arch {
        "thumbv7neon" => with_arch("armv7", "+v7,+thumb-mode,+thumb2,+vfp3,+neon", None),
        "armv7" if hard_float => with_arch("armv7", "+v7,+vfp3,-d32,+thumb2,-neon", None),
        _ => unchanged(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::counted;

    fn ctx_for(target: Option<&str>) -> Ctx {
        let mut ctx = Ctx::new("IMPtest");
        ctx.target = target.map(str::to_owned);
        ctx
    }

    #[test]
    fn empty_program_has_target_and_runtime_declarations() {
        let ir = codegen(&counted(""), &ctx_for(Some("x86_64-unknown-linux-gnu"))).unwrap();
        assert!(
            ir.contains("target triple = \"x86_64-unknown-linux-gnu\""),
            "{ir}"
        );
        assert!(ir.contains("target datalayout = "), "{ir}");
        assert!(
            ir.contains("declare void @imp_rt_fail(i32, ptr, i64, ptr, i64, ptr, i64, ptr, i64)"),
            "{ir}"
        );
        assert!(
            ir.contains("declare void @imp_rt_debug_print(ptr, i64, i1 zeroext, i64, ptr)"),
            "{ir}"
        );
        assert!(ir.contains("declare ptr @malloc(i64)"), "{ir}");
        assert!(ir.contains("declare ptr @calloc(i64, i64)"), "{ir}");
    }

    /// `usize` follows the target: 32 bits on a 32-bit target.
    #[test]
    fn usize_is_pointer_sized() {
        let ir = codegen(&counted(""), &ctx_for(Some("i686-unknown-linux-gnu"))).unwrap();
        assert!(ir.contains("declare ptr @malloc(i32)"), "{ir}");
    }

    #[test]
    fn unknown_triple_is_an_error() {
        let Err(d) = target_machine(&ctx_for(Some("nonsense64-unknown-linux-gnu"))) else {
            panic!("expected an error");
        };
        assert!(
            d.message
                .starts_with("LLVM does not know target `nonsense64-unknown-linux-gnu`"),
            "{d:?}"
        );
    }

    fn mapped(rust: &str) -> (String, String, Option<&'static str>) {
        let t = llvm_target(rust);
        (t.triple, t.features, t.abi)
    }

    #[test]
    fn riscv_isa_letters_become_features() {
        let cases = [
            (
                "riscv64gc-unknown-linux-gnu",
                "riscv64-unknown-linux-gnu",
                "+m,+a,+f,+d,+c",
                Some("lp64d"),
            ),
            (
                "riscv64gc-unknown-none-elf",
                "riscv64-unknown-none-elf",
                "+m,+a,+f,+d,+c",
                Some("lp64d"),
            ),
            (
                "riscv64imac-unknown-none-elf",
                "riscv64-unknown-none-elf",
                "+m,+a,+c",
                None,
            ),
            (
                "riscv32gc-unknown-linux-gnu",
                "riscv32-unknown-linux-gnu",
                "+m,+a,+f,+d,+c",
                Some("ilp32d"),
            ),
            (
                "riscv32i-unknown-none-elf",
                "riscv32-unknown-none-elf",
                "",
                None,
            ),
            (
                "riscv32im-unknown-none-elf",
                "riscv32-unknown-none-elf",
                "+m",
                None,
            ),
            (
                "riscv32imc-unknown-none-elf",
                "riscv32-unknown-none-elf",
                "+m,+c",
                None,
            ),
            (
                "riscv32imac-unknown-none-elf",
                "riscv32-unknown-none-elf",
                "+m,+a,+c",
                None,
            ),
            (
                "riscv32imafc-unknown-none-elf",
                "riscv32-unknown-none-elf",
                "+m,+a,+f,+c",
                Some("ilp32f"),
            ),
            (
                "riscv32e-unknown-none-elf",
                "riscv32-unknown-none-elf",
                "+e",
                Some("ilp32e"),
            ),
        ];
        for (rust, triple, features, abi) in cases {
            assert_eq!(
                mapped(rust),
                (triple.to_owned(), features.to_owned(), abi),
                "{rust}"
            );
        }
    }

    #[test]
    fn arm_hard_float_gets_fpu_features() {
        assert_eq!(
            mapped("thumbv7neon-unknown-linux-gnueabihf"),
            (
                "armv7-unknown-linux-gnueabihf".to_owned(),
                "+v7,+thumb-mode,+thumb2,+vfp3,+neon".to_owned(),
                None
            )
        );
        assert_eq!(
            mapped("armv7-unknown-linux-gnueabihf").1,
            "+v7,+vfp3,-d32,+thumb2,-neon"
        );
        assert_eq!(mapped("armv7-unknown-linux-gnueabi").1, "");
    }

    #[test]
    fn other_triples_pass_through() {
        for rust in [
            "x86_64-unknown-linux-gnu",
            "i586-unknown-linux-gnu",
            "i686-pc-windows-msvc",
            "aarch64-apple-darwin",
            "wasm32-unknown-unknown",
            "riscv64gcv-unknown-linux-gnu",
            "riscv",
        ] {
            assert_eq!(
                mapped(rust),
                (rust.to_owned(), String::new(), None),
                "{rust}"
            );
        }
    }

    /// Every mapped triple gives a target machine, where LLVM was built with that target.
    #[test]
    fn mapped_triples_give_target_machines() {
        for rust in [
            "riscv64gc-unknown-linux-gnu",
            "riscv32imac-unknown-none-elf",
            "riscv32e-unknown-none-elf",
            "thumbv7neon-unknown-linux-gnueabihf",
            "armv7-unknown-linux-gnueabihf",
            "i586-unknown-linux-gnu",
            "i686-unknown-linux-gnu",
            "wasm32-unknown-unknown",
            "aarch64-apple-darwin",
        ] {
            let _ = target_machine(&ctx_for(None)); // initialises the targets
            let triple = TargetTriple::create(&llvm_target(rust).triple);
            if Target::from_triple(&triple).is_err() {
                continue; // LLVM was built without this target
            }
            target_machine(&ctx_for(Some(rust))).unwrap_or_else(|d| panic!("{rust}: {d:?}"));
        }
    }

    #[test]
    fn riscv_abi_is_a_module_flag() {
        let ctx = ctx_for(Some("riscv64gc-unknown-linux-gnu"));
        let triple = TargetTriple::create(&llvm_target("riscv64gc-unknown-linux-gnu").triple);
        let _ = target_machine(&ctx_for(None));
        if Target::from_triple(&triple).is_err() {
            return; // LLVM was built without RISC-V
        }
        let ir = codegen(&counted(""), &ctx).unwrap();
        assert!(
            ir.contains("target triple = \"riscv64-unknown-linux-gnu\""),
            "{ir}"
        );
        assert!(ir.contains("!\"target-abi\", !\"lp64d\""), "{ir}");
    }
}
