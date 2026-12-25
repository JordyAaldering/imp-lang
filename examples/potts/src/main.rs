//! Cell sorting with the Cellular Potts Model.
//!
//! Two kinds of cells start out mixed. Cells of the first kind stick to each other the most, so
//! over time they gather in the middle, surrounded by cells of the second kind.
//!
//! Graner & Glazier (1992), Simulation of biological cell sorting using a two-dimensional extended
//! Potts model. See <https://artistoo.net/examples.html> for this and other examples of the model.

#[cfg(test)]
mod test_potts;

include!(concat!(env!("OUT_DIR"), "/potts.rs"));

use std::time::{SystemTime, UNIX_EPOCH};

use imp::*;
use minifb::{Key, Scale, Window, WindowOptions};

/// There are `BLOCK * BLOCK` cells
const BLOCK: usize = 12;
/// Cells start as squares of `CELL_SIZE * CELL_SIZE` pixels
const CELL_SIZE: usize = 6;
const MARGIN: usize = 24;
const SIZE: usize = BLOCK * CELL_SIZE + 2 * MARGIN;

const STEPS_PER_FRAME: usize = 2;
/// The simulation then pauses. IMP does not free memory yet, and every step leaks four grids
/// (0.45 MB), so running on would eventually exhaust the memory.
const MAX_STEPS: usize = 2000;

const TEMPERATURE: f64 = 10.0;

// The kinds are: medium, dark cells, light cells
#[rustfmt::skip]
const ADHESION: [f64; 9] = [
     0.0, 16.0, 16.0,
    16.0,  2.0, 11.0,
    16.0, 11.0, 14.0,
];
const LAMBDA: [f64; 3] = [0.0, 1.0, 1.0];
const TARGET: [f64; 3] = [0.0, 40.0, 40.0];

const PALETTE: [u32; 3] = [0xF1FAEE, 0x1D3557, 0xE9C46A];
const BORDER: u32 = 0x6C757D;

fn monte_carlo_step(
    cells: ImpArray<usize>,
    kinds: &ImpArray<usize>,
    seed: u64,
    time: usize,
) -> Result<ImpArray<usize>, ImpError> {
    step(
        cells,
        kinds.clone(),
        ImpArray::new(vec![3, 3], ADHESION.to_vec()),
        ImpArray::vec(LAMBDA.to_vec()),
        ImpArray::vec(TARGET.to_vec()),
        TEMPERATURE,
        seed,
        time,
    )
}

fn draw(cells: &ImpArray<usize>, kinds: &ImpArray<usize>) -> Result<ImpArray<u32>, ImpError> {
    let palette = ImpArray::vec(PALETTE.to_vec());
    render(cells.clone(), kinds.clone(), palette, BORDER)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The debug checks of IMP allocate on every selection.
    // Nothing is freed yet, so a debug build leaks over 100MB per step.
    if cfg!(debug_assertions) {
        return Err("a debug build runs out of memory, use `cargo run --release`".into());
    }

    let seed = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64;

    let kinds = init_kinds(BLOCK * BLOCK + 1, seed)?;
    let mut cells = init_cells(BLOCK, CELL_SIZE, MARGIN)?;
    let mut time = 0;

    let options = WindowOptions {
        scale: Scale::X4,
        ..WindowOptions::default()
    };
    let mut window = Window::new("Cellular Potts Model", SIZE, SIZE, options)?;
    window.set_target_fps(30);

    let mut frame = draw(&cells, &kinds)?;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        window.update_with_buffer(frame.data(), SIZE, SIZE)?;

        if time < MAX_STEPS {
            for _ in 0..STEPS_PER_FRAME {
                cells = monte_carlo_step(cells, &kinds, seed, time)?;
                time += 1;
            }
            frame = draw(&cells, &kinds)?;
        }
    }

    Ok(())
}
