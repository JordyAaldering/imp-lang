//! Stencils are not only useful for blurring, but also for, for example, edge detection.
//! Show both examples here.

include!(concat!(env!("OUT_DIR"), "/stencil.rs"));

use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::Path,
};

use imp_core::*;
use png::{BitDepth, Decoder, Encoder, OutputInfo};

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

fn read() -> (Vec<ImpArray<f64>>, OutputInfo) {
    let assets = Path::new(env!("CARGO_WORKSPACE_DIR")).join("assets");

    let file = File::open(assets.join("netherrack.png")).unwrap();
    let mut decoder = Decoder::new(BufReader::new(file));
    // Expand the image to RGB if it's grayscale or has a palette
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut rdr = decoder.read_info().unwrap();

    let buf_size = rdr
        .output_buffer_size()
        .expect("Failed to get output buffer size");
    let mut buf = vec![0; buf_size];

    let info = rdr.next_frame(&mut buf).unwrap();
    println!("Image info: {:?}", info);

    assert_eq!(info.bit_depth, BitDepth::Eight, "Expected an 8-bit image");
    // assert_eq!(info.color_type, ColorType::Rgb, "Expected an RGB image");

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
        println!(
            "Channel {}: shape = {:?}, elements = {}",
            c,
            channel.shape(),
            channel.len()
        );

        for (i, &v) in channel.data().iter().enumerate() {
            let idx = i * samples + c;
            let v = v.round().clamp(0.0, 255.0);
            pixels[idx] = v as u8;
        }
    }

    pixels
}

fn write(channels: Vec<ImpArray<f64>>, info: OutputInfo) {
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
    let mut encoder = Encoder::new(BufWriter::new(file), w as u32, h as u32);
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
    debug_assert_eq!(sum(weights.clone())?, 1.0, "Weights should sum to 1.0");

    let (channels, info) = read();
    let mut blurred = Vec::with_capacity(channels.len());

    for channel in channels {
        println!("Channel shape = {:?}", channel.shape());
        let res = stencil(channel, weights.clone())?;
        blurred.push(res);
    }

    write(blurred, info);

    Ok(())
}
