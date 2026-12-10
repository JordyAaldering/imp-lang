//! Reads the image from examples/assets/blur.png, blurs each colour channel with an IMP
//! stencil, and writes the result to examples/assets/blurred.png.

include!(concat!(env!("OUT_DIR"), "/IMPblur.rs"));

use std::{fs::File, io::BufWriter, path::Path};

use imp_core::*;

fn main() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");

    let decoder = png::Decoder::new(std::io::BufReader::new(File::open(assets.join("blur.png")).unwrap()));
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
