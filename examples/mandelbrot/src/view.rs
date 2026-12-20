use super::{WIDTH, HEIGHT};

#[derive(Clone, Copy)]
pub struct View {
    pub xmin: f64,
    pub xmax: f64,
    pub ymin: f64,
    pub ymax: f64,
}

/// Initial view of the complex plane.
///
/// TODO: calculate initial view based on aspect ratio of WIDTH and HEIGHT,
/// which will later be passed as clap arguments.
pub const INITIAL_VIEW: View = View {
    xmin: -2.5,
    xmax: 1.0,
    ymin: -1.3125,
    ymax: 1.3125,
};

impl View {
    pub fn screen_to_complex(&self, x: f32, y: f32) -> (f64, f64) {
        let x = x as f64 / (WIDTH - 1) as f64;
        let y = y as f64 / (HEIGHT - 1) as f64;
        let re = self.xmin + x * (self.xmax - self.xmin);
        let im = self.ymax - y * (self.ymax - self.ymin);
        (re, im)
    }

    pub fn zoom_to_selection(&self, start: (f32, f32), end: (f32, f32)) -> Self {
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
