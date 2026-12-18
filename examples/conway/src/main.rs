//! https://conwaylife.appspot.com/library/

#[cfg(test)]
mod test_conway;

include!(concat!(env!("OUT_DIR"), "/conway.rs"));

use std::{fs::File, path::PathBuf, thread, time::Duration};

use ca_formats::rle::Rle;
use clap::Parser;
use imp_core::*;

#[derive(Parser)]
struct Args {
    path: PathBuf,
    #[clap(short('s'), long, default_value_t = 100)]
    sleep_ms: u64,
    #[clap(short('c'), long)]
    clear: bool,
}

fn main() -> Result<(), ImpError> {
    let Args {
        path,
        sleep_ms,
        clear,
    } = Args::parse();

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

    loop {
        // Clear terminal and move cursor to top-left
        if clear {
            print!("\x1B[2J\x1B[H");
        }

        for y in 0..yres {
            for x in 0..xres {
                let alive = arr.data()[x + y * xres];
                print!("{}", if alive { "#" } else { "." });
            }
            println!();
        }

        arr = step(arr)?;

        thread::sleep(Duration::from_millis(sleep_ms));
    }
}
