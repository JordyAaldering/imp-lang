mod record;
#[cfg(test)]
mod test_potts;

include!(concat!(env!("OUT_DIR"), "/potts.rs"));

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use clap::Parser;
use imp::*;
use minifb::{Key, Scale, Window, WindowOptions};

use crate::record::Recorder;

/// There are `BLOCK * BLOCK` cells
const BLOCK: usize = 12;
/// Cells start as squares of `CELL_SIZE * CELL_SIZE` pixels
const CELL_SIZE: usize = 6;
const MARGIN: usize = 24;
const SIZE: usize = BLOCK * CELL_SIZE + 2 * MARGIN;

const STEPS_PER_FRAME: usize = 2;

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

#[derive(Parser)]
struct Args {
    /// Random seed
    #[clap(long)]
    seed: Option<u64>,

    /// Record the simulation directly to a looping GIF
    #[clap(long)]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[clap(long, default_value_t = 300)]
    frames: usize,
}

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

fn initial_state(seed: u64) -> Result<(ImpArray<usize>, ImpArray<usize>), ImpError> {
    let kinds = init_kinds(BLOCK * BLOCK + 1, seed)?;
    let cells = init_cells(BLOCK, CELL_SIZE, MARGIN)?;
    Ok((cells, kinds))
}

fn run_window(seed: u64) -> Result<(), Box<dyn std::error::Error>> {
    let (mut cells, kinds) = initial_state(seed)?;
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

        for _ in 0..STEPS_PER_FRAME {
            cells = monte_carlo_step(cells, &kinds, seed, time)?;
            time += 1;
        }

        frame = draw(&cells, &kinds)?;
    }

    Ok(())
}

fn record(path: PathBuf, frames: usize, seed: u64) -> Result<(), Box<dyn std::error::Error>> {
    let (mut cells, kinds) = initial_state(seed)?;
    let mut time = 0;
    let colors: Vec<_> = PALETTE.into_iter().chain([BORDER]).collect();
    let mut recorder = Recorder::new(path, SIZE, SIZE, colors)?;

    for frame_index in 0..frames {
        let frame = draw(&cells, &kinds)?;
        recorder.record_frame(frame.data())?;

        if frame_index + 1 < frames {
            for _ in 0..STEPS_PER_FRAME {
                cells = monte_carlo_step(cells, &kinds, seed, time)?;
                time += 1;
            }
        }
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        seed,
        record: path,
        frames,
    } = Args::parse();

    let seed = match seed {
        Some(seed) => seed,
        None => SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64,
    };

    match path {
        Some(path) => record(path, frames, seed),
        None => run_window(seed),
    }
}
