#[cfg(test)]
mod test_xoshiro;

include!(concat!(env!("OUT_DIR"), "/xoshiro.rs"));

use std::time::{SystemTime, UNIX_EPOCH};

use imp::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seed = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64;
    let mut state = srand256(seed)?;

    for _ in 0..5 {
        let (x1, next) = xoshiro256p(state)?;
        let (x2, next) = xoshiro256p(next)?;
        state = next;

        let uniform = to_uniform(x1, 0.0, 1.0)?;
        let (n1, n2) = to_normal(x1, x2, 0.0, 1.0)?;
        println!("{x1:20} uniform: {uniform:.6} normal: {n1:9.6} {n2:9.6}");
    }

    // Independent states for four parallel workers
    let states = seed_arr(ImpArray::vec(vec![4]), state)?;
    println!("{:?}", states);

    Ok(())
}
