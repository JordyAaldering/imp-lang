mod record;
#[cfg(test)]
mod test_stencil;

include!(concat!(env!("OUT_DIR"), "/stencil.rs"));

use std::{
    error::Error,
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
};

use clap::Parser;
use font8x8::{BASIC_FONTS, UnicodeFonts};
use imp::*;
use minifb::{Key, MouseButton, MouseMode, Scale, Window, WindowOptions};

use crate::record::Recorder;

const UI_HEIGHT: usize = 52;
const DROPDOWN_WIDTH: usize = 190;
const DROPDOWN_ROW_HEIGHT: usize = 20;
const CONTROL_HEIGHT: usize = 24;
const MIN_WINDOW_WIDTH: usize = 640;
const MAX_WINDOW_WIDTH: usize = 1200;
const MAX_WINDOW_HEIGHT: usize = 900;
const DEFAULT_RADIUS: usize = 2;
const BACKGROUND: u32 = 0x20242B;
const PANEL: u32 = 0x303640;
const PANEL_HOVER: u32 = 0x454D59;
const ACCENT: u32 = 0x4EA1FF;
const TEXT: u32 = 0xF2F5F8;

#[derive(Parser)]
struct Args {
    /// Path to the PNG image to process
    path: PathBuf,

    /// Record every operation as a frame of a GIF
    #[arg(long)]
    record: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Original,
    GaussianBlur,
    BoxBlur,
    MotionBlur,
    Sharpen,
    Outline,
    Emboss,
}

impl Operation {
    const ALL: [Self; 7] = [
        Self::Original,
        Self::GaussianBlur,
        Self::BoxBlur,
        Self::MotionBlur,
        Self::Sharpen,
        Self::Outline,
        Self::Emboss,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::GaussianBlur => "Gaussian blur",
            Self::BoxBlur => "Box blur",
            Self::MotionBlur => "Motion blur",
            Self::Sharpen => "Sharpen",
            Self::Outline => "Outline",
            Self::Emboss => "Emboss",
        }
    }

    fn uses_radius(self) -> bool {
        matches!(self, Self::GaussianBlur | Self::BoxBlur | Self::MotionBlur)
    }
}

struct Image {
    channels: Vec<ImpArray<f64>>,
    color_type: png::ColorType,
    width: usize,
    height: usize,
}

fn pixels_to_channels(
    pixels: &[u8],
    samples: usize,
    width: usize,
    height: usize,
) -> Vec<ImpArray<f64>> {
    (0..samples)
        .map(|channel| {
            let data = pixels
                .iter()
                .skip(channel)
                .step_by(samples)
                .map(|&pixel| f64::from(pixel))
                .collect();
            ImpArray::new(vec![height, width], data)
        })
        .collect()
}

fn read_png(path: &Path) -> Result<Image, Box<dyn Error>> {
    let file = File::open(path)?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;

    let size = reader
        .output_buffer_size()
        .ok_or("failed to determine decoded image size")?;
    let mut pixels = vec![0; size];
    let info = reader.next_frame(&mut pixels)?;

    if info.bit_depth != png::BitDepth::Eight {
        return Err(format!("unsupported bit depth: {:?}", info.bit_depth).into());
    }

    let width = info.width as usize;
    let height = info.height as usize;
    let samples = info.color_type.samples();
    if info.buffer_size() != width * height * samples {
        return Err("decoded PNG size does not match its dimensions".into());
    }

    Ok(Image {
        channels: pixels_to_channels(&pixels[..info.buffer_size()], samples, width, height),
        color_type: info.color_type,
        width,
        height,
    })
}

/// Alpha of the original image, which every operation preserves
fn alpha(image: &Image) -> ImpArray<f64> {
    match image.color_type {
        png::ColorType::GrayscaleAlpha => image.channels[1].clone(),
        png::ColorType::Rgba => image.channels[3].clone(),
        _ => ImpArray::new(
            vec![image.height, image.width],
            vec![255.0; image.height * image.width],
        ),
    }
}

/// Converts filtered color channels to ARGB pixels
fn channels_to_pixels(
    image: &Image,
    channels: &[ImpArray<f64>],
) -> Result<ImpArray<u32>, ImpError> {
    let (r, g, b) = match image.color_type {
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => (0, 0, 0),
        png::ColorType::Rgb | png::ColorType::Rgba => (0, 1, 2),
        png::ColorType::Indexed => unreachable!("EXPAND converts indexed PNGs"),
    };
    pack_argb(
        alpha(image),
        channels[r].clone(),
        channels[g].clone(),
        channels[b].clone(),
    )
}

fn kernel(values: &[&[f64]]) -> ImpArray<f64> {
    let width = values[0].len();
    debug_assert!(values.iter().all(|row| row.len() == width));
    ImpArray::new(
        vec![values.len(), width],
        values.iter().flat_map(|row| row.iter().copied()).collect(),
    )
}

