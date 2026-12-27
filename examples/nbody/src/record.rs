use std::{fs::File, path::Path};

use gif::{Encoder, Frame, Repeat};

pub struct Recorder {
    encoder: Encoder<File>,
    width: usize,
    height: usize,
    colors: Vec<u32>,
    transparent: u8,
    frame_index: usize,
    previous: Option<Vec<u32>>,
}

impl Recorder {
    pub fn new(
        path: impl AsRef<Path>,
        width: usize,
        height: usize,
        colors: impl Into<Vec<u32>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let colors = colors.into();
        if colors.is_empty() || colors.len() >= 256 {
            return Err("GIF palettes must contain between 1 and 255 recording colors".into());
        }

        let transparent = colors.len() as u8;
        let palette = colors
            .iter()
            .flat_map(|&color| [(color >> 16) as u8, (color >> 8) as u8, color as u8])
            .chain([0, 0, 0])
            .collect::<Vec<_>>();

        let mut encoder = Encoder::new(
            File::create(path)?,
            width.try_into()?,
            height.try_into()?,
            &palette,
        )?;
        encoder.set_repeat(Repeat::Infinite)?;

        Ok(Self {
            encoder,
            width,
            height,
            colors,
            transparent,
            frame_index: 0,
            previous: None,
        })
    }

    pub fn record_frame(&mut self, pixels: &[u32]) -> Result<(), Box<dyn std::error::Error>> {
        if pixels.len() != self.width * self.height {
            return Err("frame dimensions do not match the recorder dimensions".into());
        }

        let mut frame = match self.previous.as_deref() {
            None => Frame::from_indexed_pixels(
                self.width as u16,
                self.height as u16,
                pixels
                    .iter()
                    .map(|&color| self.color_index(color))
                    .collect::<Vec<_>>(),
                None,
            ),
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

    fn color_index(&self, color: u32) -> u8 {
        self.colors
            .iter()
            .position(|&candidate| candidate == color)
            .expect("all rendered colors must be in the GIF palette") as u8
    }

    fn delta_frame(&self, pixels: &[u32], previous: &[u32]) -> Frame<'static> {
        let Some((left, top, right, bottom)) = self.changed_bounds(pixels, previous) else {
            return Frame::from_indexed_pixels(
                1,
                1,
                vec![self.transparent],
                Some(self.transparent),
            );
        };

        let width = right - left + 1;
        let height = bottom - top + 1;
        let mut indexed = vec![self.transparent; width * height];

        for y in top..=bottom {
            for x in left..=right {
                let index = x + y * self.width;
                if pixels[index] != previous[index] {
                    indexed[(x - left) + (y - top) * width] = self.color_index(pixels[index]);
                }
            }
        }

        let mut frame = Frame::from_indexed_pixels(
            width as u16,
            height as u16,
            indexed,
            Some(self.transparent),
        );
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
