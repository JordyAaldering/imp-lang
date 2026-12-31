//! Colors that make the noise look like a terrain, with the noise as the height

/// Number of colors in the palette. A GIF has at most 256, and is smaller with fewer.
const COLORS: usize = 64;

/// Heights outside of this range get the first or the last color. Noise rarely gets there.
const MIN_HEIGHT: f64 = -0.6;
const MAX_HEIGHT: f64 = 0.6;

/// The height up to which a band reaches, and its colors at the bottom and at the top
const BANDS: [(f64, u32, u32); 7] = [
    (-0.18, 0x0B2A55, 0x1F5F9E),      // deep water
    (-0.05, 0x2A74B0, 0x5FB4D0),      // shallow water
    (0.01, 0xD9C48A, 0xE8D8A0),       // sand
    (0.16, 0x7DB954, 0x4C8C3A),       // grass
    (0.27, 0x35753A, 0x24552C),       // forest
    (0.38, 0x6E675F, 0x9A938B),       // rock
    (MAX_HEIGHT, 0xE2E8EE, 0xFFFFFF), // snow
];

/// Mix two colors, from `a` at 0 through `b` at 1.
fn mix(a: u32, b: u32, t: f64) -> u32 {
    [16, 8, 0].into_iter().fold(0, |color, shift| {
        let (a, b) = (
            f64::from((a >> shift) & 0xFF),
            f64::from((b >> shift) & 0xFF),
        );
        color | ((a + (b - a) * t).round() as u32) << shift
    })
}

/// The colors of evenly spaced heights, from low to high
pub fn palette() -> Vec<u32> {
    (0..COLORS)
        .map(|i| {
            let ratio = i as f64 / (COLORS - 1) as f64;
            let height = MIN_HEIGHT + ratio * (MAX_HEIGHT - MIN_HEIGHT);
            let band = BANDS
                .iter()
                .position(|&(top, ..)| height < top)
                .unwrap_or(BANDS.len() - 1);
            let (top, low, high) = BANDS[band];
            let bottom = if band == 0 {
                MIN_HEIGHT
            } else {
                BANDS[band - 1].0
            };
            mix(low, high, ((height - bottom) / (top - bottom)).min(1.0))
        })
        .collect()
}

/// The index in the palette of the color for a noise value
pub fn color_index(noise: f64) -> usize {
    let ratio = (noise - MIN_HEIGHT) / (MAX_HEIGHT - MIN_HEIGHT);
    (ratio.clamp(0.0, 1.0) * (COLORS - 1) as f64).round() as usize
}
