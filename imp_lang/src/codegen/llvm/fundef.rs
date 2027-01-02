//! UDFs in `codegen::llvm`: every UDF's internal `.body`, the thunk of an exported one, and the
//! statements and expressions of a body, including the scalar primitives, the array
//! primitives, array literals, tuples and projections, and an intrinsic declaration's body (an
//! LLVM call or instruction on scalars).
//!
//! `FunGen` emits one `.body`, or one dry-run clone of it in dry mode (`clone.rs`). Every
//! variable gets an entry-block `alloca` (its slot); a `Let` stores into its lhs's slot and a
//! use loads from it, so a `Cond` needs no phi: each branch stores its result into the lhs's
//! slot. O2's `mem2reg` turns the slots into registers.
//!
//! A variable that is surely a scalar holds its LLVM scalar, any other array an `%ImpArray`
//! by value, and a tuple an LLVM struct of its elements so held. Where a value moves between
//! the two (a call's argument or result, a branch of a `Cond`, the fundef's result, an array
//! primitive's operand or result, a tuple element), `FunGen::represent` boxes it into a fresh
//! rank-0 array or unboxes its one element, which typing has proven to exist;
//! `FunGen::represent_as` does so per element of a tuple. A scalar primitive's operands are
//! surely scalars (`check_operands`).
//!
//! An array is built in a new descriptor (`imp.desc`): the shape is written there, and the
//! length and data pointer are stored once the data is filled, so that LLVM still knows that a
//! new data buffer aliases nothing. `@setVxAxS` builds one only if its operand's count is above
//! 1; at count 1 it overwrites the operand, which is then its result.
//!
//! A thunk takes and returns arrays as pointers to `imp`'s descriptors. It loads an argument's
//! fields into an `%ImpArray`, and returns the descriptor of each array of the result.
//!
//! `retain` and `release` statements count the references that variables hold. `FunGen` releases
//! what has no variable: an array that is unboxed where its reference is consumed, a box that
//! the callee of a call does not take, the operand of `@setVxAxS` after a copy, and in a thunk
//! an argument that the body borrows, as the host hands over every array. A surely-scalar operand
//! that is only read is not boxed, but read through a view (`view_of`).

use imp::rt::{BaseCode, Counter, FailKind};
use inkwell::{
    AddressSpace, FloatPredicate, IntPredicate,
    attributes::{Attribute, AttributeLoc},
    builder::Builder,
    context::Context,
    llvm_sys::LLVMCallConv,
    module::{Linkage, Module},
    types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, IntType, PointerType, StructType},
    values::{
        BasicMetadataValueEnum, BasicValueEnum, FunctionValue, IntValue, PointerValue, StructValue,
    },
};

use super::{
    clone::{Clones, Original},
    dispatch::Wrapper,
    rt::{self, Slice},
    tensor::Checked,
};
use crate::prelude::*;
use crate::{
    ast::Intrinsic as IntrinsicExpr,
    codegen::{TupleStruct, llvm_op},
    common::llvm_op::{LlvmOp, ScalarTy},
};

/// LLVM's `fastcc`, the calling convention of every `.body`.
pub(super) const FASTCC: u32 = LLVMCallConv::LLVMFastCallConv as u32;

/// What every function of the module shares.
pub(super) struct Cx<'a, 'ctx> {
    pub context: &'ctx Context,
    pub module: &'a Module<'ctx>,
    pub ctx: &'a Ctx,
    /// The program, for the representation and ownership of a callee's parameters and result.
    pub program: &'a Program<Counted>,
    /// `usize`: the target's pointer-sized integer.
    pub usize_t: IntType<'ctx>,
    /// `%ImpArray`.
    pub array_t: StructType<'ctx>,
}

/// The functions of one UDF.
#[derive(Clone, Copy)]
pub(super) struct Udf<'ctx> {
    /// `<link name>.body`: internal, `fastcc`, natural LLVM types.
    pub body: FunctionValue<'ctx>,
    /// `<link name>`: external, C calling convention, the host ABI. `None` if the module does not
    /// export the UDF.
    pub thunk: Option<FunctionValue<'ctx>>,
}

impl<'ctx> Cx<'_, 'ctx> {
    /// The LLVM type of a value of type `ty` in a register; a tuple is a struct of its
    /// elements' types.
    pub(super) fn value_type(&self, ty: &ValueType) -> BasicTypeEnum<'ctx> {
        match ty {
            ValueType::Array(ty) => self.array_type(ty),
            ValueType::Tuple(tys) => {
                let elems: Vec<BasicTypeEnum> = tys.iter().map(|ty| self.array_type(ty)).collect();
                self.context.struct_type(&elems, false).into()
            }
        }
    }

    /// Whether a value of type `ty` is surely a scalar, so held as an LLVM scalar. A tuple is
    /// not.
    fn is_scalar(&self, ty: &ValueType) -> bool {
        match ty {
            ValueType::Array(ty) => ty.is_definitely_scalar(),
            ValueType::Tuple(_) => false,
        }
    }

    /// The LLVM type of a family's `#[repr(C)]` tuple struct `t`: per field a descriptor
    /// pointer or the scalar as in memory (`bool` as `i8`), so it has `repr(C)`'s
    /// layout under the target's data layout.
    fn tuple_struct_type(&self, t: &TupleStruct) -> StructType<'ctx> {
        let fields: Vec<BasicTypeEnum> = (t.fields.iter())
            .map(|field| match field.array {
                true => self.ptr_t().into(),
                false => self.elem_type(&field.base),
            })
            .collect();
        self.context.struct_type(&fields, false)
    }

    /// The LLVM type of an array type: its base type if it is surely a scalar, otherwise
    /// `%ImpArray`.
    pub(super) fn array_type(&self, ty: &Type<VarId>) -> BasicTypeEnum<'ctx> {
        if ty.is_definitely_scalar() {
            self.scalar_type(&ty.base)
        } else {
            self.array_t.into()
        }
    }

    /// The LLVM type of a scalar of base type `base` in a register.
    pub(super) fn scalar_type(&self, base: &BaseType) -> BasicTypeEnum<'ctx> {
        match base {
            BaseType::Bool => self.context.bool_type().into(),
            BaseType::Usize => self.usize_t.into(),
            BaseType::U8 | BaseType::I8 => self.context.i8_type().into(),
            BaseType::U16 | BaseType::I16 => self.context.i16_type().into(),
            BaseType::U32 | BaseType::I32 => self.context.i32_type().into(),
            BaseType::U64 | BaseType::I64 => self.context.i64_type().into(),
            BaseType::F32 => self.context.f32_type().into(),
            BaseType::F64 => self.context.f64_type().into(),
        }
    }

    /// The LLVM type of an array element in memory: as in a register, but `bool` is `i8`,
    /// like Rust's `bool` in `ImpArray<bool>`.
    fn elem_type(&self, base: &BaseType) -> BasicTypeEnum<'ctx> {
        match base {
            BaseType::Bool => self.context.i8_type().into(),
            _ => self.scalar_type(base),
        }
    }

    /// The size in bytes of an array element in memory, as a `usize`.
    pub(super) fn elem_size(&self, base: &BaseType) -> IntValue<'ctx> {
        let bytes = match base {
            BaseType::Bool | BaseType::U8 | BaseType::I8 => 1,
            BaseType::U16 | BaseType::I16 => 2,
            BaseType::U32 | BaseType::I32 | BaseType::F32 => 4,
            BaseType::U64 | BaseType::I64 | BaseType::F64 => 8,
            BaseType::Usize => self.usize_t.get_bit_width() / 8,
        };
        self.usize(bytes as u64)
    }

    /// The `usize` constant `n`.
    pub(super) fn usize(&self, n: u64) -> IntValue<'ctx> {
        self.usize_t.const_int(n, false)
    }

    /// The opaque pointer type.
    pub(super) fn ptr_t(&self) -> PointerType<'ctx> {
        self.context.ptr_type(AddressSpace::default())
    }

    /// The null pointer.
    pub(super) fn null(&self) -> PointerValue<'ctx> {
        self.ptr_t().const_null()
    }

    /// How the host ABI extends a scalar narrower than 32 bits, or `None` for a wider one.
    /// Rust's C ABI relies on it: a caller may use the whole register of such a result.
    fn extension(&self, base: &BaseType) -> Option<Attribute> {
        let name = match base {
            BaseType::Bool | BaseType::U8 | BaseType::U16 => "zeroext",
            BaseType::I8 | BaseType::I16 => "signext",
            BaseType::Usize
            | BaseType::U32
            | BaseType::U64
            | BaseType::I32
            | BaseType::I64
            | BaseType::F32
            | BaseType::F64 => return None,
        };
        let kind = Attribute::get_named_enum_kind_id(name);
        Some(self.context.create_enum_attribute(kind, 0))
    }
}

/// Adds the `.body` of `f` and, if it is exported, its thunk, named after its link name `name`,
/// without bodies.
pub(super) fn declare_udf<'ctx>(cx: &Cx<'_, 'ctx>, f: &Fundef<Counted>, name: &str) -> Udf<'ctx> {
    let params: Vec<BasicMetadataTypeEnum> = f
        .params
        .iter()
        .map(|p| cx.array_type(&p.ty).into())
        .collect();
    let body = cx.module.add_function(
        &format!("{name}.body"),
        cx.value_type(&f.ret).fn_type(&params, false),
        Some(Linkage::Internal),
    );
    body.set_call_conventions(FASTCC);
    let exported = cx.program.exports.contains(&f.name);
    Udf {
        body,
        thunk: exported.then(|| declare_thunk(cx, f, name)),
    }
}

/// Adds the thunk `name` of `f`, without a body. It follows the host ABI: a scalar parameter
/// or result by value (one narrower than 32 bits extended, see `Cx::extension`), an array
/// parameter or result as a pointer to its descriptor, and a tuple result through an
/// out-pointer, the first parameter.
fn declare_thunk<'ctx>(cx: &Cx<'_, 'ctx>, f: &Fundef<Counted>, name: &str) -> FunctionValue<'ctx> {
    let ptr_t = cx.ptr_t();
    let tuple_ret = matches!(f.ret, ValueType::Tuple(_));
    let mut thunk_params: Vec<BasicMetadataTypeEnum> = Vec::new();
    if tuple_ret {
        thunk_params.push(ptr_t.into());
    }
    for p in &f.params {
        if p.ty.is_definitely_scalar() {
            thunk_params.push(cx.array_type(&p.ty).into());
        } else {
            thunk_params.push(ptr_t.into());
        }
    }
    let thunk_t = if tuple_ret {
        cx.context.void_type().fn_type(&thunk_params, false)
    } else if cx.is_scalar(&f.ret) {
        cx.value_type(&f.ret).fn_type(&thunk_params, false)
    } else {
        ptr_t.fn_type(&thunk_params, false)
    };
    let thunk = cx.module.add_function(name, thunk_t, None);
    for (i, p) in f.params.iter().enumerate() {
        if p.ty.is_definitely_scalar()
            && let Some(extension) = cx.extension(&p.ty.base)
        {
            let i = i as u32 + tuple_ret as u32;
            thunk.add_attribute(AttributeLoc::Param(i), extension);
        }
    }
    if let ValueType::Array(ty) = &f.ret
        && ty.is_definitely_scalar()
        && let Some(extension) = cx.extension(&ty.base)
    {
        thunk.add_attribute(AttributeLoc::Return, extension);
    }
    thunk
}

/// Emits the `.body` of `f` and its thunk, if it has one. The thunk loads its array arguments
/// from their descriptors, passes its arguments on, and returns the result, an array
/// as its descriptor. A tuple result is stored into `tuple`, the struct of `f`'s family, each
/// element boxed where the family's field is an array but `f`'s element is surely a scalar.
pub(super) fn emit_udf<'ctx>(
    cx: &Cx<'_, 'ctx>,
    callees: &Callees<'ctx>,
    f: &Fundef<Counted>,
    udf: Udf<'ctx>,
    tuple: Option<&TupleStruct>,
) {
    emit_body(cx, callees, f, udf.body, false);
    let Some(thunk) = udf.thunk else {
        return;
    };
    // The thunk has no variables.
    let vars = Vars::new(f.vars.owner());
    let g = FunGen::new(cx, callees, &vars, thunk);
    let builder = &g.builder;
    let params = thunk.get_params();
    let (out, params) = match f.ret {
        ValueType::Array(_) => (None, &params[..]),
        ValueType::Tuple(_) => (Some(params[0].into_pointer_value()), &params[1..]),
    };
    // The host hands over a reference to every array.
    let args: Vec<Arg> = (f.params.iter().zip(params))
        .map(|(p, &arg)| match p.ty.is_definitely_scalar() {
            true => Arg {
                value: arg,
                scalar: true,
                held: false,
            },
            false => Arg {
                value: g.load_desc(arg.into_pointer_value()).into(),
                scalar: false,
                held: true,
            },
        })
        .collect();
    let result = g.call_body(f.vars.owner(), &args);
    match (out, &f.ret) {
        (Some(out), ValueType::Tuple(elems)) => {
            let t = tuple.expect("a family whose UDFs return tuples has a tuple struct");
            g.store_tuple(out, result.into_struct_value(), elems, t);
            builder.build_return(None).unwrap();
        }
        (None, ValueType::Array(ty)) if !ty.is_definitely_scalar() => {
            let desc = g.field(result.into_struct_value(), DESC);
            builder.build_return(Some(&desc)).unwrap();
        }
        (None, _) => {
            builder.build_return(Some(&result)).unwrap();
        }
        (Some(_), ValueType::Array(_)) => unreachable!("only a tuple result has an out-pointer"),
    }
}

/// Emits `f` into `function`: its `.body`, or with `dry` its `.dry` clone, in dry mode.
pub(super) fn emit_body<'ctx>(
    cx: &Cx<'_, 'ctx>,
    callees: &Callees<'ctx>,
    f: &Fundef<Counted>,
    function: FunctionValue<'ctx>,
    dry: bool,
) {
    let mut g = FunGen::new(cx, callees, &f.vars, function);
    g.dry = dry;
    for (param, value) in f.params.iter().zip(function.get_params()) {
        g.store(param.var, value);
    }
    g.block(&f.body);
    let ret = f.body.ret;
    let result = g.represent_as_owned(g.load(ret), &f.vars[ret].ty, &f.ret);
    g.builder.build_return(Some(&result)).unwrap();
}

/// The functions a body can call: every UDF, the dispatch wrapper of every family that
/// some call reaches through `Callee::Wrapper` (`None` for the others), and the dry-run
/// clones of both, declared on demand.
pub(super) struct Callees<'ctx> {
    pub udfs: IndexVec<FundefId, Udf<'ctx>>,
    pub wrappers: IndexVec<FamilyId, Option<Wrapper<'ctx>>>,
    pub clones: Clones<'ctx>,
}

/// One argument of a call, as the caller has it.
#[derive(Clone, Copy)]
pub(super) struct Arg<'ctx> {
    pub value: BasicValueEnum<'ctx>,
    /// Whether `value` is an LLVM scalar, not an `%ImpArray`.
    pub scalar: bool,
    /// Whether the caller holds a reference to the array that it gives up with this call.
    pub held: bool,
}

/// Emits one function's statements.
pub(super) struct FunGen<'a, 'ctx> {
    pub(super) cx: &'a Cx<'a, 'ctx>,
    pub(super) callees: &'a Callees<'ctx>,
    pub(super) vars: &'a Vars<Counted>,
    pub(super) function: FunctionValue<'ctx>,
    pub(super) builder: Builder<'ctx>,
    /// The type and the entry-block alloca of every variable, by `VarId::index`.
    slots: Vec<(BasicTypeEnum<'ctx>, PointerValue<'ctx>)>,
    /// Dry mode: guarded selections, no `debug_print`, calls to clones.
    pub(super) dry: bool,
    /// The bound checks (`tensor.rs`) already emitted in the enclosing blocks, and in the
    /// current one up to here. Each dominates the current point, and an SSA variable never
    /// changes, so it need not run again. `block` drops those emitted inside it.
    pub(super) checked: Vec<Checked>,
}

impl<'a, 'ctx> FunGen<'a, 'ctx> {
    /// A `FunGen` for `function`, positioned in a new entry block that holds a slot for each
    /// of `vars`.
    pub(super) fn new(
        cx: &'a Cx<'a, 'ctx>,
        callees: &'a Callees<'ctx>,
        vars: &'a Vars<Counted>,
        function: FunctionValue<'ctx>,
    ) -> Self {
        let builder = cx.context.create_builder();
        builder.position_at_end(cx.context.append_basic_block(function, "entry"));
        let slots = (vars.iter_enumerated())
            .map(|(_, info)| {
                let ty = cx.value_type(&info.ty);
                let name = info.name.map_or("", |n| n.as_str());
                (ty, builder.build_alloca(ty, name).unwrap())
            })
            .collect();
        FunGen {
            cx,
            callees,
            vars,
            function,
            builder,
            slots,
            dry: false,
            checked: Vec::new(),
        }
    }

