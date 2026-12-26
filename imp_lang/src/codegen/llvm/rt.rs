//! The runtime that `codegen::llvm`'s code calls: the declarations of `imp_rt_fail`,
//! `imp_rt_debug_print` (both in `imp::rt`) and libc `malloc`/`calloc`, the
//! `%ImpArrayRaw` type, the layout of `imp`'s descriptor, the module's two IR helpers,
//! `imp.alloc` and `imp.desc`, and the emission of a `usize` multiplication through the
//! `llvm.umul.with.overflow` intrinsic.

use imp::rt::FailKind;
use inkwell::{
    AddressSpace, IntPredicate,
    attributes::{Attribute, AttributeLoc},
    builder::Builder,
    context::Context,
    intrinsics::Intrinsic,
    module::{Linkage, Module},
    types::{IntType, StructType},
    values::{IntValue, PointerValue},
};

/// The name of the allocation helper.
pub(super) const ALLOC: &str = "imp.alloc";

/// `%ImpArrayRaw = type { iN len, iN dim, ptr shp, ptr data }`, `imp`'s `#[repr(C)]
/// ImpArrayRaw`. `len` is the element count, `dim` the rank.
pub(super) fn raw_type<'ctx>(context: &'ctx Context, usize_t: IntType<'ctx>) -> StructType<'ctx> {
    let raw_t = context.opaque_struct_type("ImpArrayRaw");
    let ptr_t = context.ptr_type(AddressSpace::default());
    raw_t.set_body(
        &[usize_t.into(), usize_t.into(), ptr_t.into(), ptr_t.into()],
        false,
    );
    raw_t
}

/// The name of the helper that allocates a descriptor.
pub(super) const DESC: &str = "imp.desc";

/// The header of `imp`'s `#[repr(C)] Desc`: `{ count, len, dim, data, vec_bytes, vec_align }`.
/// The `dim` extents of the shape follow it in the same block. An anonymous struct type, which
/// LLVM uniques.
pub(super) fn desc_type<'ctx>(context: &'ctx Context, usize_t: IntType<'ctx>) -> StructType<'ctx> {
    let ptr_t = context.ptr_type(AddressSpace::default());
    let word = usize_t.into();
    context.struct_type(&[word, word, word, ptr_t.into(), word, word], false)
}

/// The fields of a descriptor's header.
pub(super) const DESC_COUNT: u32 = 0;
pub(super) const DESC_LEN: u32 = 1;
pub(super) const DESC_DIM: u32 = 2;
pub(super) const DESC_DATA: u32 = 3;
pub(super) const DESC_VEC_BYTES: u32 = 4;
pub(super) const DESC_VEC_ALIGN: u32 = 5;

/// Emits `x * y` on `usize` through `llvm.umul.with.overflow` and returns `(product,
/// overflowed)`, the product wrapped and `overflowed` an `i1`.
pub(super) fn umul_with_overflow<'ctx>(
    b: &Builder<'ctx>,
    module: &Module<'ctx>,
    usize_t: IntType<'ctx>,
    x: IntValue<'ctx>,
    y: IntValue<'ctx>,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    with_overflow("llvm.umul", b, module, usize_t, x, y)
}

/// Emits `x op y` on `usize` through `<op>.with.overflow` (`llvm.uadd`, `llvm.umul`, declared
/// in `module` on first use) and returns the wrapped result and whether it overflowed, an `i1`.
pub(super) fn with_overflow<'ctx>(
    op: &str,
    b: &Builder<'ctx>,
    module: &Module<'ctx>,
    usize_t: IntType<'ctx>,
    x: IntValue<'ctx>,
    y: IntValue<'ctx>,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    let name = format!("{op}.with.overflow");
    let intrinsic = Intrinsic::find(&name)
        .and_then(|i| i.get_declaration(module, &[usize_t.into()]))
        .unwrap_or_else(|| panic!("LLVM has `{name}`"));
    let result = b
        .build_call(intrinsic, &[x.into(), y.into()], "")
        .unwrap()
        .try_as_basic_value()
        .unwrap_basic()
        .into_struct_value();
    let value = b.build_extract_value(result, 0, "").unwrap();
    let overflowed = b.build_extract_value(result, 1, "").unwrap();
    (value.into_int_value(), overflowed.into_int_value())
}

