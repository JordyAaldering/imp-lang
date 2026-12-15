use std::fmt;

/// An error returned by a generated Rust wrapper of an IMP function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImpError {
    /// No UDF of the function's family accepts the shapes of the arguments.
    NoMatchingUdf { function: &'static str },
}

impl fmt::Display for ImpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImpError::NoMatchingUdf { function } => {
                write!(
                    f,
                    "no UDF of `{function}` accepts the shapes of these arguments"
                )
            }
        }
    }
}

impl std::error::Error for ImpError {}
