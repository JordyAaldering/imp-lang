//! Diagnostics: user-facing errors with source spans, rendered with `codespan-reporting`.
//!
//! Phases collect `Diagnostic`s instead of panicking; panics are only for compiler bugs.
//! `render` returns plain text (no colour), so tests can compare it.

use crate::common::span::Span;
use codespan_reporting::diagnostic::{self as cs, Label};
use codespan_reporting::files::SimpleFile;
use codespan_reporting::term;

/// An error at `span`, with optional secondary labels pointing at related source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
    pub labels: Vec<(Span, String)>,
}

impl Diagnostic {
    pub fn error(span: Span, message: impl Into<String>) -> Self {
        Diagnostic {
            span,
            message: message.into(),
            labels: Vec::new(),
        }
    }

    pub fn with_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push((span, message.into()));
        self
    }
}

/// Renders `diags` against the source `src` of the file `file_name`, one after another.
pub fn render(diags: &[Diagnostic], file_name: &str, src: &str) -> String {
    let file = SimpleFile::new(file_name, src);
    let config = term::Config::default();
    let mut out = String::new();
    for d in diags {
        let mut labels = vec![Label::primary((), d.span.range())];
        labels.extend(
            d.labels
                .iter()
                .map(|(span, msg)| Label::secondary((), span.range()).with_message(msg)),
        );
        let d = cs::Diagnostic::error()
            .with_message(&d.message)
            .with_labels(labels);
        term::emit_to_string(&mut out, &config, &file, &d)
            .expect("diagnostic span lies outside its source file");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_shows_line_and_label() {
        let src = "fn f() -> i32 {\n    x + 1\n}\n";
        let x = src.find('x').unwrap() as u32;
        let d = Diagnostic::error(Span::new(x, x + 5), "type mismatch")
            .with_label(Span::new(x, x + 1), "`x` is unbound");
        let out = render(&[d], "t.imp", src);
        assert!(out.contains("error: type mismatch"), "{out}");
        assert!(out.contains("t.imp:2:5"), "{out}");
        assert!(out.contains("    x + 1"), "{out}");
        assert!(out.contains("`x` is unbound"), "{out}");
    }
}
