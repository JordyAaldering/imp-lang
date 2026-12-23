//! LLVM operations an intrinsic declaration may name, and the typing rules of instructions.
//!
//! This module is LLVM-free: opcodes, predicates, and scalar types are our own enums, so the
//! AST does not depend on inkwell. `codegen::llvm_op` maps them to LLVM.
//!
//! [`LlvmOp::parse`] implements the string grammar of an intrinsic declaration exactly: an
//! LLVM intrinsic name without type suffix (`llvm.` and more), an opcode, or `icmp <pred>` /
//! `fcmp <pred>` with one space. No flags and no surrounding spaces. After `llvm.` the name has
//! only letters, digits, `.` and `_`, in non-empty `.`-separated segments. [`Instr::check`] holds
//! LangRef's typing rules for the supported instructions, so no ill-typed instruction reaches
//! LLVM.

use std::fmt;

use thiserror::Error;
use ustr::Ustr;

use super::ty::BaseType;

/// A binary instruction opcode: integer, float, shift and bitwise operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    UDiv,
    SDiv,
    URem,
    SRem,
    FAdd,
    FSub,
    FMul,
    FDiv,
    FRem,
    Shl,
    LShr,
    AShr,
    And,
    Or,
    Xor,
}

/// A cast instruction opcode, including `bitcast`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CastOp {
    Trunc,
    ZExt,
    SExt,
    FPTrunc,
    FPExt,
    FPToUI,
    FPToSI,
    UIToFP,
    SIToFP,
    BitCast,
}

/// The predicate of an `icmp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntPred {
    Eq,
    Ne,
    Ugt,
    Uge,
    Ult,
    Ule,
    Sgt,
    Sge,
    Slt,
    Sle,
}

/// The predicate of an `fcmp`, including the constant `false` and `true`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatPred {
    False,
    Oeq,
    Ogt,
    Oge,
    Olt,
    Ole,
    One,
    Ord,
    Uno,
    Ueq,
    Ugt,
    Uge,
    Ult,
    Ule,
    Une,
    True,
}

/// A supported LLVM instruction, without flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Instr {
    Bin(BinOp),
    FNeg,
    Cast(CastOp),
    ICmp(IntPred),
    FCmp(FloatPred),
    Select,
}

/// The operation named by an intrinsic declaration's string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LlvmOp {
    /// An unmangled LLVM intrinsic name, such as `llvm.sqrt`.
    Intrinsic(Ustr),
    Instr(Instr),
}

/// An LLVM scalar type that an IMP base type maps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScalarTy {
    I1,
    I32,
    I64,
    F32,
    F64,
}

pub(crate) const BIN_OPS: [(&str, BinOp); 18] = [
    ("add", BinOp::Add),
    ("sub", BinOp::Sub),
    ("mul", BinOp::Mul),
    ("udiv", BinOp::UDiv),
    ("sdiv", BinOp::SDiv),
    ("urem", BinOp::URem),
    ("srem", BinOp::SRem),
    ("fadd", BinOp::FAdd),
    ("fsub", BinOp::FSub),
    ("fmul", BinOp::FMul),
    ("fdiv", BinOp::FDiv),
    ("frem", BinOp::FRem),
    ("shl", BinOp::Shl),
    ("lshr", BinOp::LShr),
    ("ashr", BinOp::AShr),
    ("and", BinOp::And),
    ("or", BinOp::Or),
    ("xor", BinOp::Xor),
];

pub(crate) const CAST_OPS: [(&str, CastOp); 10] = [
    ("trunc", CastOp::Trunc),
    ("zext", CastOp::ZExt),
    ("sext", CastOp::SExt),
    ("fptrunc", CastOp::FPTrunc),
    ("fpext", CastOp::FPExt),
    ("fptoui", CastOp::FPToUI),
    ("fptosi", CastOp::FPToSI),
    ("uitofp", CastOp::UIToFP),
    ("sitofp", CastOp::SIToFP),
    ("bitcast", CastOp::BitCast),
];

