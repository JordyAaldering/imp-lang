use std::{fs::File, path::Path};

use gif::{Encoder, Frame, Repeat};

pub struct Recorder {
    encoder: Encoder<File>,
    width: usize,
    height: usize,
    frame_index: usize,
    previous: Option<Vec<u32>>,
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

    pub fn record_frame(&mut self, pixels: &[u32]) -> Result<(), Box<dyn std::error::Error>> {
        if pixels.len() != self.width * self.height {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        let mut frame = match self.previous.as_deref() {
            None => rgb_frame(self.width, self.height, pixels),
            Some(previous) => self.delta_frame(pixels, previous),
        };

        frame.delay = self.frame_delay();
        self.encoder.write_frame(&frame)?;

        match self.previous.as_deref_mut() {
            Some(previous) => previous.copy_from_slice(pixels),
            None => self.previous = Some(pixels.to_vec()),
        }
        self.frame_index += 1;

        Ok(())
    }

    fn delta_frame(&self, pixels: &[u32], previous: &[u32]) -> Frame<'static> {
        let Some((left, top, right, bottom)) = self.changed_bounds(pixels, previous) else {
            return rgba_frame(1, 1, &[0]);
        };

        let width = right - left + 1;
        let height = bottom - top + 1;
        let mut region = vec![0; width * height];

        for y in top..=bottom {
            for x in left..=right {
                let index = x + y * self.width;
                if pixels[index] != previous[index] {
                    region[(x - left) + (y - top) * width] = pixels[index] | 0xFF00_0000;
                }
            }
        }

        let mut frame = rgba_frame(width, height, &region);
        frame.left = left as u16;
        frame.top = top as u16;
        frame
    }

    fn changed_bounds(
        &self,
        pixels: &[u32],
        previous: &[u32],
    ) -> Option<(usize, usize, usize, usize)> {
        let mut left = self.width;
        let mut top = self.height;
        let mut right = 0;
        let mut bottom = 0;

        for (index, (&current, &old)) in pixels.iter().zip(previous).enumerate() {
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

fn rgb_frame(width: usize, height: usize, pixels: &[u32]) -> Frame<'static> {
    let rgb = pixels
        .iter()
        .flat_map(|&color| [(color >> 16) as u8, (color >> 8) as u8, color as u8])
        .collect::<Vec<_>>();
    Frame::from_rgb(width as u16, height as u16, &rgb)
}

fn rgba_frame(width: usize, height: usize, pixels: &[u32]) -> Frame<'static> {
    let mut rgba = pixels
        .iter()
        .flat_map(|&color| {
            [
                (color >> 16) as u8,
                (color >> 8) as u8,
                color as u8,
                (color >> 24) as u8,
            ]
        })
        .collect::<Vec<_>>();
    Frame::from_rgba(width as u16, height as u16, &mut rgba)
}
