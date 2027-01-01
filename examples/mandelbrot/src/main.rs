mod record;
#[cfg(test)]
mod test_mandelbrot;
mod view;

include!(concat!(env!("OUT_DIR"), "/mandelbrot.rs"));

use std::{path::PathBuf, time::Instant};

use clap::Parser;
use imp::*;
use minifb::{Key, MouseButton, MouseMode, Window};

use crate::record::Recorder;
use crate::view::*;

const FPS: f64 = 30.0;

#[derive(Parser)]
struct Args {
    /// Width of the window in pixels
    #[arg(short('w'), long, default_value_t = 400)]
    width: usize,

    /// Maximum number of escape time iterations
    #[arg(short('d'), long, default_value_t = 256)]
    depth: usize,

    /// Automatically zoom toward a complex coordinate (real,imaginary)
    #[arg(long, value_parser = parse_complex, allow_hyphen_values = true)]
    zoom: Option<(f64, f64)>,

    /// Automatic zoom magnification factor per second
    #[arg(long, default_value_t = 1.5, value_parser = parse_zoom_speed)]
    zoom_speed: f64,

    /// Record the automatic zoom directly to a GIF
    #[arg(long, requires = "zoom")]
    record: Option<PathBuf>,

    /// Number of frames to record
    #[arg(long, default_value_t = 300)]
    frames: usize,
}

fn parse_complex(value: &str) -> Result<(f64, f64), String> {
    let (real, imaginary) = value
        .split_once(',')
        .ok_or("expected a complex coordinate as real,imaginary")?;
    let real: f64 = real.parse().map_err(|_| "invalid real component")?;
    let imaginary: f64 = imaginary
        .parse()
        .map_err(|_| "invalid imaginary component")?;
    if !real.is_finite() || !imaginary.is_finite() {
        return Err("complex coordinate components must be finite".into());
    }
    Ok((real, imaginary))
}

fn parse_zoom_speed(value: &str) -> Result<f64, String> {
    let speed: f64 = value.parse().map_err(|_| "invalid zoom speed")?;
    if !speed.is_finite() || speed <= 1.0 {
        return Err("zoom speed must be finite and greater than 1".into());
    }
    Ok(speed)
}

/// Two opposite corners of a view
fn corners(view: &View) -> (ImpArray<f64>, ImpArray<f64>) {
    (
        ImpArray::vec(vec![view.xmin, view.ymin]),
        ImpArray::vec(vec![view.xmax, view.ymax]),
    )
}

fn render_view(
    width: usize,
    height: usize,
    depth: usize,
    view: &View,
) -> Result<ImpArray<u32>, ImpError> {
    let (cmin, cmax) = corners(view);
    render(width, height, cmin, cmax, depth)
}

fn selection_end(start: (f32, f32), cursor: (f32, f32)) -> (f32, f32) {
    let dx = cursor.0 - start.0;
    let dy = cursor.1 - start.1;
    let width = dx.abs().min(dy.abs() * 4.0 / 3.0);
    let height = width * 3.0 / 4.0;
    (
        start.0 + dx.signum() * width,
        start.1 + dy.signum() * height,
    )
}

fn draw_selection(
    width: usize,
    height: usize,
    buffer: &mut [u32],
    start: (f32, f32),
    end: (f32, f32),
) {
    let x0 = (start.0.min(end.0) as usize).min(width - 1);
    let x1 = (start.0.max(end.0) as usize).min(width - 1);
    let y0 = (start.1.min(end.1) as usize).min(height - 1);
    let y1 = (start.1.max(end.1) as usize).min(height - 1);

    let color = 0xFFFFFF;

    for x in x0..=x1 {
        buffer[x + y0 * width] = color;
        buffer[x + y1 * width] = color;
    }

    for y in y0..=y1 {
        buffer[x0 + y * width] = color;
        buffer[x1 + y * width] = color;
    }
}