pub(crate) const INT_PREDS: [(&str, IntPred); 10] = [
    ("eq", IntPred::Eq),
    ("ne", IntPred::Ne),
    ("ugt", IntPred::Ugt),
    ("uge", IntPred::Uge),
    ("ult", IntPred::Ult),
    ("ule", IntPred::Ule),
    ("sgt", IntPred::Sgt),
    ("sge", IntPred::Sge),
    ("slt", IntPred::Slt),
    ("sle", IntPred::Sle),
];

pub(crate) const FLOAT_PREDS: [(&str, FloatPred); 16] = [
    ("false", FloatPred::False),
    ("oeq", FloatPred::Oeq),
    ("ogt", FloatPred::Ogt),
    ("oge", FloatPred::Oge),
    ("olt", FloatPred::Olt),
    ("ole", FloatPred::Ole),
    ("one", FloatPred::One),
    ("ord", FloatPred::Ord),
    ("uno", FloatPred::Uno),
    ("ueq", FloatPred::Ueq),
    ("ugt", FloatPred::Ugt),
    ("uge", FloatPred::Uge),
    ("ult", FloatPred::Ult),
    ("ule", FloatPred::Ule),
    ("une", FloatPred::Une),
    ("true", FloatPred::True),
];

fn name_of<T: PartialEq + Copy>(table: &[(&'static str, T)], v: T) -> &'static str {
    table.iter().find(|(_, t)| *t == v).expect("in table").0
}

fn lookup<T: Copy>(table: &[(&str, T)], s: &str) -> Option<T> {
    table.iter().find(|(n, _)| *n == s).map(|(_, t)| *t)
}

/// Why [`LlvmOp::parse`] rejects the string of an intrinsic declaration.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum LlvmOpParseError {
    #[error("whitespace is only allowed as the single space of `icmp <pred>` and `fcmp <pred>`")]
    Whitespace,
    #[error("expected an LLVM intrinsic name after `llvm.`")]
    MissingIntrinsicName,
    #[error("unexpected `{0}` in an LLVM intrinsic name")]
    UnexpectedChar(char),
    #[error("an LLVM intrinsic name has an empty segment (`..` or a trailing `.`)")]
    EmptySegment,
    /// After `icmp` or `fcmp`.
    #[error("expected a predicate after `{0}`")]
    MissingPredicate(&'static str),
    #[error("`{0}` is not an integer comparison predicate")]
    NotIntPred(String),
    #[error("`{0}` is not a float comparison predicate")]
    NotFloatPred(String),
    #[error("`{0}` is neither an LLVM intrinsic (`llvm.<name>`) nor a supported instruction")]
    Unknown(String),
}

impl LlvmOp {
    /// Parses the string of an intrinsic declaration. See the module docs for the grammar.
    pub fn parse(s: &str) -> Result<LlvmOp, LlvmOpParseError> {
        let cmp = s
            .strip_prefix("icmp ")
            .map(|p| ("icmp", p))
            .or_else(|| s.strip_prefix("fcmp ").map(|p| ("fcmp", p)));
        let operand = cmp.map_or(s, |(_, p)| p);
        if operand.contains(char::is_whitespace) {
            return Err(LlvmOpParseError::Whitespace);
        }
        if let Some(rest) = s.strip_prefix("llvm.") {
            return if rest.is_empty() {
                Err(LlvmOpParseError::MissingIntrinsicName)
            } else if let Some(c) = rest
                .chars()
                .find(|c| !(c.is_ascii_alphanumeric() || *c == '.' || *c == '_'))
            {
                Err(LlvmOpParseError::UnexpectedChar(c))
            } else if rest.split('.').any(str::is_empty) {
                Err(LlvmOpParseError::EmptySegment)
            } else {
                Ok(LlvmOp::Intrinsic(Ustr::from(s)))
            };
        }
        if let Some((kind, pred)) = cmp {
            if pred.is_empty() {
                return Err(LlvmOpParseError::MissingPredicate(kind));
            }
            return if kind == "icmp" {
                lookup(&INT_PREDS, pred)
                    .map(|p| LlvmOp::Instr(Instr::ICmp(p)))
                    .ok_or_else(|| LlvmOpParseError::NotIntPred(pred.to_string()))
            } else {
                lookup(&FLOAT_PREDS, pred)
                    .map(|p| LlvmOp::Instr(Instr::FCmp(p)))
                    .ok_or_else(|| LlvmOpParseError::NotFloatPred(pred.to_string()))
            };
        }
        let instr = match s {
            "fneg" => Some(Instr::FNeg),
            "select" => Some(Instr::Select),
            _ => lookup(&BIN_OPS, s)
                .map(Instr::Bin)
                .or_else(|| lookup(&CAST_OPS, s).map(Instr::Cast)),
        };
        instr
            .map(LlvmOp::Instr)
            .ok_or_else(|| LlvmOpParseError::Unknown(s.to_string()))
    }
}

impl fmt::Display for Instr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Instr::Bin(op) => f.write_str(name_of(&BIN_OPS, *op)),
            Instr::FNeg => f.write_str("fneg"),
            Instr::Cast(op) => f.write_str(name_of(&CAST_OPS, *op)),
            Instr::ICmp(p) => write!(f, "icmp {}", name_of(&INT_PREDS, *p)),
            Instr::FCmp(p) => write!(f, "fcmp {}", name_of(&FLOAT_PREDS, *p)),
            Instr::Select => f.write_str("select"),
        }
    }
}