fn operation_kernel(operation: Operation, radius: usize) -> Result<ImpArray<f64>, ImpError> {
    match operation {
        Operation::Original => unreachable!("the original image has no kernel"),
        Operation::GaussianBlur => {
            let weights = binomial_weights(radius * 2 + 1)?;
            normalize(outer_product(weights)?)
        }
        Operation::BoxBlur => box_kernel(radius * 2 + 1),
        Operation::MotionBlur => motion_kernel(radius * 2 + 1),
        Operation::Sharpen => Ok(kernel(&[
            &[0.0, -1.0, 0.0],
            &[-1.0, 5.0, -1.0],
            &[0.0, -1.0, 0.0],
        ])),
        Operation::Outline => unreachable!("outline uses separate Sobel kernels"),
        Operation::Emboss => Ok(kernel(&[
            &[-2.0, -1.0, 0.0],
            &[-1.0, 1.0, 1.0],
            &[0.0, 1.0, 2.0],
        ])),
    }
}

fn process(image: &Image, operation: Operation, radius: usize) -> Result<ImpArray<u32>, ImpError> {
    if operation == Operation::Original {
        return channels_to_pixels(image, &image.channels);
    }
    if operation == Operation::Outline {
        return outline(image);
    }

    let kernel = operation_kernel(operation, radius)?;
    let channels = image
        .channels
        .iter()
        .cloned()
        .map(|channel| stencil(channel, kernel.clone()))
        .collect::<Result<Vec<_>, _>>()?;
    channels_to_pixels(image, &channels)
}

fn outline(image: &Image) -> Result<ImpArray<u32>, ImpError> {
    let color_channels = match image.color_type {
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => 1,
        png::ColorType::Rgb | png::ColorType::Rgba => 3,
        png::ColorType::Indexed => unreachable!("EXPAND converts indexed PNGs"),
    };

    let mut magnitudes = sobel(image.channels[0].clone())?;
    for channel in &image.channels[1..color_channels] {
        magnitudes = maximum(magnitudes, sobel(channel.clone())?)?;
    }

    pack_argb(
        alpha(image),
        magnitudes.clone(),
        magnitudes.clone(),
        magnitudes,
    )
}

fn draw_rect(buffer: &mut [u32], width: usize, x: usize, y: usize, w: usize, h: usize, color: u32) {
    let x_end = (x + w).min(width);
    let height = buffer.len() / width;
    let y_end = (y + h).min(height);
    for py in y.min(height)..y_end {
        for px in x.min(width)..x_end {
            buffer[px + py * width] = color;
        }
    }
}

fn draw_text(buffer: &mut [u32], width: usize, x: usize, y: usize, text: &str, color: u32) {
    for (column, glyph) in text.chars().enumerate() {
        let Some(glyph) = BASIC_FONTS.get(glyph) else {
            continue;
        };
        for (row, bits) in glyph.into_iter().enumerate() {
            for bit in 0..8 {
                if bits & (1 << bit) != 0 {
                    let px = x + column * 8 + bit;
                    let py = y + row;
                    if px < width && py < buffer.len() / width {
                        buffer[px + py * width] = color;
                    }
                }
            }
        }
    }
}

fn inside(pos: Option<(f32, f32)>, x: usize, y: usize, w: usize, h: usize) -> bool {
    pos.is_some_and(|(px, py)| {
        px >= x as f32 && px < (x + w) as f32 && py >= y as f32 && py < (y + h) as f32
    })
}

fn draw_image(
    framebuffer: &mut [u32],
    window_width: usize,
    window_height: usize,
    pixels: &ImpArray<u32>,
) -> Result<(), ImpError> {
    let (image_height, image_width) = (pixels.extent(0), pixels.extent(1));
    let available_height = window_height - UI_HEIGHT;
    let scale = (window_width as f64 / image_width as f64)
        .min(available_height as f64 / image_height as f64);
    let display_width = (image_width as f64 * scale).floor() as usize;
    let display_height = (image_height as f64 * scale).floor() as usize;
    let offset_x = (window_width - display_width) / 2;
    let offset_y = UI_HEIGHT + (available_height - display_height) / 2;

    let image = scale_image(
        pixels.clone(),
        display_height,
        display_width,
        scale,
        BACKGROUND,
    )?;
    for y in 0..display_height {
        let start = offset_x + (offset_y + y) * window_width;
        framebuffer[start..start + display_width]
            .copy_from_slice(&image.data()[y * display_width..(y + 1) * display_width]);
    }

    Ok(())
}

