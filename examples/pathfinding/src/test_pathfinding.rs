use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use rstest::*;

mod expected {
    use std::collections::VecDeque;

    pub fn adjacent(rows: usize, cols: usize, p: usize) -> Vec<usize> {
        let (i, j) = (p / cols, p % cols);
        let mut res = Vec::new();
        if i > 0 {
            res.push(p - cols);
        }
        if i + 1 < rows {
            res.push(p + cols);
        }
        if j > 0 {
            res.push(p - 1);
        }
        if j + 1 < cols {
            res.push(p + 1);
        }
        res
    }

    /// Breadth-first search
    pub fn distances(rows: usize, cols: usize, walls: &[bool], start: usize) -> Vec<usize> {
        let mut dist = vec![rows * cols; rows * cols];
        dist[start] = 0;
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            for q in adjacent(rows, cols, p) {
                if !walls[q] && dist[q] == rows * cols {
                    dist[q] = dist[p] + 1;
                    queue.push_back(q);
                }
            }
        }
        dist
    }
}

/// Parse a grid: `#` is a wall, `S` the start and `E` the end
fn parse(lines: &[&str]) -> Grid {
    let mut grid = Grid::new(lines.len(), lines[0].len());
    for (i, line) in lines.iter().enumerate() {
        for (j, c) in line.chars().enumerate() {
            match c {
                '#' => grid.right_click((i, j)),
                'S' => grid.start = Some((i, j)),
                'E' => grid.end = Some((i, j)),
                _ => {}
            }
        }
    }
    grid
}

/// Check the distances and the path against a breadth-first search
fn check(grid: &Grid) -> Solution {
    let (rows, cols) = (grid.rows, grid.cols);
    let start = grid.index(grid.start.unwrap());
    let end = grid.index(grid.end.unwrap());

    let solution = grid.solve().unwrap();
    let expected = expected::distances(rows, cols, &grid.walls, start);
    assert_eq!(&[rows, cols], solution.dist.shape());
    assert_eq!(expected.as_slice(), solution.dist.data());

    let path = &solution.path;
    if expected[end] == rows * cols {
        assert!(path.is_empty());
    } else {
        assert_eq!(expected[end] + 1, path.len());
        assert_eq!(start, path[0]);
        assert_eq!(end, path[path.len() - 1]);
        assert!(path.iter().all(|&p| !grid.walls[p]));
        for step in path.windows(2) {
            assert!(expected::adjacent(rows, cols, step[0]).contains(&step[1]));
        }
    }
    solution
}

#[rstest]
#[case::open(&["S...", "....", "...E"], Some(5))]
#[case::detour(&["S#E", ".#.", "..."], Some(6))]
#[case::snake(&["S....", "####.", ".....", ".####", "....E"], Some(16))]
#[case::blocked(&["S#.", "##.", "..E"], None)]
#[case::adjacent(&["ES"], Some(1))]
#[case::same_cell(&["..", ".E"], Some(0))]
#[case::single_row(&["E....S"], Some(5))]
#[case::single_column(&["S", ".", "E"], Some(2))]
fn test_solve(#[case] lines: &[&str], #[case] distance: Option<usize>) {
    let mut grid = parse(lines);
    grid.start = grid.start.or(grid.end);
    let solution = check(&grid);
    assert_eq!(distance.map_or(0, |d| d + 1), solution.path.len());
}

#[rstest]
fn test_random(
    #[values((1, 1), (7, 12), (15, 9), (ROWS, COLS))] shape: (usize, usize),
    #[values(0, 20, 40)] wall_percentage: u64,
    #[values(1, 2, 3)] seed: u64,
) {
    let (rows, cols) = shape;
    let mut grid = Grid::new(rows, cols);
    grid.start = Some((rows / 2, cols / 3));
    grid.end = Some((rows - 1, cols - 1));

    // A linear congruential generator
    let mut state = seed;
    for i in 0..rows {
        for j in 0..cols {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            if (state >> 33) % 100 < wall_percentage {
                grid.right_click((i, j));
            }
        }
    }

    check(&grid);
}

#[rstest]
fn test_clicks() {
    let mut grid = Grid::new(3, 3);

    grid.left_click((0, 0));
    assert_eq!((Some((0, 0)), None), (grid.start, grid.end));
    grid.left_click((2, 2));
    assert_eq!((Some((0, 0)), Some((2, 2))), (grid.start, grid.end));
    grid.left_click((0, 1));
    assert_eq!((Some((0, 1)), Some((2, 2))), (grid.start, grid.end));

    // A click on a wall does not use up the turn of the end
    grid.right_click((1, 1));
    assert!(grid.walls[4]);
    grid.left_click((1, 1));
    grid.left_click((2, 0));
    assert_eq!((Some((0, 1)), Some((2, 0))), (grid.start, grid.end));

    // The start and the end cannot become walls
    grid.right_click((0, 1));
    grid.right_click((2, 0));
    assert_eq!(1, grid.walls.iter().filter(|&&wall| wall).count());

    grid.right_click((1, 1));
    assert!(!grid.walls[4]);
}

#[rstest]
fn test_no_start() {
    let solution = Grid::new(2, 3).solve().unwrap();
    assert_eq!(&[6; 6], solution.dist.data());
    assert!(solution.path.is_empty());
}

#[rstest]
fn test_heatmap() {
    let walls = ImpArray::new(vec![1, 5], vec![false, false, false, true, false]);
    let dist = ImpArray::new(vec![1, 5], vec![0, 1, 2, 5, 5]);
    let colors = heatmap(walls, dist, 0x00FF10, 0x640020, 1, 2).unwrap();
    assert_eq!(&[1, 5], colors.shape());
    assert_eq!(&[0x00FF10, 0x327F18, 0x640020, 1, 2], colors.data());
}

#[rstest]
fn test_draw() {
    let grid = parse(&["S.E", "##."]);
    let frame = grid.draw(&grid.solve().unwrap(), 2).unwrap();
    assert_eq!(&[4, 6], frame.shape());
    #[rustfmt::skip]
    assert_eq!(
        &[
            LINE, LINE,  LINE, LINE, LINE, LINE,
            LINE, START, LINE, PATH, LINE, END,
            LINE, LINE,  LINE, LINE, LINE, LINE,
            LINE, WALL,  LINE, WALL, LINE, FAR,
        ],
        frame.data()
    );
}
