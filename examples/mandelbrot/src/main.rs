#[cfg(test)]
mod test_mandelbrot;

include!(concat!(env!("OUT_DIR"), "/mandelbrot.rs"));

use imp_core::*;

fn main() {
    let xres = 200;
    let yres = 100;
    let depth = 512;

    let cmin = ImpArray::vec(vec![-2.2, 1.0]);
    let cmax = ImpArray::vec(vec![0.8, -1.0]);

    let arr = gen_complex_array(xres, yres, cmin, cmax).unwrap();
    let (ts, vs) = escape_time_and_value(arr, depth).unwrap();
    let vs = normalize_values(ts, vs).unwrap();

    println!("Normalized values:\n{:.3?}", vs);
}

// DRAFT
/*
use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};

const WIDTH: usize = 800;
const HEIGHT: usize = 600;
const DEPTH: usize = 256;

#[derive(Clone, Copy)]
struct View {
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
}

/// Initial view of the complex plane.
///
/// TODO: calculate initial view based on aspect ratio of WIDTH and HEIGHT,
/// which will later be passed as clap arguments.
const INITIAL_VIEW: View = View {
    xmin: -2.5,
    xmax: 1.0,
    ymin: -1.3125,
    ymax: 1.3125,
};

impl View {
    fn screen_to_complex(&self, x: f32, y: f32) -> (f64, f64) {
        let x = x as f64 / (WIDTH - 1) as f64;
        let y = y as f64 / (HEIGHT - 1) as f64;
        let re = self.xmin + x * (self.xmax - self.xmin);
        let im = self.ymax - y * (self.ymax - self.ymin);
        (re, im)
    }

    fn zoom_to_selection(&self, start: (f32, f32), end: (f32, f32)) -> Self {
        let (x0, y0) = start;
        let (x1, y1) = end;

        let left = x0.min(x1);
        let right = x0.max(x1);
        let top = y0.min(y1);
        let bottom = y0.max(y1);

        let (xmin, ymax) = self.screen_to_complex(left, top);
        let (xmax, ymin) = self.screen_to_complex(right, bottom);

        let mut width = xmax - xmin;
        let mut height = ymax - ymin;

        // Preserve the aspect ratio of the rendered image.
        let aspect = WIDTH as f64 / HEIGHT as f64;

        if width / height > aspect {
            height = width / aspect;
        } else {
            width = height * aspect;
        }

        // Expand around the centre of the selection.
        let cx = (xmin + xmax) / 2.0;
        let cy = (ymin + ymax) / 2.0;

        Self {
            xmin: cx - width / 2.0,
            xmax: cx + width / 2.0,
            ymin: cy - height / 2.0,
            ymax: cy + height / 2.0,
        }
    }
}

fn render(view: &View, buffer: &mut [u32]) {
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (re, im) = view.screen_to_complex(x as f32, y as f32);

            let (iterations, _) =
                escape_time_and_value([re, im], DEPTH);

            // TODO: use `gradient` implementation from imp.
            // it returns an u8[2:shp,3]
            let color = if iterations >= DEPTH {
                0x000000
            } else {
                // Simple colour gradient based on escape time.
                let t = iterations as f64 / DEPTH as f64;

                let r = (9.0 * (1.0 - t) * t * t * t * 255.0) as u32;
                let g = (15.0 * (1.0 - t).powi(2) * t * t * 255.0) as u32;
                let b = (8.5 * (1.0 - t).powi(3) * t * 255.0) as u32;

                (r.min(255) << 16)
                    | (g.min(255) << 8)
                    | b.min(255)
            };

            buffer[x + y * WIDTH] = color;
        }
    }
}

// Draw a rectangular selection outline.
fn draw_selection(
    buffer: &mut [u32],
    start: (f32, f32),
    end: (f32, f32),
) {
    let x0 = (start.0.min(end.0) as usize).min(WIDTH - 1);
    let x1 = (start.0.max(end.0) as usize).min(WIDTH - 1);
    let y0 = (start.1.min(end.1) as usize).min(HEIGHT - 1);
    let y1 = (start.1.max(end.1) as usize).min(HEIGHT - 1);

    let color = 0xFFFFFF;

    for x in x0..=x1 {
        buffer[x + y0 * WIDTH] = color;
        buffer[x + y1 * WIDTH] = color;
    }

    for y in y0..=y1 {
        buffer[x0 + y * WIDTH] = color;
        buffer[x1 + y * WIDTH] = color;
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut window = Window::new(
        "Mandelbrot - imp",
        WIDTH,
        HEIGHT,
        WindowOptions::default(),
    )?;

    window.set_target_fps(60);

    let mut view = INITIAL_VIEW;
    let mut history: Vec<View> = Vec::new();

    let mut framebuffer = vec![0u32; WIDTH * HEIGHT];
    let mut display_buffer = vec![0u32; WIDTH * HEIGHT];

    render(&view, &mut framebuffer);

    let mut dragging = false;
    let mut drag_start = (0.0f32, 0.0f32);
    let mut drag_end = (0.0f32, 0.0f32);

    let mut previous_left = false;
    let mut previous_right = false;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let mouse_pos = window.get_mouse_pos(MouseMode::Clamp);

        let left_down = window.get_mouse_down(MouseButton::Left);
        let right_down = window.get_mouse_down(MouseButton::Right);

        let left_pressed = left_down && !previous_left;
        let left_released = !left_down && previous_left;
        let right_pressed = right_down && !previous_right;

        previous_left = left_down;
        previous_right = right_down;

        if let Some(pos) = mouse_pos {
            if left_pressed {
                dragging = true;
                drag_start = pos;
                drag_end = pos;
            }

            if dragging && left_down {
                drag_end = pos;
            }
        }

        // Zoom into the selected region when the mouse is released.
        if dragging && left_released {
            dragging = false;

            let dx = (drag_end.0 - drag_start.0).abs();
            let dy = (drag_end.1 - drag_start.1).abs();

            // Ignore accidental clicks and very small selections.
            if dx >= 3.0 && dy >= 3.0 {
                history.push(view);
                view = view.zoom_to_selection(drag_start, drag_end);

                render(&view, &mut framebuffer);
            }
        }

        // Right-click restores the previous view.
        if right_pressed {
            if let Some(previous_view) = history.pop() {
                view = previous_view;
                render(&view, &mut framebuffer);
            }
        }

        // Start with the unmodified Mandelbrot image.
        display_buffer.copy_from_slice(&framebuffer);

        // Draw the selection rectangle on top of the image.
        if dragging {
            draw_selection(
                &mut display_buffer,
                drag_start,
                drag_end,
            );
        }

        window.update_with_buffer(
            &display_buffer,
            WIDTH,
            HEIGHT,
        )?;
    }

    Ok(())
}
*/
