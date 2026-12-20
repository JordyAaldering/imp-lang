//! LLVM operations an intrinsic declaration may name, and the typing rules of instructions.
//!
//! This module is LLVM-free: opcodes, predicates, and scalar types are our own enums, so the
//! AST does not depend on inkwell. `cg::llvm_op` maps them to LLVM.
//!
//! [`LlvmOp::parse`] implements the string grammar of an intrinsic declaration exactly: an
//! LLVM intrinsic name without type suffix (`llvm.` and more), an opcode, or `icmp <pred>` /
//! `fcmp <pred>` with one space. No flags and no surrounding spaces. After `llvm.` the name has
//! only letters, digits, `.` and `_`, in non-empty `.`-separated segments. [`Instr::check`] holds
//! LangRef's typing rules for the supported instructions, so no ill-typed instruction reaches
//! LLVM.

use std::fmt;

use super::symbol::Symbol;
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
    Intrinsic(Symbol),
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

impl LlvmOp {
    /// Parses the string of an intrinsic declaration. See the module docs for the grammar.
    pub fn parse(s: &str) -> Result<LlvmOp, String> {
        let cmp = s
            .strip_prefix("icmp ")
            .map(|p| ("icmp", p))
            .or_else(|| s.strip_prefix("fcmp ").map(|p| ("fcmp", p)));
        let operand = cmp.map_or(s, |(_, p)| p);
        if operand.contains(char::is_whitespace) {
            return Err(
                "whitespace is only allowed as the single space of `icmp <pred>` and `fcmp <pred>`"
                    .to_string(),
            );
        }
        if let Some(rest) = s.strip_prefix("llvm.") {
            return if rest.is_empty() {
                Err("expected an LLVM intrinsic name after `llvm.`".to_string())
            } else if let Some(c) = rest
                .chars()
                .find(|c| !(c.is_ascii_alphanumeric() || *c == '.' || *c == '_'))
            {
                Err(format!("unexpected `{c}` in an LLVM intrinsic name"))
            } else if rest.split('.').any(str::is_empty) {
                Err(
                    "an LLVM intrinsic name has an empty segment (`..` or a trailing `.`)"
                        .to_string(),
                )
            } else {
                Ok(LlvmOp::Intrinsic(Symbol::intern(s)))
            };
        }
        if let Some((kind, pred)) = cmp {
            if pred.is_empty() {
                return Err(format!("expected a predicate after `{kind}`"));
            }
            return if kind == "icmp" {
                lookup(&INT_PREDS, pred)
                    .map(|p| LlvmOp::Instr(Instr::ICmp(p)))
                    .ok_or_else(|| format!("`{pred}` is not an integer comparison predicate"))
            } else {
                lookup(&FLOAT_PREDS, pred)
                    .map(|p| LlvmOp::Instr(Instr::FCmp(p)))
                    .ok_or_else(|| format!("`{pred}` is not a float comparison predicate"))
            };
        }
        let instr = match s {
            "fneg" => Some(Instr::FNeg),
            "select" => Some(Instr::Select),
            _ => lookup(&BIN_OPS, s)
                .map(Instr::Bin)
                .or_else(|| lookup(&CAST_OPS, s).map(Instr::Cast)),
        };
        instr.map(LlvmOp::Instr).ok_or_else(|| {
            format!(
                "`{s}` is neither an LLVM intrinsic (`llvm.<name>`) nor a supported instruction"
            )
        })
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

impl Instr {
    /// LangRef's typing rule for this instruction, applied to a declared signature. The error
    /// is only the reason of the violated rule, naming no types; the caller formats the message
    /// from the declared types.
    pub fn check(&self, args: &[ScalarTy], ret: ScalarTy) -> Result<(), String> {
        let arity = |n: usize| args.len() == n;
        let reason = match self {
            Instr::Bin(_) | Instr::ICmp(_) | Instr::FCmp(_) if !arity(2) => "takes two operands",
            Instr::FNeg | Instr::Cast(_) if !arity(1) => "takes one operand",
            Instr::Select if !arity(3) => "takes three operands",
            Instr::Bin(op) => {
                let float = matches!(
                    op,
                    BinOp::FAdd | BinOp::FSub | BinOp::FMul | BinOp::FDiv | BinOp::FRem
                );
                let (a, b) = (args[0], args[1]);
                if a != b || a != ret {
                    "both operands and the result must have the same type"
                } else if a.is_float() != float {
                    if float {
                        "a float operation needs float operands"
                    } else {
                        "an integer operation needs integer operands"
                    }
                } else {
                    return Ok(());
                }
            }
            Instr::FNeg => {
                if args[0] != ret {
                    "the operand and the result must have the same type"
                } else if !ret.is_float() {
                    "`fneg` needs a float operand"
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
                    CastOp::Trunc => "`trunc` must narrow an integer",
                    CastOp::ZExt => "`zext` must widen an integer",
                    CastOp::SExt => "`sext` must widen an integer",
                    CastOp::FPTrunc => "`fptrunc` must narrow a float",
                    CastOp::FPExt => "`fpext` must widen a float",
                    CastOp::FPToUI | CastOp::FPToSI => {
                        "`fptosi`/`fptoui` cast a float to an integer"
                    }
                    CastOp::UIToFP | CastOp::SIToFP => {
                        "`sitofp`/`uitofp` cast an integer to a float"
                    }
                    CastOp::BitCast => "`bitcast` needs operand and result of equal bit width",
                }
            }
            Instr::ICmp(_) | Instr::FCmp(_) => {
                let int = matches!(self, Instr::ICmp(_));
                if args[0] != args[1] {
                    "both operands must have the same type"
                } else if args[0].is_int() != int {
                    if int {
                        "`icmp` needs integer operands"
                    } else {
                        "`fcmp` needs float operands"
                    }
                } else if ret != ScalarTy::I1 {
                    "a comparison returns `bool`"
                } else {
                    return Ok(());
                }
            }
            Instr::Select => {
                if args[0] != ScalarTy::I1 || args[1] != args[2] || args[1] != ret {
                    "`select` takes (bool, T, T) -> T"
                } else {
                    return Ok(());
                }
            }
        };
        Err(reason.to_string())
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
            assert_eq!(e, format!("expected a predicate after `{kind}`"));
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
            let e = LlvmOp::parse(s).unwrap_err();
            assert!(e.contains("whitespace"), "{s:?}: {e}");
        }
    }

    #[test]
    fn check_reasons_differ_per_rule() {
        let cases: [(Instr, &[ScalarTy], ScalarTy); 21] = [
            (Instr::Bin(BinOp::Add), &[I32], I32),
            (Instr::FNeg, &[F64, F64], F64),
            (Instr::Select, &[I1, F64], F64),
            (Instr::Bin(BinOp::Add), &[I32, I64], I32),
            (Instr::Bin(BinOp::Add), &[F32, F32], F32),
            (Instr::Bin(BinOp::FAdd), &[I32, I32], I32),
            (Instr::FNeg, &[I32], I32),
            (Instr::ICmp(IntPred::Ult), &[F32, F32], I1),
            (Instr::FCmp(FloatPred::Olt), &[I32, I32], I1),
            (Instr::ICmp(IntPred::Ult), &[I32, I32], I32),
            (Instr::Cast(CastOp::ZExt), &[I64], I32),
            (Instr::Cast(CastOp::FPToSI), &[I32], I32),
            (Instr::Select, &[I32, F64, F64], F64),
            (Instr::Cast(CastOp::BitCast), &[I32], I64),
            (Instr::FNeg, &[F32], F64),
            (Instr::ICmp(IntPred::Ult), &[I32, I64], I1),
            (Instr::Cast(CastOp::Trunc), &[I32], I64),
            (Instr::Cast(CastOp::SExt), &[I64], I32),
            (Instr::Cast(CastOp::FPTrunc), &[F32], F64),
            (Instr::Cast(CastOp::FPExt), &[F64], F32),
            (Instr::Cast(CastOp::SIToFP), &[F64], F64),
        ];
        let reasons: Vec<String> = cases
            .iter()
            .map(|(i, a, r)| i.check(a, *r).unwrap_err())
            .collect();
        for (i, a) in reasons.iter().enumerate() {
            for b in &reasons[i + 1..] {
                assert_ne!(a, b);
            }
            for ty in ["i1", "i32", "i64", "f32", "f64", "double"] {
                assert!(!a.contains(ty), "{a}");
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