    pub(super) fn load(&self, v: VarId) -> BasicValueEnum<'ctx> {
        let (ty, slot) = self.slots[v.index()];
        self.builder.build_load(ty, slot, "").unwrap()
    }

    pub(super) fn store(&self, v: VarId, value: BasicValueEnum<'ctx>) {
        self.builder
            .build_store(self.slots[v.index()].1, value)
            .unwrap();
    }

    /// The block's statements; its `ret` is left for the caller to load. The checks emitted
    /// inside it are forgotten after it (`checked`): the code after a loop or a `Cond` need
    /// not have run them.
    pub(super) fn block(&mut self, b: &Block<Counted>) {
        let outer = self.checked.len();
        for s in &b.stmts {
            match s {
                Stmt::Let(l) => self.let_(l.lhs, &l.rhs, l.span),
                Stmt::DebugPrint(p) => self.debug_print(p.var, p.span),
                Stmt::RefCount(r) => self.ref_count(r),
            }
        }
        self.checked.truncate(outer);
    }

    /// `retain` adds 1 to the count of the place's descriptor; `release` calls `imp.release`.
    /// Also in dry mode, so that a clone's counts stay balanced.
    fn ref_count(&self, r: &RefCount) {
        let Place { var, elem } = r.place;
        let value = self.load(var);
        let array = match elem {
            Some(i) => self.field(value.into_struct_value(), i as u32),
            None => value,
        };
        match r.op {
            RefCountOp::Retain => {
                let (ptr, count) = self.count_of(array.into_struct_value());
                let count = (self.builder)
                    .build_int_add(count, self.cx.usize(1), "")
                    .unwrap();
                self.builder.build_store(ptr, count).unwrap();
            }
            RefCountOp::Release => self.release(array),
        }
    }

    /// The address of the count in `array`'s descriptor, and the count.
    fn count_of(&self, array: StructValue<'ctx>) -> (PointerValue<'ctx>, IntValue<'ctx>) {
        let desc_t = rt::desc_type(self.cx.context, self.cx.usize_t);
        let desc = self.field(array, DESC).into_pointer_value();
        let ptr = (self.builder)
            .build_struct_gep(desc_t, desc, rt::DESC_COUNT, "")
            .unwrap();
        let count = self.builder.build_load(self.cx.usize_t, ptr, "").unwrap();
        (ptr, count.into_int_value())
    }

    /// Gives up a reference to the `%ImpArray` `array` (`imp.release`).
    pub(super) fn release(&self, array: BasicValueEnum<'ctx>) {
        let desc = self.field(array.into_struct_value(), DESC);
        let release = self.cx.module.get_function(rt::RELEASE).unwrap();
        self.builder
            .build_call(release, &[desc.into()], "")
            .unwrap();
    }

    /// Frees a buffer from `alloc` that belongs to no array. Counted as freed.
    pub(super) fn free_buffer(&self, buffer: PointerValue<'ctx>) {
        rt::count(&self.builder, self.cx.module, Counter::BufferFreed);
        let free = self.cx.module.get_function("free").unwrap();
        self.builder.build_call(free, &[buffer.into()], "").unwrap();
    }

    /// `debug_print(var)`: calls `imp_rt_debug_print` with `span`'s `<file>:<line>` as
    /// the header and one `ImpRtVal` per value, one per element if `var` is a tuple. A scalar
    /// is passed as a rank-0 array whose data is a stack slot. `lower` keeps the statement
    /// only with `ctx.debug_print`. Nothing in dry mode.
    fn debug_print(&mut self, var: VarId, span: Span) {
        if self.dry {
            return;
        }
        let value = self.load(var);
        let (tuple, parts) = match &self.vars[var].ty {
            ValueType::Array(ty) => (false, vec![(value, ty)]),
            ValueType::Tuple(tys) => {
                let value = value.into_struct_value();
                let parts = (tys.iter().enumerate())
                    .map(|(i, ty)| {
                        let elem = self.builder.build_extract_value(value, i as u32, "");
                        (elem.unwrap(), ty)
                    })
                    .collect();
                (true, parts)
            }
        };
        let context = self.cx.context;
        let (i32_t, n) = (context.i32_type(), parts.len());
        let view_t = rt::view_type(context, self.cx.usize_t);
        let val_t = context.struct_type(&[i32_t.into(), view_t.into()], false);
        let vals = self.entry_alloca(val_t.array_type(n as u32), "vals");
        for (i, (value, ty)) in parts.into_iter().enumerate() {
            let fields: [BasicValueEnum; 4] = if ty.is_definitely_scalar() {
                let slot = self.entry_alloca(self.cx.elem_type(&ty.base), "scalar");
                self.store_elem(slot, self.cx.usize(0), &ty.base, value);
                let (one, zero) = (self.cx.usize(1), self.cx.usize(0));
                [one.into(), zero.into(), self.cx.null().into(), slot.into()]
            } else {
                [LEN, DIM, SHP, DATA].map(|i| self.field(value.into_struct_value(), i))
            };
            let view = self.build_struct(view_t, fields);
            let code = i32_t.const_int(base_code(&ty.base) as u64, false);
            let val = (self.builder)
                .build_insert_value(val_t.get_undef(), code, 0, "")
                .unwrap();
            let val = self.builder.build_insert_value(val, view, 1, "").unwrap();
            let ptr = unsafe {
                (self.builder).build_in_bounds_gep(val_t, vals, &[self.cx.usize(i as u64)], "")
            };
            self.builder.build_store(ptr.unwrap(), val).unwrap();
        }
        let (header, header_len) = self.loc(span);
        let tuple = context.bool_type().const_int(tuple as u64, false);
        let n = self.cx.usize(n as u64);
        let print = self.cx.module.get_function("imp_rt_debug_print").unwrap();
        let args = [
            header.into(),
            header_len.into(),
            tuple.into(),
            n.into(),
            vals.into(),
        ];
        self.builder.build_call(print, &args, "").unwrap();
    }

    /// Evaluates `rhs` and stores its value in `lhs`'s slot. `span` is the `Let`'s, the
    /// location of the run-time checks.
    fn let_(&mut self, lhs: VarId, rhs: &Expr<Counted>, span: Span) {
        use Prf::*;
        match rhs {
            Expr::Const(c) => self.store(lhs, self.constant(*c)),
            Expr::Call(c) => self.call(lhs, c, span),
            Expr::Cond(c) => self.cond(lhs, c),
            Expr::Prf(
                p @ (DimA(_) | ShapeA(_) | SelVxA(..) | SetVxAxS(..) | ReshapeVxA(..) | TakeSxV(..)
                | DropSxV(..)),
            ) => self.array_prf(lhs, p, span),
            Expr::Prf(p) => self.store(lhs, self.prf(p)),
            Expr::Intrinsic(i) => self.store(lhs, self.intrinsic(i)),
            Expr::Array(a) => self.array(lhs, &a.elems, span),
            Expr::Tensor(t) => self.tensor(lhs, t, span),
            Expr::Fold(f) => self.fold(lhs, f, span),
            Expr::While(w) => self.while_(lhs, w),
            Expr::Tuple(t) => self.tuple(lhs, &t.elems),
            Expr::Proj(p) => self.proj(lhs, p),
        }
    }

    /// A signed constant is sign-extended, so `const_int` keeps its two's complement bits.
    fn constant(&self, c: Const) -> BasicValueEnum<'ctx> {
        let context = self.cx.context;
        match c {
            Const::Bool(b) => context.bool_type().const_int(b as u64, false).into(),
            Const::Usize(n) => self.cx.usize_t.const_int(n as u64, false).into(),
            Const::U8(n) => context.i8_type().const_int(n as u64, false).into(),
            Const::U16(n) => context.i16_type().const_int(n as u64, false).into(),
            Const::U32(n) => context.i32_type().const_int(n as u64, false).into(),
            Const::U64(n) => context.i64_type().const_int(n, false).into(),
            Const::I8(n) => context.i8_type().const_int(n as u64, true).into(),
            Const::I16(n) => context.i16_type().const_int(n as u64, true).into(),
            Const::I32(n) => context.i32_type().const_int(n as u64, true).into(),
            Const::I64(n) => context.i64_type().const_int(n as u64, true).into(),
            Const::F32(x) => context.f32_type().const_float(x as f64).into(),
            Const::F64(x) => context.f64_type().const_float(x).into(),
        }
    }

    /// A call of the callee's `.body` or its family's dispatch wrapper, or in dry mode of its
    /// `.dry` clone; `span` is the call site that a failed dispatch reports. The caller holds a
    /// reference to each argument that the call consumes.
    fn call(&mut self, lhs: VarId, c: &Call<Counted>, span: Span) {
        let program = self.cx.program;
        let args: Vec<Arg> = (c.args.iter().enumerate())
            .map(|(i, &a)| Arg {
                value: self.load(a),
                scalar: self.is_scalar(a),
                held: program.call_consumes(&c.callee, i, |udf| program.fundefs[udf].ownership[i]),
            })
            .collect();
        self.call_callee(lhs, c.callee, &args, span);
    }

    /// Calls `callee` with `args` and stores the result in `lhs`'s slot: a UDF's `.body`
    /// directly, a wrapper with `span` as the call site. In dry mode, the callee's `.dry` clone.
    pub(super) fn call_callee(
        &mut self,
        lhs: VarId,
        callee: Callee,
        args: &[Arg<'ctx>],
        span: Span,
    ) {
        match callee {
            Callee::Udf { udf, .. } => self.call_udf(lhs, udf, args),
            Callee::Wrapper(fam) => self.call_wrapper(lhs, fam, args, span),
        }
    }

    /// Calls `udf`'s `.body` (or a clone, see `call_callee`) with `args`, and stores the result
    /// in `lhs`'s slot, in `lhs`'s representation.
    fn call_udf(&mut self, lhs: VarId, udf: FundefId, args: &[Arg<'ctx>]) {
        let result = self.call_body(udf, args);
        let ret = &self.cx.program.fundefs[udf].ret;
        let result = self.represent_as_owned(result, ret, &self.vars[lhs].ty);
        self.store(lhs, result);
    }

    /// Calls `udf`'s `.body` (or a clone, see `call_callee`) with `args` (`call_with`), and
    /// returns the result in the callee's representation.
    pub(super) fn call_body(&self, udf: FundefId, args: &[Arg<'ctx>]) -> BasicValueEnum<'ctx> {
        let f = &self.cx.program.fundefs[udf];
        let params = (f.params.iter().zip(&f.ownership)).map(|(p, &ownership)| {
            let to_scalar = p.ty.is_definitely_scalar();
            (&p.ty.base, to_scalar, ownership == Ownership::Owned)
        });
        self.call_with(self.callee_fn(Original::Udf(udf)), args, params, &[])
    }

    /// Calls `function` with `args`, followed by `extra`. `params` gives per argument the
    /// parameter's base type, whether it is a scalar, and whether the callee takes a reference
    /// to it. Each argument is converted to the parameter's representation. A held array that
    /// is unboxed is released before the call. After it, so is an array that the callee does not
    /// take but that the caller holds or has just boxed.
    pub(super) fn call_with<'b>(
        &self,
        function: FunctionValue<'ctx>,
        args: &[Arg<'ctx>],
        params: impl Iterator<Item = (&'b BaseType, bool, bool)>,
        extra: &[BasicMetadataValueEnum<'ctx>],
    ) -> BasicValueEnum<'ctx> {
        let mut values: Vec<BasicMetadataValueEnum> = Vec::new();
        let mut after = Vec::new();
        for (arg, (base, to_scalar, taken)) in args.iter().zip(params) {
            let value = self.represent(arg.value, base, arg.scalar, to_scalar);
            if to_scalar {
                if !arg.scalar && arg.held {
                    self.release(arg.value);
                }
            } else if !taken && (arg.held || arg.scalar) {
                after.push(value);
            }
            values.push(value.into());
        }
        values.extend_from_slice(extra);
        let call = self.builder.build_call(function, &values, "").unwrap();
        call.set_call_convention(FASTCC);
        for array in after {
            self.release(array);
        }
        call.try_as_basic_value().unwrap_basic()
    }

    /// Branches on `c.cond`; each branch stores its result in `lhs`'s slot (boxed or unboxed
    /// as `lhs` needs) and jumps to the join block, where emission continues.
    fn cond(&mut self, lhs: VarId, c: &Cond<Counted>) {
        let context = self.cx.context;
        let then_bb = context.append_basic_block(self.function, "then");
        let else_bb = context.append_basic_block(self.function, "else");
        let join_bb = context.append_basic_block(self.function, "join");
        let pred = self.load(c.cond).into_int_value();
        self.builder
            .build_conditional_branch(pred, then_bb, else_bb)
            .unwrap();
        for (bb, block) in [(then_bb, &c.then), (else_bb, &c.els)] {
            self.builder.position_at_end(bb);
            self.block(block);
            let value = self.load(block.ret);
            let (from, to) = (&self.vars[block.ret].ty, &self.vars[lhs].ty);
            self.store(lhs, self.represent_as_owned(value, from, to));
            self.builder.build_unconditional_branch(join_bb).unwrap();
        }
        self.builder.position_at_end(join_bb);
    }

    /// `(a, b)`: a struct of the elements, each in the representation of `lhs`'s element.
    fn tuple(&mut self, lhs: VarId, elems: &[VarId]) {
        let ValueType::Tuple(tys) = &self.vars[lhs].ty else {
            panic!("invariant violated: a tuple's lhs is a tuple");
        };
        let struct_t = self.slots[lhs.index()].0.into_struct_type();
        let values = (elems.iter().zip(tys)).map(|(&e, ty)| {
            let to_scalar = ty.is_definitely_scalar();
            self.represent_owned(self.load(e), self.base(e), self.is_scalar(e), to_scalar)
        });
        self.store(lhs, self.build_struct(struct_t, values).into());
    }

    /// `t.i`: element `i` of the tuple, in `lhs`'s representation.
    fn proj(&mut self, lhs: VarId, p: &Proj) {
        let ValueType::Tuple(tys) = &self.vars[p.tuple].ty else {
            panic!("invariant violated: a projection's operand is a tuple");
        };
        let tuple = self.load(p.tuple).into_struct_value();
        let value = self.field(tuple, p.index as u32);
        self.assign(lhs, value, tys[p.index].is_definitely_scalar());
    }

    /// `v`'s base type. Panics if `v` is a tuple.
    pub(super) fn base(&self, v: VarId) -> &BaseType {
        match &self.vars[v].ty {
            ValueType::Array(ty) => &ty.base,
            ValueType::Tuple(_) => panic!("invariant violated: a tuple has no base type"),
        }
    }

    /// The arithmetic class of `v`'s base type.
    fn kind(&self, v: VarId) -> Kind {
        Kind::of(self.base(v))
    }

    /// Invariant: the operands of a scalar primitive are surely scalars, those of a binary
    /// one have the same base type, those of `@andSxS`, `@orSxS` and `@notS` are `bool`, and
    /// those of the arithmetic primitives (`@addSxS` .. `@modSxS`, `@negS`) are not `bool`.
    /// `typecheck::type_infer` does not check these yet; without this, such a program would
    /// give wrong IR or a verifier failure.
    fn check_operands(&self, prf: &Prf<VarId>) {
        use Prf::*;
        let name = prf.nameof();
        for &v in prf.operands() {
            assert!(
                self.is_scalar(v),
                "invariant violated: `{name}` takes scalar operands"
            );
        }
        let bool_operand = |v: VarId| {
            let base = self.base(v);
            assert!(
                *base == BaseType::Bool,
                "invariant violated: `{name}` expects `bool` operands, got `{base}`"
            );
        };
        let not_bool_operand = |v: VarId| {
            assert!(
                *self.base(v) != BaseType::Bool,
                "invariant violated: `{name}` does not take `bool` operands"
            );
        };
        match *prf {
            AndSxS(..) | OrSxS(..) | NotS(_) => prf.operands().for_each(|&v| bool_operand(v)),
            AddSxS(..) | SubSxS(..) | MulSxS(..) | DivSxS(..) | ModSxS(..) | NegS(_) => {
                prf.operands().for_each(|&v| not_bool_operand(v))
            }
            _ => {}
        }
        if let [x, y] = prf.operands().collect::<Vec<_>>()[..] {
            let (a, b) = (self.base(*x), self.base(*y));
            assert!(
                a == b,
                "invariant violated: `{name}` expects operands of one base type, got `{a}` and `{b}`"
            );
        }
    }

    /// The value of a scalar primitive. The first operand's base
    /// type picks the signed, unsigned or float instruction; `bool` is unsigned. Panics when
    /// the operands break `check_operands`'s invariant.
    fn prf(&self, prf: &Prf<VarId>) -> BasicValueEnum<'ctx> {
        use Prf::*;
        self.check_operands(prf);
        let b = &self.builder;
        match *prf {
            DimA(_) | ShapeA(_) | SelVxA(..) | SetVxAxS(..) | ReshapeVxA(..) | TakeSxV(..)
            | DropSxV(..) => {
                unreachable!("`let_` emits the array primitives through `array_prf`")
            }
            NegS(a) if self.kind(a) == Kind::Float => b
                .build_float_neg(self.load(a).into_float_value(), "")
                .unwrap()
                .into(),
            NegS(a) => b
                .build_int_neg(self.load(a).into_int_value(), "")
                .unwrap()
                .into(),
            AddSxS(x, y) | SubSxS(x, y) | MulSxS(x, y) | DivSxS(x, y) | ModSxS(x, y) => {
                self.arith(prf, x, y)
            }
            AndSxS(x, y) => b
                .build_and(
                    self.load(x).into_int_value(),
                    self.load(y).into_int_value(),
                    "",
                )
                .unwrap()
                .into(),
            OrSxS(x, y) => b
                .build_or(
                    self.load(x).into_int_value(),
                    self.load(y).into_int_value(),
                    "",
                )
                .unwrap()
                .into(),
            NotS(a) => b
                .build_not(self.load(a).into_int_value(), "")
                .unwrap()
                .into(),
            LtSxS(x, y) | LeSxS(x, y) | GtSxS(x, y) | GeSxS(x, y) | EqSxS(x, y) | NeSxS(x, y) => {
                self.compare(prf, x, y)
            }
        }
    }

    /// `+`, `-`, `*`, `/`, `%`. Integers wrap (no `nsw`/`nuw`) and `/`, `%` truncate; a zero
    /// divisor, signed `MIN / -1` and signed `MIN % -1` are undefined, so there is no guard.
    fn arith(&self, prf: &Prf<VarId>, x: VarId, y: VarId) -> BasicValueEnum<'ctx> {
        use Prf::*;
        let b = &self.builder;
        let kind = self.kind(x);
        if kind == Kind::Float {
            let (x, y) = (
                self.load(x).into_float_value(),
                self.load(y).into_float_value(),
            );
            let value = match prf {
                AddSxS(..) => b.build_float_add(x, y, ""),
                SubSxS(..) => b.build_float_sub(x, y, ""),
                MulSxS(..) => b.build_float_mul(x, y, ""),
                DivSxS(..) => b.build_float_div(x, y, ""),
                _ => b.build_float_rem(x, y, ""),
            };
            return value.unwrap().into();
        }
        let signed = kind == Kind::Signed;
        let (x, y) = (self.load(x).into_int_value(), self.load(y).into_int_value());
        let value = match prf {
            AddSxS(..) => b.build_int_add(x, y, ""),
            SubSxS(..) => b.build_int_sub(x, y, ""),
            MulSxS(..) => b.build_int_mul(x, y, ""),
            DivSxS(..) if signed => b.build_int_signed_div(x, y, ""),
            DivSxS(..) => b.build_int_unsigned_div(x, y, ""),
            _ if signed => b.build_int_signed_rem(x, y, ""),
            _ => b.build_int_unsigned_rem(x, y, ""),
        };
        value.unwrap().into()
    }

    /// `<`, `<=`, `>`, `>=`, `==`, `!=`. Float comparisons are ordered, so they are `false`
    /// with a NaN operand, except `!=` (`une`), which is `true`.
    fn compare(&self, prf: &Prf<VarId>, x: VarId, y: VarId) -> BasicValueEnum<'ctx> {
        use Prf::*;
        let b = &self.builder;
        let kind = self.kind(x);
        if kind == Kind::Float {
            let pred = match prf {
                LtSxS(..) => FloatPredicate::OLT,
                LeSxS(..) => FloatPredicate::OLE,
                GtSxS(..) => FloatPredicate::OGT,
                GeSxS(..) => FloatPredicate::OGE,
                EqSxS(..) => FloatPredicate::OEQ,
                _ => FloatPredicate::UNE,
            };
            let (x, y) = (
                self.load(x).into_float_value(),
                self.load(y).into_float_value(),
            );
            return b.build_float_compare(pred, x, y, "").unwrap().into();
        }
        let signed = kind == Kind::Signed;
        let pred = match prf {
            LtSxS(..) if signed => IntPredicate::SLT,
            LtSxS(..) => IntPredicate::ULT,
            LeSxS(..) if signed => IntPredicate::SLE,
            LeSxS(..) => IntPredicate::ULE,
            GtSxS(..) if signed => IntPredicate::SGT,
            GtSxS(..) => IntPredicate::UGT,
            GeSxS(..) if signed => IntPredicate::SGE,
            GeSxS(..) => IntPredicate::UGE,
            EqSxS(..) => IntPredicate::EQ,
            _ => IntPredicate::NE,
        };
        let (x, y) = (self.load(x).into_int_value(), self.load(y).into_int_value());
        b.build_int_compare(pred, x, y, "").unwrap().into()
    }

    /// An intrinsic declaration's body. Its arguments are the fundef's parameters, which
    /// are scalars. An LLVM intrinsic was resolved by `typecheck::validate_intrinsics`, so
    /// resolving it again cannot fail.
    fn intrinsic(&self, i: &IntrinsicExpr<VarId>) -> BasicValueEnum<'ctx> {
        let args: Vec<_> = i.args.iter().map(|&a| self.load(a)).collect();
        match i.op {
            LlvmOp::Instr(instr) => {
                let ret = self.cx.scalar_type(&i.ret);
                llvm_op::build_instr(&self.builder, instr, &args, ret)
            }
            LlvmOp::Intrinsic(name) => {
                let bits = self.cx.usize_t.get_bit_width();
                let tys: Vec<_> = (i.args.iter())
                    .map(|&a| ScalarTy::of(self.base(a), bits))
                    .collect();
                let ret = ScalarTy::of(&i.ret, bits);
                let r = llvm_op::resolve(name.as_str(), &tys, ret)
                    .expect("`typecheck::validate_intrinsics` validated the intrinsic");
                let callee = llvm_op::declare(self.cx.module, &r);
                let args: Vec<BasicMetadataValueEnum> = args.into_iter().map(Into::into).collect();
                let call = self.builder.build_call(callee, &args, "").unwrap();
                call.try_as_basic_value().unwrap_basic()
            }
        }
    }
}

