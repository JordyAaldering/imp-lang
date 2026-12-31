use std::{collections::HashMap, fs::File, path::Path};

use gif::{Encoder, Frame, Repeat};

/// Time each frame is shown, in hundredths of a second
const FRAME_DELAY: u16 = 5;

/// Writes frames to a GIF
pub struct Recorder {
    encoder: Encoder<File>,
    width: u16,
    height: u16,
    /// The position in the palette of every color
    indices: HashMap<u32, u8>,
}

impl Recorder {
    pub fn new(
        path: impl AsRef<Path>,
        width: usize,
        height: usize,
        colors: &[u32],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let width = width.try_into()?;
        let height = height.try_into()?;
        let palette = colors
            .iter()
            .flat_map(|&color| [(color >> 16) as u8, (color >> 8) as u8, color as u8])
            .collect::<Vec<_>>();
        let indices = colors.iter().copied().zip(0..=u8::MAX).collect();
        let mut encoder = Encoder::new(File::create(path)?, width, height, &palette)?;
        encoder.set_repeat(Repeat::Infinite)?;

        Ok(Self {
            encoder,
            width,
            height,
            indices,
        })
    }

    pub fn record_frame(&mut self, pixels: &[u32]) -> Result<(), Box<dyn std::error::Error>> {
        if pixels.len() != usize::from(self.width) * usize::from(self.height) {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        let indexed = pixels
            .iter()
            .map(|pixel| self.indices.get(pixel).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or("the frame contains a color that is not in the palette")?;
        let mut frame = Frame::from_indexed_pixels(self.width, self.height, indexed, None);
        frame.delay = FRAME_DELAY;
        self.encoder.write_frame(&frame)?;

        Ok(())
    }
}
