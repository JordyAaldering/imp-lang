include!(concat!(env!("OUT_DIR"), "/conway.rs"));

use std::{thread, time::Duration};

use imp_core::*;

fn main() -> Result<(), ImpError> {
    let xres = 30;
    let yres = 20;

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

    let mut cells = ImpArray::new(vec![xres, yres], data);

    loop {
        // Clear terminal and move cursor to top-left
        print!("\x1B[2J\x1B[H");

        for y in 0..yres {
            for x in 0..xres {
                let alive = cells.data()[x + y * xres];
                print!("{}", if alive { "#" } else { "." });
            }
            println!();
        }

        cells = step(cells)?;

        thread::sleep(Duration::from_millis(500));
    }
}
