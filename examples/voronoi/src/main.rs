mod record;
#[cfg(test)]
mod test_voronoi;

include!(concat!(env!("OUT_DIR"), "/voronoi.rs"));

use std::{f64::consts::TAU, path::PathBuf, thread, time::Duration};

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

    /// Record the animation directly to a looping GIF
    #[clap(long)]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[clap(long, default_value_t = 300)]
    frames: usize,
}

/// Generate moving Voronoi sites.
///
/// Each site follows an elliptical trajectory with its own
/// frequency, phase and radius.
fn generate_sites(time: f64) -> Vec<f64> {
    let mut sites = Vec::with_capacity(SITE_COUNT * 2);

    for i in 0..SITE_COUNT {
        let phase = i as f64 * TAU / SITE_COUNT as f64;

        let frequency = 0.35 + (i % 4) as f64 * 0.12;
        let radius_x = 0.35 + (i % 3) as f64 * 0.12;
        let radius_y = 0.30 + (i % 4) as f64 * 0.08;

        let angle = phase + time * frequency;

        let x = radius_x * angle.cos();
        let y = radius_y * (angle * 1.3).sin();

        sites.push(x);
        sites.push(y);
    }

    sites
}

/// Convert the site indices into RGB framebuffer pixels.
fn colorize(indices: &ImpArray<usize>, buffer: &mut [u32]) {
    for (i, &index) in indices.data().iter().enumerate() {
        buffer[i] = COLORS[index as usize % SITE_COUNT];
    }
}

/// Render one frame.
fn render(time: f64, buffer: &mut [u32]) -> Result<(), Box<dyn std::error::Error>> {
    let minimum = ImpArray::vec(MIN.to_vec());
    let maximum = ImpArray::vec(MAX.to_vec());

    let coordinates = gen_coordinates(WIDTH, HEIGHT, minimum, maximum)?;

    let sites = ImpArray::new(vec![SITE_COUNT, 2], generate_sites(time));

    let indices = voronoi_map(coordinates, sites)?;

    colorize(&indices, buffer);

    Ok(())
}

fn run_window(delta_time: f64) -> Result<(), Box<dyn std::error::Error>> {
    let mut window = Window::new("Voronoi", WIDTH, HEIGHT, WindowOptions::default())?;
    window.set_target_fps(30);

    let mut time = 0.0;
    let mut framebuffer = vec![0u32; WIDTH * HEIGHT];

    while window.is_open() && !window.is_key_down(minifb::Key::Escape) {
        render(time, &mut framebuffer)?;

        window.update_with_buffer(&framebuffer, WIDTH, HEIGHT)?;

        thread::sleep(Duration::from_millis(100));
        time += delta_time;
    }

    Ok(())
}

fn record(path: PathBuf, frames: usize, delta_time: f64) -> Result<(), Box<dyn std::error::Error>> {
    let mut time = 0.0;
    let mut framebuffer = vec![0u32; WIDTH * HEIGHT];
    let mut recorder = Recorder::new(path, WIDTH, HEIGHT, COLORS)?;

    for frame_index in 0..frames {
        render(time, &mut framebuffer)?;
        recorder.record_frame(&framebuffer)?;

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