impl fmt::Display for LlvmOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LlvmOp::Intrinsic(name) => write!(f, "{name}"),
            LlvmOp::Instr(i) => i.fmt(f),
        }
    }
}

impl fmt::Display for ScalarTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ScalarTy::I1 => "i1",
            ScalarTy::I32 => "i32",
            ScalarTy::I64 => "i64",
            ScalarTy::F32 => "f32",
            ScalarTy::F64 => "f64",
        })
    }
}

impl ScalarTy {
    /// The LLVM type of a base type. `usize` has the target's pointer width.
    pub fn of(base: &BaseType, usize_bits: u32) -> ScalarTy {
        assert!(
            usize_bits == 32 || usize_bits == 64,
            "unsupported pointer width {usize_bits}"
        );
        match base {
            BaseType::Bool => ScalarTy::I1,
            BaseType::Usize if usize_bits == 32 => ScalarTy::I32,
            BaseType::Usize | BaseType::U64 | BaseType::I64 => ScalarTy::I64,
            BaseType::U32 | BaseType::I32 => ScalarTy::I32,
            BaseType::F32 => ScalarTy::F32,
            BaseType::F64 => ScalarTy::F64,
        }
    }

    /// Whether this is an integer type (`i1` included).
    pub fn is_int(self) -> bool {
        matches!(self, ScalarTy::I1 | ScalarTy::I32 | ScalarTy::I64)
    }

    /// Whether this is a floating-point type.
    pub fn is_float(self) -> bool {
        !self.is_int()
    }

    /// The width in bits.
    pub fn bits(self) -> u32 {
        match self {
            ScalarTy::I1 => 1,
            ScalarTy::I32 | ScalarTy::F32 => 32,
            ScalarTy::I64 | ScalarTy::F64 => 64,
        }
    }
}

/// The typing rule of LangRef that a declared signature violates, as [`Instr::check`] reports
/// it. The message names no types and reads after the instruction: "it takes two operands".
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum InstrError {
    #[error("it takes one operand")]
    OneOperand,
    #[error("it takes two operands")]
    TwoOperands,
    #[error("it takes three operands")]
    ThreeOperands,
    /// A binary operation whose operands and result are not all of one type.
    #[error("its operands and result must have the same type")]
    OperandsAndResultDiffer,
    /// `fneg` whose operand and result types differ.
    #[error("its operand and result must have the same type")]
    OperandAndResultDiffer,
    /// A comparison whose operand types differ.
    #[error("both operands must have the same type")]
    OperandsDiffer,
    /// A float binary operation or `fcmp` on integers.
    #[error("it needs float operands")]
    NeedsFloatOperands,
    /// An integer binary operation or `icmp` on floats.
    #[error("it needs integer operands")]
    NeedsIntOperands,
    /// `fneg` on an integer.
    #[error("it needs a float operand")]
    NeedsFloatOperand,
    /// `trunc`.
    #[error("it must narrow an integer")]
    NarrowInt,
    /// `zext` or `sext`.
    #[error("it must widen an integer")]
    WidenInt,
    /// `fptrunc`.
    #[error("it must narrow a float")]
    NarrowFloat,
    /// `fpext`.
    #[error("it must widen a float")]
    WidenFloat,
    /// `fptoui` or `fptosi`.
    #[error("it casts a float to an integer")]
    FloatToInt,
    /// `uitofp` or `sitofp`.
    #[error("it casts an integer to a float")]
    IntToFloat,
    /// `bitcast`.
    #[error("its operand and result must have equal bit width")]
    BitWidthDiffers,
    #[error("a comparison returns `bool`")]
    ComparisonNotBool,
    #[error("it takes `(bool, T, T) -> T`")]
    SelectType,
}

