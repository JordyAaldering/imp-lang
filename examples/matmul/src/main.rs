#[cfg(test)]
mod test_matmul;

include!(concat!(env!("OUT_DIR"), "/matmul.rs"));

use clap::Parser;
use imp::*;

#[derive(Parser)]
struct Args {
    #[arg(default_value = "30")]
    u: usize,
    #[arg(default_value = "30")]
    v: usize,
    #[arg(default_value = "30")]
    w: usize,
}

fn main() -> Result<(), ImpError> {
    let Args { u, v, w } = Args::parse();

    let a = matrix(u, v)?;
    let b = matrix(v, w)?;

    let res = transpose_matmul(a, b)?;

    println!("{:?}", res);

    Ok(())
}
