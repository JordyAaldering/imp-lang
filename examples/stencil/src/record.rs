use std::{fs::File, path::Path};

use gif::{Encoder, Frame, Repeat};

/// Time each frame is shown, in hundredths of a second
const FRAME_DELAY: u16 = 100;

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
        let mut encoder = Encoder::new(File::create(path)?, width, height, &[])?;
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

        let rgb = pixels
            .iter()
            .flat_map(|&color| [(color >> 16) as u8, (color >> 8) as u8, color as u8])
            .collect::<Vec<_>>();
        let mut frame = Frame::from_rgb(self.width, self.height, &rgb);
        frame.delay = FRAME_DELAY;
        self.encoder.write_frame(&frame)?;

        Ok(())
    }
}
