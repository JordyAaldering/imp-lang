//! Colors that make the noise look like a terrain, with the noise as the height

use imp::*;

use crate::terrain_palette;

/// Number of colors in the palette. A GIF has at most 256, and is smaller with fewer.
pub const COLORS: usize = 64;

/// Heights outside of this range get the first or the last color. Noise rarely gets there.
pub const MIN_HEIGHT: f64 = -0.6;
pub const MAX_HEIGHT: f64 = 0.6;

/// The height up to which a band reaches, and its colors at the bottom and at the top
pub const BANDS: [(f64, u32, u32); 7] = [
    (-0.18, 0x0B2A55, 0x1F5F9E),      // deep water
    (-0.05, 0x2A74B0, 0x5FB4D0),      // shallow water
    (0.01, 0xD9C48A, 0xE8D8A0),       // sand
    (0.16, 0x7DB954, 0x4C8C3A),       // grass
    (0.27, 0x35753A, 0x24552C),       // forest
    (0.38, 0x6E675F, 0x9A938B),       // rock
    (MAX_HEIGHT, 0xE2E8EE, 0xFFFFFF), // snow
];

/// The colors of evenly spaced heights, from low to high
pub fn palette() -> Result<ImpArray<u32>, ImpError> {
    terrain_palette(
        COLORS,
        MIN_HEIGHT,
        MAX_HEIGHT,
        ImpArray::vec(BANDS.iter().map(|band| band.0).collect()),
        ImpArray::vec(BANDS.iter().map(|band| band.1).collect()),
        ImpArray::vec(BANDS.iter().map(|band| band.2).collect()),
    )
}

/// Convert noise into the colors of a terrain.
pub fn colorize(noise: ImpArray<f64>, palette: &ImpArray<u32>) -> Result<ImpArray<u32>, ImpError> {
    crate::colorize(noise, MIN_HEIGHT, MAX_HEIGHT, palette.clone())
}
