//! Shortest paths on a grid, with the Bellman-Ford algorithm.
//!
//! - Left click: place the start, then the end, then move the start, then the end, and so on.
//! - Right click: make a cell impassable, or passable again.
//! - Escape: quit.
//!
//! Cells are coloured by their distance from the start.
//!
//! Use a release build: the debug checks of IMP allocate on every selection, so a debug build is
//! slow.

#[cfg(test)]
mod test_pathfinding;

include!(concat!(env!("OUT_DIR"), "/pathfinding.rs"));

use imp::*;
use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};

const ROWS: usize = 24;
const COLS: usize = 32;
/// Cells are drawn as squares of `CELL_SIZE * CELL_SIZE` pixels
const CELL_SIZE: usize = 30;
const WIDTH: usize = COLS * CELL_SIZE;
const HEIGHT: usize = ROWS * CELL_SIZE;

const TITLE: &str = "Bellman-Ford";

const NEAR: u32 = 0xA8DADC;
const FAR: u32 = 0x1D3557;
const WALL: u32 = 0x212529;
const UNREACHED: u32 = 0xF1FAEE;
const LINE: u32 = 0x6C757D;
const PATH: u32 = 0xE9C46A;
const START: u32 = 0x2A9D8F;
const END: u32 = 0xE63946;

/// A row and a column
type Cell = (usize, usize);

struct Grid {
    rows: usize,
    cols: usize,
    walls: Vec<bool>,
    start: Option<Cell>,
    end: Option<Cell>,
    /// Whether the next left click places the end instead of the start
    place_end: bool,
}

/// The distances from the start, and the path to the end. The path is empty if there is none.
struct Solution {
    dist: ImpArray<usize>,
    path: Vec<usize>,
}

impl Grid {
    fn new(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            walls: vec![false; rows * cols],
            start: None,
            end: None,
            place_end: false,
        }
    }

    fn index(&self, (i, j): Cell) -> usize {
        i * self.cols + j
    }

    fn walls(&self) -> ImpArray<bool> {
        ImpArray::new(vec![self.rows, self.cols], self.walls.clone())
    }

    /// Place the start or the end, in turns. Clicks on walls are ignored.
    fn left_click(&mut self, cell: Cell) {
        if self.walls[self.index(cell)] {
            return;
        }
        if self.place_end {
            self.end = Some(cell);
        } else {
            self.start = Some(cell);
        }
        self.place_end = !self.place_end;
    }

    /// Add or remove a wall. Clicks on the start and the end are ignored.
    fn right_click(&mut self, cell: Cell) {
        if self.start != Some(cell) && self.end != Some(cell) {
            let index = self.index(cell);
            self.walls[index] = !self.walls[index];
        }
    }

    fn solve(&self) -> Result<Solution, ImpError> {
        let Some((si, sj)) = self.start else {
            let n = self.rows * self.cols;
            return Ok(Solution {
                dist: ImpArray::new(vec![self.rows, self.cols], vec![n; n]),
                path: Vec::new(),
            });
        };

        let Some((ei, ej)) = self.end else {
            return Ok(Solution {
                dist: distances(self.walls(), si, sj)?,
                path: Vec::new(),
            });
        };

        let (dist, path) = solve(self.walls(), si, sj, ei, ej)?;
        Ok(Solution {
            dist,
            path: path.data().to_vec(),
        })
    }

    fn draw(&self, solution: &Solution, cell_size: usize) -> Result<ImpArray<u32>, ImpError> {
        let dist = solution.dist.clone();
        let colors = heatmap(self.walls(), dist, NEAR, FAR, WALL, UNREACHED)?;

        let mut colors = colors.data().to_vec();
        for &index in &solution.path {
            colors[index] = PATH;
        }
        if let Some(cell) = self.start {
            colors[self.index(cell)] = START;
        }
        if let Some(cell) = self.end {
            colors[self.index(cell)] = END;
        }

        let colors = ImpArray::new(vec![self.rows, self.cols], colors);
        draw_cells(colors, cell_size, LINE)
    }

    fn title(&self, solution: &Solution) -> String {
        match (self.start, self.end) {
            (None, _) => format!("{TITLE} - left click to place the start"),
            (_, None) => format!("{TITLE} - left click to place the end"),
            _ if solution.path.is_empty() => format!("{TITLE} - no path"),
            _ => format!("{TITLE} - distance {}", solution.path.len() - 1),
        }
    }
}

/// The cell under the mouse
fn hovered_cell(window: &Window) -> Option<Cell> {
    let (x, y) = window.get_mouse_pos(MouseMode::Discard)?;
    let (i, j) = (y as usize / CELL_SIZE, x as usize / CELL_SIZE);
    (i < ROWS && j < COLS).then_some((i, j))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut grid = Grid::new(ROWS, COLS);
    let mut solution = grid.solve()?;
    let mut frame = grid.draw(&solution, CELL_SIZE)?;

    let title = grid.title(&solution);
    let mut window = Window::new(&title, WIDTH, HEIGHT, WindowOptions::default())?;
    window.set_target_fps(30);

    let (mut left_was_down, mut right_was_down) = (false, false);

    while window.is_open() && !window.is_key_down(Key::Escape) {
        window.update_with_buffer(frame.data(), WIDTH, HEIGHT)?;

        // A click is the moment at which a button goes down
        let left_down = window.get_mouse_down(MouseButton::Left);
        let right_down = window.get_mouse_down(MouseButton::Right);
        let left_clicked = left_down && !left_was_down;
        let right_clicked = right_down && !right_was_down;
        (left_was_down, right_was_down) = (left_down, right_down);

        if !(left_clicked || right_clicked) {
            continue;
        }
        let Some(cell) = hovered_cell(&window) else {
            continue;
        };

        if left_clicked {
            grid.left_click(cell);
        }
        if right_clicked {
            grid.right_click(cell);
        }

        solution = grid.solve()?;
        frame = grid.draw(&solution, CELL_SIZE)?;
        window.set_title(&grid.title(&solution));
    }

    Ok(())
}
