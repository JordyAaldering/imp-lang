#[cfg(test)]
mod test_perlin;

include!(concat!(env!("OUT_DIR"), "/perlin.rs"));

use clap::Parser;
use imp::*;
use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};

const MIN_SCALE: f64 = 0.001;
const MAX_SCALE: f64 = 0.2;
const DEFAULT_SCALE: f64 = 0.05;
const SLIDER_HEIGHT: usize = 24;

#[derive(Parser)]
struct Args {
    /// Width of the image in pixels
    #[arg(short('w'), long, default_value_t = 320)]
    width: usize,

    /// Height of the image in pixels
    #[arg(short('H'), long, default_value_t = 240)]
    height: usize,
}

fn grayscale(values: &ImpArray<f64>) -> Vec<u32> {
    values
        .data()
        .iter()
        .map(|noise| {
            let gray = (((noise + 1.0) * 127.5).round()).clamp(0.0, 255.0) as u32;
            (gray << 16) | (gray << 8) | gray
        })
        .collect()
}

fn render(width: usize, height: usize, scale: f64) -> Result<Vec<u32>, ImpError> {
    let coords = coordinates(width, height, scale)?;
    let noise = perlin_map(coords)?;
    Ok(grayscale(&noise))
}

fn slider_bounds(width: usize) -> (usize, usize) {
    (12.min(width / 2), width.saturating_sub(13))
}

fn draw_slider(buffer: &mut [u32], width: usize, height: usize, scale: f64) {
    let slider_y = height.saturating_sub(SLIDER_HEIGHT);
    for pixel in &mut buffer[slider_y * width..] {
        *pixel = 0x181818;
    }

    let (start, end) = slider_bounds(width);
    if start > end {
        return;
    }

    let track_y = slider_y + SLIDER_HEIGHT / 2;
    for x in start..=end {
        for y in track_y.saturating_sub(1)..=track_y.saturating_add(1).min(height - 1) {
            buffer[y * width + x] = 0xAAAAAA;
        }
    }

    let ratio = (scale / MIN_SCALE).log10() / (MAX_SCALE / MIN_SCALE).log10();
    let knob_x = start + (ratio * (end - start) as f64).round() as usize;
    let radius = 5.min(height.saturating_sub(slider_y) / 2);
    for x in knob_x.saturating_sub(radius)..=knob_x.saturating_add(radius).min(width - 1) {
        for y in track_y.saturating_sub(radius)..=track_y.saturating_add(radius).min(height - 1) {
            buffer[y * width + x] = 0xFFFFFF;
        }
    }
}

fn scale_from_x(x: f32, width: usize) -> f64 {
    let (start, end) = slider_bounds(width);
    if start >= end {
        return DEFAULT_SCALE;
    }

    let ratio = ((x as f64 - start as f64) / (end - start) as f64).clamp(0.0, 1.0);
    MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(ratio)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args { width, height } = Args::parse();

    let mut scale = DEFAULT_SCALE;
    let mut framebuffer = render(width, height, scale)?;
    let mut window = Window::new("Perlin noise", width, height, WindowOptions::default())?;
    let mut dragging = false;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let mouse_down = window.get_mouse_down(MouseButton::Left);
        if mouse_down {
            if let Some((x, y)) = window.get_mouse_pos(MouseMode::Clamp) {
                let slider_y = height.saturating_sub(SLIDER_HEIGHT);
                dragging |= y >= slider_y as f32;
                if dragging {
                    scale = scale_from_x(x, width);
                    framebuffer = render(width, height, scale)?;
                }
            }
        } else {
            dragging = false;
        }

        draw_slider(&mut framebuffer, width, height, scale);
        window.update_with_buffer(&framebuffer, width, height)?;
    }

    Ok(())
}
