#[cfg(test)]
mod test_kmeans;

include!(concat!(env!("OUT_DIR"), "/kmeans.rs"));

use std::{fs, path::PathBuf};

use clap::Parser;
use imp::*;
use minifb::{Key, Window, WindowOptions};

const RESOLUTION: usize = 720;
const MAX_ITERATIONS: usize = 1000;

#[rustfmt::skip]
const COLORS: [u32; 12] = [
    0xD00000, 0x0065BD, 0x00875A, 0x9634B3,
    0xC35C00, 0x00838F, 0xD1006F, 0x635600,
    0x5C4AC7, 0x7B521B, 0x006951, 0xA32D3B,
];

#[derive(Parser)]
struct Args {
    /// Postcard file containing an ImpArray<f64> of uniform point pairs
    input: PathBuf,

    /// Number of clusters
    #[arg(short, long, default_value_t = 5)]
    clusters: usize,
}

fn read_points(bytes: &[u8]) -> Result<ImpArray<f64>, Box<dyn std::error::Error>> {
    let (points, remaining): (ImpArray<f64>, _) = postcard::take_from_bytes(bytes)?;

    if !remaining.is_empty() {
        return Err("unexpected data after the point array".into());
    }

    if points.shape().len() != 2 || points.shape()[1] != 2 || points.shape()[0] == 0 {
        return Err("expected a non-empty array of point pairs with shape [n, 2]".into());
    }

    if points.data().iter().any(|x| !(0.0..1.0).contains(x)) {
        return Err("point coordinates must be finite and in [0, 1)".into());
    }

    Ok(points)
}

fn render(
    points: &ImpArray<f64>,
    labels: &ImpArray<usize>,
    centroids: &ImpArray<f64>,
) -> Result<Vec<u32>, ImpError> {
    let point_pixels = project(points.clone(), RESOLUTION)?;
    let centroid_pixels = project(centroids.clone(), RESOLUTION)?;
    let mut buffer = vec![0xFFFFFF; RESOLUTION * RESOLUTION];
    let mut occupied = vec![false; centroids.shape()[0]];

    for (pixel, &label) in point_pixels.data().chunks_exact(2).zip(labels.data()) {
        buffer[pixel[0] + pixel[1] * RESOLUTION] = COLORS[label];
        occupied[label] = true;
    }

    for (cluster, pixel) in centroid_pixels.data().chunks_exact(2).enumerate() {
        if !occupied[cluster] {
            continue;
        }

        let (x, y) = (pixel[0], pixel[1]);
        for dy in -7isize..=7 {
            for dx in -7isize..=7 {
                if (dx.abs() <= 2 && dy.abs() <= 7) || (dy.abs() <= 2 && dx.abs() <= 7) {
                    // Clip the marker to the window
                    let (Some(px), Some(py)) = (x.checked_add_signed(dx), y.checked_add_signed(dy))
                    else {
                        continue;
                    };
                    if px >= RESOLUTION || py >= RESOLUTION {
                        continue;
                    }

                    buffer[px + py * RESOLUTION] = if dx.abs() <= 1 || dy.abs() <= 1 {
                        COLORS[cluster]
                    } else {
                        0x000000
                    };
                }
            }
        }
    }

    Ok(buffer)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args { input, clusters } = Args::parse();
    let points = read_points(&fs::read(input)?)?;

    if clusters == 0 || clusters > COLORS.len() || clusters > points.shape()[0] {
        return Err(format!(
            "clusters must be between 1 and {}, and no more than the number of points",
            COLORS.len()
        )
        .into());
    }

    let initial = ImpArray::new(vec![clusters, 2], points.data()[..2 * clusters].to_vec());
    let (labels, centroids, converged) = kmeans(points.clone(), initial, MAX_ITERATIONS)?;
    if !converged {
        return Err(
            format!("clustering did not converge within {MAX_ITERATIONS} iterations").into(),
        );
    }

    let buffer = render(&points, &labels, &centroids)?;
    let mut window = Window::new("K-means", RESOLUTION, RESOLUTION, WindowOptions::default())?;
    window.set_target_fps(30);
    while window.is_open() && !window.is_key_down(Key::Escape) {
        window.update_with_buffer(&buffer, RESOLUTION, RESOLUTION)?;
    }

    Ok(())
}