/// Arrays: representations, the array primitives and literals.
impl<'ctx> FunGen<'_, 'ctx> {
    /// Whether `v` is surely a scalar, so held as an LLVM scalar.
    pub(super) fn is_scalar(&self, v: VarId) -> bool {
        self.cx.is_scalar(&self.vars[v].ty)
    }

    /// `v`'s value, as a scalar or an `%ImpArray` (`to_scalar`).
    fn load_as(&self, v: VarId, to_scalar: bool) -> BasicValueEnum<'ctx> {
        let base = self.base(v).clone();
        self.represent(self.load(v), &base, self.is_scalar(v), to_scalar)
    }

    /// `v`'s value as an `%ImpArray`, boxed if it is surely a scalar.
    pub(super) fn array_of(&self, v: VarId) -> StructValue<'ctx> {
        self.load_as(v, false).into_struct_value()
    }

    /// `v`'s value as an `%ImpArray` to only read. A surely-scalar `v` is not boxed: the view has
    /// its element in a stack slot, and a null `desc`.
    pub(super) fn view_of(&self, v: VarId) -> StructValue<'ctx> {
        if !self.is_scalar(v) {
            return self.load(v).into_struct_value();
        }
        let base = self.base(v);
        let slot = self.entry_alloca(self.cx.elem_type(base), "view");
        self.store_elem(slot, self.cx.usize(0), base, self.load(v));
        let (one, zero, null) = (self.cx.usize(1), self.cx.usize(0), self.cx.null());
        self.array_value(one, zero, null, slot, null)
    }

    /// `assign` of a value whose reference moves to `lhs`: an array that is unboxed is released.
    pub(super) fn assign_owned(&self, lhs: VarId, value: BasicValueEnum<'ctx>, from_scalar: bool) {
        self.assign(lhs, value, from_scalar);
        if !from_scalar && self.is_scalar(lhs) {
            self.release(value);
        }
    }

    /// `represent` of a value whose reference moves with it: an array that is unboxed is
    /// released.
    pub(super) fn represent_owned(
        &self,
        value: BasicValueEnum<'ctx>,
        base: &BaseType,
        from_scalar: bool,
        to_scalar: bool,
    ) -> BasicValueEnum<'ctx> {
        let converted = self.represent(value, base, from_scalar, to_scalar);
        if !from_scalar && to_scalar {
            self.release(value);
        }
        converted
    }

    /// `represent_as` of a value whose references move with it: each array that is unboxed is
    /// released.
    pub(super) fn represent_as_owned(
        &self,
        value: BasicValueEnum<'ctx>,
        from: &ValueType,
        to: &ValueType,
    ) -> BasicValueEnum<'ctx> {
        let converted = self.represent_as(value, from, to);
        self.release_where_scalar(value, from, to);
        converted
    }

    /// Releases each array of `value`, of type `ty`, that is surely a scalar in `other`: the
    /// value itself, or per element of a tuple.
    fn release_where_scalar(&self, value: BasicValueEnum<'ctx>, ty: &ValueType, other: &ValueType) {
        let unboxes = |ty: &Type<VarId>, other: &Type<VarId>| {
            !ty.is_definitely_scalar() && other.is_definitely_scalar()
        };
        match (ty, other) {
            (ValueType::Array(ty), ValueType::Array(other)) => {
                if unboxes(ty, other) {
                    self.release(value);
                }
            }
            (ValueType::Tuple(tys), ValueType::Tuple(others)) => {
                for (i, (ty, other)) in tys.iter().zip(others).enumerate() {
                    if unboxes(ty, other) {
                        self.release(self.field(value.into_struct_value(), i as u32));
                    }
                }
            }
            _ => panic!("invariant violated: a tuple meets an array"),
        }
    }

    /// Stores `value`, a scalar or not (`from_scalar`), in `lhs`'s slot, in `lhs`'s
    /// representation.
    pub(super) fn assign(&self, lhs: VarId, value: BasicValueEnum<'ctx>, from_scalar: bool) {
        let base = self.base(lhs).clone();
        self.store(
            lhs,
            self.represent(value, &base, from_scalar, self.is_scalar(lhs)),
        );
    }

    /// `value` of base type `base`, converted from a scalar or an `%ImpArray`
    /// (`from_scalar`) to one (`to_scalar`): boxed into a fresh rank-0 array, or unboxed to its
    /// one element. Unboxing assumes rank 0, which typing has proven.
    pub(super) fn represent(
        &self,
        value: BasicValueEnum<'ctx>,
        base: &BaseType,
        from_scalar: bool,
        to_scalar: bool,
    ) -> BasicValueEnum<'ctx> {
        match (from_scalar, to_scalar) {
            (true, false) => {
                let one = self.cx.usize(1);
                let desc = self.new_desc(self.cx.usize(0));
                let data = self.alloc(one, base, false);
                self.store_elem(data, self.cx.usize(0), base, value);
                self.finish_array(desc, one, self.cx.usize(0), data).into()
            }
            (false, true) => {
                let data = self.field(value.into_struct_value(), DATA);
                self.load_elem(data.into_pointer_value(), self.cx.usize(0), base)
            }
            _ => value,
        }
    }

    /// `value` of type `from`, converted to the representation of type `to` with `represent`;
    /// a tuple element by element. Panics if one is a tuple and the other is not.
    pub(super) fn represent_as(
        &self,
        value: BasicValueEnum<'ctx>,
        from: &ValueType,
        to: &ValueType,
    ) -> BasicValueEnum<'ctx> {
        let array = |value, f: &Type<VarId>, t: &Type<VarId>| {
            self.represent(
                value,
                &t.base,
                f.is_definitely_scalar(),
                t.is_definitely_scalar(),
            )
        };
        match (from, to) {
            (ValueType::Array(f), ValueType::Array(t)) => array(value, f, t),
            (ValueType::Tuple(fs), ValueType::Tuple(ts)) => {
                let tuple = value.into_struct_value();
                let elems = (fs.iter().zip(ts).enumerate())
                    .map(|(i, (f, t))| array(self.field(tuple, i as u32), f, t));
                let struct_t = self.cx.value_type(to).into_struct_type();
                self.build_struct(struct_t, elems).into()
            }
            _ => panic!("invariant violated: a tuple meets an array"),
        }
    }

    /// The `%ImpArray` of the array with descriptor `desc`; its shape is the one inside the
    /// descriptor.
    fn load_desc(&self, desc: PointerValue<'ctx>) -> StructValue<'ctx> {
        let desc_t = rt::desc_type(self.cx.context, self.cx.usize_t);
        let load = |field, ty: BasicTypeEnum<'ctx>| {
            let ptr = (self.builder)
                .build_struct_gep(desc_t, desc, field, "")
                .unwrap();
            self.builder.build_load(ty, ptr, "").unwrap()
        };
        let len = load(rt::DESC_LEN, self.cx.usize_t.into()).into_int_value();
        let dim = load(rt::DESC_DIM, self.cx.usize_t.into()).into_int_value();
        let data = load(rt::DESC_DATA, self.cx.ptr_t().into()).into_pointer_value();
        self.array_value(len, dim, self.desc_shape(desc), data, desc)
    }

    /// A new descriptor of rank `dim`; the caller writes the extents at `desc_shape` and
    /// completes it with `finish_array` or `store_desc`.
    pub(super) fn new_desc(&self, dim: IntValue<'ctx>) -> PointerValue<'ctx> {
        let alloc = self.cx.module.get_function(rt::DESC).unwrap();
        (self.builder)
            .build_call(alloc, &[dim.into()], "desc")
            .unwrap()
            .try_as_basic_value()
            .unwrap_basic()
            .into_pointer_value()
    }

    /// Stores the length and data pointer of `array` in its descriptor.
    pub(super) fn store_desc(&self, array: StructValue<'ctx>) {
        let desc_t = rt::desc_type(self.cx.context, self.cx.usize_t);
        let desc = self.field(array, DESC).into_pointer_value();
        for (field, i) in [(rt::DESC_LEN, LEN), (rt::DESC_DATA, DATA)] {
            let ptr = (self.builder)
                .build_struct_gep(desc_t, desc, field, "")
                .unwrap();
            self.builder.build_store(ptr, self.field(array, i)).unwrap();
        }
    }

    /// The `%ImpArray` of `len` elements at `data` with the new descriptor `desc` of rank
    /// `dim`, whose shape is written: stores the length and data pointer there.
    pub(super) fn finish_array(
        &self,
        desc: PointerValue<'ctx>,
        len: IntValue<'ctx>,
        dim: IntValue<'ctx>,
        data: PointerValue<'ctx>,
    ) -> StructValue<'ctx> {
        let array = self.array_value(len, dim, self.desc_shape(desc), data, desc);
        self.store_desc(array);
        array
    }

    /// The first extent of the shape that follows the header of `desc`.
    pub(super) fn desc_shape(&self, desc: PointerValue<'ctx>) -> PointerValue<'ctx> {
        let desc_t = rt::desc_type(self.cx.context, self.cx.usize_t);
        let one = self.cx.usize(1);
        let shp = unsafe { self.builder.build_in_bounds_gep(desc_t, desc, &[one], "") };
        shp.unwrap()
    }

    /// Stores `tuple`, of element types `elems`, through `out`, a pointer to the family's
    /// tuple struct `t`: each element boxed or unboxed to its field, an array as its
    /// descriptor, a `bool` as `i8`.
    fn store_tuple(
        &self,
        out: PointerValue<'ctx>,
        tuple: StructValue<'ctx>,
        elems: &[Type<VarId>],
        t: &TupleStruct,
    ) {
        let struct_t = self.cx.tuple_struct_type(t);
        for (i, (ty, field)) in elems.iter().zip(&t.fields).enumerate() {
            let elem = self.field(tuple, i as u32);
            let elem = self.represent(elem, &field.base, ty.is_definitely_scalar(), !field.array);
            let ptr = (self.builder)
                .build_struct_gep(struct_t, out, i as u32, "")
                .unwrap();
            match field.array {
                true => {
                    let desc = self.field(elem.into_struct_value(), DESC);
                    self.builder.build_store(ptr, desc).unwrap();
                }
                false => self.store_elem(ptr, self.cx.usize(0), &field.base, elem),
            }
        }
    }

    /// An `%ImpArray` of its five fields.
    pub(super) fn array_value(
        &self,
        len: IntValue<'ctx>,
        dim: IntValue<'ctx>,
        shp: PointerValue<'ctx>,
        data: PointerValue<'ctx>,
        desc: PointerValue<'ctx>,
    ) -> StructValue<'ctx> {
        let fields = [len.into(), dim.into(), shp.into(), data.into(), desc.into()];
        self.build_struct(self.cx.array_t, fields)
    }

    /// A vector of `len` elements whose data is `data`, in a new descriptor.
    fn vector(&self, len: IntValue<'ctx>, data: PointerValue<'ctx>) -> StructValue<'ctx> {
        let one = self.cx.usize(1);
        let desc = self.new_desc(one);
        let shp = self.desc_shape(desc);
        self.store_elem(shp, self.cx.usize(0), &BaseType::Usize, len.into());
        self.finish_array(desc, len, one, data)
    }

    /// A struct of type `ty` of `fields`, inserted in order.
    pub(super) fn build_struct(
        &self,
        ty: StructType<'ctx>,
        fields: impl IntoIterator<Item = BasicValueEnum<'ctx>>,
    ) -> StructValue<'ctx> {
        let mut value = ty.get_undef();
        for (i, field) in fields.into_iter().enumerate() {
            value = (self.builder)
                .build_insert_value(value, field, i as u32, "")
                .unwrap()
                .into_struct_value();
        }
        value
    }

    /// The shape and rank of `array`, as a slice for `imp_rt_fail` or a cell shape.
    pub(super) fn array_shape(&self, array: StructValue<'ctx>) -> Slice<'ctx> {
        (
            self.field(array, SHP).into_pointer_value(),
            self.field(array, DIM).into_int_value(),
        )
    }

    /// Field `i` (`LEN`, `DIM`, `SHP`, `DATA` or `DESC`) of `array`.
    pub(super) fn field(&self, array: StructValue<'ctx>, i: u32) -> BasicValueEnum<'ctx> {
        self.builder.build_extract_value(array, i, "").unwrap()
    }

    /// The pointer to element `index` of `data`, an array of `base` elements.
    pub(super) fn elem_ptr(
        &self,
        data: PointerValue<'ctx>,
        index: IntValue<'ctx>,
        base: &BaseType,
    ) -> PointerValue<'ctx> {
        let elem_t = self.cx.elem_type(base);
        unsafe { (self.builder).build_in_bounds_gep(elem_t, data, &[index], "") }.unwrap()
    }

    /// Element `index` of `data`; a `bool` is loaded as `i8` and truncated.
    pub(super) fn load_elem(
        &self,
        data: PointerValue<'ctx>,
        index: IntValue<'ctx>,
        base: &BaseType,
    ) -> BasicValueEnum<'ctx> {
        let ptr = self.elem_ptr(data, index, base);
        let value = (self.builder)
            .build_load(self.cx.elem_type(base), ptr, "")
            .unwrap();
        match base {
            BaseType::Bool => (self.builder)
                .build_int_truncate(value.into_int_value(), self.cx.context.bool_type(), "")
                .unwrap()
                .into(),
            _ => value,
        }
    }

    /// Stores `value` as element `index` of `data`; a `bool` is zero-extended to `i8`.
    pub(super) fn store_elem(
        &self,
        data: PointerValue<'ctx>,
        index: IntValue<'ctx>,
        base: &BaseType,
        value: BasicValueEnum<'ctx>,
    ) {
        let value = match base {
            BaseType::Bool => (self.builder)
                .build_int_z_extend(value.into_int_value(), self.cx.context.i8_type(), "")
                .unwrap()
                .into(),
            _ => value,
        };
        let ptr = self.elem_ptr(data, index, base);
        self.builder.build_store(ptr, value).unwrap();
    }

    /// `count` elements of `base` from `imp.alloc`, zero-filled if `zeroed`. Counted as a buffer.
    pub(super) fn alloc(
        &self,
        count: IntValue<'ctx>,
        base: &BaseType,
        zeroed: bool,
    ) -> PointerValue<'ctx> {
        let alloc = self.cx.module.get_function(rt::ALLOC).unwrap();
        let zeroed = self.cx.context.bool_type().const_int(zeroed as u64, false);
        let size = self.cx.elem_size(base);
        let args = [count.into(), size.into(), zeroed.into()];
        let call = self.builder.build_call(alloc, &args, "").unwrap();
        rt::count(&self.builder, self.cx.module, Counter::BufferAllocated);
        call.try_as_basic_value()
            .unwrap_basic()
            .into_pointer_value()
    }

    /// Copies `count` `usize`s from `src` to `dst`.
    pub(super) fn copy_usizes(
        &self,
        dst: PointerValue<'ctx>,
        src: PointerValue<'ctx>,
        count: IntValue<'ctx>,
    ) {
        let size = self.cx.elem_size(&BaseType::Usize);
        let bytes = self.builder.build_int_mul(count, size, "").unwrap();
        let align = self.cx.usize_t.get_bit_width() / 8;
        (self.builder)
            .build_memcpy(dst, align, src, align, bytes)
            .unwrap();
    }

    /// Copies `count` elements of type `base` from `src` to `dst`.
    pub(super) fn copy_elems(
        &self,
        dst: PointerValue<'ctx>,
        src: PointerValue<'ctx>,
        count: IntValue<'ctx>,
        base: &BaseType,
    ) {
        let size = self.cx.elem_size(base);
        let bytes = self.builder.build_int_mul(count, size, "").unwrap();
        (self.builder).build_memcpy(dst, 1, src, 1, bytes).unwrap();
    }

    /// A slot of type `ty` in the entry block, for a helper value that a loop updates.
    pub(super) fn entry_alloca(&self, ty: impl BasicType<'ctx>, name: &str) -> PointerValue<'ctx> {
        let entry = self.function.get_first_basic_block().unwrap();
        let b = self.cx.context.create_builder();
        match entry.get_first_instruction() {
            Some(first) => b.position_before(&first),
            None => b.position_at_end(entry),
        }
        b.build_alloca(ty, name).unwrap()
    }

    /// Emits `for i in 0..n { body(self, i) }`; emission continues after the loop.
    pub(super) fn count_loop(
        &mut self,
        n: IntValue<'ctx>,
        body: impl FnOnce(&mut Self, IntValue<'ctx>),
    ) {
        let context = self.cx.context;
        let counter = self.entry_alloca(self.cx.usize_t, "i");
        self.builder.build_store(counter, self.cx.usize(0)).unwrap();
        let head = context.append_basic_block(self.function, "loop");
        let body_bb = context.append_basic_block(self.function, "body");
        let exit = context.append_basic_block(self.function, "exit");
        self.builder.build_unconditional_branch(head).unwrap();

        self.builder.position_at_end(head);
        let i = (self.builder)
            .build_load(self.cx.usize_t, counter, "")
            .unwrap()
            .into_int_value();
        let more = (self.builder)
            .build_int_compare(IntPredicate::ULT, i, n, "")
            .unwrap();
        (self.builder)
            .build_conditional_branch(more, body_bb, exit)
            .unwrap();

        self.builder.position_at_end(body_bb);
        body(self, i);
        let next = (self.builder)
            .build_int_add(i, self.cx.usize(1), "")
            .unwrap();
        self.builder.build_store(counter, next).unwrap();
        self.builder.build_unconditional_branch(head).unwrap();

        self.builder.position_at_end(exit);
    }

    /// `span`'s `<file>:<line>`, a global string, for `imp_rt_fail` and `imp_rt_debug_print`.
    pub(super) fn loc(&self, span: Span) -> Slice<'ctx> {
        let loc = format!("{}:{}", self.cx.ctx.file, self.cx.ctx.line_of(span));
        self.global_str(&loc, "loc")
    }

    /// `s` as a global string named `name`, and its length.
    pub(super) fn global_str(&self, s: &str, name: &str) -> Slice<'ctx> {
        let ptr = (self.builder)
            .build_global_string_ptr(s, name)
            .unwrap()
            .as_pointer_value();
        (ptr, self.cx.usize(s.len() as u64))
    }

    /// Calls `imp_rt_fail` with `kind` at `span` unless `ok` holds; emission continues where it
    /// does.
    pub(super) fn fail_unless(
        &mut self,
        ok: IntValue<'ctx>,
        kind: FailKind,
        span: Span,
        a: Slice<'ctx>,
        b: Slice<'ctx>,
    ) {
        let loc = self.loc(span);
        self.fail_unless_with(ok, kind, loc, None, a, Some(b));
    }

    /// Branches to a new `fail` block unless `ok` holds, calls `imp_rt_fail` there with this
    /// report (as `rt::call_fail`), and continues emission in a new `ok` block.
    pub(super) fn fail_unless_with(
        &self,
        ok: IntValue<'ctx>,
        kind: FailKind,
        loc: Slice<'ctx>,
        name: Option<Slice<'ctx>>,
        a: Slice<'ctx>,
        b: Option<Slice<'ctx>>,
    ) {
        let context = self.cx.context;
        let fail_bb = context.append_basic_block(self.function, "fail");
        let ok_bb = context.append_basic_block(self.function, "ok");
        (self.builder)
            .build_conditional_branch(ok, ok_bb, fail_bb)
            .unwrap();
        self.builder.position_at_end(fail_bb);
        let (module, usize_t) = (self.cx.module, self.cx.usize_t);
        rt::call_fail(&self.builder, module, usize_t, kind, Some(loc), name, a, b);
        self.builder.position_at_end(ok_bb);
    }

    /// `@dimA`, `@shapeA`, `@selVxA`, `@setVxAxS`, `@reshapeVxA`, `@takeSxV` or `@dropSxV`,
    /// stored in `lhs`'s slot. An operand that is surely a scalar is read through a view, the
    /// array of `@setVxAxS` boxed. `span` locates the checks.
    fn array_prf(&mut self, lhs: VarId, prf: &Prf<VarId>, span: Span) {
        match *prf {
            Prf::DimA(a) => {
                let dim = self.field(self.view_of(a), DIM);
                self.assign(lhs, dim, true);
            }
            Prf::ShapeA(a) => {
                let shape = self.shape(a);
                self.assign_owned(lhs, shape.into(), false);
            }
            Prf::SelVxA(idx, arr) => {
                let elem = self.sel(idx, arr, span);
                self.assign(lhs, elem, true);
            }
            Prf::SetVxAxS(idx, arr, value) => {
                let updated = self.set(idx, arr, value, span);
                self.assign_owned(lhs, updated.into(), false);
            }
            Prf::ReshapeVxA(shp, arr) => {
                let reshaped = self.reshape(shp, arr, span);
                self.assign_owned(lhs, reshaped.into(), false);
            }
            Prf::TakeSxV(n, v) | Prf::DropSxV(n, v) => {
                let part = self.take_drop(matches!(prf, Prf::DropSxV(..)), n, v, span);
                self.assign_owned(lhs, part.into(), false);
            }
            _ => unreachable!("`array_prf` takes only the array primitives"),
        }
    }

    /// `@shapeA(a)`: a new vector holding a copy of `a`'s shape.
    fn shape(&mut self, a: VarId) -> StructValue<'ctx> {
        let a = self.view_of(a);
        let dim = self.field(a, DIM).into_int_value();
        let shp = self.field(a, SHP).into_pointer_value();
        let data = self.alloc(dim, &BaseType::Usize, false);
        self.copy_usizes(data, shp, dim);
        self.vector(dim, data)
    }

    /// `@selVxA(idx, arr)`: the element of `arr` at `idx`'s `flat_index`. In dry mode, an
    /// index outside the shape yields a zero without a load.
    fn sel(&mut self, idx: VarId, arr: VarId, span: Span) -> BasicValueEnum<'ctx> {
        let base = self.base(arr).clone();
        let (idx, arr) = (self.view_of(idx), self.view_of(arr));
        let data = self.field(arr, DATA).into_pointer_value();
        let (flat, inside) = self.flat_index(idx, arr, span);
        match inside {
            Some(inside) => self.load_elem_if(inside, data, flat, &base),
            None => self.load_elem(data, flat, &base),
        }
    }

    /// `@setVxAxS(idx, arr, value)`: `arr` with `value` stored at `idx`'s `flat_index`. The
    /// update consumes a reference to `arr`. At count 1 that is the only one, so `arr`'s data is
    /// overwritten. Otherwise a copy of shape and data is updated, and the reference released.
    /// In dry mode, an index outside the shape stores nothing.
    fn set(&mut self, idx: VarId, arr: VarId, value: VarId, span: Span) -> StructValue<'ctx> {
        let base = self.base(arr).clone();
        let value = self.load(value);
        let (idx, arr) = (self.view_of(idx), self.array_of(arr));
        let (flat, inside) = self.flat_index(idx, arr, span);

        let context = self.cx.context;
        let in_place_bb = context.append_basic_block(self.function, "in_place");
        let copy_bb = context.append_basic_block(self.function, "copy");
        let store_bb = context.append_basic_block(self.function, "store");
        let (_, count) = self.count_of(arr);
        let unique = (self.builder)
            .build_int_compare(IntPredicate::EQ, count, self.cx.usize(1), "")
            .unwrap();
        (self.builder)
            .build_conditional_branch(unique, in_place_bb, copy_bb)
            .unwrap();

        self.builder.position_at_end(in_place_bb);
        rt::count(&self.builder, self.cx.module, Counter::UpdateInPlace);
        self.builder.build_unconditional_branch(store_bb).unwrap();

        self.builder.position_at_end(copy_bb);
        rt::count(&self.builder, self.cx.module, Counter::UpdateCopied);
        let len = self.field(arr, LEN).into_int_value();
        let (shp, dim) = self.array_shape(arr);
        let desc = self.new_desc(dim);
        self.copy_usizes(self.desc_shape(desc), shp, dim);
        let data = self.alloc(len, &base, false);
        let from = self.field(arr, DATA).into_pointer_value();
        self.copy_elems(data, from, len, &base);
        self.release(arr.into());
        let copy = self.finish_array(desc, len, dim, data);
        self.builder.build_unconditional_branch(store_bb).unwrap();

        self.builder.position_at_end(store_bb);
        let updated = self.builder.build_phi(self.cx.array_t, "").unwrap();
        updated.add_incoming(&[(&arr, in_place_bb), (&copy, copy_bb)]);
        let updated = updated.as_basic_value().into_struct_value();
        let data = self.field(updated, DATA).into_pointer_value();
        match inside {
            Some(inside) => self.store_elem_if(inside, data, flat, &base, value),
            None => self.store_elem(data, flat, &base, value),
        }
        updated
    }

    /// The row-major flat index of the index vector `idx` in `arr`. With `ctx.checks`, `idx`'s
    /// length must be `arr`'s rank and every index below its extent, else `OutOfBounds` at
    /// `span`; without, such an index is undefined behaviour. In dry mode nothing is checked,
    /// and the second value is whether `idx` is inside the shape; only then may the flat index
    /// be used. Outside dry mode it is `None`.
    fn flat_index(
        &mut self,
        idx: StructValue<'ctx>,
        arr: StructValue<'ctx>,
        span: Span,
    ) -> (IntValue<'ctx>, Option<IntValue<'ctx>>) {
        let k = self.field(idx, LEN).into_int_value();
        let ivs = self.field(idx, DATA).into_pointer_value();
        let dim = self.field(arr, DIM).into_int_value();
        let shp = self.field(arr, SHP).into_pointer_value();
        let checks = self.cx.ctx.checks && !self.dry;
        let bool_t = self.cx.context.bool_type();
        let (a, b) = ((ivs, k), (shp, dim));
        let same = (self.builder)
            .build_int_compare(IntPredicate::EQ, k, dim, "")
            .unwrap();
        if checks {
            self.fail_unless(same, FailKind::OutOfBounds, span, a, b);
        }
        // Dry mode: whether the index is inside so far. The loop then runs only for the right
        // length, so it reads no extent past the rank.
        let inside = self.dry.then(|| self.entry_alloca(bool_t, "inside"));
        let mut n = k;
        if let Some(inside) = inside {
            self.builder.build_store(inside, same).unwrap();
            let zero = self.cx.usize(0);
            n = (self.builder.build_select(same, k, zero, ""))
                .unwrap()
                .into_int_value();
        }
        let flat = self.entry_alloca(self.cx.usize_t, "flat");
        self.builder.build_store(flat, self.cx.usize(0)).unwrap();
        self.count_loop(n, |g, d| {
            let (i, extent) = (g.usize_at(ivs, d), g.usize_at(shp, d));
            let below = (g.builder)
                .build_int_compare(IntPredicate::ULT, i, extent, "")
                .unwrap();
            if checks {
                g.fail_unless(below, FailKind::OutOfBounds, span, a, b);
            }
            if let Some(inside) = inside {
                let so_far = (g.builder.build_load(bool_t, inside, ""))
                    .unwrap()
                    .into_int_value();
                let both = g.builder.build_and(so_far, below, "").unwrap();
                g.builder.build_store(inside, both).unwrap();
            }
            let b = &g.builder;
            let acc = b.build_load(g.cx.usize_t, flat, "").unwrap();
            let acc = b.build_int_mul(acc.into_int_value(), extent, "").unwrap();
            let acc = b.build_int_add(acc, i, "").unwrap();
            b.build_store(flat, acc).unwrap();
        });
        let flat = (self.builder)
            .build_load(self.cx.usize_t, flat, "")
            .unwrap()
            .into_int_value();
        let inside = inside.map(|inside| {
            (self.builder.build_load(bool_t, inside, ""))
                .unwrap()
                .into_int_value()
        });
        (flat, inside)
    }

    /// `@reshapeVxA(shp, arr)`: a copy of `arr`'s data under a copy of `shp`. The data is
    /// copied, not shared, so freeing both the operand and the result is no double free.
    /// With `ctx.checks`, the element count of `shp` must be `arr`'s, else `ReshapeCount`;
    /// without, a different count is undefined behaviour. The count saturates at `usize::MAX`,
    /// which no array's element count reaches. It has its own product loop rather than
    /// `extent_product` because it must saturate, where `extent_product` fails.
    fn reshape(&mut self, shp: VarId, arr: VarId, span: Span) -> StructValue<'ctx> {
        let base = self.base(arr).clone();
        let (new, arr) = (self.view_of(shp), self.view_of(arr));
        let n = self.field(new, LEN).into_int_value();
        let extents = self.field(new, DATA).into_pointer_value();
        let len = self.field(arr, LEN).into_int_value();
        if self.cx.ctx.checks {
            let usize_t = self.cx.usize_t;
            let count = self.entry_alloca(usize_t, "count");
            self.builder.build_store(count, self.cx.usize(1)).unwrap();
            self.count_loop(n, |g, d| {
                let extent = g.load_elem(extents, d, &BaseType::Usize);
                let b = &g.builder;
                let acc = b.build_load(usize_t, count, "").unwrap().into_int_value();
                let extent = extent.into_int_value();
                let (value, overflowed) =
                    rt::umul_with_overflow(b, g.cx.module, usize_t, acc, extent);
                let max = usize_t.const_all_ones();
                let saturated = b.build_select(overflowed, max, value, "").unwrap();
                b.build_store(count, saturated).unwrap();
            });
            let count = (self.builder)
                .build_load(usize_t, count, "")
                .unwrap()
                .into_int_value();
            let same = (self.builder)
                .build_int_compare(IntPredicate::EQ, count, len, "")
                .unwrap();
            let old = self.array_shape(arr);
            self.fail_unless(same, FailKind::ReshapeCount, span, (extents, n), old);
        }
        let desc = self.new_desc(n);
        self.copy_usizes(self.desc_shape(desc), extents, n);
        let data = self.alloc(len, &base, false);
        let from = self.field(arr, DATA).into_pointer_value();
        self.copy_elems(data, from, len, &base);
        self.finish_array(desc, len, n, data)
    }

    /// `@takeSxV(n, v)`, or `@dropSxV(n, v)` when `drop`: a new vector holding a copy of the
    /// first `n` elements of `v`, or of the ones after them. `v`'s length is its element
    /// count, which typing does not prove to be a vector's. With `ctx.checks`, `n` must not
    /// exceed it, else `OutOfBounds`; without, a larger `n` is undefined behaviour.
    fn take_drop(&mut self, drop: bool, n: VarId, v: VarId, span: Span) -> StructValue<'ctx> {
        let base = self.base(v).clone();
        let n = self.load(n).into_int_value();
        let v = self.view_of(v);
        let len = self.field(v, LEN).into_int_value();
        if self.cx.ctx.checks {
            let count = self.entry_alloca(self.cx.usize_t, "count");
            self.builder.build_store(count, n).unwrap();
            let fits = (self.builder)
                .build_int_compare(IntPredicate::ULE, n, len, "")
                .unwrap();
            let one = self.cx.usize(1);
            self.fail_unless(
                fits,
                FailKind::OutOfBounds,
                span,
                (count, one),
                self.array_shape(v),
            );
        }
        let (start, k) = match drop {
            false => (self.cx.usize(0), n),
            true => (n, self.builder.build_int_sub(len, n, "").unwrap()),
        };
        let data = self.alloc(k, &base, false);
        let from = self.elem_ptr(self.field(v, DATA).into_pointer_value(), start, &base);
        self.copy_elems(data, from, k, &base);
        self.vector(k, data)
    }

    /// An array literal, stored in `lhs`'s slot. If every element is surely a scalar, a vector
    /// of `elems`' values; `[]` is an empty vector. Otherwise `array_of_cells`, with `span`
    /// locating its checks.
    fn array(&mut self, lhs: VarId, elems: &[VarId], span: Span) {
        if !elems.iter().all(|&e| self.is_scalar(e)) {
            return self.array_of_cells(lhs, elems, span);
        }
        let base = self.base(lhs).clone();
        let k = self.cx.usize(elems.len() as u64);
        let data = self.alloc(k, &base, false);
        for (i, &e) in elems.iter().enumerate() {
            self.store_elem(data, self.cx.usize(i as u64), &base, self.load(e));
        }
        self.assign(lhs, self.vector(k, data).into(), false);
    }

    /// An array literal of `k` elements that are not all surely scalars, stored in
    /// `lhs`'s slot: shape `[k] ++ shape(elems[0])`, each element's data copied in order (a
    /// scalar is read through a view). A shape whose element count overflows fails with
    /// `ShapeOverflow`. With `ctx.checks`, every later element whose shape `typecheck::type_infer`
    /// has not proven equal to the first's (both AKS) is compared with it, else `CellShape` at
    /// `span`; without, a different shape is undefined behaviour.
    fn array_of_cells(&mut self, lhs: VarId, elems: &[VarId], span: Span) {
        let base = self.base(lhs).clone();
        let first = self.view_of(elems[0]);
        let cell_len = self.field(first, LEN).into_int_value();
        let cell_dim = self.field(first, DIM).into_int_value();
        let cell_shp = self.field(first, SHP).into_pointer_value();
        let dim = (self.builder)
            .build_int_add(cell_dim, self.cx.usize(1), "")
            .unwrap();
        let desc = self.new_desc(dim);
        let shp = self.desc_shape(desc);
        let k = self.cx.usize(elems.len() as u64);
        self.store_elem(shp, self.cx.usize(0), &BaseType::Usize, k.into());
        let cell_axes = self.elem_ptr(shp, self.cx.usize(1), &BaseType::Usize);
        self.copy_usizes(cell_axes, cell_shp, cell_dim);
        let usize_t = self.cx.usize_t;
        let (len, overflowed) =
            rt::umul_with_overflow(&self.builder, self.cx.module, usize_t, k, cell_len);
        let fits = self.builder.build_not(overflowed, "").unwrap();
        let none = self.no_numbers();
        self.fail_unless(fits, FailKind::ShapeOverflow, span, (shp, dim), none);
        let data = self.alloc(len, &base, false);
        for (i, &e) in elems.iter().enumerate() {
            let cell = if i == 0 { first } else { self.view_of(e) };
            if i > 0 && self.cx.ctx.checks && !(self.is_aks(elems[0]) && self.is_aks(e)) {
                self.cell_shape_check((cell_shp, cell_dim), cell, span);
            }
            let start = (self.builder)
                .build_int_mul(self.cx.usize(i as u64), cell_len, "")
                .unwrap();
            let to = self.elem_ptr(data, start, &base);
            let from = self.field(cell, DATA).into_pointer_value();
            self.copy_elems(to, from, cell_len, &base);
        }
        self.assign(lhs, self.finish_array(desc, len, dim, data).into(), false);
    }

    /// Whether `typecheck::type_infer` knows `v`'s shape (AKS).
    pub(super) fn is_aks(&self, v: VarId) -> bool {
        matches!(&self.vars[v].ty, ValueType::Array(ty) if ty.shape.shape().is_some())
    }

    /// Fails with `CellShape` at `span` unless `cell` has the shape `expected`. The rank is
    /// tested first, so no extent is read out of range.
    pub(super) fn cell_shape_check(
        &mut self,
        expected: Slice<'ctx>,
        cell: StructValue<'ctx>,
        span: Span,
    ) {
        let (shp, dim) = expected;
        let got = self.array_shape(cell);
        let same_rank = (self.builder)
            .build_int_compare(IntPredicate::EQ, dim, got.1, "")
            .unwrap();
        self.fail_unless(same_rank, FailKind::CellShape, span, expected, got);
        self.count_loop(dim, |g, d| {
            let (x, y) = (g.usize_at(shp, d), g.usize_at(got.0, d));
            let same = (g.builder)
                .build_int_compare(IntPredicate::EQ, x, y, "")
                .unwrap();
            g.fail_unless(same, FailKind::CellShape, span, expected, got);
        });
    }
}

