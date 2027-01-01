mod config;
mod record;
#[cfg(test)]
mod test_potts;

include!(concat!(env!("OUT_DIR"), "/potts.rs"));

use std::{
    num::NonZeroUsize,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use clap::Parser;
use imp::*;
use minifb::{Key, Window, WindowOptions};

use crate::config::Config;
use crate::record::Recorder;

#[derive(Parser)]
struct Args {
    /// Read simulation parameters from a TOML file
    #[clap(long, value_name = "FILE")]
    config: PathBuf,

    /// Random seed
    #[clap(long)]
    seed: Option<u64>,

    /// Record the simulation directly to a GIF
    #[clap(long, requires = "frames")]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[clap(long, requires = "record")]
    frames: Option<NonZeroUsize>,
}

/// Run a number of Monte Carlo steps, and draw a frame.
fn monte_carlo_steps(
    cells: ImpArray<usize>,
    kinds: &ImpArray<usize>,
    config: &Config,
    seed: u64,
    time: usize,
    steps: usize,
) -> Result<(ImpArray<usize>, ImpArray<u32>), ImpError> {
    simulate(
        cells,
        kinds.clone(),
        ImpArray::new(
            vec![config.cpm.lambda.len(), config.cpm.lambda.len()],
            config.cpm.adhesion.iter().flatten().copied().collect(),
        ),
        ImpArray::vec(config.cpm.lambda.clone()),
        ImpArray::vec(config.cpm.target.clone()),
        config.cpm.temperature,
        seed,
        time,
        steps,
        ImpArray::vec(config.display.palette.clone()),
        config.display.border,
    )
}

fn initial_state(
    seed: u64,
    config: &Config,
) -> Result<(ImpArray<usize>, ImpArray<usize>), ImpError> {
    let kinds = init_kinds(
        config.grid.blocks * config.grid.blocks + 1,
        config.cpm.lambda.len() - 1,
        seed,
    )?;
    let cells = init_cells(
        config.grid.blocks,
        config.grid.cell_size,
        config.grid.margin,
    )?;
    Ok((cells, kinds))
}

fn run_window(seed: u64, config: &Config) -> Result<(), Box<dyn std::error::Error>> {
    let steps = config.simulation.steps_per_frame;
    let (cells, kinds) = initial_state(seed, config)?;
    let (mut cells, mut frame) = monte_carlo_steps(cells, &kinds, config, seed, 0, 0)?;
    let mut time = 0;
    let options = WindowOptions {
        scale: config.scale(),
        ..WindowOptions::default()
    };
    let size = config.size();
    let mut window = Window::new("Cellular Potts Model", size, size, options)?;
    window.set_target_fps(30);

    while window.is_open() && !window.is_key_down(Key::Escape) {
        window.update_with_buffer(frame.data(), size, size)?;

        (cells, frame) = monte_carlo_steps(cells, &kinds, config, seed, time, steps)?;
        time += steps;
    }

    Ok(())
}

fn record(
    path: PathBuf,
    frames: usize,
    seed: u64,
    config: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    let steps = config.simulation.steps_per_frame;
    let (cells, kinds) = initial_state(seed, config)?;
    let (mut cells, mut frame) = monte_carlo_steps(cells, &kinds, config, seed, 0, 0)?;
    let mut time = 0;
    let colors: Vec<_> = config
        .display
        .palette
        .iter()
        .copied()
        .chain([config.display.border])
        .collect();
    let size = config.size();
    let mut recorder = Recorder::new(path, size, size, colors)?;

    for frame_index in 0..frames {
        recorder.record_frame(frame.data())?;

        if frame_index + 1 < frames {
            (cells, frame) = monte_carlo_steps(cells, &kinds, config, seed, time, steps)?;
            time += steps;
        }
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        config: path,
        seed,
        record: record_path,
        frames,
    } = Args::parse();

    let config = Config::load(&path)?;

    let seed = match seed.or(config.simulation.seed) {
        Some(seed) => seed,
        None => SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64,
    };
    match (record_path, frames) {
        (Some(path), Some(frames)) => record(path, frames.get(), seed, &config),
        (None, None) => run_window(seed, &config),
        _ => unreachable!("Clap requires --record and --frames together"),
    }
}