/// Declares the runtime functions that generated code calls and defines `imp.alloc` and
/// `imp.desc`.
/// `usize` is the target's pointer-sized integer; Rust's `bool` parameter is `i1 zeroext`.
pub(super) fn declare_runtime<'ctx>(
    context: &'ctx Context,
    module: &Module<'ctx>,
    usize_t: IntType<'ctx>,
) {
    let ptr_t = context.ptr_type(AddressSpace::default());
    let u32_t = context.i32_type();
    let bool_t = context.bool_type();
    let void_t = context.void_type();
    let attr =
        |name: &str| context.create_enum_attribute(Attribute::get_named_enum_kind_id(name), 0);

    // imp_rt_fail(kind, loc, loc_len, name, name_len, a, a_len, b, b_len) -> !
    let fail_t = void_t.fn_type(
        &[
            u32_t.into(),
            ptr_t.into(),
            usize_t.into(),
            ptr_t.into(),
            usize_t.into(),
            ptr_t.into(),
            usize_t.into(),
            ptr_t.into(),
            usize_t.into(),
        ],
        false,
    );
    let fail = module.add_function("imp_rt_fail", fail_t, None);
    fail.add_attribute(AttributeLoc::Function, attr("noreturn"));
    fail.add_attribute(AttributeLoc::Function, attr("cold"));

    // imp_rt_debug_print(header, header_len, tuple, n, vals)
    let print_t = void_t.fn_type(
        &[
            ptr_t.into(),
            usize_t.into(),
            bool_t.into(),
            usize_t.into(),
            ptr_t.into(),
        ],
        false,
    );
    let print = module.add_function("imp_rt_debug_print", print_t, None);
    print.add_attribute(AttributeLoc::Param(2), attr("zeroext"));

    module.add_function("malloc", ptr_t.fn_type(&[usize_t.into()], false), None);
    let calloc_t = ptr_t.fn_type(&[usize_t.into(), usize_t.into()], false);
    module.add_function("calloc", calloc_t, None);

    define_alloc(context, module, usize_t);
    define_desc(context, module, usize_t);
}

/// `ptr imp.alloc(iN count, iN elem_size, i1 zeroed)`: `count * elem_size` bytes from
/// `calloc` (zeroed) or `malloc`, at least 1, so that 0 is never passed. A byte count that
/// overflows fails with `AllocOverflow` (a: `[count, elem_size]`), a null result with
/// `AllocFailed` (a: `[bytes]`). Neither knows a source location.
fn define_alloc<'ctx>(context: &'ctx Context, module: &Module<'ctx>, usize_t: IntType<'ctx>) {
    let ptr_t = context.ptr_type(AddressSpace::default());
    let fn_t = ptr_t.fn_type(
        &[usize_t.into(), usize_t.into(), context.bool_type().into()],
        false,
    );
    let alloc = module.add_function(ALLOC, fn_t, Some(Linkage::Internal));
    let [count, size, zeroed] = [0, 1, 2].map(|i| alloc.get_nth_param(i).unwrap());
    let (count, size, zeroed) = (
        count.into_int_value(),
        size.into_int_value(),
        zeroed.into_int_value(),
    );
    let bb = |name| context.append_basic_block(alloc, name);
    let (entry, overflow, sized, calloc_bb, malloc_bb, done, null, ok) = (
        bb("entry"),
        bb("overflow"),
        bb("sized"),
        bb("calloc"),
        bb("malloc"),
        bb("done"),
        bb("null"),
        bb("ok"),
    );
    let b = context.create_builder();

    b.position_at_end(entry);
    // Two slots for the numbers that a failure reports.
    let numbers = b.build_alloca(usize_t.array_type(2), "numbers").unwrap();
    let (bytes, overflowed) = umul_with_overflow(&b, module, usize_t, count, size);
    b.build_conditional_branch(overflowed, overflow, sized)
        .unwrap();

    b.position_at_end(overflow);
    b.build_store(numbers, count).unwrap();
    let second = unsafe { b.build_gep(usize_t, numbers, &[usize_t.const_int(1, false)], "") };
    b.build_store(second.unwrap(), size).unwrap();
    call_fail(
        &b,
        module,
        usize_t,
        FailKind::AllocOverflow,
        None,
        None,
        (numbers, usize_t.const_int(2, false)),
        None,
    );

    b.position_at_end(sized);
    let is_zero = b
        .build_int_compare(IntPredicate::EQ, bytes, usize_t.const_zero(), "")
        .unwrap();
    let one = usize_t.const_int(1, false);
    let n = b.build_select(is_zero, one, bytes, "n").unwrap();
    b.build_conditional_branch(zeroed, calloc_bb, malloc_bb)
        .unwrap();

    b.position_at_end(calloc_bb);
    let calloc = module.get_function("calloc").unwrap();
    let zeroed_p = b.build_call(calloc, &[n.into(), one.into()], "").unwrap();
    b.build_unconditional_branch(done).unwrap();

    b.position_at_end(malloc_bb);
    let malloc = module.get_function("malloc").unwrap();
    let plain_p = b.build_call(malloc, &[n.into()], "").unwrap();
    b.build_unconditional_branch(done).unwrap();

    b.position_at_end(done);
    let p = b.build_phi(ptr_t, "p").unwrap();
    let zeroed_p = zeroed_p.try_as_basic_value().unwrap_basic();
    let plain_p = plain_p.try_as_basic_value().unwrap_basic();
    p.add_incoming(&[(&zeroed_p, calloc_bb), (&plain_p, malloc_bb)]);
    let p = p.as_basic_value().into_pointer_value();
    b.build_conditional_branch(b.build_is_null(p, "").unwrap(), null, ok)
        .unwrap();

    b.position_at_end(null);
    b.build_store(numbers, n).unwrap();
    call_fail(
        &b,
        module,
        usize_t,
        FailKind::AllocFailed,
        None,
        None,
        (numbers, one),
        None,
    );

    b.position_at_end(ok);
    b.build_return(Some(&p)).unwrap();
}

