//! The control panel below the noise map

use font8x8::{BASIC_FONTS, UnicodeFonts};

use crate::options::{Options, Setting};

const GLYPH_SIZE: usize = 8;
const MARGIN: usize = 12;
const ROW_HEIGHT: usize = 20;
/// Space for the longest name, and for the longest value
const NAME_WIDTH: usize = 12 * GLYPH_SIZE;
const VALUE_WIDTH: usize = 7 * GLYPH_SIZE;
const KNOB_WIDTH: usize = 8;

/// One row per slider, and one for the offset
pub const HEIGHT: usize = (Setting::ALL.len() + 1) * ROW_HEIGHT + MARGIN;
pub const MIN_WIDTH: usize = 320;

const BACKGROUND: u32 = 0x20242B;
const TRACK: u32 = 0x454D59;
const ACCENT: u32 = 0x4EA1FF;
const TEXT: u32 = 0xF2F5F8;

/// The start and the length of the slider tracks
fn track(width: usize) -> (usize, usize) {
    let start = MARGIN + NAME_WIDTH;
    (start, width - start - VALUE_WIDTH - MARGIN)
}

/// The slider at a position, relative to the top left of the panel
pub fn slider_at(x: f32, y: f32, width: usize) -> Option<Setting> {
    let (start, length) = track(width);
    let grab = KNOB_WIDTH / 2;
    let columns = (start - grab) as f32..(start + length + grab) as f32;
    let y = y - (MARGIN / 2) as f32;
    if !columns.contains(&x) || y < 0.0 {
        return None;
    }
    Setting::ALL.get(y as usize / ROW_HEIGHT).copied()
}

/// The position on the slider track, below 0 or above 1 when next to it
pub fn slider_ratio(x: f32, width: usize) -> f64 {
    let (start, length) = track(width);
    (f64::from(x) - start as f64) / length as f64
}

fn draw_rect(buffer: &mut [u32], width: usize, x: usize, y: usize, w: usize, h: usize, color: u32) {
    for row in buffer.chunks_exact_mut(width).skip(y).take(h) {
        row[x..x + w].fill(color);
    }
}

fn draw_text(buffer: &mut [u32], width: usize, x: usize, y: usize, text: &str, color: u32) {
    for (column, char) in text.chars().enumerate() {
        let glyph = BASIC_FONTS.get(char).unwrap_or_default();
        for (row, bits) in glyph.into_iter().enumerate() {
            for bit in (0..GLYPH_SIZE).filter(|bit| bits & (1 << bit) != 0) {
                let px = x + column * GLYPH_SIZE + bit;
                if px < width {
                    buffer[(y + row) * width + px] = color;
                }
            }
        }
    }
}

/// Draws the panel into a buffer of `width` by `HEIGHT` pixels
pub fn draw(buffer: &mut [u32], width: usize, options: &Options, active: Option<Setting>) {
    buffer.fill(BACKGROUND);

    let (start, length) = track(width);
    for (i, setting) in Setting::ALL.into_iter().enumerate() {
        let center = MARGIN / 2 + i * ROW_HEIGHT + ROW_HEIGHT / 2;
        let text_y = center - GLYPH_SIZE / 2;
        draw_text(buffer, width, MARGIN, text_y, setting.name(), TEXT);

        let knob = (setting.ratio(options).clamp(0.0, 1.0) * length as f64).round() as usize;
        draw_rect(buffer, width, start, center - 1, length, 3, TRACK);
        draw_rect(buffer, width, start, center - 1, knob, 3, ACCENT);
        let color = if active == Some(setting) {
            TEXT
        } else {
            ACCENT
        };
        let knob_x = start + knob - KNOB_WIDTH / 2;
        draw_rect(buffer, width, knob_x, center - 6, KNOB_WIDTH, 13, color);

        let value_x = start + length + GLYPH_SIZE;
        let text = setting.text(options);
        draw_text(buffer, width, value_x, text_y, &text, TEXT);
    }

    let text_y = MARGIN / 2 + Setting::ALL.len() * ROW_HEIGHT + (ROW_HEIGHT - GLYPH_SIZE) / 2;
    let offset = format!("{:.2}, {:.2}", options.offset_x, options.offset_y);
    draw_text(buffer, width, MARGIN, text_y, "Offset", TEXT);
    draw_text(buffer, width, start, text_y, &offset, TEXT);
}
