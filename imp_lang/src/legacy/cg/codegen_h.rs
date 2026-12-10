//! # C header generation (`CGH`)
//!
//! Emits the C header: the `ImpArrayRaw` struct and a prototype for every function.
//! `ImpArrayRaw` is the representation shared by C and the host: element count, rank, shape
//! pointer, and data pointer.
//!
//! **Runs:** after `RNF`. **Input:** `TypedAst`. **Output:** the header as a `String`.

use crate::legacy::{Phase, ast::*};

const HEADER: &str = r#"#pragma once
#include <stdlib.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    size_t len;
    size_t dim;
    size_t *shp;
    void *data;
} ImpArrayRaw;
"#;

pub fn emit_h(ast: &mut Program<'_, TypedAst>) -> String {
    let mut cg = CompileHeader::default();
    cg.trav_program(ast);
    cg.output
}

#[derive(Default)]
struct CompileHeader {
    output: String,
}

impl<'ast> Traverse<'ast> for CompileHeader {
    const PHASE: Phase = Phase::CGH;

    type Ast = TypedAst;

    type DeclOut = ();

    type ExprOut = ();

    fn trav_program(&mut self, program: &mut Program<'ast, TypedAst>) {
        self.output.push_str(HEADER);
        self.output.push('\n');

        for (_, fundef) in program.fundefs.iter_mut() {
            self.trav_fundef(fundef);
        }
    }

    fn trav_fundef(&mut self, fundef: &mut Fundef<'ast, TypedAst>) {
        let args: Vec<String> = fundef
            .args
            .iter()
            .map(|arg| format!("{} {}", &arg.ty.c_str(), arg.id))
            .collect();

        self.output.push_str(&format!(
            "{} IMP_{}({});\n",
            fundef.ret_type.c_str(),
            fundef.name,
            args.join(", "),
        ));
    }
}
