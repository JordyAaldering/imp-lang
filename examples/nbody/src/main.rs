//! We have multiple options for the nbody function:
//!
//! 1. 3 arguments; f64[nbodies,3] positions, f64[nbodies,3] velocities, and f64[nbodies] masses
//! 2. 7 arguments; splitting positions and velocities into separate x,y,z arrays
//!    This is faster, but less convenient to write.
//! 3. 1 argument; a struct containing all of the above
//!    This struct could then be generated as AoS or SoA, depending on a pragma on the struct
//!    definition. This is the most convenient and the fastest, but requires significant
//!    effort to implement in the compiler.
//!
//! For now, we go with option 1. It is convenient, fast enough, and is a better test
//! because it mixes 2d and 3d arrays in the same function call.
//!
//! Later, we could have three variants.
//! That provides us with more tests, and a good way to check if all compute
//! the same result. The cleanest way to do this is with three separate binaries.
mod planet;
mod record;
#[cfg(test)]
mod test_nbody;

include!(concat!(env!("OUT_DIR"), "/nbody.rs"));

use std::path::PathBuf;

use clap::Parser;
use imp::*;
use minifb::{Key, Window, WindowOptions};

use crate::planet::*;
use crate::record::Recorder;

const SIZE: usize = 720;
const VIEW_RADIUS: f64 = 35.0;
const BACKGROUND: u32 = 0x08111F;
const COLORS: [u32; 5] = [0xFFD166, 0xE9A76A, 0xE9D8A6, 0x90DDE0, 0x6699FF];

#[derive(Parser)]
struct Args {
    /// Simulated time per step, in years
    #[clap(short('t'), long, default_value_t = 0.05)]
    delta_time: f64,

    /// Record the simulation directly to a GIF
    #[clap(long)]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[clap(long, default_value_t = 300)]
    frames: usize,
}

/// The colors of the trails that the bodies leave behind
fn trail_colors() -> Result<ImpArray<u32>, ImpError> {
    darken(ImpArray::vec(COLORS.to_vec()))
}

fn render(
    pixels: &ImpArray<usize>,
    visible: &ImpArray<bool>,
    trail_colors: &ImpArray<u32>,
    trails: &mut [u32],
    frame: &mut [u32],
) {
    let bodies = || {
        pixels
            .data()
            .chunks_exact(2)
            .map(|pixel| (pixel[0], pixel[1]))
            .zip(visible.data())
            .enumerate()
            .filter_map(|(i, (pixel, &visible))| visible.then_some((i, pixel)))
    };

    for (i, (x, y)) in bodies() {
        trails[x + y * SIZE] = trail_colors.data()[i];
    }

    frame.copy_from_slice(trails);

    for (i, (x, y)) in bodies() {
        for py in y.saturating_sub(3)..=(y + 3).min(SIZE - 1) {
            for px in x.saturating_sub(3)..=(x + 3).min(SIZE - 1) {
                if px.abs_diff(x).pow(2) + py.abs_diff(y).pow(2) <= 9 {
                    frame[px + py * SIZE] = COLORS[i];
                }
            }
        }
    }
}

fn initial_state()
-> Result<(ImpArray<f64>, ImpArray<f64>, ImpArray<f64>), Box<dyn std::error::Error>> {
    #[rustfmt::skip]
    let pos = ImpArray::new(
        vec![5, 3],
        vec![
            SUN.x, SUN.y, SUN.z,
            JUPITER.x, JUPITER.y, JUPITER.z,
            SATURN.x, SATURN.y, SATURN.z,
            URANUS.x, URANUS.y, URANUS.z,
            NEPTUNE.x, NEPTUNE.y, NEPTUNE.z,
        ],
    );

    #[rustfmt::skip]
    let vel = ImpArray::new(
        vec![5, 3],
        vec![
            SUN.vx, SUN.vy, SUN.vz,
            JUPITER.vx, JUPITER.vy, JUPITER.vz,
            SATURN.vx, SATURN.vy, SATURN.vz,
            URANUS.vx, URANUS.vy, URANUS.vz,
            NEPTUNE.vx, NEPTUNE.vy, NEPTUNE.vz,
        ],
    );

    let mass = ImpArray::vec(vec![
        SUN.mass,
        JUPITER.mass,
        SATURN.mass,
        URANUS.mass,
        NEPTUNE.mass,
    ]);
    let vel = offset_momentum(vel, mass.clone())?;

    Ok((pos, vel, mass))
}

fn record(path: PathBuf, frames: usize, delta_time: f64) -> Result<(), Box<dyn std::error::Error>> {
    let (mut pos, mut vel, mass) = initial_state()?;
    let mut trails = vec![BACKGROUND; SIZE * SIZE];
    let mut frame = trails.clone();
    let trail_colors = trail_colors()?;
    let (mut pixels, mut visible) = project(pos.clone(), VIEW_RADIUS, SIZE)?;
    render(&pixels, &visible, &trail_colors, &mut trails, &mut frame);

    let colors = [BACKGROUND]
        .into_iter()
        .chain(COLORS)
        .chain(trail_colors.data().iter().copied())
        .collect::<Vec<_>>();
    let mut recorder = Recorder::new(path, SIZE, SIZE, colors)?;

    for frame_index in 0..frames {
        recorder.record_frame(&frame)?;

        if frame_index + 1 < frames {
            (pos, vel, pixels, visible) =
                advance_and_project(pos, vel, mass.clone(), delta_time, VIEW_RADIUS, SIZE)?;
            render(&pixels, &visible, &trail_colors, &mut trails, &mut frame);
        }
    }

    Ok(())
}

fn run_window(delta_time: f64) -> Result<(), Box<dyn std::error::Error>> {
    let (mut pos, mut vel, mass) = initial_state()?;
    let mut window = Window::new("N-body simulation", SIZE, SIZE, WindowOptions::default())?;
    window.set_target_fps(30);
    let mut trails = vec![BACKGROUND; SIZE * SIZE];
    let mut frame = trails.clone();
    let trail_colors = trail_colors()?;
    let (mut pixels, mut visible) = project(pos.clone(), VIEW_RADIUS, SIZE)?;
    render(&pixels, &visible, &trail_colors, &mut trails, &mut frame);

    while window.is_open() && !window.is_key_down(Key::Escape) {
        window.update_with_buffer(&frame, SIZE, SIZE)?;
        if window.is_open() && !window.is_key_down(Key::Escape) {
            (pos, vel, pixels, visible) =
                advance_and_project(pos, vel, mass.clone(), delta_time, VIEW_RADIUS, SIZE)?;
            render(&pixels, &visible, &trail_colors, &mut trails, &mut frame);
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
