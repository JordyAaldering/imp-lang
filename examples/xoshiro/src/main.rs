#[cfg(test)]
mod test_xoshiro;

include!(concat!(env!("OUT_DIR"), "/xoshiro.rs"));

use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use clap::Parser;
use imp::*;

#[derive(Parser)]
struct Args {
    /// Write uniformly distributed point pairs to a postcard file.
    #[arg(long)]
    output: PathBuf,

    /// Number of point pairs to write.
    #[arg(long, default_value_t = 100_000)]
    samples: usize,

    /// Seed for reproducible output (defaults to the current time).
    #[arg(long)]
    seed: Option<u64>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let seed = match args.seed {
        Some(seed) => seed,
        None => SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64,
    };
    if args.samples == 0 {
        return Err("the number of samples must be positive".into());
    }
    if args.samples > isize::MAX as usize / (2 * size_of::<f64>()) {
        return Err("the requested point array is too large".into());
    }
    let points = uniform_points(args.samples, srand256(seed)?)?;
    let writer = BufWriter::new(File::create(args.output)?);
    let mut writer = postcard::to_io(&points, writer)?;
    writer.flush()?;
    println!("Wrote {} point pairs (seed {seed})", args.samples);
    Ok(())
}
