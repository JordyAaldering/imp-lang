//! `export { f, + };`: which functions of a module the host can call. Only in the parse form:
//! `lower` resolves it to `Program::exports`.

use super::prelude::*;

/// The export statement of a module. A name stands for every overload of that name; an operator
/// is named by its symbol. The lists are not empty, and may still hold unknown or repeated
/// names, which `lower` reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ParseExport {
    /// `export all;`, or no export statement.
    #[default]
    All,
    /// `export { f, g };`
    Only(Vec<(Ustr, Span)>),
    /// `export all except { f, g };`
    AllExcept(Vec<(Ustr, Span)>),
}

impl ParseExport {
    /// The statement and an empty line. Nothing for `All`, the default.
    pub fn show(&self, p: &mut ParsePrinter) {
        let (prefix, names) = match self {
            ParseExport::All => return,
            ParseExport::Only(names) => ("export", names),
            ParseExport::AllExcept(names) => ("export all except", names),
        };
        let names: Vec<&str> = names.iter().map(|(name, _)| name.as_str()).collect();
        p.write(&format!("{prefix} {{ {} }};\n\n", names.join(", ")));
    }
}