fn run_window(
    width: usize,
    depth: usize,
    zoom: Option<(f64, f64)>,
    zoom_speed: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut zoom = zoom;
    let height = (width as f64 * 0.75) as usize;

    let mut window = Window::new(
        "Mandelbrot",
        width,
        height,
        minifb::WindowOptions::default(),
    )?;

    window.set_target_fps(FPS as usize);

    let mut view = INITIAL_VIEW;
    let mut history: Vec<View> = Vec::new();

    let mut framebuffer = render_view(width, height, depth, &view)?;
    let mut display_buffer = vec![0u32; width * height];

    let mut dragging = false;
    let mut drag_start = (0f32, 0f32);
    let mut drag_end = (0f32, 0f32);

    let mut previous_left = false;
    let mut previous_right = false;
    let mut last_zoom = Instant::now();

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let mouse_pos = window.get_mouse_pos(MouseMode::Clamp);

        let left_down = window.get_mouse_down(MouseButton::Left);
        let right_down = window.get_mouse_down(MouseButton::Right);

        let left_pressed = left_down && !previous_left;
        let left_released = !left_down && previous_left;
        let right_pressed = right_down && !previous_right;

        previous_left = left_down;
        previous_right = right_down;

        if zoom.is_none() {
            if let Some(pos) = mouse_pos {
                if left_pressed {
                    dragging = true;
                    drag_start = pos;
                    drag_end = pos;
                }

                if dragging && left_down {
                    drag_end = selection_end(drag_start, pos);
                }
            }

            // Zoom into the selected region when the mouse is released.
            if dragging && left_released {
                dragging = false;

                let dx = (drag_end.0 - drag_start.0).abs();
                let dy = (drag_end.1 - drag_start.1).abs();

                // Ignore accidental clicks and very small selections.
                if dx >= 3.0 && dy >= 3.0 {
                    history.push(view);
                    view = view.zoom_to_selection(width, height, drag_start, drag_end);

                    framebuffer = render_view(width, height, depth, &view)?;
                }
            }

            // Right-click restores the previous view.
            if right_pressed {
                if let Some(previous_view) = history.pop() {
                    view = previous_view;
                    framebuffer = render_view(width, height, depth, &view)?;
                }
            }
        } else if let Some(target) = zoom {
            let now = Instant::now();
            let scale = zoom_speed.powf(-now.duration_since(last_zoom).as_secs_f64());
            if scale < 1.0 {
                last_zoom = now;
                if let Some(next_view) = view.zoom_toward(target, scale) {
                    view = next_view;
                    framebuffer = render_view(width, height, depth, &view)?;
                } else {
                    eprintln!("Automatic zoom stopped: floating-point precision exhausted.");
                    zoom = None;
                }
            }
        }

        // Start with the unmodified Mandelbrot image.
        display_buffer.copy_from_slice(framebuffer.data());

        // Draw the selection rectangle on top of the image.
        if dragging {
            draw_selection(width, height, &mut display_buffer, drag_start, drag_end);
        }

        window.update_with_buffer(&display_buffer, width, height)?;
    }

    Ok(())
}

fn record(
    path: PathBuf,
    frames: usize,
    width: usize,
    depth: usize,
    target: (f64, f64),
    zoom_speed: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    let height = (width as f64 * 0.75) as usize;
    let mut view = INITIAL_VIEW;
    let mut recorder = Recorder::new(path, width, height)?;
    let scale = zoom_speed.powf(-1.0 / FPS);

    for frame_index in 0..frames {
        let (cmin, cmax) = corners(&view);
        recorder.record_frame(render_rgb(width, height, cmin, cmax, depth)?)?;

        if frame_index + 1 < frames {
            let Some(next_view) = view.zoom_toward(target, scale) else {
                return Err("automatic zoom exhausted floating-point precision".into());
            };
            view = next_view;
        }
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        width,
        depth,
        zoom,
        zoom_speed,
        record: path,
        frames,
    } = Args::parse();

    match path {
        Some(path) => record(path, frames, width, depth, zoom.unwrap(), zoom_speed),
        None => run_window(width, depth, zoom, zoom_speed),
    }
}
