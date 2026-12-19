#[cfg(test)]
mod test_perlin;

include!(concat!(env!("OUT_DIR"), "/perlin.rs"));

use imp_core::*;

fn main() -> Result<(), ImpError> {
    let coords = coordinates(10, 10, 0.1)?;
    let res = perlin_map(coords)?;

    println!("{:?}", res);

    Ok(())
}
