use std::{fs::File, path::Path};

use gif::{DisposalMethod, Encoder, Frame, Repeat};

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

    /// Adds a frame of red, green, blue and alpha bytes. GIF pixels are either fully transparent or
    /// fully opaque, so alpha must be 0 or 255.
    pub fn record_frame(&mut self, rgba: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        if rgba.len() != 4 * usize::from(self.width) * usize::from(self.height) {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        let mut frame = Frame::from_rgba(self.width, self.height, &mut rgba.to_vec());
        frame.delay = FRAME_DELAY;
        // Otherwise the previous frame shows through the transparent pixels
        frame.dispose = DisposalMethod::Background;
        self.encoder.write_frame(&frame)?;

        Ok(())
    }
}