fn draw_controls(
    framebuffer: &mut [u32],
    width: usize,
    operation: Operation,
    radius: usize,
    dropdown_open: bool,
    mouse: Option<(f32, f32)>,
) {
    draw_rect(framebuffer, width, 0, 0, width, UI_HEIGHT, BACKGROUND);
    let dropdown_hovered = inside(mouse, 12, 12, DROPDOWN_WIDTH, CONTROL_HEIGHT);
    draw_rect(
        framebuffer,
        width,
        12,
        12,
        DROPDOWN_WIDTH,
        CONTROL_HEIGHT,
        if dropdown_hovered { PANEL_HOVER } else { PANEL },
    );
    draw_text(framebuffer, width, 20, 20, operation.name(), TEXT);
    draw_text(framebuffer, width, DROPDOWN_WIDTH - 4, 20, "v", TEXT);

    if operation.uses_radius() {
        let track_x = DROPDOWN_WIDTH + 42;
        draw_text(framebuffer, width, track_x, 20, "Radius:", TEXT);
        let slider_x = track_x + 62;
        let slider_width = width.saturating_sub(slider_x + 20);
        if slider_width > 12 {
            draw_rect(
                framebuffer,
                width,
                slider_x,
                22,
                slider_width,
                4,
                PANEL_HOVER,
            );
            let knob_x = slider_x + (radius - 1) * slider_width / 5;
            draw_rect(
                framebuffer,
                width,
                knob_x.saturating_sub(5),
                16,
                10,
                16,
                ACCENT,
            );
            draw_text(
                framebuffer,
                width,
                slider_x + slider_width - 8,
                40,
                &radius.to_string(),
                TEXT,
            );
        }
    }

    if dropdown_open {
        for (index, option) in Operation::ALL.into_iter().enumerate() {
            let y = CONTROL_HEIGHT + 12 + index * DROPDOWN_ROW_HEIGHT;
            let hovered = inside(mouse, 12, y, DROPDOWN_WIDTH, DROPDOWN_ROW_HEIGHT);
            draw_rect(
                framebuffer,
                width,
                12,
                y,
                DROPDOWN_WIDTH,
                DROPDOWN_ROW_HEIGHT,
                if hovered {
                    PANEL_HOVER
                } else if option == operation {
                    ACCENT
                } else {
                    PANEL
                },
            );
            draw_text(framebuffer, width, 20, y + 6, option.name(), TEXT);
        }
    }
}

fn run_window(image: Image) -> Result<(), Box<dyn Error>> {
    let window_width = image.width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
    let window_height = (image.height + UI_HEIGHT).min(MAX_WINDOW_HEIGHT);
    let options = WindowOptions {
        scale: Scale::X1,
        ..WindowOptions::default()
    };
    let mut window = Window::new("Stencil", window_width, window_height, options)?;
    window.set_target_fps(30);

    let mut operation = Operation::Original;
    let mut radius = DEFAULT_RADIUS;
    let mut dropdown_open = false;
    let mut processed = process(&image, operation, radius)?;
    let mut framebuffer = vec![BACKGROUND; window_width * window_height];
    let mut previous_mouse_down = false;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let mouse = window.get_mouse_pos(MouseMode::Clamp);
        let mouse_down = window.get_mouse_down(MouseButton::Left);
        let mouse_pressed = mouse_down && !previous_mouse_down;
        previous_mouse_down = mouse_down;

        let mut selection_changed = false;
        if mouse_pressed && dropdown_open {
            for (index, option) in Operation::ALL.into_iter().enumerate() {
                let y = CONTROL_HEIGHT + 12 + index * DROPDOWN_ROW_HEIGHT;
                if inside(mouse, 12, y, DROPDOWN_WIDTH, DROPDOWN_ROW_HEIGHT) {
                    operation = option;
                    selection_changed = true;
                    dropdown_open = false;
                    break;
                }
            }

            if !selection_changed {
                dropdown_open = false;
            }
        } else if mouse_pressed && inside(mouse, 12, 12, DROPDOWN_WIDTH, CONTROL_HEIGHT) {
            dropdown_open = true;
        }

        let track_x = DROPDOWN_WIDTH + 104;
        let slider_width = window_width.saturating_sub(track_x + 20);
        if operation.uses_radius()
            && mouse_down
            && slider_width > 0
            && inside(mouse, track_x, 12, slider_width, CONTROL_HEIGHT)
        {
            if let Some((mouse_x, _)) = mouse {
                let ratio = ((mouse_x - track_x as f32) / slider_width as f32).clamp(0.0, 1.0);
                let new_radius = (ratio * 5.0).round() as usize + 1;
                if new_radius != radius {
                    radius = new_radius;
                    selection_changed = true;
                }
            }
        }

        if selection_changed {
            processed = process(&image, operation, radius)?;
        }

        framebuffer.fill(BACKGROUND);
        draw_image(&mut framebuffer, window_width, window_height, &processed)?;
        draw_controls(
            &mut framebuffer,
            window_width,
            operation,
            radius,
            dropdown_open,
            mouse,
        );
        window.update_with_buffer(&framebuffer, window_width, window_height)?;
    }

    Ok(())
}

fn record(image: Image, output: &Path) -> Result<(), Box<dyn Error>> {
    let mut recorder = Recorder::new(output, image.width, image.height)?;

    for operation in Operation::ALL {
        let mut frame = process(&image, operation, DEFAULT_RADIUS)?.data().to_vec();
        let label_width = operation.name().len() * 8 + 8;
        let (background, text) = (0xFF00_0000 | BACKGROUND, 0xFF00_0000 | TEXT);
        draw_rect(&mut frame, image.width, 0, 0, label_width, 16, background);
        draw_text(&mut frame, image.width, 4, 4, operation.name(), text);
        recorder.record_frame(&frame)?;
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let Args {
        path,
        record: output,
    } = Args::parse();
    let image = read_png(&path)?;

    match output {
        Some(output) => record(image, &output),
        None => run_window(image),
    }
}
