use std::{fs::File, path::Path};

use gif::{Encoder, Frame, Repeat};

/// Number of shades of gray. Every pixel changes in every frame, so the size of the file mostly
/// depends on how well a single frame compresses, which is better with fewer shades.
const SHADES: usize = 64;

/// Time each frame is shown, in hundredths of a second
const FRAME_DELAY: u16 = 5;

/// Writes grayscale frames to a GIF
pub struct Recorder {
    encoder: Encoder<File>,
    width: u16,
    height: u16,
}

impl Recorder {
    pub fn new(
        path: impl AsRef<Path>,
        width: usize,
        height: usize,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let width = width.try_into()?;
        let height = height.try_into()?;
        let palette = (0..SHADES)
            .flat_map(|shade| [(shade * 255 / (SHADES - 1)) as u8; 3])
            .collect::<Vec<_>>();
        let mut encoder = Encoder::new(File::create(path)?, width, height, &palette)?;
        encoder.set_repeat(Repeat::Infinite)?;

        Ok(Self {
            encoder,
            width,
            height,
        })
    }

    pub fn record_frame(&mut self, pixels: &[u32]) -> Result<(), Box<dyn std::error::Error>> {
        if pixels.len() != usize::from(self.width) * usize::from(self.height) {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        // The channels of a gray pixel are equal, so the lowest one is its brightness.
        let shades = pixels
            .iter()
            .map(|&pixel| ((pixel & 0xFF) as usize * SHADES / 256) as u8)
            .collect::<Vec<_>>();
        let mut frame = Frame::from_indexed_pixels(self.width, self.height, shades, None);
        frame.delay = FRAME_DELAY;
        self.encoder.write_frame(&frame)?;

        Ok(())
    }
}