/// The fields of `%ImpArray`.
pub(super) const LEN: u32 = 0;
pub(super) const DIM: u32 = 1;
pub(super) const SHP: u32 = 2;
pub(super) const DATA: u32 = 3;
pub(super) const DESC: u32 = 4;

/// `base`'s code in `ImpRtVal::base`.
fn base_code(base: &BaseType) -> BaseCode {
    match base {
        BaseType::Bool => BaseCode::Bool,
        BaseType::Usize => BaseCode::Usize,
        BaseType::U8 => BaseCode::U8,
        BaseType::U16 => BaseCode::U16,
        BaseType::U32 => BaseCode::U32,
        BaseType::U64 => BaseCode::U64,
        BaseType::I8 => BaseCode::I8,
        BaseType::I16 => BaseCode::I16,
        BaseType::I32 => BaseCode::I32,
        BaseType::I64 => BaseCode::I64,
        BaseType::F32 => BaseCode::F32,
        BaseType::F64 => BaseCode::F64,
    }
}

/// How LLVM treats a scalar base type in arithmetic, comparisons and conversions.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `bool`, `usize`, `u8`, `u16`, `u32`, `u64`.
    Unsigned,
    /// `i8`, `i16`, `i32`, `i64`.
    Signed,
    /// `f32`, `f64`.
    Float,
}

