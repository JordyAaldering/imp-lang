include!(concat!(env!("OUT_DIR"), "/conway.rs"));

use std::{thread, time::Duration};

use clap::Parser;
use imp_core::*;

#[derive(Parser)]
struct Args {
    #[clap(short('x'), long, default_value_t = 40)]
    xres: usize,
    #[clap(short('y'), long, default_value_t = 20)]
    yres: usize,
    #[clap(short('i'), long, default_value_t = 100)]
    iterations: usize,
    #[clap(short('s'), long, default_value_t = 100)]
    sleep_ms: u64,
    #[clap(short('c'), long)]
    clear: bool,
}

fn main() -> Result<(), ImpError> {
    let Args {
        xres,
        yres,
        iterations,
        sleep_ms,
        clear,
    } = Args::parse();

    let mut data = vec![false; xres * yres];

    //   XX
    //  XX
    //  X
    // XX
    data[10 + 10 * xres] = true;
    data[11 + 10 * xres] = true;
    data[11 + 11 * xres] = true;
    data[11 + 12 * xres] = true;
    data[12 + 12 * xres] = true;
    data[12 + 13 * xres] = true;
    data[13 + 13 * xres] = true;

    let mut cells = ImpArray::new(vec![yres, xres], data);

    for _ in 0..iterations {
        // Clear terminal and move cursor to top-left
        if clear {
            print!("\x1B[2J\x1B[H");
        }

        for y in 0..yres {
            for x in 0..xres {
                let alive = cells.data()[x + y * xres];
                print!("{}", if alive { "#" } else { "." });
            }
            println!();
        }

        cells = step(cells)?;

        thread::sleep(Duration::from_millis(sleep_ms));
    }

    Ok(())
}
