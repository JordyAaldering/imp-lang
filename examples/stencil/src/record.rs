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

    pub fn record_frame(&mut self, pixels: &[u32]) -> Result<(), Box<dyn std::error::Error>> {
        if pixels.len() != usize::from(self.width) * usize::from(self.height) {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        // GIF pixels are either fully transparent or fully opaque
        let mut rgba = pixels
            .iter()
            .flat_map(|&color| {
                let alpha = if color >> 24 < 128 { 0 } else { 255 };
                [(color >> 16) as u8, (color >> 8) as u8, color as u8, alpha]
            })
            .collect::<Vec<_>>();
        let mut frame = Frame::from_rgba(self.width, self.height, &mut rgba);
        frame.delay = FRAME_DELAY;
        // Otherwise the previous frame shows through the transparent pixels
        frame.dispose = DisposalMethod::Background;
        self.encoder.write_frame(&frame)?;

        Ok(())
    }
}
