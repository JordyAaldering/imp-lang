//! https://conwaylife.appspot.com/library/

#[cfg(test)]
mod test_conway;

include!(concat!(env!("OUT_DIR"), "/conway.rs"));

use std::{
    fs::File,
    path::PathBuf,
    time::{Duration, Instant},
};

use ca_formats::rle::Rle;
use clap::Parser;
use imp::*;
use minifb::{Key, Scale, Window, WindowOptions};

#[derive(Parser)]
struct Args {
    path: PathBuf,
    #[clap(short('s'), long, default_value_t = 100)]
    sleep_ms: u64,
}

fn render(cells: &ImpArray<bool>, frame: &mut [u32]) {
    for (pixel, &alive) in frame.iter_mut().zip(cells.data()) {
        *pixel = if alive { 0xFFFFFF } else { 0x000000 };
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args { path, sleep_ms } = Args::parse();

    let file = File::open(path).unwrap();
    let rle = Rle::new_from_file(file).unwrap();

    let header = rle.header_data().unwrap();
    let xres = header.x as usize;
    let yres = header.y as usize;

    let mut data = vec![false; yres * xres];

    for cell in rle {
        let (x, y) = cell.unwrap().position;
        let idx = x as usize + y as usize * xres;
        data[idx] = true;
    }

    let mut arr = ImpArray::new(vec![yres, xres], data);
    let mut frame = vec![0; xres * yres];
    render(&arr, &mut frame);

    let options = WindowOptions {
        scale: Scale::X8,
        ..WindowOptions::default()
    };
    let mut window = Window::new("Conway's Game of Life", xres, yres, options)?;
    window.set_target_fps(60);

    let delay = Duration::from_millis(sleep_ms);
    let mut last_step = Instant::now();
    while window.is_open() && !window.is_key_down(Key::Escape) {
        window.update_with_buffer(&frame, xres, yres)?;
        if window.is_open() && !window.is_key_down(Key::Escape) && last_step.elapsed() >= delay {
            arr = step(arr)?;
            render(&arr, &mut frame);
            last_step = Instant::now();
        }
    }

    Ok(())
}
