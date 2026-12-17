//! TODO: rather than outputting the result to a file, it might be nice
//! to instead display it in a window. Then, in that window we could
//! provide a slider to adjust the blur radius, or a dropdown to select
//! different kernels, for example blur, outline, etc.
//! We could also add an image selection dialog

include!(concat!(env!("OUT_DIR"), "/stencil.rs"));

use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::Path,
};

use imp_core::*;

fn pixels_to_channels(pixels: &[u8], samples: usize, w: usize, h: usize) -> Vec<ImpArray<f64>> {
    (0..samples)
        .map(|c| {
            let data = pixels
                .iter()
                .skip(c)
                .step_by(samples)
                .map(|&p| p as f64)
                .collect();
            ImpArray::new(vec![w, h], data)
        })
        .collect()
}

fn read() -> (Vec<ImpArray<f64>>, png::OutputInfo) {
    let assets = Path::new(env!("CARGO_WORKSPACE_DIR")).join("assets");

    let file = File::open(assets.join("netherrack.png")).unwrap();
    let mut decoder = png::Decoder::new(BufReader::new(file));
    // Expand the image to RGB if it's grayscale or has a palette
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut rdr = decoder.read_info().unwrap();

    let buf_size = rdr
        .output_buffer_size()
        .expect("Failed to get output buffer size");
    let mut buf = vec![0; buf_size];

    let info = rdr.next_frame(&mut buf).unwrap();
    println!("Image info: {:?}", info);

    assert_eq!(
        info.bit_depth,
        png::BitDepth::Eight,
        "Expected an 8-bit image"
    );

    let pixels = &buf[..info.buffer_size()];

    let w = info.width as usize;
    let h = info.height as usize;
    let samples = info.color_type.samples();
    let channels = pixels_to_channels(pixels, samples, w, h);
    println!(
        "Read {} channels with {} elements each",
        channels.len(),
        w * h
    );

    (channels, info)
}

fn channels_to_pixels(channels: Vec<ImpArray<f64>>, samples: usize, w: usize, h: usize) -> Vec<u8> {
    let mut pixels = vec![0u8; samples * w * h];

    for (c, channel) in channels.iter().enumerate() {
        for (i, &v) in channel.data().iter().enumerate() {
            let idx = i * samples + c;
            let v = v.round().clamp(0.0, 255.0);
            pixels[idx] = v as u8;
        }
    }

    pixels
}

fn write(channels: Vec<ImpArray<f64>>, info: png::OutputInfo) {
    let assets = Path::new(env!("CARGO_WORKSPACE_DIR")).join("assets");

    let w = info.width as usize;
    let h = info.height as usize;
    let samples = info.color_type.samples();

    debug_assert_eq!(
        samples,
        channels.len(),
        "Number of samples does not match the number of channels"
    );

    let file = File::create(assets.join("blurred.png")).unwrap();
    let mut encoder = png::Encoder::new(BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(info.color_type);
    encoder.set_depth(info.bit_depth);

    let pixels = channels_to_pixels(channels, samples, w, h);

    let mut wtr = encoder.write_header().unwrap();
    wtr.write_image_data(&pixels).unwrap();
}

fn main() -> Result<(), ImpError> {
    let row = ImpArray::vector(vec![1.0, 4.0, 6.0, 4.0, 1.0]);

    let kernel = outer_product(row)?;
    println!("kernel = {:?}", kernel);
    let weights = normalize(kernel)?;
    println!("weights = {:?}", weights);

    // TODO: Shouldn't need to be clone; read-only argument could be an `&ImpArray`
    debug_assert!(sum(weights.clone())?.abs() - 1.0 < 1e-5, "Weights should sum to 1.0");

    let (channels, info) = read();
    let mut blurred = Vec::with_capacity(channels.len());

    for channel in channels {
        let res = stencil(channel, weights.clone())?;
        blurred.push(res);
    }

    write(blurred, info);

    Ok(())
}
