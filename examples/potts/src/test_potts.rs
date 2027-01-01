use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use rstest::*;

mod expected {
    use crate::config::CpmConfig;

    const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

    fn splitmix64(x: u64) -> u64 {
        let x = x.wrapping_add(GAMMA);
        let z = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn random(key: u64, index: usize) -> u64 {
        splitmix64(key.wrapping_add((index as u64).wrapping_mul(GAMMA)))
    }

    pub fn volumes(cells: &[usize], n: usize) -> Vec<usize> {
        let mut volumes = vec![0; n];
        for &c in cells {
            volumes[c] += 1;
        }
        volumes
    }

    fn neighbors(rows: usize, cols: usize, i: usize, j: usize) -> Vec<usize> {
        let mut res = Vec::new();
        for di in [rows - 1, 0, 1] {
            for dj in [cols - 1, 0, 1] {
                if (di, dj) != (0, 0) {
                    res.push((i + di) % rows * cols + (j + dj) % cols);
                }
            }
        }
        res
    }

    /// The energy of the whole grid, with every pair of neighbours counted once
    fn energy(
        rows: usize,
        cols: usize,
        cells: &[usize],
        kinds: &[usize],
        vols: &[usize],
        cpm: &CpmConfig,
    ) -> f64 {
        let mut pairs = 0.0;
        for i in 0..rows {
            for j in 0..cols {
                let a = cells[i * cols + j];
                for n in neighbors(rows, cols, i, j) {
                    let b = cells[n];
                    if a != b {
                        pairs += cpm.adhesion[kinds[a]][kinds[b]];
                    }
                }
            }
        }

        let volume: f64 = (0..kinds.len())
            .map(|c| cpm.lambda[kinds[c]] * (vols[c] as f64 - cpm.target[kinds[c]]).powi(2))
            .sum();

        pairs / 2.0 + volume
    }

    /// Computes energy changes as the difference between two energies of the whole grid
    pub fn step(
        rows: usize,
        cols: usize,
        mut cells: Vec<usize>,
        kinds: &[usize],
        cpm: &CpmConfig,
        seed: u64,
        time: usize,
    ) -> Vec<usize> {
        for s in 0..4 {
            let key = random(splitmix64(seed), 4 * time + s);
            let offset = random(key, rows * cols) as usize;
            let vols = volumes(&cells, kinds.len());
            let before = energy(rows, cols, &cells, kinds, &vols, cpm);

            let mut next = cells.clone();
            for i in (offset % 2..rows).step_by(2) {
                for j in (offset / 2 % 2..cols).step_by(2) {
                    let idx = i * cols + j;
                    let r = random(key, idx);
                    let old = cells[idx];
                    let new = cells[neighbors(rows, cols, i, j)[r as usize % 8]];
                    if new == old {
                        continue;
                    }

                    let mut changed = cells.clone();
                    changed[idx] = new;
                    let after = energy(
                        rows,
                        cols,
                        &changed,
                        kinds,
                        &volumes(&changed, kinds.len()),
                        cpm,
                    );

                    let uniform = (r >> 11) as f64 / (1u64 << 53) as f64;
                    if uniform < (-(after - before) / cpm.temperature).exp() {
                        next[idx] = new;
                    }
                }
            }
            cells = next;
        }
        cells
    }
}

fn parse_config(contents: &str) -> Config {
    let config: Config = toml::from_str(contents).unwrap();
    config.validate().unwrap();
    config
}

/// Of all contacts between pixels of different cells, the fraction that is between different kinds.
/// Contacts with the medium do not count.
fn mixed_fraction(size: usize, cells: &[usize], kinds: &[usize]) -> f64 {
    let (mut mixed, mut total) = (0, 0);
    for i in 0..size {
        for j in 0..size {
            let a = cells[i * size + j];
            let right = cells[i * size + (j + 1) % size];
            let below = cells[(i + 1) % size * size + j];
            for b in [right, below] {
                if a != b && a != 0 && b != 0 {
                    total += 1;
                    mixed += (kinds[a] != kinds[b]) as usize;
                }
            }
        }
    }
    mixed as f64 / total as f64
}

#[rstest]
fn test_init_cells() {
    let cells = init_cells(2, 2, 1).unwrap();
    assert_eq!(&[6, 6], cells.shape());
    #[rustfmt::skip]
    assert_eq!(
        &[
            0, 0, 0, 0, 0, 0,
            0, 1, 1, 2, 2, 0,
            0, 1, 1, 2, 2, 0,
            0, 3, 3, 4, 4, 0,
            0, 3, 3, 4, 4, 0,
            0, 0, 0, 0, 0, 0,
        ],
        cells.data()
    );
}

#[rstest]
fn test_init_kinds() {
    let kinds = init_kinds(101, 2, 42).unwrap();
    assert_eq!(&[101], kinds.shape());
    assert_eq!(0, kinds.data()[0]);
    assert!(kinds.data()[1..].iter().all(|k| [1, 2].contains(k)));
    assert!(kinds.data().contains(&1) && kinds.data().contains(&2));
}

#[rstest]
fn test_volumes() {
    let cells = init_cells(3, 4, 2).unwrap();
    let expected = expected::volumes(cells.data(), 11);
    assert_eq!(expected, volumes(cells, 11).unwrap().data());
}

/// The margin of 0 lets cells interact across the edges of the grid from the start
#[rstest]
#[case::margin(3, 4, 4)]
#[case::torus(3, 6, 0)]
fn test_step(
    #[case] m: usize,
    #[case] size: usize,
    #[case] margin: usize,
    #[values(1, 2)] seed: u64,
) {
    let config = parse_config(include_str!("../assets/cell-sorting.toml"));

    let n = m * size + 2 * margin;
    let kinds = init_kinds(m * m + 1, config.cpm.lambda.len() - 1, seed).unwrap();
    let mut actual = init_cells(m, size, margin).unwrap();
    let initial = actual.data().to_vec();
    let mut expected = initial.clone();

    for time in 0..20 {
        expected = expected::step(n, n, expected, kinds.data(), &config.cpm, seed, time);
        (actual, _, _) = monte_carlo_steps(actual, &kinds, &config, seed, time, 1).unwrap();
        assert_eq!(&[n, n], actual.shape());
        assert_eq!(expected.as_slice(), actual.data(), "at time {time}");
    }

    assert_ne!(initial, expected);
}

#[rstest]
fn test_rectangular_step() {
    let config = parse_config(include_str!("../assets/cell-sorting.toml"));

    let (rows, cols) = (8, 12);
    let data: Vec<usize> = (0..rows * cols).map(|p| p % cols / 4).collect();
    let kinds = ImpArray::vec(vec![0, 1, 2]);
    let expected = expected::step(rows, cols, data.clone(), kinds.data(), &config.cpm, 3, 0);
    let actual = monte_carlo_steps(
        ImpArray::new(vec![rows, cols], data),
        &kinds,
        &config,
        3,
        0,
        1,
    )
    .unwrap()
    .0;
    assert_eq!(&[rows, cols], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

/// Cells keep their volume near the target, and the two kinds sort
#[rstest]
#[cfg_attr(debug_assertions, ignore = "too slow in a debug build")]
fn test_sorting() {
    let config = parse_config(include_str!("../assets/cell-sorting.toml"));

    let seed = 42;
    let kinds = init_kinds(
        config.grid.blocks * config.grid.blocks + 1,
        config.cpm.lambda.len() - 1,
        seed,
    )
    .unwrap();
    let mut cells = init_cells(
        config.grid.blocks,
        config.grid.cell_size,
        config.grid.margin,
    )
    .unwrap();
    let size = config.size();
    let before = mixed_fraction(size, cells.data(), kinds.data());

    for time in 0..500 {
        (cells, _, _) = monte_carlo_steps(cells, &kinds, &config, seed, time, 1).unwrap();
    }

    let after = mixed_fraction(size, cells.data(), kinds.data());
    assert!(
        after < 0.75 * before,
        "mixed fraction went from {before} to {after}"
    );

    let vols = expected::volumes(cells.data(), kinds.len());
    let mean =
        vols[1..].iter().sum::<usize>() as f64 / (config.grid.blocks * config.grid.blocks) as f64;
    assert!((mean - 40.0).abs() < 5.0, "mean volume {mean}");
}

/// Several steps in one call give the same cells as one step per call.
#[test]
fn test_simulate() {
    let config = parse_config(include_str!("../assets/cell-sorting.toml"));
    let kinds = init_kinds(10, config.cpm.lambda.len() - 1, 1).unwrap();
    let initial = init_cells(3, 4, 4).unwrap();

    let mut expected = initial.clone();
    for time in 5..8 {
        (expected, _, _) = monte_carlo_steps(expected, &kinds, &config, 1, time, 1).unwrap();
    }
    let (actual, indices, frame) = monte_carlo_steps(initial, &kinds, &config, 1, 5, 3).unwrap();
    assert_eq!(expected.data(), actual.data());

    let (expected_indices, expected_frame) = render(actual, kinds, palette(&config)).unwrap();
    assert_eq!(expected_indices.data(), indices.data());
    assert_eq!(expected_frame.data(), frame.data());
}

/// A pixel has the color of its kind, or the last color if the cell to its right or below it is
/// another.
#[test]
fn test_render() {
    let cells = ImpArray::new(vec![2, 4], vec![0, 0, 1, 1, 0, 0, 1, 1]);
    let kinds = ImpArray::vec(vec![0, 2]);
    let palette = ImpArray::vec(vec![10, 20, 30, 40]);
    let (indices, frame) = render(cells, kinds, palette).unwrap();

    assert_eq!(&[2, 4], indices.shape());
    assert_eq!(&[0, 3, 2, 3, 0, 3, 2, 3], indices.data());
    assert_eq!(&[2, 4], frame.shape());
    assert_eq!(&[10, 40, 30, 40, 10, 40, 30, 40], frame.data());
}

#[test]
fn test_unpack_rgb() {
    let actual = unpack_rgb(ImpArray::vec(vec![0x123456, 0xFF0001])).unwrap();

    assert_eq!(vec![2, 3], actual.shape());
    assert_eq!(&[0x12, 0x34, 0x56, 0xFF, 0x00, 0x01], actual.data());
}
