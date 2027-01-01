use std::{fs::File, path::Path};

use gif::{Encoder, Frame, Repeat};
use imp::*;

use crate::delta_rgba;

pub struct Recorder {
    encoder: Encoder<File>,
    width: usize,
    height: usize,
    frame_index: usize,
    previous: Option<ImpArray<u8>>,
}

impl Recorder {
    pub fn new(
        path: impl AsRef<Path>,
        width: usize,
        height: usize,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut encoder = Encoder::new(
            File::create(path)?,
            width.try_into()?,
            height.try_into()?,
            &[],
        )?;
        encoder.set_repeat(Repeat::Infinite)?;

        Ok(Self {
            encoder,
            width,
            height,
            frame_index: 0,
            previous: None,
        })
    }

    /// Adds a frame of red, green and blue bytes, of shape [height, width, 3].
    pub fn record_frame(&mut self, colors: ImpArray<u8>) -> Result<(), Box<dyn std::error::Error>> {
        if colors.shape() != [self.height, self.width, 3] {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        let mut frame = match &self.previous {
            None => Frame::from_rgb(self.width as u16, self.height as u16, colors.data()),
            Some(previous) => self.delta_frame(&colors, previous)?,
        };

        frame.delay = self.frame_delay();
        self.encoder.write_frame(&frame)?;

        self.previous = Some(colors);
        self.frame_index += 1;

        Ok(())
    }

    fn delta_frame(
        &self,
        colors: &ImpArray<u8>,
        previous: &ImpArray<u8>,
    ) -> Result<Frame<'static>, ImpError> {
        let bounds = self.changed_bounds(colors.data(), previous.data());
        let Some((left, top, right, bottom)) = bounds else {
            return Ok(Frame::from_rgba(1, 1, &mut [0; 4]));
        };

        let width = right - left + 1;
        let height = bottom - top + 1;
        let region = delta_rgba(colors.clone(), previous.clone(), top, left, height, width)?;

        let mut rgba = region.data().to_vec();
        let mut frame = Frame::from_rgba(width as u16, height as u16, &mut rgba);
        frame.left = left as u16;
        frame.top = top as u16;
        Ok(frame)
    }

    fn changed_bounds(
        &self,
        colors: &[u8],
        previous: &[u8],
    ) -> Option<(usize, usize, usize, usize)> {
        let mut left = self.width;
        let mut top = self.height;
        let mut right = 0;
        let mut bottom = 0;

        let pixels = colors.chunks_exact(3).zip(previous.chunks_exact(3));
        for (index, (current, old)) in pixels.enumerate() {
            if current == old {
                continue;
            }

            let x = index % self.width;
            let y = index / self.width;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }

        (left <= right).then_some((left, top, right, bottom))
    }

    fn frame_delay(&self) -> u16 {
        (((self.frame_index + 1) * 10 / 3) - (self.frame_index * 10 / 3)) as u16
    }
}
