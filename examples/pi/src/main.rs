#[cfg(test)]
mod test_pi;

include!(concat!(env!("OUT_DIR"), "/pi.rs"));

use std::{fs, path::PathBuf};

use clap::Parser;
use imp::ImpArray;

#[derive(Parser)]
struct Args {
    /// Postcard file containing an ImpArray<f64> of uniform point pairs.
    input: PathBuf,
}

fn read_points(bytes: &[u8]) -> Result<ImpArray<f64>, Box<dyn std::error::Error>> {
    let (points, remaining): (ImpArray<f64>, _) = postcard::take_from_bytes(bytes)?;

    if !remaining.is_empty() {
        return Err("unexpected data after the point array".into());
    }

    if points.shape().len() != 2 || points.shape()[1] != 2 || points.shape()[0] == 0 {
        return Err("expected a non-empty array of point pairs with shape [n, 2]".into());
    }

    if points.data().iter().any(|x| !(0.0..1.0).contains(x)) {
        return Err("point coordinates must be finite and in [0, 1)".into());
    }

    Ok(points)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args { input } = Args::parse();

    let points = read_points(&fs::read(input)?)?;
    let count = points.shape()[0];

    println!("pi ≈ {} ({count} samples)", estimate_pi(points)?);

    Ok(())
}
