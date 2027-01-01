use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/pathfinding.rs"));
}

/// A grid in which every fourth row is a wall with one gap, alternately at its right and left end,
/// so that the shortest path from the first to the last cell winds through the whole grid.
fn walls(rows: usize, cols: usize) -> ImpArray<bool> {
    let is_wall = |i: usize, j: usize| {
        let gap = if i % 8 == 3 { cols - 1 } else { 0 };
        i % 4 == 3 && i + 1 < rows && j != gap
    };
    let data = (0..rows * cols)
        .map(|k| is_wall(k / cols, k % cols))
        .collect();
    ImpArray::new(vec![rows, cols], data)
}

fn solved(rows: usize, cols: usize) -> ImpArray<usize> {
    module::distances(walls(rows, cols), 0, 0).unwrap()
}

fn walls_and_solved(rows: usize, cols: usize) -> (ImpArray<bool>, ImpArray<usize>) {
    (walls(rows, cols), solved(rows, cols))
}

/// The colours of the cells, and the size at which to draw them.
fn colors(rows: usize, cols: usize, size: usize) -> (ImpArray<u32>, usize) {
    let data = (0..rows * cols).map(|k| k as u32).collect();
    (ImpArray::new(vec![rows, cols], data), size)
}

#[library_benchmark]
#[bench::grid24x32(args = (24, 32), setup = walls)]
fn distances(walls: ImpArray<bool>) -> ImpArray<usize> {
    module::distances(walls, 0, 0).unwrap()
}

#[library_benchmark]
#[bench::grid24x32(args = (24, 32), setup = solved)]
fn path(dist: ImpArray<usize>) -> ImpArray<usize> {
    module::path(dist, 23, 31).unwrap()
}

#[library_benchmark]
#[bench::grid24x32(args = (24, 32), setup = walls_and_solved)]
fn heatmap((walls, dist): (ImpArray<bool>, ImpArray<usize>)) -> ImpArray<u32> {
    module::heatmap(walls, dist, 0xA8DADC, 0x1D3557, 0x212529, 0xF1FAEE).unwrap()
}

#[library_benchmark]
#[bench::grid24x32_s10(args = (24, 32, 10), setup = colors)]
fn draw_cells((colors, size): (ImpArray<u32>, usize)) -> ImpArray<u32> {
    module::draw_cells(colors, size, 0x6C757D).unwrap()
}

library_benchmark_group!(
    name = benches,
    benchmarks = [distances, path, heatmap, draw_cells]
);

main!(library_benchmark_groups = benches);
