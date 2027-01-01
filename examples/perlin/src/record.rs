use std::{fs::File, path::Path};

use gif::{Encoder, Frame, Repeat};

/// Time each frame is shown, in hundredths of a second
const FRAME_DELAY: u16 = 5;

/// Writes frames to a GIF
pub struct Recorder {
    encoder: Encoder<File>,
    width: u16,
    height: u16,
}

impl Recorder {
    /// `palette` has the red, green and blue bytes of every color.
    pub fn new(
        path: impl AsRef<Path>,
        width: usize,
        height: usize,
        palette: &[u8],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let width = width.try_into()?;
        let height = height.try_into()?;
        let mut encoder = Encoder::new(File::create(path)?, width, height, palette)?;
        encoder.set_repeat(Repeat::Infinite)?;

        Ok(Self {
            encoder,
            width,
            height,
        })
    }

    /// Adds a frame, of which every pixel is an index into the palette.
    pub fn record_frame(&mut self, pixels: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        if pixels.len() != usize::from(self.width) * usize::from(self.height) {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        let mut frame = Frame::from_indexed_pixels(self.width, self.height, pixels, None);
        frame.delay = FRAME_DELAY;
        self.encoder.write_frame(&frame)?;

        Ok(())
    }
}