impl Instr {
    /// LangRef's typing rule for this instruction, applied to a declared signature. The error
    /// is only the violated rule, naming no types; the caller formats the message from the
    /// declared types.
    pub fn check(&self, args: &[ScalarTy], ret: ScalarTy) -> Result<(), InstrError> {
        let arity = |n: usize| args.len() == n;
        let error = match self {
            Instr::Bin(_) | Instr::ICmp(_) | Instr::FCmp(_) if !arity(2) => InstrError::TwoOperands,
            Instr::FNeg | Instr::Cast(_) if !arity(1) => InstrError::OneOperand,
            Instr::Select if !arity(3) => InstrError::ThreeOperands,
            Instr::Bin(op) => {
                let float = matches!(
                    op,
                    BinOp::FAdd | BinOp::FSub | BinOp::FMul | BinOp::FDiv | BinOp::FRem
                );
                let (a, b) = (args[0], args[1]);
                if a != b || a != ret {
                    InstrError::OperandsAndResultDiffer
                } else if a.is_float() != float {
                    if float {
                        InstrError::NeedsFloatOperands
                    } else {
                        InstrError::NeedsIntOperands
                    }
                } else {
                    return Ok(());
                }
            }
            Instr::FNeg => {
                if args[0] != ret {
                    InstrError::OperandAndResultDiffer
                } else if !ret.is_float() {
                    InstrError::NeedsFloatOperand
                } else {
                    return Ok(());
                }
            }
            Instr::Cast(op) => {
                let (a, r) = (args[0], ret);
                let ok = match op {
                    CastOp::Trunc => a.is_int() && r.is_int() && r.bits() < a.bits(),
                    CastOp::ZExt | CastOp::SExt => a.is_int() && r.is_int() && r.bits() > a.bits(),
                    CastOp::FPTrunc => a.is_float() && r.is_float() && r.bits() < a.bits(),
                    CastOp::FPExt => a.is_float() && r.is_float() && r.bits() > a.bits(),
                    CastOp::FPToUI | CastOp::FPToSI => a.is_float() && r.is_int(),
                    CastOp::UIToFP | CastOp::SIToFP => a.is_int() && r.is_float(),
                    CastOp::BitCast => a.bits() == r.bits(),
                };
                if ok {
                    return Ok(());
                }
                match op {
                    CastOp::Trunc => InstrError::NarrowInt,
                    CastOp::ZExt | CastOp::SExt => InstrError::WidenInt,
                    CastOp::FPTrunc => InstrError::NarrowFloat,
                    CastOp::FPExt => InstrError::WidenFloat,
                    CastOp::FPToUI | CastOp::FPToSI => InstrError::FloatToInt,
                    CastOp::UIToFP | CastOp::SIToFP => InstrError::IntToFloat,
                    CastOp::BitCast => InstrError::BitWidthDiffers,
                }
            }
            Instr::ICmp(_) | Instr::FCmp(_) => {
                let int = matches!(self, Instr::ICmp(_));
                if args[0] != args[1] {
                    InstrError::OperandsDiffer
                } else if args[0].is_int() != int {
                    if int {
                        InstrError::NeedsIntOperands
                    } else {
                        InstrError::NeedsFloatOperands
                    }
                } else if ret != ScalarTy::I1 {
                    InstrError::ComparisonNotBool
                } else {
                    return Ok(());
                }
            }
            Instr::Select => {
                if args[0] != ScalarTy::I1 || args[1] != args[2] || args[1] != ret {
                    InstrError::SelectType
                } else {
                    return Ok(());
                }
            }
        };
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ScalarTy::*;

    #[test]
    fn every_opcode_and_predicate_round_trips() {
        let mut names: Vec<String> = ["fneg", "select"].map(String::from).to_vec();
        names.extend(BIN_OPS.iter().map(|(n, _)| n.to_string()));
        names.extend(CAST_OPS.iter().map(|(n, _)| n.to_string()));
        names.extend(INT_PREDS.iter().map(|(n, _)| format!("icmp {n}")));
        names.extend(FLOAT_PREDS.iter().map(|(n, _)| format!("fcmp {n}")));
        names.push("llvm.sqrt".to_string());
        for n in names {
            assert_eq!(LlvmOp::parse(&n).unwrap().to_string(), n);
        }
    }

    #[test]
    fn parse_rejects_malformed_strings() {
        for s in [
            "load",
            "add nsw",
            "icmp  ult",
            " add",
            "add ",
            "icmp",
            "icmp true",
            "fcmp slt",
            "llvm.",
            "freeze",
            "",
            "llvm.sqrt ",
            " llvm.sqrt",
            "llvm.sqrt  nsw",
            "fcmp  true",
            "fcmp true ",
            "llvm.sqrt nsw",
            "llvm.sqrt.",
            "llvm..x",
            "icmp\tult",
            "add\t",
            "llvm.sqrt\tnsw",
        ] {
            assert!(LlvmOp::parse(s).is_err(), "{s:?} should be rejected");
        }
    }

    #[test]
    fn parse_accepts_fcmp_true() {
        assert_eq!(
            LlvmOp::parse("fcmp true"),
            Ok(LlvmOp::Instr(Instr::FCmp(FloatPred::True)))
        );
    }

    #[test]
    fn check_rejects_ill_typed_instructions() {
        let icmp = Instr::ICmp(IntPred::Ult);
        assert!(icmp.check(&[I32, I32], I32).is_err());
        assert!(icmp.check(&[I32, I64], I1).is_err());
        let zext = Instr::Cast(CastOp::ZExt);
        assert!(zext.check(&[I64], I32).is_err());
        assert!(Instr::Bin(BinOp::FAdd).check(&[I32, I32], I32).is_err());
        assert!(Instr::Bin(BinOp::Add).check(&[F32, F32], F32).is_err());
        assert!(Instr::Cast(CastOp::BitCast).check(&[I32], I64).is_err());
        assert!(Instr::Select.check(&[I32, F64, F64], F64).is_err());
        assert!(Instr::FNeg.check(&[I32], I32).is_err());
        assert!(Instr::FNeg.check(&[F32, F32], F32).is_err());
    }

    #[test]
    fn check_accepts_well_typed_instructions() {
        let bitcast = Instr::Cast(CastOp::BitCast);
        assert!(bitcast.check(&[I32], I32).is_ok());
        assert!(bitcast.check(&[I32], F32).is_ok());
        assert!(Instr::Bin(BinOp::And).check(&[I1, I1], I1).is_ok());
        assert!(Instr::Cast(CastOp::ZExt).check(&[I1], I64).is_ok());
        assert!(Instr::Select.check(&[I1, F64, F64], F64).is_ok());
        assert!(Instr::FNeg.check(&[F64], F64).is_ok());
        assert!(Instr::FCmp(FloatPred::Olt).check(&[F64, F64], I1).is_ok());
        assert!(Instr::Cast(CastOp::FPToSI).check(&[F64], I32).is_ok());
    }

    #[test]
    fn parse_names_missing_predicate() {
        for kind in ["icmp", "fcmp"] {
            let e = LlvmOp::parse(&format!("{kind} ")).unwrap_err();
            assert_eq!(e, LlvmOpParseError::MissingPredicate(kind));
        }
    }

    #[test]
    fn parse_names_whitespace() {
        for s in [
            "icmp\tult",
            "add\t",
            "llvm.sqrt\tnsw",
            "llvm.sqrt nsw",
            "add nsw",
            "icmp ult nsw",
            "fneg x",
        ] {
            assert_eq!(LlvmOp::parse(s), Err(LlvmOpParseError::Whitespace), "{s:?}");
        }
    }

    use InstrError::*;

    /// A violation of each typing rule of `Instr::check`, with the expected error. Every
    /// `InstrError` variant occurs; add a case for a new variant.
    const CHECK_CASES: [(Instr, &[ScalarTy], ScalarTy, InstrError); 21] = [
        (Instr::Bin(BinOp::Add), &[I32], I32, TwoOperands),
        (Instr::FNeg, &[F64, F64], F64, OneOperand),
        (Instr::Select, &[I1, F64], F64, ThreeOperands),
        (
            Instr::Bin(BinOp::Add),
            &[I32, I64],
            I32,
            OperandsAndResultDiffer,
        ),
        (Instr::Bin(BinOp::Add), &[F32, F32], F32, NeedsIntOperands),
        (
            Instr::Bin(BinOp::FAdd),
            &[I32, I32],
            I32,
            NeedsFloatOperands,
        ),
        (Instr::FNeg, &[I32], I32, NeedsFloatOperand),
        (Instr::ICmp(IntPred::Ult), &[F32, F32], I1, NeedsIntOperands),
        (
            Instr::FCmp(FloatPred::Olt),
            &[I32, I32],
            I1,
            NeedsFloatOperands,
        ),
        (
            Instr::ICmp(IntPred::Ult),
            &[I32, I32],
            I32,
            ComparisonNotBool,
        ),
        (Instr::Cast(CastOp::ZExt), &[I64], I32, WidenInt),
        (Instr::Cast(CastOp::FPToSI), &[I32], I32, FloatToInt),
        (Instr::Select, &[I32, F64, F64], F64, SelectType),
        (Instr::Cast(CastOp::BitCast), &[I32], I64, BitWidthDiffers),
        (Instr::FNeg, &[F32], F64, OperandAndResultDiffer),
        (Instr::ICmp(IntPred::Ult), &[I32, I64], I1, OperandsDiffer),
        (Instr::Cast(CastOp::Trunc), &[I32], I64, NarrowInt),
        (Instr::Cast(CastOp::SExt), &[I64], I32, WidenInt),
        (Instr::Cast(CastOp::FPTrunc), &[F32], F64, NarrowFloat),
        (Instr::Cast(CastOp::FPExt), &[F64], F32, WidenFloat),
        (Instr::Cast(CastOp::SIToFP), &[F64], F64, IntToFloat),
    ];

    #[test]
    fn check_names_the_violated_rule() {
        for (instr, args, ret, expected) in CHECK_CASES {
            assert_eq!(instr.check(args, ret), Err(expected), "{instr}");
        }
    }

    /// The caller adds the declared types, so a reason must not name any. Distinct variants
    /// have distinct reasons.
    #[test]
    fn check_reasons_name_no_types() {
        let mut variants: Vec<InstrError> = Vec::new();
        for (.., v) in CHECK_CASES {
            if !variants.contains(&v) {
                variants.push(v);
            }
        }
        let reasons: Vec<String> = variants.iter().map(ToString::to_string).collect();
        for (i, reason) in reasons.iter().enumerate() {
            assert!(
                !reasons[i + 1..].contains(reason),
                "shared reason: {reason}"
            );
            for ty in ["i1", "i32", "i64", "f32", "f64", "double"] {
                assert!(!reason.contains(ty), "{reason}");
            }
        }
    }

    #[test]
    #[should_panic(expected = "unsupported pointer width")]
    fn usize_rejects_16_bits() {
        ScalarTy::of(&BaseType::Usize, 16);
    }

    #[test]
    fn usize_follows_pointer_width() {
        assert_eq!(ScalarTy::of(&BaseType::Usize, 64), I64);
        assert_eq!(ScalarTy::of(&BaseType::Usize, 32), I32);
        assert_eq!(ScalarTy::of(&BaseType::Bool, 64), I1);
    }
}
