use std::ops::RangeInclusive;

use clap::Args;

// Not a doc comment, as clap would show it as the description of the program.
// What part of the noise to show, and how to generate it
#[derive(Args, Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Distance in noise space between two pixels; smaller values zoom in
    #[arg(short, long, default_value_t = 0.01)]
    pub scale: f64,

    /// Horizontal position in noise space of the left edge
    #[arg(short('x'), long, default_value_t = 0.0, allow_negative_numbers = true)]
    pub offset_x: f64,

    /// Vertical position in noise space of the top edge
    #[arg(short('y'), long, default_value_t = 0.0, allow_negative_numbers = true)]
    pub offset_y: f64,

    /// Number of layers of noise
    #[arg(short, long, default_value_t = 4)]
    pub octaves: usize,

    /// Amplitude of each layer relative to the previous one
    #[arg(short, long, default_value_t = 0.5)]
    pub persistence: f64,

    /// Frequency of each layer relative to the previous one
    #[arg(short, long, default_value_t = 2.0)]
    pub lacunarity: f64,

    /// Selects a different noise map
    #[arg(short('r'), long, default_value_t = 0)]
    pub seed: usize,
}

impl Options {
    pub fn validate(&self) -> Result<(), String> {
        for setting in Setting::ALL {
            let (value, range) = (setting.get(self), setting.range());
            if !range.contains(&value) {
                return Err(format!(
                    "{} must be from {} through {}, found {value}",
                    setting.name().to_lowercase(),
                    range.start(),
                    range.end(),
                ));
            }
        }
        if !self.offset_x.is_finite() || !self.offset_y.is_finite() {
            return Err("the offset must be finite".into());
        }
        Ok(())
    }

    /// Moves the map by a number of pixels
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.offset_x -= dx * self.scale;
        self.offset_y -= dy * self.scale;
    }

    /// Changes the scale while the noise at pixel (x, y) stays in place
    pub fn zoom(&mut self, scale: f64, x: f64, y: f64) {
        let range = Setting::Scale.range();
        let scale = scale.clamp(*range.start(), *range.end());
        self.offset_x += x * (self.scale - scale);
        self.offset_y += y * (self.scale - scale);
        self.scale = scale;
    }
}

/// An option with a slider
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Scale,
    Octaves,
    Persistence,
    Lacunarity,
    Seed,
}

impl Setting {
    pub const ALL: [Self; 5] = [
        Self::Scale,
        Self::Octaves,
        Self::Persistence,
        Self::Lacunarity,
        Self::Seed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Scale => "Scale",
            Self::Octaves => "Octaves",
            Self::Persistence => "Persistence",
            Self::Lacunarity => "Lacunarity",
            Self::Seed => "Seed",
        }
    }

    pub fn range(self) -> RangeInclusive<f64> {
        match self {
            Self::Scale => 0.001..=0.2,
            Self::Octaves => 1.0..=8.0,
            Self::Persistence => 0.0..=1.0,
            Self::Lacunarity => 1.0..=4.0,
            Self::Seed => 0.0..=255.0,
        }
    }

    fn get(self, options: &Options) -> f64 {
        match self {
            Self::Scale => options.scale,
            Self::Octaves => options.octaves as f64,
            Self::Persistence => options.persistence,
            Self::Lacunarity => options.lacunarity,
            Self::Seed => options.seed as f64,
        }
    }

    /// The value as text, at most 6 characters
    pub fn text(self, options: &Options) -> String {
        match self {
            Self::Scale => format!("{:.4}", options.scale),
            Self::Persistence | Self::Lacunarity => format!("{:.2}", self.get(options)),
            Self::Octaves | Self::Seed => self.get(options).to_string(),
        }
    }

    /// Position of the slider knob, from 0 through 1. The scale slider is logarithmic.
    pub fn ratio(self, options: &Options) -> f64 {
        let (min, max) = self.range().into_inner();
        let value = self.get(options);
        match self {
            Self::Scale => (value / min).ln() / (max / min).ln(),
            _ => (value - min) / (max - min),
        }
    }

    /// Sets the value for a position of the slider knob. A new scale keeps the center of a map of
    /// `size` pixels in place.
    pub fn set_ratio(self, options: &mut Options, ratio: f64, size: (usize, usize)) {
        let (min, max) = self.range().into_inner();
        let ratio = ratio.clamp(0.0, 1.0);
        let value = min + ratio * (max - min);
        match self {
            Self::Scale => {
                let scale = min * (max / min).powf(ratio);
                options.zoom(scale, size.0 as f64 / 2.0, size.1 as f64 / 2.0);
            }
            Self::Octaves => options.octaves = value.round() as usize,
            Self::Persistence => options.persistence = value,
            Self::Lacunarity => options.lacunarity = value,
            Self::Seed => options.seed = value.round() as usize,
        }
    }
}
