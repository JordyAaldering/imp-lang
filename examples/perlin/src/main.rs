mod options;
mod panel;
mod record;
mod terrain;
#[cfg(test)]
mod test_perlin;

include!(concat!(env!("OUT_DIR"), "/perlin.rs"));

use std::path::{Path, PathBuf};

use clap::Parser;
use imp::*;
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Scale, Window, WindowOptions};

use crate::options::{Options, Setting};
use crate::record::Recorder;

/// Number of pixels the map moves between two recorded frames
const RECORD_STEP: (f64, f64) = (2.0, -1.0);

#[derive(Parser)]
struct Args {
    /// Width of the noise map in pixels
    #[arg(short('w'), long, default_value_t = 320)]
    width: usize,

    /// Height of the noise map in pixels
    #[arg(short('H'), long, default_value_t = 240)]
    height: usize,

    #[command(flatten)]
    options: Options,

    /// Record a moving map directly to a GIF
    #[arg(long)]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[arg(long, default_value_t = 100)]
    frames: usize,
}

/// What the left mouse button is holding
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    /// The map, with the last position of the mouse
    Map(f32, f32),
    /// A slider, with the setting it controls
    Slider(Setting),
    /// A part of the window that does not respond to dragging
    Nothing,
}

/// Convert noise into the colors of a terrain.
fn colorize(noise: &ImpArray<f64>, palette: &[u32], buffer: &mut [u32]) {
    for (pixel, &noise) in buffer.iter_mut().zip(noise.data()) {
        *pixel = palette[terrain::color_index(noise)];
    }
}

/// Render the noise map.
fn render(
    width: usize,
    height: usize,
    options: &Options,
    palette: &[u32],
    buffer: &mut [u32],
) -> Result<(), ImpError> {
    let coords = coordinates(
        width,
        height,
        options.scale,
        options.offset_x,
        options.offset_y,
    )?;
    let noise = fractal_map(
        coords,
        options.octaves,
        options.persistence,
        options.lacunarity,
        options.seed,
    )?;
    colorize(&noise, palette, buffer);
    Ok(())
}

/// Start dragging whatever is at a position in the window.
fn grab(x: f32, y: f32, width: usize, height: usize) -> Drag {
    let (w, h) = (width as f32, height as f32);
    if (0.0..w).contains(&x) && (0.0..h).contains(&y) {
        Drag::Map(x, y)
    } else {
        panel::slider_at(x, y - h, width).map_or(Drag::Nothing, Drag::Slider)
    }
}

fn run_window(
    width: usize,
    height: usize,
    initial: Options,
) -> Result<(), Box<dyn std::error::Error>> {
    let window_height = height + panel::HEIGHT;
    let window_options = WindowOptions {
        scale: Scale::X1,
        ..WindowOptions::default()
    };
    let mut window = Window::new("Perlin noise", width, window_height, window_options)?;
    window.set_target_fps(60);

    let palette = terrain::palette();
    let mut options = initial;
    let mut rendered = None;
    let mut drag = None;
    let mut framebuffer = vec![0u32; width * window_height];

    while window.is_open() && !window.is_key_down(Key::Escape) {
        // Positions outside the window let a drag continue there.
        let mouse = window.get_mouse_pos(MouseMode::Pass);

        if !window.get_mouse_down(MouseButton::Left) {
            drag = None;
        } else if let Some((x, y)) = mouse {
            let held = drag.unwrap_or_else(|| grab(x, y, width, height));
            drag = Some(match held {
                Drag::Map(last_x, last_y) => {
                    options.pan(f64::from(x - last_x), f64::from(y - last_y));
                    Drag::Map(x, y)
                }
                Drag::Slider(setting) => {
                    let ratio = panel::slider_ratio(x, width);
                    setting.set_ratio(&mut options, ratio, (width, height));
                    held
                }
                Drag::Nothing => held,
            });
        }

        if window.is_key_pressed(Key::R, KeyRepeat::No) {
            options = initial;
        }

        let (map, controls) = framebuffer.split_at_mut(width * height);
        if rendered != Some(options) {
            render(width, height, &options, &palette, map)?;
            rendered = Some(options);
        }
        let active = match drag {
            Some(Drag::Slider(setting)) => Some(setting),
            _ => None,
        };
        panel::draw(controls, width, &options, active);
        window.update_with_buffer(&framebuffer, width, window_height)?;
    }

    Ok(())
}

fn record(
    path: &Path,
    frames: usize,
    width: usize,
    height: usize,
    mut options: Options,
) -> Result<(), Box<dyn std::error::Error>> {
    let palette = terrain::palette();
    let mut recorder = Recorder::new(path, width, height, &palette)?;
    let mut framebuffer = vec![0u32; width * height];
    let (dx, dy) = RECORD_STEP;

    for _ in 0..frames {
        render(width, height, &options, &palette, &mut framebuffer)?;
        recorder.record_frame(&framebuffer)?;
        options.pan(dx, dy);
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        width,
        height,
        options,
        record: path,
        frames,
    } = Args::parse();

    if width < panel::MIN_WIDTH || height == 0 {
        return Err(format!(
            "the width must be at least {}, and the height at least 1",
            panel::MIN_WIDTH
        )
        .into());
    }
    options.validate()?;

    match path {
        Some(path) => record(&path, frames, width, height, options),
        None => run_window(width, height, options),
    }
}