/// `ptr imp.desc(iN dim)`: a `malloc`ed descriptor of rank `dim` with count 1, whose data
/// buffer is freed with `free`. The caller stores `len`, `data` and the `dim` extents.
fn define_desc<'ctx>(context: &'ctx Context, module: &Module<'ctx>, usize_t: IntType<'ctx>) {
    let ptr_t = context.ptr_type(AddressSpace::default());
    let fn_t = ptr_t.fn_type(&[usize_t.into()], false);
    let function = module.add_function(DESC, fn_t, Some(Linkage::Internal));
    let dim = function.get_nth_param(0).unwrap().into_int_value();
    let b = context.create_builder();
    b.position_at_end(context.append_basic_block(function, "entry"));

    let desc_t = desc_type(context, usize_t);
    // The header is six words, and each extent one.
    let word = usize_t.const_int(u64::from(usize_t.get_bit_width() / 8), false);
    let header = usize_t.const_int(u64::from(desc_t.count_fields()), false);
    let words = b.build_int_add(header, dim, "words").unwrap();
    let alloc = module.get_function(ALLOC).unwrap();
    let zeroed = context.bool_type().const_zero();
    let desc = b
        .build_call(alloc, &[words.into(), word.into(), zeroed.into()], "desc")
        .unwrap()
        .try_as_basic_value()
        .unwrap_basic()
        .into_pointer_value();

    let fields = [
        (DESC_COUNT, usize_t.const_int(1, false)),
        (DESC_DIM, dim),
        (DESC_VEC_BYTES, usize_t.const_zero()),
        (DESC_VEC_ALIGN, usize_t.const_zero()),
    ];
    for (field, value) in fields {
        let ptr = b.build_struct_gep(desc_t, desc, field, "").unwrap();
        b.build_store(ptr, value).unwrap();
    }
    b.build_return(Some(&desc)).unwrap();
}

/// A pointer and a length: a string or a `usize` slice for `imp_rt_fail`.
pub(super) type Slice<'ctx> = (PointerValue<'ctx>, IntValue<'ctx>);

/// Emits a call of `imp_rt_fail` at the builder's position, then `unreachable`. A `None` for
/// `loc`, `name` or `b` passes a null pointer and 0; only `NoMatchingUdf` has a `name`.
pub(super) fn call_fail<'ctx>(
    builder: &Builder<'ctx>,
    module: &Module<'ctx>,
    usize_t: IntType<'ctx>,
    kind: FailKind,
    loc: Option<Slice<'ctx>>,
    name: Option<Slice<'ctx>>,
    a: Slice<'ctx>,
    b: Option<Slice<'ctx>>,
) {
    let context = usize_t.get_context();
    let none = (
        context.ptr_type(AddressSpace::default()).const_null(),
        usize_t.const_zero(),
    );
    let (loc, name, b) = (loc.unwrap_or(none), name.unwrap_or(none), b.unwrap_or(none));
    let kind = context.i32_type().const_int(kind as u64, false);
    let fail = module.get_function("imp_rt_fail").unwrap();
    let args = [
        kind.into(),
        loc.0.into(),
        loc.1.into(),
        name.0.into(),
        name.1.into(),
        a.0.into(),
        a.1.into(),
        b.0.into(),
        b.1.into(),
    ];
    builder.build_call(fail, &args, "").unwrap();
    builder.build_unreachable().unwrap();
}
