//! https://conwaylife.appspot.com/library/

mod record;
#[cfg(test)]
mod test_conway;

include!(concat!(env!("OUT_DIR"), "/conway.rs"));

use std::{
    fs::File,
    path::PathBuf,
    time::{Duration, Instant},
};

use ca_formats::rle::Rle;
use clap::Parser;
use imp::*;
use minifb::{Key, Scale, Window, WindowOptions};

use crate::record::Recorder;

const PALETTE: [u32; 5] = [0x000000, 0x9DDC15, 0xFFD539, 0xF58F20, 0xCA204D];

#[derive(Parser)]
struct Args {
    /// Path to the RLE file to load
    path: PathBuf,

    /// Time to sleep between steps in milliseconds
    #[clap(short('s'), long, default_value_t = 50)]
    sleep_ms: u64,

    /// Record the simulation directly to a looping GIF
    #[clap(long)]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[clap(long, default_value_t = 300)]
    frames: usize,
}

fn render(cells: &ImpArray<bool>, ages: &mut [u8], frame: &mut [u32]) {
    for ((pixel, age), &alive) in frame.iter_mut().zip(ages).zip(cells.data()) {
        *age = if alive { (*age + 1).min(4) } else { 0 };
        *pixel = PALETTE[*age as usize];
    }
}

fn initial_state(
    path: PathBuf,
) -> Result<(ImpArray<bool>, usize, usize), Box<dyn std::error::Error>> {
    let file = File::open(path).unwrap();
    let rle = Rle::new_from_file(file).unwrap();

    let header = rle.header_data().unwrap();
    let xres = header.x as usize;
    let yres = header.y as usize;

    let mut data = vec![false; yres * xres];

    for cell in rle {
        let (x, y) = cell.unwrap().position;
        let idx = x as usize + y as usize * xres;
        data[idx] = true;
    }

    Ok((ImpArray::new(vec![yres, xres], data), xres, yres))
}

fn run_window(path: PathBuf, sleep_ms: u64) -> Result<(), Box<dyn std::error::Error>> {
    let (mut arr, xres, yres) = initial_state(path)?;
    let mut frame = vec![0; xres * yres];
    let mut ages = vec![0; xres * yres];
    render(&arr, &mut ages, &mut frame);

    let options = WindowOptions {
        scale: Scale::X8,
        ..WindowOptions::default()
    };
    let mut window = Window::new("Conway's Game of Life", xres, yres, options)?;
    window.set_target_fps(30);

    let delay = Duration::from_millis(sleep_ms);
    let mut last_step = Instant::now();
    while window.is_open() && !window.is_key_down(Key::Escape) {
        window.update_with_buffer(&frame, xres, yres)?;
        if window.is_open() && !window.is_key_down(Key::Escape) && last_step.elapsed() >= delay {
            arr = step(arr)?;
            render(&arr, &mut ages, &mut frame);
            last_step = Instant::now();
        }
    }

    Ok(())
}

fn record(path: PathBuf, output: PathBuf, frames: usize) -> Result<(), Box<dyn std::error::Error>> {
    let (mut arr, xres, yres) = initial_state(path)?;
    let mut frame = vec![0; xres * yres];
    let mut ages = vec![0; xres * yres];
    render(&arr, &mut ages, &mut frame);

    let mut recorder = Recorder::new(output, xres, yres, PALETTE)?;

    for frame_index in 0..frames {
        recorder.record_frame(&frame)?;

        if frame_index + 1 < frames {
            arr = step(arr)?;
            render(&arr, &mut ages, &mut frame);
        }
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        path,
        sleep_ms,
        record: output,
        frames,
    } = Args::parse();

    match output {
        Some(output) => record(path, output, frames),
        None => run_window(path, sleep_ms),
    }
}
