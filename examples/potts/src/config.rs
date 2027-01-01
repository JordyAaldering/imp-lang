use std::{fs, path::Path};

use minifb::Scale;
use serde::{Deserialize, Deserializer};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub grid: GridConfig,
    pub cpm: CpmConfig,
    pub simulation: SimulationConfig,
    pub display: DisplayConfig,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridConfig {
    pub blocks: usize,
    pub cell_size: usize,
    pub margin: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CpmConfig {
    pub temperature: f64,
    pub adhesion: Vec<Vec<f64>>,
    pub lambda: Vec<f64>,
    pub target: Vec<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationConfig {
    pub seed: Option<u64>,
    pub steps_per_frame: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayConfig {
    pub scale: u32,
    #[serde(deserialize_with = "deserialize_palette")]
    pub palette: Vec<u32>,
    #[serde(deserialize_with = "deserialize_color")]
    pub border: u32,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let contents = fs::read_to_string(path).map_err(|error| {
            format!("failed to read configuration '{}': {error}", path.display())
        })?;
        let config: Self = toml::from_str(&contents)
            .map_err(|error| format!("invalid configuration '{}': {error}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), Box<dyn std::error::Error>> {
        if self.grid.blocks == 0 || self.grid.cell_size == 0 {
            return Err("grid.blocks and grid.cell_size must be greater than zero".into());
        }

        let size = self
            .grid
            .blocks
            .checked_mul(self.grid.cell_size)
            .and_then(|cells| self.grid.margin.checked_mul(2)?.checked_add(cells))
            .ok_or("configured grid size overflows usize")?;
        if size % 2 != 0 {
            return Err("the configured grid size must be even".into());
        }

        let kind_count = self.cpm.lambda.len();
        if kind_count < 2 {
            return Err("the CPM must contain at least a medium and one cell kind".into());
        }

        if kind_count > 255 {
            return Err("the CPM must contain at most 255 kinds".into());
        }

        if self.cpm.target.len() != kind_count
            || self.cpm.adhesion.len() != kind_count
            || self.cpm.adhesion.iter().any(|row| row.len() != kind_count)
        {
            return Err("adhesion must be square and match lambda and target lengths".into());
        }

        if self.display.palette.len() != kind_count {
            return Err("display.palette must contain one color for each kind".into());
        }

        if self.cpm.temperature <= 0.0 || !self.cpm.temperature.is_finite() {
            return Err("cpm.temperature must be positive and finite".into());
        }

        if self.cpm.lambda[0] != 0.0 {
            return Err("cpm.lambda[0] must be zero for the medium".into());
        }

        if self
            .cpm
            .adhesion
            .iter()
            .flatten()
            .chain(&self.cpm.lambda)
            .chain(&self.cpm.target)
            .any(|value| !value.is_finite())
        {
            return Err("CPM parameters must be finite".into());
        }

        for i in 0..kind_count {
            for j in 0..kind_count {
                if self.cpm.adhesion[i][j] != self.cpm.adhesion[j][i] {
                    return Err("cpm.adhesion must be symmetric".into());
                }
            }
        }

        if self.simulation.steps_per_frame == 0 {
            return Err("simulation.steps_per_frame must be greater than zero".into());
        }

        if ![1, 2, 4, 8, 16, 32].contains(&self.display.scale) {
            return Err("display.scale must be one of 1, 2, 4, 8, 16, or 32".into());
        }

        Ok(())
    }

    pub fn size(&self) -> usize {
        self.grid.blocks * self.grid.cell_size + 2 * self.grid.margin
    }

    pub fn scale(&self) -> Scale {
        match self.display.scale {
            1 => Scale::X1,
            2 => Scale::X2,
            4 => Scale::X4,
            8 => Scale::X8,
            16 => Scale::X16,
            32 => Scale::X32,
            _ => unreachable!("scale was validated"),
        }
    }
}

fn deserialize_color<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let color = String::deserialize(deserializer)?;
    parse_color(&color).map_err(serde::de::Error::custom)
}

fn deserialize_palette<'de, D>(deserializer: D) -> Result<Vec<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    Vec::<String>::deserialize(deserializer)?
        .iter()
        .map(|color| parse_color(color).map_err(serde::de::Error::custom))
        .collect()
}

fn parse_color(color: &str) -> Result<u32, String> {
    let digits = color
        .strip_prefix("0x")
        .or_else(|| color.strip_prefix('#'))
        .unwrap_or(color);

    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!(
            "invalid RGB color '{color}', expected six hex digits"
        ));
    }

    u32::from_str_radix(digits, 16).map_err(|error| error.to_string())
}
