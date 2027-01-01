mod record;
#[cfg(test)]
mod test_voronoi;

include!(concat!(env!("OUT_DIR"), "/voronoi.rs"));

use std::{path::PathBuf, thread, time::Duration};

use clap::Parser;
use imp::*;
use minifb::{Window, WindowOptions};

use crate::record::Recorder;

const WIDTH: usize = 320;
const HEIGHT: usize = 240;

const SITE_COUNT: usize = 12;

const MIN: [f64; 2] = [-1.0, -0.75];
const MAX: [f64; 2] = [1.0, 0.75];

#[rustfmt::skip]
const COLORS: [u32; SITE_COUNT] = [
    0xE63946, 0x457B9D, 0x2A9D8F, 0xE9C46A,
    0xF4A261, 0x9B5DE5, 0x00B4D8, 0xF15BB5,
    0x80B918, 0xFF6D00, 0x6C757D, 0x8338EC,
];

#[derive(Parser)]
struct Args {
    /// Simulated time per step, in years
    #[clap(short('t'), long, default_value_t = 0.05)]
    delta_time: f64,

    /// Record the animation directly to a GIF
    #[clap(long)]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[clap(long, default_value_t = 300)]
    frames: usize,
}

/// Render one frame.
fn render(time: f64) -> Result<ImpArray<u32>, ImpError> {
    let minimum = ImpArray::vec(MIN.to_vec());
    let maximum = ImpArray::vec(MAX.to_vec());

    let coordinates = gen_coordinates(WIDTH, HEIGHT, minimum, maximum)?;
    let sites = generate_sites(SITE_COUNT, time)?;
    let indices = voronoi_map(coordinates, sites)?;

    colorize(indices, ImpArray::vec(COLORS.to_vec()))
}

fn run_window(delta_time: f64) -> Result<(), Box<dyn std::error::Error>> {
    let mut window = Window::new("Voronoi", WIDTH, HEIGHT, WindowOptions::default())?;
    window.set_target_fps(30);

    let mut time = 0.0;

    while window.is_open() && !window.is_key_down(minifb::Key::Escape) {
        let framebuffer = render(time)?;

        window.update_with_buffer(framebuffer.data(), WIDTH, HEIGHT)?;

        thread::sleep(Duration::from_millis(100));
        time += delta_time;
    }

    Ok(())
}

fn record(path: PathBuf, frames: usize, delta_time: f64) -> Result<(), Box<dyn std::error::Error>> {
    let mut time = 0.0;
    let mut recorder = Recorder::new(path, WIDTH, HEIGHT, COLORS)?;

    for frame_index in 0..frames {
        let framebuffer = render(time)?;
        recorder.record_frame(framebuffer.data())?;

        if frame_index + 1 < frames {
            time += delta_time;
        }
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        delta_time,
        record: path,
        frames,
    } = Args::parse();

    match path {
        Some(path) => record(path, frames, delta_time),
        None => run_window(delta_time),
    }
}
