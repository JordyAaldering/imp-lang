//! Reads the image from examples/assets/nether.png, blurs each colour channel with an IMP
//! stencil, and writes the result to examples/assets/blurred.png.

include!(concat!(env!("OUT_DIR"), "/IMPblur.rs"));

use std::{fs::File, io::BufWriter, path::Path};

use imp_core::*;

fn main() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");

    let decoder = png::Decoder::new(std::io::BufReader::new(File::open(assets.join("nether.png")).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.bit_depth, png::BitDepth::Eight, "expected an 8-bit image");
    let channels = info.color_type.samples();
    let (w, h) = (info.width as usize, info.height as usize);
    let pixels = &buf[..info.buffer_size()];

    // 5x5 binomial kernel, the outer product of [1, 4, 6, 4, 1].
    let row = [1.0, 4.0, 6.0, 4.0, 1.0];
    let kernel = row.iter().flat_map(|a| row.iter().map(move |b| a * b)).collect();
    let weights = normalize(ImpArray::new(vec![5, 5], kernel)).unwrap();

    let mut out = vec![0u8; pixels.len()];
    for c in 0..channels {
        let channel = pixels.iter().skip(c).step_by(channels).map(|&p| p as f64).collect();
        let blurred = stencil(ImpArray::new(vec![h, w], channel), weights.clone()).unwrap();
        for (i, &v) in blurred.data().iter().enumerate() {
            out[i * channels + c] = v.round().clamp(0.0, 255.0) as u8;
        }
    }

    let file = File::create(assets.join("blurred.png")).unwrap();
    let mut encoder = png::Encoder::new(BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(info.color_type);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&out).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn my_stencil(arr: Vec<Vec<f64>>, w: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
        (0..arr.len())
            .map(|i| {
                (0..arr[0].len())
                    .map(|j| {
                        let mut sum = 0.0;
                        for ki in 0..w.len() {
                            for kj in 0..w[0].len() {
                                let ii = (i + ki + arr.len() - w.len() / 2) % arr.len();
                                let jj = (j + kj + arr[0].len() - w[0].len() / 2) % arr[0].len();
                                sum += w[ki][kj] * arr[ii][jj];
                            }
                        }
                        sum
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn test_blur() {
        let weights = normalize(ImpArray::new(
            vec![3, 3],
            vec![1.0, 2.0, 1.0, 2.0, 4.0, 2.0, 1.0, 2.0, 1.0],
        ))
        .unwrap();

        assert_eq!(sum(weights.clone()).unwrap(), 1.0);

        let n = 10;
        let arr = ImpArray::new(vec![n, n], (0..n * n).map(|i| i as f64).collect());

        let blurred = stencil(arr, weights).unwrap();

        // panic!(
        //     "blurred = {:?}\nexpected = {:?}",
        //     blurred,
        //     my_stencil(
        //         (0..n)
        //             .map(|i| (0..n).map(|j| i as f64 * n as f64 + j as f64).collect())
        //             .collect(),
        //         vec![vec![1.0/ 16.0, 2.0/ 16.0, 1.0/ 16.0], vec![2.0/ 16.0, 4.0/ 16.0, 2.0/ 16.0], vec![1.0/ 16.0, 2.0/ 16.0, 1.0/ 16.0]]
        //     )
        // );
    }
}
