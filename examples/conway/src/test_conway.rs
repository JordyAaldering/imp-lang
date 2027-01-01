use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use std::{fs::File, path::Path};

use ca_formats::rle::Rle;
use rstest::*;

mod expected {
    pub fn step(xres: usize, yres: usize, arr: Vec<bool>) -> Vec<bool> {
        let mut next = vec![false; yres * xres];

        for y in 1..(yres - 1) {
            for x in 1..(xres - 1) {
                let idx = x + y * xres;
                let alive = arr[idx];
                let mut neighbors = 0;

                for dy in 0..=2 {
                    for dx in 0..=2 {
                        if dx == 1 && dy == 1 {
                            continue;
                        }

                        let nx = x + dx - 1;
                        let ny = y + dy - 1;

                        if arr[nx + ny * xres] {
                            neighbors += 1;
                        }
                    }
                }

                next[idx] = match (alive, neighbors) {
                    (true, 2) | (_, 3) => true,
                    _ => false,
                };
            }
        }

        next
    }
}

#[rstest]
#[case::achimsp4original("achimsp4original.rle")]
#[case::almostgun2("almostgun2.rle")]
#[case::ambidextrousg6transceiver("ambidextrousg6transceiver.rle")]
#[case::gosperglidergun("gosperglidergun.rle")]
fn test_conway(#[case] filename: &str) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let file = File::open(assets.join(filename)).unwrap();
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

    let mut expected = data.clone();
    let mut actual = ImpArray::new(vec![yres, xres], data);

    assert_eq!(vec![yres, xres], actual.shape());

    for _ in 0..20 {
        expected = expected::step(xres, yres, expected);
        actual = step(actual).unwrap();

        assert_eq!(vec![yres, xres], actual.shape());
        assert_eq!(expected.as_slice(), actual.data());
    }
}

#[test]
fn test_render() {
    let cells = ImpArray::new(vec![2, 2], vec![true, true, false, true]);
    let ages = ImpArray::new(vec![2, 2], vec![0, 3, 2, 4]);
    let (ages, frame) = render(cells, ages, palette()).unwrap();

    assert_eq!(vec![2, 2], ages.shape());
    assert_eq!(&[1, 4, 0, 4], ages.data());
    assert_eq!(vec![2, 2], frame.shape());
    assert_eq!(
        &[PALETTE[1], PALETTE[4], PALETTE[0], PALETTE[4]],
        frame.data()
    );
}

#[test]
fn test_step_and_render() {
    // A blinker, which turns from horizontal to vertical
    let mut cells = vec![false; 25];
    cells[11..14].fill(true);
    let cells = ImpArray::new(vec![5, 5], cells);
    let ages = ImpArray::new(vec![5, 5], vec![1; 25]);

    let expected_cells = step(cells.clone()).unwrap();
    let (expected_ages, expected_frame) =
        render(expected_cells.clone(), ages.clone(), palette()).unwrap();
    let (cells, ages, frame) = step_and_render(cells, ages, palette()).unwrap();

    assert!(cells.data()[7] && cells.data()[12] && cells.data()[17]);
    assert_eq!(expected_cells.data(), cells.data());
    assert_eq!(expected_ages.data(), ages.data());
    assert_eq!(expected_frame.data(), frame.data());
}

#[test]
fn test_unpack_rgb() {
    let actual = unpack_rgb(ImpArray::vec(vec![0x123456, 0xFF0001])).unwrap();

    assert_eq!(vec![2, 3], actual.shape());
    assert_eq!(&[0x12, 0x34, 0x56, 0xFF, 0x00, 0x01], actual.data());
}