impl Kind {
    fn of(base: &BaseType) -> Kind {
        match base {
            BaseType::Bool
            | BaseType::Usize
            | BaseType::U8
            | BaseType::U16
            | BaseType::U32
            | BaseType::U64 => Kind::Unsigned,
            BaseType::I8 | BaseType::I16 | BaseType::I32 | BaseType::I64 => Kind::Signed,
            BaseType::F32 | BaseType::F64 => Kind::Float,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::NonNull;

    use imp::{ImpArray, desc::Desc};

    use crate::prelude::*;
    use crate::{
        codegen::llvm::test_jit::{
            Jit, assert_aborts, call, child_stderr, jit, jit_with, malformed_desc, parts,
        },
        test_util::run_to_with,
    };

    fn ir(src: &str) -> String {
        ir_with(src, Ctx::new("IMPtest"))
    }

    fn ir_with(src: &str, ctx: Ctx) -> String {
        run_to_with(src, Pass::Codegen(Codegen::Llvm), ctx).unwrap_or_else(|d| panic!("{d:?}"))
    }

    /// A `Ctx` with the debug checks on.
    fn checked() -> Ctx {
        let mut ctx = Ctx::new("IMPtest");
        ctx.checks = true;
        ctx
    }

    /// A `Ctx` that keeps `debug_print`.
    fn printing() -> Ctx {
        let mut ctx = Ctx::new("IMPtest");
        ctx.debug_print = true;
        ctx
    }

    /// One entry per `debug_print` on stderr: a scalar (also a `bool`, stored as one byte) and
    /// a matrix, laid out by `imp::rt`. The calls run in a child process.
    #[test]
    fn debug_print_writes_entries_to_stderr() {
        let src = "
fn f(i32 x) -> i32 { debug_print(x); x }
fn b(bool x) -> bool { debug_print(x); x }
fn show(i32[d:shp] a) -> i32[d:shp] { debug_print(a); a }";
        let test = concat!(module_path!(), "::debug_print_writes_entries_to_stderr");
        let stderr = child_stderr(test, || {
            let j = jit_with(src, printing());
            assert_eq!(call!(j, "IMP_f__i32_0"(-7i32) -> i32), -7);
            assert!(call!(j, "IMP_b__bool_0"(true) -> bool));
            let a = ImpArray::new(vec![2, 2], vec![1i32, 2, 3, 4]);
            let shown = call!(j, "IMP_show__i32_d0_shp"(arr a) -> arr i32);
            assert_eq!(shown.data(), &[1, 2, 3, 4]);
        });
        if let Some(stderr) = stderr {
            let expected = "\
<input>:2 i32 = -7
<input>:3 bool = true
<input>:4 i32[2,2] = [[1, 2],
 [3, 4]]
";
            assert_eq!(stderr, expected);
        }
    }

    /// A tuple of a scalar and an array is one entry, its elements passed as two values.
    #[test]
    fn debug_print_of_a_tuple_is_one_entry() {
        let src = "fn p(i32 x, i32[d:s] y) -> i32 { let t = (x, y); debug_print(t); x }";
        let test = concat!(module_path!(), "::debug_print_of_a_tuple_is_one_entry");
        let stderr = child_stderr(test, || {
            let j = jit_with(src, printing());
            let y = ImpArray::vec(vec![4i32, 5]);
            assert_eq!(call!(j, "IMP_p__i32_0__i32_d0_s"(3i32, arr y) -> i32), 3);
        });
        if let Some(stderr) = stderr {
            assert_eq!(stderr, "<input>:1 (i32, i32[2]) = (3, [4, 5])\n");
        }
    }

    /// Each branch builds a tuple; in the `else` branch the scalar `x` is boxed where the
    /// conditional's tuple has an array.
    #[test]
    fn tuple_from_a_conditional() {
        let j = jit("
            fn pick(bool c, i32 x, i32[d:s] a) -> (i32[d:s], i32) {
                if c { (a, x) } else { (x, @negS(x)) }
            }");
        for (c, data, second) in [(true, vec![1, 2], 7i32), (false, vec![7], -7)] {
            let a = ImpArray::vec(vec![1i32, 2]);
            let (first, r) = call!(j,
                "IMP_pick__bool_0__i32_0__i32_d0_s"(c, 7i32, arr a) -> (arr i32, i32));
            assert_eq!((first.data(), r), (&data[..], second));
        }
    }

    const DIVMOD: &str = "
        fn divmod(u32 a, u32 b) -> (u32, u32) {
            let q = @divSxS(a, b);
            (q, @subSxS(a, @mulSxS(q, b)))
        }
        fn digits(u32 x) -> u32 { let (q, r) = divmod(x, 10u32); @addSxS(@mulSxS(r, 10u32), q) }";

    /// `let (q, r) = divmod(..)` projects the call's tuple; the thunk of a tuple of scalars
    /// fills a struct of scalars.
    #[test]
    fn tuple_result_and_projections() {
        let j = jit(DIVMOD);
        assert_eq!(call!(j, "IMP_digits__u32_0"(37u32) -> u32), 73);
        let r = call!(j, "IMP_divmod__u32_0__u32_0"(7u32, 2u32) -> (u32, u32));
        assert_eq!(r, (3, 1));
    }

    /// A `bool` field is one byte, and a field is an array when some UDF of the family
    /// returns an array there, so the scalar UDF's thunk boxes its element.
    #[test]
    fn tuple_struct_fields_follow_the_family() {
        let j = jit("
            fn f(i32 x) -> (i32, bool) { (x, true) }
            fn f(i32[n] x) -> (i32[n], bool) { (x, false) }");
        let (first, second) = call!(j, "IMP_f__i32_0"(5i32) -> (arr i32, bool));
        assert_eq!(
            (first.shape(), first.data(), second),
            (&[][..], &[5][..], true)
        );
        let x = ImpArray::vec(vec![1i32, 2]);
        let (first, second) = call!(j, "IMP_f__i32_n"(arr x) -> (arr i32, bool));
        assert_eq!((first.data(), second), (&[1, 2][..], false));
    }

    #[test]
    fn constants_of_every_scalar_type() {
        let j = jit("
            fn b() -> bool { true }
            fn z() -> usize { 18446744073709551615 }
            fn u() -> u32 { 4294967295u32 }
            fn v() -> u64 { 18446744073709551615u64 }
            fn i() -> i32 { 2147483647i32 }
            fn l() -> i64 { 9223372036854775807i64 }
            fn f() -> f32 { 2.5f32 }
            fn d() -> f64 { 0.1f64 }
        ");
        unsafe {
            assert!(
                j.get::<unsafe extern "C" fn() -> bool>("IMP_b__void")
                    .call()
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> usize>("IMP_z__void")
                    .call(),
                usize::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> u32>("IMP_u__void").call(),
                u32::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> u64>("IMP_v__void").call(),
                u64::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i32>("IMP_i__void").call(),
                i32::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i64>("IMP_l__void").call(),
                i64::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> f32>("IMP_f__void").call(),
                2.5
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> f64>("IMP_d__void").call(),
                0.1
            );
        }
    }

    /// `-c` reaches `codegen::llvm` as one negative constant; the `i64` needs all 64 bits.
    #[test]
    fn negative_constants() {
        let j = jit("
            fn i() -> i32 { -2147483648i32 }
            fn l() -> i64 { -9223372036854775808i64 }
            fn m() -> i64 { -4294967297i64 }
        ");
        unsafe {
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i32>("IMP_i__void").call(),
                i32::MIN
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i64>("IMP_l__void").call(),
                i64::MIN
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i64>("IMP_m__void").call(),
                -4294967297
            );
        }
    }

    #[test]
    fn conditional_nested_in_a_branch() {
        let j = jit("
            fn f(bool c, bool d, i32 a) -> i32 { if c { if d { a } else { 1i32 } } else { 2i32 } }
        ");
        unsafe {
            let f = j.get::<unsafe extern "C" fn(bool, bool, i32) -> i32>(
                "IMP_f__bool_0__bool_0__i32_0",
            );
            assert_eq!(f.call(true, true, 5), 5);
            assert_eq!(f.call(true, false, 5), 1);
            assert_eq!(f.call(false, true, 5), 2);
            assert_eq!(f.call(false, false, 5), 2);
        }
    }

    /// Integer `+`, `-`, `*` and `@negS` wrap.
    #[test]
    fn integer_arithmetic_wraps() {
        let j = jit("
            fn wrap(u32 a) -> u32 { @subSxS(a, 1u32) }
            fn + (i32 a, i32 b) -> i32 { @addSxS(a, b) }
            fn * (u64 a, u64 b) -> u64 { @mulSxS(a, b) }
            fn - (i32 a) -> i32 { @negS(a) }
            fn negl(i64 a) -> i64 { @negS(a) }
        ");
        unsafe {
            let wrap = j.get::<unsafe extern "C" fn(u32) -> u32>("IMP_wrap__u32_0");
            assert_eq!(wrap.call(0), 4294967295);
            let add = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_add__i32_0__i32_0");
            assert_eq!(add.call(i32::MAX, 1), i32::MIN);
            let mul = j.get::<unsafe extern "C" fn(u64, u64) -> u64>("IMP_mul__u64_0__u64_0");
            assert_eq!(mul.call(u64::MAX, 2), u64::MAX - 1);
            let neg = j.get::<unsafe extern "C" fn(i32) -> i32>("IMP_neg__i32_0");
            assert_eq!(neg.call(i32::MIN), i32::MIN);
            assert_eq!(neg.call(5), -5);
            let negl = j.get::<unsafe extern "C" fn(i64) -> i64>("IMP_negl__i64_0");
            assert_eq!(negl.call(i64::MIN), i64::MIN);
        }
    }

    /// Signed `/` and `%` truncate; unsigned ones treat the top bit as a value bit.
    #[test]
    fn division_truncates_and_follows_signedness() {
        let j = jit("
            fn / (i32 a, i32 b) -> i32 { @divSxS(a, b) }
            fn rem(i32 a, i32 b) -> i32 { @modSxS(a, b) }
            fn udiv(u32 a, u32 b) -> u32 { @divSxS(a, b) }
            fn urem(u32 a, u32 b) -> u32 { @modSxS(a, b) }
        ");
        unsafe {
            let div = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_div__i32_0__i32_0");
            assert_eq!(div.call(-7, 2), -3);
            assert_eq!(div.call(7, -2), -3);
            let rem = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_rem__i32_0__i32_0");
            assert_eq!(rem.call(-7, 2), -1);
            assert_eq!(rem.call(7, -2), 1);
            let udiv = j.get::<unsafe extern "C" fn(u32, u32) -> u32>("IMP_udiv__u32_0__u32_0");
            assert_eq!(udiv.call(u32::MAX, 2), 2147483647);
            let urem = j.get::<unsafe extern "C" fn(u32, u32) -> u32>("IMP_urem__u32_0__u32_0");
            assert_eq!(urem.call(u32::MAX, 10), 5);
        }
    }

    #[test]
    fn float_arithmetic() {
        let j = jit("
            fn / (f64 a, f64 b) -> f64 { @divSxS(@subSxS(a, b), @mulSxS(a, b)) }
            fn - (f32 a) -> f32 { @negS(a) }
        ");
        unsafe {
            let div = j.get::<unsafe extern "C" fn(f64, f64) -> f64>("IMP_div__f64_0__f64_0");
            assert_eq!(div.call(3.0, 1.0), 2.0 / 3.0);
            assert!(div.call(1.0, 0.0).is_infinite());
            // `fneg`, not `0 - x`: the sign of zero flips.
            let neg = j.get::<unsafe extern "C" fn(f32) -> f32>("IMP_neg__f32_0");
            assert!(neg.call(0.0).is_sign_negative());
        }
    }

    /// Float to integer saturates like Rust's `as`.
    #[test]
    fn float_to_integer_saturates() {
        let j = jit(r#"
            intrinsic fn i(f64) -> i32 = "llvm.fptosi.sat";
            intrinsic fn u(f64) -> u32 = "llvm.fptoui.sat";
            intrinsic fn l(f32) -> i64 = "llvm.fptosi.sat";
        "#);
        unsafe {
            let i = j.get::<unsafe extern "C" fn(f64) -> i32>("IMP_i__f64_0");
            let u = j.get::<unsafe extern "C" fn(f64) -> u32>("IMP_u__f64_0");
            let l = j.get::<unsafe extern "C" fn(f32) -> i64>("IMP_l__f32_0");
            for x in [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                1e10,
                -1e10,
                -1.5,
                2.9,
            ] {
                assert_eq!(i.call(x), x as i32, "{x}");
                assert_eq!(u.call(x), x as u32, "{x}");
                assert_eq!(l.call(x as f32), x as f32 as i64, "{x}");
            }
        }
    }

    /// A scalar narrower than 32 bits is extended by its signedness in the host ABI, in both
    /// directions. The results wrap, so their upper bits would otherwise be garbage.
    #[test]
    fn small_integers_are_extended_in_the_host_abi() {
        let src = "
            fn u8_(u8 a, u8 b) -> u8 { @addSxS(a, b) }
            fn i8_(i8 a, i8 b) -> i8 { @addSxS(a, b) }
            fn u16_(u16 a, u16 b) -> u16 { @addSxS(a, b) }
            fn i16_(i16 a, i16 b) -> i16 { @addSxS(a, b) }";
        let ir = ir(src);
        for thunk in [
            "define zeroext i8 @IMP_u8___u8_0__u8_0(i8 zeroext %0, i8 zeroext %1)",
            "define signext i8 @IMP_i8___i8_0__i8_0(i8 signext %0, i8 signext %1)",
            "define zeroext i16 @IMP_u16___u16_0__u16_0(i16 zeroext %0, i16 zeroext %1)",
            "define signext i16 @IMP_i16___i16_0__i16_0(i16 signext %0, i16 signext %1)",
        ] {
            assert!(ir.contains(thunk), "{thunk}\n{ir}");
        }

        let j = jit(src);
        assert_eq!(
            call!(j, "IMP_u8___u8_0__u8_0"(200u8, 100u8) -> u8) as u32,
            44
        );
        assert_eq!(
            call!(j, "IMP_i8___i8_0__i8_0"(100i8, 100i8) -> i8) as i32,
            -56
        );
        assert_eq!(
            call!(j, "IMP_u16___u16_0__u16_0"(65535u16, 2u16) -> u16) as u32,
            1
        );
        assert_eq!(
            call!(j, "IMP_i16___i16_0__i16_0"(-32768i16, -1i16) -> i16) as i32,
            32767
        );
    }

    /// Constants at the ends of the small integers' ranges, and arrays of them: an element takes
    /// one or two bytes.
    #[test]
    fn small_integer_constants_and_arrays() {
        let j = jit("
            fn a() -> u8[2] { [0u8, 255u8] }
            fn b() -> i8[2] { [-128i8, 127i8] }
            fn c() -> u16[2] { [0u16, 65535u16] }
            fn d() -> i16[2] { [-32768i16, 32767i16] }
            fn halve(i8[n] x) -> i8[n] { [@divSxS(@selVxA([i], x), 2i8) : [i] < [n]] }
            fn below(u16[n] x, u16 y) -> bool[n] { [@ltSxS(@selVxA([i], x), y) : [i] < [n]] }");
        assert_eq!(call!(j, "IMP_a__void"() -> arr u8).data(), [0, u8::MAX]);
        assert_eq!(
            call!(j, "IMP_b__void"() -> arr i8).data(),
            [i8::MIN, i8::MAX]
        );
        assert_eq!(call!(j, "IMP_c__void"() -> arr u16).data(), [0, u16::MAX]);
        assert_eq!(
            call!(j, "IMP_d__void"() -> arr i16).data(),
            [i16::MIN, i16::MAX]
        );
        let x = ImpArray::vec(vec![-128i8, -3, 127]);
        let halved = call!(j, "IMP_halve__i8_n"(arr x) -> arr i8);
        assert_eq!(halved.data(), [-64, -1, 63]);
        let x = ImpArray::vec(vec![1u16, 40000, 3]);
        let below = call!(j, "IMP_below__u16_n__u16_0"(arr x, 32768u16) -> arr bool);
        assert_eq!(below.data(), [true, false, true]);
    }

    /// Integers truncate or extend by the source's signedness; `bool` is 0 or 1.
    #[test]
    fn integer_and_float_conversions() {
        let j = jit(r#"
            intrinsic fn sext(i32) -> i64 = "sext";
            intrinsic fn zext(u32) -> i64 = "zext";
            intrinsic fn trunc(i64) -> u32 = "trunc";
            intrinsic fn bool_int(bool) -> i32 = "zext";
            intrinsic fn sitofp(i32) -> f64 = "sitofp";
            intrinsic fn uitofp(u32) -> f64 = "uitofp";
            intrinsic fn bool_float(bool) -> f32 = "uitofp";
            intrinsic fn narrow(f64) -> f32 = "fptrunc";
            intrinsic fn widen(f32) -> f64 = "fpext";
            intrinsic fn size(i32) -> usize = "sext";
        "#);
        unsafe {
            let sext = j.get::<unsafe extern "C" fn(i32) -> i64>("IMP_sext__i32_0");
            assert_eq!(sext.call(-1), -1);
            let zext = j.get::<unsafe extern "C" fn(u32) -> i64>("IMP_zext__u32_0");
            assert_eq!(zext.call(u32::MAX), 4294967295);
            let trunc = j.get::<unsafe extern "C" fn(i64) -> u32>("IMP_trunc__i64_0");
            assert_eq!(trunc.call(-4294967297), u32::MAX);
            let bool_int = j.get::<unsafe extern "C" fn(bool) -> i32>("IMP_bool_int__bool_0");
            assert_eq!(bool_int.call(true), 1);
            assert_eq!(bool_int.call(false), 0);
            let sitofp = j.get::<unsafe extern "C" fn(i32) -> f64>("IMP_sitofp__i32_0");
            assert_eq!(sitofp.call(-1), -1.0);
            let uitofp = j.get::<unsafe extern "C" fn(u32) -> f64>("IMP_uitofp__u32_0");
            assert_eq!(uitofp.call(u32::MAX), 4294967295.0);
            let bool_float = j.get::<unsafe extern "C" fn(bool) -> f32>("IMP_bool_float__bool_0");
            assert_eq!(bool_float.call(true), 1.0);
            let narrow = j.get::<unsafe extern "C" fn(f64) -> f32>("IMP_narrow__f64_0");
            assert_eq!(narrow.call(0.1), 0.1f32);
            let widen = j.get::<unsafe extern "C" fn(f32) -> f64>("IMP_widen__f32_0");
            assert_eq!(widen.call(0.1), 0.1f32 as f64);
            let size = j.get::<unsafe extern "C" fn(i32) -> usize>("IMP_size__i32_0");
            assert_eq!(size.call(-1), -1i32 as usize);
        }
    }

    /// `usize` is the pointer-sized integer in both directions; same-width integer casts keep
    /// the bits.
    #[test]
    fn usize_and_same_width_conversions() {
        let j = jit(r#"
            intrinsic fn sat(f64) -> usize = "llvm.fptoui.sat";
            intrinsic fn float(usize) -> f32 = "uitofp";
            intrinsic fn to_size(u64) -> usize = "bitcast";
            intrinsic fn to_u64(usize) -> u64 = "bitcast";
            intrinsic fn to_u32(i32) -> u32 = "bitcast";
            intrinsic fn to_i32(u32) -> i32 = "bitcast";
        "#);
        unsafe {
            let sat = j.get::<unsafe extern "C" fn(f64) -> usize>("IMP_sat__f64_0");
            for x in [f64::NAN, f64::INFINITY, -1.0, 1e30, 2.9] {
                assert_eq!(sat.call(x), x as usize, "{x}");
            }
            let float = j.get::<unsafe extern "C" fn(usize) -> f32>("IMP_float__usize_0");
            assert_eq!(float.call(usize::MAX), usize::MAX as f32);
            let to_size = j.get::<unsafe extern "C" fn(u64) -> usize>("IMP_to_size__u64_0");
            assert_eq!(to_size.call(u64::MAX), u64::MAX as usize);
            let to_u64 = j.get::<unsafe extern "C" fn(usize) -> u64>("IMP_to_u64__usize_0");
            assert_eq!(to_u64.call(usize::MAX), usize::MAX as u64);
            let to_u32 = j.get::<unsafe extern "C" fn(i32) -> u32>("IMP_to_u32__i32_0");
            assert_eq!(to_u32.call(-1), u32::MAX);
            let to_i32 = j.get::<unsafe extern "C" fn(u32) -> i32>("IMP_to_i32__u32_0");
            assert_eq!(to_i32.call(u32::MAX), -1);
        }
    }

    /// `@andSxS` on non-`bool`s is not rejected by `typecheck::type_infer` yet; `codegen::llvm`
    /// panics instead of emitting a bitwise `and`.
    #[test]
    #[should_panic(expected = "invariant violated: `@andSxS` expects `bool` operands, got `i32`")]
    fn and_of_integers_panics() {
        ir("fn f(i32 a, i32 b) -> bool { @andSxS(a, b) }");
    }

    /// `@notS` on a non-`bool` would be a bitwise `not`.
    #[test]
    #[should_panic(expected = "invariant violated: `@notS` expects `bool` operands, got `u32`")]
    fn not_of_an_integer_panics() {
        ir("fn f(u32 a) -> bool { @notS(a) }");
    }

    /// `@addSxS` on `bool`s would be `add i1`, which is `xor`.
    #[test]
    #[should_panic(expected = "invariant violated: `@addSxS` does not take `bool` operands")]
    fn add_of_bools_panics() {
        ir("fn f(bool a, bool b) -> bool { @addSxS(a, b) }");
    }

    /// The second operand is checked too, before the one-base-type check. (`typecheck::type_infer`
    /// already rejects a `bool` dividend of `@modSxS`.)
    #[test]
    #[should_panic(expected = "invariant violated: `@modSxS` does not take `bool` operands")]
    fn mod_with_a_bool_divisor_panics() {
        ir("fn f(i32 a, bool b) -> i32 { @modSxS(a, b) }");
    }

    /// `@negS` of a `bool` would be the identity on `i1`.
    #[test]
    #[should_panic(expected = "invariant violated: `@negS` does not take `bool` operands")]
    fn neg_of_a_bool_panics() {
        ir("fn f(bool a) -> bool { @negS(a) }");
    }

    /// An operand that may be an array would be loaded as an `%ImpArray`.
    #[test]
    #[should_panic(expected = "invariant violated: `@addSxS` takes scalar operands")]
    fn add_of_an_array_panics() {
        ir("fn f(i32[d:s] a, i32 x) -> i32 { @addSxS(a, x) }");
    }

    /// The second operand is checked too.
    #[test]
    #[should_panic(expected = "invariant violated: `@addSxS` takes scalar operands")]
    fn add_to_an_array_panics() {
        ir("fn f(i32 x, i32[d:s] a) -> i32 { @addSxS(x, a) }");
    }

    /// Mixed signedness of one width would silently use the first operand's signedness.
    #[test]
    #[should_panic(
        expected = "invariant violated: `@ltSxS` expects operands of one base type, got `i32` and `u32`"
    )]
    fn comparison_of_mixed_base_types_panics() {
        ir("fn f(i32 a, u32 b) -> bool { @ltSxS(a, b) }");
    }

    /// `tobool` is `x != 0`; NaN is `true`.
    #[test]
    fn to_bool() {
        let j = jit("
            fn f(f64 x) -> bool { @neSxS(x, 0f64) }
            fn i(i32 x) -> bool { @neSxS(x, 0i32) }
        ");
        unsafe {
            let f = j.get::<unsafe extern "C" fn(f64) -> bool>("IMP_f__f64_0");
            assert!(f.call(f64::NAN));
            assert!(f.call(0.5));
            assert!(!f.call(0.0));
            assert!(!f.call(-0.0));
            let i = j.get::<unsafe extern "C" fn(i32) -> bool>("IMP_i__i32_0");
            assert!(i.call(-2));
            assert!(!i.call(0));
        }
    }

    /// Float comparisons with a NaN operand are `false`, except `!=`.
    #[test]
    fn float_comparisons_with_nan() {
        let j = jit("
            fn < (f64 a, f64 b) -> bool { @ltSxS(a, b) }
            fn <= (f64 a, f64 b) -> bool { @leSxS(a, b) }
            fn > (f64 a, f64 b) -> bool { @gtSxS(a, b) }
            fn >= (f64 a, f64 b) -> bool { @geSxS(a, b) }
            fn == (f64 a, f64 b) -> bool { @eqSxS(a, b) }
            fn != (f64 a, f64 b) -> bool { @neSxS(a, b) }
        ");
        let names = ["lt", "le", "gt", "ge", "eq", "ne"];
        let expect: [fn(f64, f64) -> bool; 6] = [
            |a, b| a < b,
            |a, b| a <= b,
            |a, b| a > b,
            |a, b| a >= b,
            |a, b| a == b,
            |a, b| a != b,
        ];
        let nan = f64::NAN;
        for (name, expect) in names.iter().zip(expect) {
            let f = unsafe {
                j.get::<unsafe extern "C" fn(f64, f64) -> bool>(&format!(
                    "IMP_{name}__f64_0__f64_0"
                ))
            };
            for (a, b) in [(nan, 1.0), (1.0, nan), (nan, nan), (1.0, 2.0), (2.0, 2.0)] {
                assert_eq!(unsafe { f.call(a, b) }, expect(a, b), "{name}({a}, {b})");
            }
        }
    }

    /// Signed and unsigned operands of the same width compare differently.
    #[test]
    fn integer_comparisons_follow_signedness() {
        let j = jit("
            fn s(i32 a, i32 b) -> bool { @ltSxS(a, b) }
            fn u(u32 a, u32 b) -> bool { @geSxS(a, b) }
            fn b(bool a, bool b) -> bool { @gtSxS(a, b) }
        ");
        unsafe {
            let s = j.get::<unsafe extern "C" fn(i32, i32) -> bool>("IMP_s__i32_0__i32_0");
            assert!(s.call(-1, 0));
            let u = j.get::<unsafe extern "C" fn(u32, u32) -> bool>("IMP_u__u32_0__u32_0");
            assert!(u.call(u32::MAX, 0));
            assert!(!u.call(0, 1));
            let b = j.get::<unsafe extern "C" fn(bool, bool) -> bool>("IMP_b__bool_0__bool_0");
            assert!(b.call(true, false));
            assert!(!b.call(false, true));
        }
    }

    #[test]
    fn array_literals() {
        let j = jit("
            fn v() -> i32[3] { [1i32, -2i32, 3i32] }
            fn e() -> usize[0] { [] }
            fn b() -> bool[3] { [true, false, true] }
        ");
        let v = call!(j, "IMP_v__void"() -> arr i32);
        assert_eq!((v.shape(), v.data()), (&[3][..], &[1, -2, 3][..]));
        let e = call!(j, "IMP_e__void"() -> arr usize);
        assert_eq!((e.shape(), e.data()), (&[0][..], &[][..]));
        let b = call!(j, "IMP_b__void"() -> arr bool);
        assert_eq!(b.data(), &[true, false, true]);
    }

    /// Literals of non-scalar elements: `pairs`, a nested literal, cells whose shape is
    /// known only at run time, empty cells, and a scalar boxed next to an any-rank element.
    #[test]
    fn literals_of_cells() {
        let j = jit("
            fn pairs(i32 x) -> i32[2,2] { let r = [x, x]; [r, r] }
            fn st(i32[n] a, i32[n] b) -> i32[2,n] { [a, b] }
            fn m(i32 x, i32[d:s] a) -> i32[2] { [x, a] }
            fn nest() -> i32[2,2] { [[1i32, 2i32], [3i32, 4i32]] }
        ");
        let r = call!(j, "IMP_pairs__i32_0"(5i32) -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[2, 2][..], &[5, 5, 5, 5][..]));
        let a = ImpArray::vec(vec![1i32, 2]);
        let b = ImpArray::vec(vec![3i32, 4]);
        let r = call!(j, "IMP_st__i32_n__i32_n"(arr a, arr b) -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[2, 2][..], &[1, 2, 3, 4][..]));
        let e = || ImpArray::vec(Vec::<i32>::new());
        let r = call!(j, "IMP_st__i32_n__i32_n"(arr e(), arr e()) -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[2, 0][..], &[][..]));
        let a = ImpArray::scalar(7i32);
        let r = call!(j, "IMP_m__i32_0__i32_d0_s"(1i32, arr a) -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[2][..], &[1, 7][..]));
        let r = call!(j, "IMP_nest__void"() -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[2, 2][..], &[1, 2, 3, 4][..]));
    }

    /// `[a, b]` of two vectors whose lengths `typecheck::type_infer` does not relate, compiled with
    /// `ctx`.
    fn stack(ctx: Ctx, a: Vec<i32>, b: Vec<i32>) -> (Vec<usize>, Vec<i32>) {
        let j = jit_with("fn st(i32[n] a, i32[m] b) -> i32[2,n] { [a, b] }", ctx);
        let (a, b) = (ImpArray::vec(a), ImpArray::vec(b));
        parts(call!(j, "IMP_st__i32_n__i32_m"(arr a, arr b) -> arr i32))
    }

    /// With `ctx.checks`, literal elements of different shapes abort with `CellShape`.
    #[test]
    fn literal_cell_shape_aborts() {
        assert_aborts(
            concat!(module_path!(), "::literal_cell_shape_aborts"),
            "<input>:1: cell of shape [3] where shape [2] was expected",
            || {
                stack(checked(), vec![1, 2], vec![3, 4, 5]);
            },
        );
    }

    /// Without `ctx.checks` there is no check: here the first element's length is copied.
    #[test]
    fn literal_cell_shape_unchecked() {
        let r = stack(Ctx::new("IMPtest"), vec![1, 2], vec![3, 4, 5]);
        assert_eq!(r, (vec![2, 2], vec![1, 2, 3, 4]));
    }

    /// With `ctx.checks`, a rank difference aborts before any extent is read: a scalar first
    /// element next to a vector.
    #[test]
    fn literal_cell_rank_aborts() {
        assert_aborts(
            concat!(module_path!(), "::literal_cell_rank_aborts"),
            "<input>:1: cell of shape [1] where shape [] was expected",
            || {
                let j = jit_with("fn m(i32 x, i32[d:s] a) -> i32[2] { [x, a] }", checked());
                let a = ImpArray::vec(vec![7i32]);
                call!(j, "IMP_m__i32_0__i32_d0_s"(1i32, arr a) -> arr i32);
            },
        );
    }

    #[test]
    fn dim_and_shape() {
        let j = jit("
            fn d(i32[d:s] a) -> usize { @dimA(a) }
            fn s(i32[d:t] a) -> usize[d] { @shapeA(a) }
        ");
        let a = ImpArray::new(vec![2, 3], vec![0i32; 6]);
        assert_eq!(call!(j, "IMP_d__i32_d0_s"(arr a) -> usize), 2);
        let a = ImpArray::new(vec![2, 0, 4], Vec::<i32>::new());
        let shape = call!(j, "IMP_s__i32_d0_t"(arr a) -> arr usize);
        assert_eq!((shape.shape(), shape.data()), (&[3][..], &[2, 0, 4][..]));
    }

    /// Row-major selection, of `f64`s and of `bool`s (one byte each).
    #[test]
    fn selection() {
        let j = jit("
            fn sel(usize[d] i, f64[d:t] a) -> f64 { @selVxA(i, a) }
            fn first(bool[_] a) -> bool { @selVxA([2], a) }
        ");
        for (i, expect) in [
            ([0usize, 0], 0.0),
            ([0, 2], 2.0),
            ([1, 0], 3.0),
            ([1, 2], 5.0),
        ] {
            let a = ImpArray::new(vec![2, 3], vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
            let i = ImpArray::vec(i.to_vec());
            let r = call!(j, "IMP_sel__usize_d__f64_d0_t"(arr i, arr a) -> f64);
            assert_eq!(r, expect);
        }
        let a = ImpArray::vec(vec![false, false, true, false]);
        assert!(call!(j, "IMP_first__bool_X"(arr a) -> bool));
    }

    /// `@setVxAxS` on any rank, including 0, and on `bool`s (one byte each). An operand that
    /// the host still holds keeps its value and its own buffers.
    #[test]
    fn set() {
        let src = "
            fn set(usize[d] i, i32[d:t] a, i32 s) -> i32[d:t] { @setVxAxS(i, a, s) }
            fn flag(bool[n] a) -> bool[n] { @setVxAxS([1], a, true) }
            fn scalar(i32 x) -> i32 { @setVxAxS([], x, 9i32) }
        ";
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(src, ctx);
            for (shape, i, flat) in [
                (vec![], vec![], 0),
                (vec![6], vec![5usize], 5),
                (vec![2, 3], vec![1, 0], 3),
                (vec![1, 2, 3], vec![0, 1, 2], 5),
            ] {
                let len = shape.iter().product::<usize>();
                let data: Vec<i32> = (0..len as i32).collect();
                let mut expect = data.clone();
                expect[flat] = -1;
                // Kept by the host the operand is copied, handed over it is updated in place.
                for kept in [true, false] {
                    let a = ImpArray::new(shape.clone(), data.clone());
                    let held = kept.then(|| a.clone());
                    let buffer = a.data().as_ptr();
                    let i = ImpArray::vec(i.clone());
                    let r = call!(j,
                        "IMP_set__usize_d__i32_d0_t__i32_0"(arr i, arr a, -1i32) -> arr i32);
                    assert_eq!((r.shape(), r.data()), (&shape[..], &expect[..]));
                    assert_eq!(r.data().as_ptr() == buffer, !kept);
                    if let Some(a) = held {
                        assert_eq!((a.shape(), a.data()), (&shape[..], &data[..]));
                    }
                }
            }

            let a = ImpArray::vec(vec![false; 3]);
            let r = call!(j, "IMP_flag__bool_n"(arr a) -> arr bool);
            assert_eq!(r.data(), &[false, true, false]);

            assert_eq!(call!(j, "IMP_scalar__i32_0"(1i32) -> i32), 9);
        }
    }

    /// `let a[i] = s;` calls the module's `set`, chosen by the shapes, and shadows `a`: a name
    /// bound to the old value keeps it.
    #[test]
    fn indexed_let_calls_set() {
        let j = jit("
            fn set(usize[1] i, i32[n] a, i32 s) -> i32[n] { @setVxAxS(i, a, s) }
            fn set(usize i, i32[n] a, i32 s) -> i32[n] { @setVxAxS([i], a, s) }
            fn f(i32[n] a) -> i32[2,n] {
                let b = a;
                let a[[0]] = 7i32;
                let a[2] = 8i32;
                [a, b]
            }
        ");
        let a = ImpArray::vec(vec![1i32, 2, 3]);
        let r = call!(j, "IMP_f__i32_n"(arr a) -> arr i32);
        assert_eq!(
            (r.shape(), r.data()),
            (&[2, 3][..], &[7, 2, 8, 1, 2, 3][..])
        );
    }

    /// Calls `@setVxAxS` with `ctx.checks` on a `[2, 3]` array with the index `i`.
    fn set_at(i: Vec<usize>) {
        let j = jit_with(
            "fn set(usize[d] i, i32[e:t] a) -> i32[e:t] { @setVxAxS(i, a, 1i32) }",
            checked(),
        );
        let i = ImpArray::vec(i);
        let a = ImpArray::new(vec![2, 3], vec![0; 6]);
        call!(j, "IMP_set__usize_d__i32_e0_t"(arr i, arr a) -> arr i32);
    }

    /// With `ctx.checks`, an index outside the shape aborts.
    #[test]
    fn set_out_of_bounds_aborts() {
        assert_aborts(
            concat!(module_path!(), "::set_out_of_bounds_aborts"),
            "<input>:1: index [0, 3] out of bounds for shape [2, 3]",
            || set_at(vec![0, 3]),
        );
    }

    /// With `ctx.checks`, an index of the wrong length aborts.
    #[test]
    fn set_with_a_short_index_aborts() {
        assert_aborts(
            concat!(module_path!(), "::set_with_a_short_index_aborts"),
            "<input>:1: index [1] out of bounds for shape [2, 3]",
            || set_at(vec![1]),
        );
    }

    /// The data and the shape are new.
    #[test]
    fn reshape() {
        let j = jit("fn r(usize[2] s, i32[d:t] a) -> i32[2:s] { @reshapeVxA(s, a) }");
        let s = ImpArray::vec(vec![3usize, 2]);
        let a = ImpArray::vec(vec![1, 2, 3, 4, 5, 6]);
        let r = call!(j, "IMP_r__usize_2__i32_d0_t"(arr s, arr a.clone()) -> arr i32);
        assert_eq!(
            (r.shape(), r.data()),
            (&[3, 2][..], &[1, 2, 3, 4, 5, 6][..])
        );
        // The result's buffers are new, and `a` keeps its own.
        assert_eq!(a.data(), &[1, 2, 3, 4, 5, 6][..]);
    }

    const TAKE_DROP: &str = "
        fn t(usize n, i32[_] v) -> i32[n] { @takeSxV(n, v) }
        fn d(usize n, f64[_] v) -> f64[o] { let r = @dropSxV(n, v); let o = @selVxA([0], @shapeA(r)); r }
    ";

    /// Calls `t` (`drop` false) or `d` of `TAKE_DROP` on `n` and `v`.
    fn take_drop<T: Copy>(ctx: Ctx, drop: bool, n: usize, v: Vec<T>) -> (Vec<usize>, Vec<T>) {
        let j = jit_with(TAKE_DROP, ctx);
        let name = if drop {
            "IMP_d__usize_0__f64_X"
        } else {
            "IMP_t__usize_0__i32_X"
        };
        let v = ImpArray::vec(v);
        parts(call!(j, name(n, arr v) -> arr T))
    }

    /// The result is a new vector, also when it is empty.
    #[test]
    fn take_and_drop() {
        for (n, expect) in [(0, &[][..]), (2, &[1, 2][..]), (3, &[1, 2, 3][..])] {
            let r = take_drop(Ctx::new("IMPtest"), false, n, vec![1i32, 2, 3]);
            assert_eq!(r, (vec![expect.len()], expect.to_vec()));
        }
        for (n, expect) in [
            (0, &[1.0, 2.0, 3.0][..]),
            (1, &[2.0, 3.0][..]),
            (3, &[][..]),
        ] {
            let r = take_drop(Ctx::new("IMPtest"), true, n, vec![1.0f64, 2.0, 3.0]);
            assert_eq!(r, (vec![expect.len()], expect.to_vec()));
        }
        let r = take_drop(checked(), true, 0, Vec::<f64>::new());
        assert_eq!(r, (vec![0], vec![]));
    }

    /// With `ctx.checks`, a count above the length aborts with `OutOfBounds`.
    #[test]
    fn take_past_the_end_aborts() {
        assert_aborts(
            concat!(module_path!(), "::take_past_the_end_aborts"),
            "<input>:2: index [4] out of bounds for shape [3]",
            || {
                take_drop(checked(), false, 4, vec![1i32, 2, 3]);
            },
        );
    }

    /// Also for `@dropSxV`, and on an empty vector.
    #[test]
    fn drop_past_the_end_aborts() {
        assert_aborts(
            concat!(module_path!(), "::drop_past_the_end_aborts"),
            "<input>:3: index [1] out of bounds for shape [0]",
            || {
                take_drop(checked(), true, 1, Vec::<f64>::new());
            },
        );
    }

    /// A scalar argument is boxed for an any-rank parameter, and the result, which typing
    /// proves scalar, is unboxed; a scalar branch of a `Cond` is boxed for an array result.
    #[test]
    fn boxing_and_unboxing() {
        let j = jit("
            fn id(i32[d:s] a) -> i32[d:s] { a }
            fn f(i32 x) -> i32 { id(x) }
            fn c(bool b, i32 x, i32[d:s] a) -> i32[d:s] { if b { x } else { a } }
        ");
        assert_eq!(call!(j, "IMP_f__i32_0"(-5i32) -> i32), -5);
        let a = ImpArray::vec(vec![1, 2]);
        let r = call!(j, "IMP_c__bool_0__i32_0__i32_d0_s"(true, 7i32, arr a) -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[][..], &[7][..]));
        let a = ImpArray::vec(vec![1, 2]);
        let r = call!(j, "IMP_c__bool_0__i32_0__i32_d0_s"(false, 7i32, arr a) -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[2][..], &[1, 2][..]));
    }

    /// A thunk returns the body's descriptor unchanged, so the result of `id` on a clone shares
    /// the original's shape and data, and dropping it leaves the original readable.
    #[test]
    fn result_of_a_cloned_argument() {
        let j = jit("fn id(i32[d:s] a) -> i32[d:s] { a }");
        let a = ImpArray::vec(vec![1i32, 2, 3]);
        let r = call!(j, "IMP_id__i32_d0_s"(arr a.clone()) -> arr i32);
        assert_eq!((r.shape(), r.data()), (&[3][..], &[1, 2, 3][..]));
        // The shape lies inside the descriptor, so this is one descriptor.
        assert_eq!(r.shape().as_ptr(), a.shape().as_ptr());
        assert_eq!(r.data().as_ptr(), a.data().as_ptr());
        drop(r);
        assert_eq!((a.shape(), a.data()), (&[3][..], &[1, 2, 3][..]));
    }

    /// A thunk stores an array field of a tuple result as the body's descriptor, unchanged.
    #[test]
    fn tuple_field_of_a_cloned_argument() {
        let j = jit("fn f(i32[n] a) -> (i32[n], i32) { (a, 1i32) }");
        let a = ImpArray::vec(vec![1i32, 2, 3]);
        let (r, one) = call!(j, "IMP_f__i32_n"(arr a.clone()) -> (arr i32, i32));
        assert_eq!((r.shape(), r.data(), one), (&[3][..], &[1, 2, 3][..], 1));
        // The shape lies inside the descriptor, so this is one descriptor.
        assert_eq!(r.shape().as_ptr(), a.shape().as_ptr());
    }

    unsafe extern "C" {
        fn free(p: *mut std::ffi::c_void);
    }

    /// Compiles `src` and runs `call`, which returns the descriptor of an array, then releases
    /// it and frees its data buffer again. glibc, or ASan under `imp_asan`, aborts on that double
    /// free, so the test aborts exactly when `release` freed the buffer. The `Jit` stays alive, so
    /// that dropping it does not disturb the allocator in between.
    fn assert_data_freed(test: &str, src: &str, call: impl FnOnce(&Jit) -> NonNull<Desc>) {
        let report = if cfg!(imp_asan) {
            "double-free"
        } else {
            "double free"
        };
        assert_aborts(test, report, || unsafe {
            let j = jit(src);
            let desc = call(&j);
            let data = (*desc.as_ptr()).data;
            Desc::release(desc);
            free(data);
        });
    }

    /// The last release of a scalar boxed by IMP frees its data.
    #[test]
    fn boxed_scalar_is_freed() {
        let test = concat!(module_path!(), "::boxed_scalar_is_freed");
        let src = "fn c(i32 x, i32[d:s] a) -> i32[d:s] { if true { x } else { a } }";
        assert_data_freed(test, src, |j| {
            let a = ImpArray::vec(vec![1i32]);
            call!(j, "IMP_c__i32_0__i32_d0_s"(7i32, arr a) -> NonNull<Desc>)
        });
    }

    /// `[]` from IMP has a non-null data buffer of length 0 (`imp.alloc` never asks for 0
    /// bytes), which the last release frees too.
    #[test]
    fn empty_array_is_freed() {
        let test = concat!(module_path!(), "::empty_array_is_freed");
        assert_data_freed(
            test,
            "fn e() -> usize[0] { [] }",
            |j| call!(j, "IMP_e__void"() -> NonNull<Desc>),
        );
    }

    const SEL: &str = "
        fn sel(usize[d] i, i32[d:t] a) -> i32 { @selVxA(i, a) }
    ";

    /// Calls `SEL` on a `[2, 3]` array with the index `i`.
    fn sel_at(ctx: Ctx, i: Vec<usize>) -> i32 {
        let j = jit_with(SEL, ctx);
        let a = ImpArray::new(vec![2, 3], vec![0; 6]);
        let i = ImpArray::vec(i);
        call!(j, "IMP_sel__usize_d__i32_d0_t"(arr i, arr a) -> i32)
    }

    /// Without `ctx.checks`, the index `[2, 0]` reads past the data of a `[2, 3]` array, which ASan
    /// reports. This fails if the JIT code is not instrumented.
    #[cfg(imp_asan)]
    #[test]
    fn asan_reports_an_invalid_read() {
        assert_aborts(
            concat!(module_path!(), "::asan_reports_an_invalid_read"),
            "heap-buffer-overflow",
            || {
                sel_at(Ctx::new("IMPtest"), vec![2, 0]);
            },
        );
    }

    /// With `ctx.checks`, an index outside the shape aborts with the `Let`'s line.
    #[test]
    fn out_of_bounds_selection_aborts() {
        assert_aborts(
            concat!(module_path!(), "::out_of_bounds_selection_aborts"),
            "<input>:2: index [2, 0] out of bounds for shape [2, 3]",
            || {
                sel_at(checked(), vec![2, 0]);
            },
        );
    }

    /// With `ctx.checks`, an index of the wrong length aborts too.
    #[test]
    fn selection_with_a_short_index_aborts() {
        assert_aborts(
            concat!(module_path!(), "::selection_with_a_short_index_aborts"),
            "<input>:2: index [1] out of bounds for shape [2, 3]",
            || {
                sel_at(checked(), vec![1]);
            },
        );
    }

    const RESHAPE: &str = "fn r(usize[2] s, i32[d:t] a) -> i32[2:s] { @reshapeVxA(s, a) }";

    /// With `ctx.checks`, a reshape that changes the element count aborts.
    #[test]
    fn reshape_count_aborts() {
        assert_aborts(
            concat!(module_path!(), "::reshape_count_aborts"),
            "<input>:1: cannot reshape shape [4] to shape [3, 2]: element counts differ",
            || {
                let j = jit_with(RESHAPE, checked());
                let s = ImpArray::vec(vec![3usize, 2]);
                let a = ImpArray::vec(vec![1, 2, 3, 4]);
                call!(j, "IMP_r__usize_2__i32_d0_t"(arr s, arr a) -> arr i32);
            },
        );
    }

    /// An element count that overflows `usize` does not wrap around to the array's count.
    #[test]
    fn reshape_count_saturates() {
        assert_aborts(
            concat!(module_path!(), "::reshape_count_saturates"),
            "element counts differ",
            || {
                let j = jit_with(RESHAPE, checked());
                // 2^32 * 2^32 wraps to 0, the count of the empty array.
                let s = ImpArray::vec(vec![1usize << 32, 1 << 32]);
                let a = ImpArray::vec(Vec::<i32>::new());
                call!(j, "IMP_r__usize_2__i32_d0_t"(arr s, arr a) -> arr i32);
            },
        );
    }

    /// `@shapeA` of an array whose rank is far too large: a valid byte count that `malloc`
    /// cannot satisfy fails with `AllocFailed`, one that overflows with `AllocOverflow`.
    fn shape_of_rank(dim: usize) {
        let j = jit("fn s(i32[d:t] a) -> usize[d] { @shapeA(a) }");
        let fake = malformed_desc([0]);
        // Claims extents that are not there; the allocation fails before they are read.
        unsafe { (*fake.as_ptr()).dim = dim };
        call!(j, "IMP_s__i32_d0_t"(fake) -> arr usize);
    }

    /// An array literal counts one array and one buffer, which the host frees; passing an array
    /// through counts nothing. The return type of `id` names a body variable, `let o = 2;`,
    /// because naming the extent of `a` would allocate and change the counts.
    #[test]
    #[cfg(debug_assertions)]
    fn arrays_are_counted() {
        use imp::stats;
        let j = jit("
            fn lit() -> i32[2] { [1i32, 2i32] }
            fn id(i32[_] a) -> i32[o] { let o = 2; a }
        ");
        let a = ImpArray::vec(vec![1i32, 2]);
        let before = (stats::live(), stats::live_buffers());
        stats::reset();
        assert_eq!(stats::live(), before.0);
        let l = call!(j, "IMP_lit__void"() -> arr i32);
        assert_eq!((stats::get().allocated, stats::get().freed), (1, 0));
        assert_eq!(
            (stats::live(), stats::live_buffers()),
            (before.0 + 1, before.1 + 1)
        );
        drop(l);
        assert_eq!((stats::get().allocated, stats::get().freed), (1, 1));
        assert_eq!((stats::live(), stats::live_buffers()), before);

        stats::reset();
        let a = call!(j, "IMP_id__i32_X"(arr a) -> arr i32);
        assert_eq!(stats::get(), stats::Stats::default());
        assert_eq!(a.data(), [1, 2]);
    }

    #[test]
    fn allocation_failure_aborts() {
        assert_aborts(
            concat!(module_path!(), "::allocation_failure_aborts"),
            "allocation of 9223372036854775808 bytes failed",
            || shape_of_rank(1 << 60),
        );
    }

    #[test]
    fn allocation_size_overflow_aborts() {
        assert_aborts(
            concat!(module_path!(), "::allocation_size_overflow_aborts"),
            "allocation of 4611686018427387904 elements of 8 bytes overflows usize",
            || shape_of_rank(1 << 62),
        );
    }

    /// Intrinsic declarations for the tests below: one per row of the call table and per
    /// instruction group.
    const INTRINSICS: &str = r#"
        intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";
        intrinsic fn pow(f64, f64) -> f64 = "llvm.pow";
        intrinsic fn max(u32, u32) -> u32 = "llvm.umax";
        intrinsic fn choose(bool, f64, f64) -> f64 = "select";
        intrinsic fn < (i32, i32) -> bool = "icmp slt";
        intrinsic fn ult(i32, i32) -> bool = "icmp ult";
        intrinsic fn olt(f64, f64) -> bool = "fcmp olt";
        intrinsic fn une(f64, f64) -> bool = "fcmp une";
        intrinsic fn tof64(i32) -> f64 = "sitofp";
        intrinsic fn utof64(u32) -> f64 = "uitofp";
        intrinsic fn tou32(f64) -> u32 = "llvm.fptoui.sat";
        intrinsic fn - (f64) -> f64 = "fneg";
        intrinsic fn - (i32, i32) -> i32 = "sub";
        intrinsic fn shl(u32, u32) -> u32 = "shl";
        intrinsic fn widen(u32) -> u64 = "zext";
        intrinsic fn bits(f32) -> u32 = "bitcast";
        fn tobool(f64 x) -> bool { @neSxS(x, 0f64) }
        fn sqrt16() -> f64 { sqrt(16f64) }
        fn pow_lit() -> f64 { pow(2f64, 10f64) }
        fn max_lit() -> u32 { max(3u32, 7u32) }
        fn choose_lit() -> f64 { choose(true, 1f64, 2f64) }
        fn lt_lit() -> bool { -1i32 < 0i32 }
        fn tof64_lit() -> f64 { tof64(-3i32) }
        fn utof64_lit() -> f64 { utof64(4000000000u32) }
        fn tou32_lit() -> u32 { tou32(-1.5f64) }
        fn sqrt_neg() -> f64 { sqrt(-1f64) }
    "#;

    /// Every intrinsic call form that IMP literals can express.
    #[test]
    fn intrinsic_call_table() {
        let j = jit(INTRINSICS);
        assert_eq!(call!(j, "IMP_sqrt16__void"() -> f64), 4.0);
        assert_eq!(call!(j, "IMP_pow_lit__void"() -> f64), 1024.0);
        assert_eq!(call!(j, "IMP_max_lit__void"() -> u32), 7);
        assert_eq!(call!(j, "IMP_choose_lit__void"() -> f64), 1.0);
        assert!(call!(j, "IMP_lt_lit__void"() -> bool));
        assert_eq!(call!(j, "IMP_tof64_lit__void"() -> f64), -3.0);
        assert_eq!(call!(j, "IMP_utof64_lit__void"() -> f64), 4000000000.0);
        assert_eq!(call!(j, "IMP_tou32_lit__void"() -> u32), 0);
        assert!(call!(j, "IMP_sqrt_neg__void"() -> f64).is_nan());
        assert!(!call!(j, "IMP_tobool__f64_0"(0.0f64) -> bool));
        assert!(call!(j, "IMP_tobool__f64_0"(5.0f64) -> bool));
        // `x != 0.0` is `fcmp une`, so NaN is true.
        assert!(call!(j, "IMP_tobool__f64_0"(f64::NAN) -> bool));
    }

    /// One test per instruction group, called with run-time arguments.
    #[test]
    fn intrinsic_instruction_groups() {
        let j = jit(INTRINSICS);
        unsafe {
            let sub = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_sub__i32_0__i32_0");
            assert_eq!(sub.call(3, 5), -2);
            let shl = j.get::<unsafe extern "C" fn(u32, u32) -> u32>("IMP_shl__u32_0__u32_0");
            assert_eq!(shl.call(3, 4), 48);
            let neg = j.get::<unsafe extern "C" fn(f64) -> f64>("IMP_neg__f64_0");
            assert_eq!(neg.call(2.5), -2.5);
            let widen = j.get::<unsafe extern "C" fn(u32) -> u64>("IMP_widen__u32_0");
            assert_eq!(widen.call(u32::MAX), u32::MAX as u64);
            let bits = j.get::<unsafe extern "C" fn(f32) -> u32>("IMP_bits__f32_0");
            assert_eq!(bits.call(1.0), 1.0f32.to_bits());
            let ult = j.get::<unsafe extern "C" fn(i32, i32) -> bool>("IMP_ult__i32_0__i32_0");
            assert!(!ult.call(-1, 0));
            assert!(ult.call(0, -1));
            let olt = j.get::<unsafe extern "C" fn(f64, f64) -> bool>("IMP_olt__f64_0__f64_0");
            assert!(olt.call(1.0, 2.0));
            assert!(!olt.call(f64::NAN, 2.0));
            let une = j.get::<unsafe extern "C" fn(f64, f64) -> bool>("IMP_une__f64_0__f64_0");
            assert!(une.call(f64::NAN, 2.0));
            let choose = j.get::<unsafe extern "C" fn(bool, f64, f64) -> f64>(
                "IMP_choose__bool_0__f64_0__f64_0",
            );
            assert_eq!(choose.call(false, 1.0, 2.0), 2.0);
            let tou32 = j.get::<unsafe extern "C" fn(f64) -> u32>("IMP_tou32__f64_0");
            assert_eq!(tou32.call(1e20), u32::MAX);
            assert_eq!(tou32.call(f64::NAN), 0);
        }
    }

    /// A call on an AUD argument goes through the dispatch wrapper, which selects the
    /// intrinsic instance on a rank-0 argument and the array overload otherwise.
    #[test]
    fn intrinsic_dispatch_on_an_aud_argument() {
        let j = jit("
            intrinsic fn sqrt(f64) -> f64 = \"llvm.sqrt\";
            fn sqrt(f64[d>0:shp] a) -> f64[d>0:shp] { [sqrt(@selVxA(iv, a)) : iv < shp] }
            fn g(f64[d:shp] a) -> f64[d:shp] { sqrt(a) }
        ");
        let scalar = ImpArray::new(vec![], vec![4.0f64]);
        let r = call!(j, "IMP_g__f64_d0_shp"(arr scalar) -> arr f64);
        assert_eq!(r.data(), &[2.0]);
        let vector = ImpArray::vec(vec![4.0f64, 9.0]);
        let r = call!(j, "IMP_g__f64_d0_shp"(arr vector) -> arr f64);
        assert_eq!(r.data(), &[2.0, 3.0]);
    }

    /// The emitted `retain` and `release`, seen through `imp::stats`.
    #[cfg(debug_assertions)]
    mod counting {
        use imp::{ImpArray, stats};
        use rstest::rstest;

        use crate::prelude::*;
        use crate::{
            codegen::llvm::test_jit::{Jit, call, jit, jit_program},
            test_util::counted,
        };

        /// `src` with `ops` on `var`, or on its component `elem`, at the end of its first fundef,
        /// after what `refcount` inserted. Its parameters are made owned, so that the thunk does
        /// not release them as well.
        fn with_counting(src: &str, var: &str, elem: Option<usize>, ops: &[RefCountOp]) -> Jit {
            let mut p = counted(src);
            let f = &mut p.fundefs[FundefId::new(0)];
            f.ownership.fill(Ownership::Owned);
            let (var, _) = (f.vars.iter_enumerated())
                .find(|(_, info)| info.name.is_some_and(|n| n.as_str() == var))
                .unwrap();
            let place = Place { var, elem };
            let stmts = ops.iter().map(|&op| RefCount { op, place });
            f.body.stmts.extend(stmts.map(Stmt::RefCount));
            jit_program(&p)
        }

        /// `release` on the last reference frees a host `Vec`'s array.
        #[test]
        fn release_frees_a_host_array() {
            use RefCountOp::{Release, Retain};
            let src = "fn f(i32[3] a) -> i32 { 1i32 }";
            for ops in [&[Release][..], &[Retain, Release, Release]] {
                let j = with_counting(src, "a", None, ops);
                let before = (stats::live(), stats::live_buffers());
                let a = ImpArray::vec(vec![1i32, 2, 3]);
                assert_eq!(call!(j, "IMP_f__i32_3"(arr a) -> i32), 1);
                assert_eq!((stats::live(), stats::live_buffers()), before);
            }
        }

        /// An empty host array has a null data pointer: `release` frees its descriptor and counts
        /// no buffer.
        #[test]
        fn release_frees_an_empty_host_array() {
            let src = "fn f(i32[0] a) -> i32 { 1i32 }";
            let j = with_counting(src, "a", None, &[RefCountOp::Release]);
            let before = (stats::live(), stats::live_buffers());
            let a = ImpArray::vec(Vec::<i32>::new());
            assert_eq!(call!(j, "IMP_f__i32_0"(arr a) -> i32), 1);
            assert_eq!((stats::live(), stats::live_buffers()), before);
        }

        /// `retain a; release a;` leaves the array alive, with its one reference.
        #[test]
        fn retain_then_release_keeps_the_array() {
            use RefCountOp::{Release, Retain};
            let src = "fn f(i32[3] a) -> i32[3] { a }";
            let j = with_counting(src, "a", None, &[Retain, Release]);
            let before = stats::live();
            let a = ImpArray::vec(vec![1i32, 2, 3]);
            let r = call!(j, "IMP_f__i32_3"(arr a) -> arr i32);
            assert_eq!(r.data(), &[1, 2, 3]);
            assert_eq!(stats::live(), before + 1);
            drop(r);
            assert_eq!(stats::live(), before);
        }

        /// The `release t.0;` of an unused tuple frees the component's descriptor and the buffer
        /// that IMP allocated.
        #[test]
        fn an_unused_tuple_component_is_released() {
            let j = jit("fn f(i32 x) -> i32 { let t = ([x, x], x); x }");
            let before = (stats::live(), stats::live_buffers());
            assert_eq!(call!(j, "IMP_f__i32_0"(7i32) -> i32), 7);
            assert_eq!((stats::live(), stats::live_buffers()), before);
        }

        /// What `update_counters` calls. `once` sets every element of its array once, in a
        /// `while`.
        const UPDATES: &str = "
            fn + (i32 a, i32 b) -> i32 { @addSxS(a, b) }
            fn + (usize a, usize b) -> usize { @addSxS(a, b) }
            fn < (usize a, usize b) -> bool { @ltSxS(a, b) }
            fn set(usize i, i32[n] arr, i32 s) -> i32[n] { @setVxAxS([i], arr, s) }
            fn sel(usize i, i32[n] arr) -> i32 { @selVxA([i], arr) }
            fn incr(i32[n] a) -> i32[n] { let a[0] = a[0] + 1i32; a }
            fn both(i32[n] a) -> (i32[n], i32[n]) { let b = set(0, a, 9i32); (a, b) }
            fn f(i32[n] a, i32[n] b) -> i32 { let c = set(0, a, 9i32); c[0] + b[0] }
            fn g(i32[n] x) -> i32 { f(x, x) }
            fn h(i32[n] a) -> i32 { let b = a; let c = set(0, b, 9i32); c[0] + a[0] }
            fn once(i32[n] a) -> i32[n] {
                let (_, b) = while((0usize, a), |(i, s)| i < n, |(i, s)| (i + 1, set(i, s, 7i32)));
                b
            }
            fn dup(i32[n] a) -> (i32[n], i32[n]) { (a, a) }
        ";

        /// One call of a fundef of `UPDATES`, which hands `a` over. Returns the elements of the
        /// result, those of a pair one after the other.
        type Host = fn(&Jit, ImpArray<i32>) -> Vec<i32>;

        fn call_incr(j: &Jit, a: ImpArray<i32>) -> Vec<i32> {
            let r = call!(j, "IMP_incr__i32_n"(arr a) -> arr i32);
            r.data().to_vec()
        }

        fn call_both(j: &Jit, a: ImpArray<i32>) -> Vec<i32> {
            let (x, y) = call!(j, "IMP_both__i32_n"(arr a) -> (arr i32, arr i32));
            [x.data(), y.data()].concat()
        }

        fn call_g(j: &Jit, a: ImpArray<i32>) -> Vec<i32> {
            vec![call!(j, "IMP_g__i32_n"(arr a) -> i32)]
        }

        fn call_h(j: &Jit, a: ImpArray<i32>) -> Vec<i32> {
            vec![call!(j, "IMP_h__i32_n"(arr a) -> i32)]
        }

        /// `f(a.clone(), a)`.
        fn call_f(j: &Jit, a: ImpArray<i32>) -> Vec<i32> {
            vec![call!(j, "IMP_f__i32_n__i32_n"(arr a.clone(), arr a) -> i32)]
        }

        fn call_once(j: &Jit, a: ImpArray<i32>) -> Vec<i32> {
            let r = call!(j, "IMP_once__i32_n"(arr a) -> arr i32);
            r.data().to_vec()
        }

        fn call_dup(j: &Jit, a: ImpArray<i32>) -> Vec<i32> {
            let (x, y) = call!(j, "IMP_dup__i32_n"(arr a) -> (arr i32, arr i32));
            [x.data(), y.data()].concat()
        }

        /// Each call overwrites its array if it holds the only reference and copies it if not,
        /// and leaves no array once the host has dropped its handles. `kept` passes a clone.
        /// The array is `[1, 2]`, and `expect` is what the call returns.
        #[rstest]
        #[case::incr(call_incr, false, &[2, 2], 1, 0)]
        #[case::incr_kept(call_incr, true, &[2, 2], 0, 1)]
        #[case::both(call_both, false, &[1, 2, 9, 2], 0, 1)]
        #[case::g(call_g, false, &[10], 0, 1)]
        #[case::h(call_h, false, &[10], 0, 1)]
        #[case::f_shared(call_f, false, &[10], 0, 1)]
        #[case::once(call_once, false, &[7, 7], 2, 0)]
        #[case::once_kept(call_once, true, &[7, 7], 1, 1)]
        #[case::dup(call_dup, false, &[1, 2, 1, 2], 0, 0)]
        fn update_counters(
            #[case] host: Host,
            #[case] kept: bool,
            #[case] expect: &[i32],
            #[case] in_place: usize,
            #[case] copied: usize,
        ) {
            let j = jit(UPDATES);
            let before = stats::live();
            let a = ImpArray::vec(vec![1i32, 2]);
            stats::reset();
            if kept {
                assert_eq!(host(&j, a.clone()), expect);
                assert_eq!(a.data(), [1, 2]);
                drop(a);
            } else {
                assert_eq!(host(&j, a), expect);
            }
            let stats = stats::get();
            assert_eq!(
                (stats.updates_in_place, stats.updates_copied),
                (in_place, copied)
            );
            assert_eq!(stats::live(), before);
        }

        /// `dup` retains its array, so the host gets two handles to it.
        #[test]
        fn an_array_returned_twice_is_two_handles() {
            let j = jit("fn dup(i32[n] a) -> (i32[n], i32[n]) { (a, a) }");
            let before = stats::live();
            let a = ImpArray::vec(vec![1i32, 2, 3]);
            let (x, y) = call!(j, "IMP_dup__i32_n"(arr a) -> (arr i32, arr i32));
            drop(x);
            assert_eq!(y.data(), &[1, 2, 3]);
            assert_eq!(stats::live(), before + 1);
            drop(y);
            assert_eq!(stats::live(), before);
        }
    }

    /// A scalar that is boxed for the array of `@setVxAxS`, or for a parameter that only reads,
    /// is freed.
    #[test]
    fn boxed_scalars_are_freed() {
        let j = jit("
            fn set(usize[0] i, i32 a) -> i32 { @setVxAxS(i, a, 5i32) }
            fn rank(i32[d:s] a) -> usize { @dimA(a) }
            fn f(i32 x) -> usize { rank(x) }
        ");
        let i = ImpArray::<usize>::vec(vec![]);
        assert_eq!(call!(j, "IMP_set__usize_0__i32_0"(arr i, 1i32) -> i32), 5);
        assert_eq!(call!(j, "IMP_f__i32_0"(1i32) -> usize), 0);
    }

    /// Freeing a `Vec`'s buffer writes no memory that LLVM can see, so shapes and other
    /// arrays survive it.
    #[test]
    fn free_vec_is_declared_with_its_attributes() {
        let ir = run_to_with(
            "fn f(i32 x) -> i32 { x }",
            Pass::Codegen(Codegen::Llvm),
            Ctx::new("IMPtest"),
        )
        .unwrap();
        let attributes = "nounwind memory(argmem: readwrite, inaccessiblemem: readwrite)";
        assert!(ir.contains("declare void @imp_rt_free_vec(ptr, "), "{ir}");
        assert!(ir.contains(attributes), "{ir}");
    }
}
