//! IMP standard library.

#[cfg(test)]
mod test_stdlib;

include!(concat!(env!("OUT_DIR"), "/stdlib.rs"));
