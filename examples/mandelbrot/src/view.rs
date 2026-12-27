#[derive(Clone, Copy)]
pub struct View {
    pub xmin: f64,
    pub xmax: f64,
    pub ymin: f64,
    pub ymax: f64,
}

/// Initial view of the complex plane.
pub const INITIAL_VIEW: View = View {
    xmin: -2.5,
    xmax: 1.0,
    ymin: -1.3125,
    ymax: 1.3125,
};

impl View {
    pub fn zoom_toward(&self, target: (f64, f64), scale: f64) -> Option<Self> {
        let next = Self {
            xmin: self.xmin * scale + target.0 * (1.0 - scale),
            xmax: self.xmax * scale + target.0 * (1.0 - scale),
            ymin: self.ymin * scale + target.1 * (1.0 - scale),
            ymax: self.ymax * scale + target.1 * (1.0 - scale),
        };
        let width = next.xmax - next.xmin;
        let height = next.ymax - next.ymin;
        if width > 0.0
            && height > 0.0
            && width < self.xmax - self.xmin
            && height < self.ymax - self.ymin
        {
            Some(next)
        } else {
            None
        }
    }

    pub fn screen_to_complex(&self, width: usize, height: usize, x: f32, y: f32) -> (f64, f64) {
        let x = x as f64 / (width - 1) as f64;
        let y = y as f64 / (height - 1) as f64;
        let re = self.xmin + x * (self.xmax - self.xmin);
        let im = self.ymax - y * (self.ymax - self.ymin);
        (re, im)
    }

    pub fn zoom_to_selection(
        &self,
        width: usize,
        height: usize,
        start: (f32, f32),
        end: (f32, f32),
    ) -> Self {
        let (x0, y0) = start;
        let (x1, y1) = end;

        let left = x0.min(x1);
        let right = x0.max(x1);
        let top = y0.min(y1);
        let bottom = y0.max(y1);

        let (xmin, ymax) = self.screen_to_complex(width, height, left, top);
        let (xmax, ymin) = self.screen_to_complex(width, height, right, bottom);

        let mut plane_width = xmax - xmin;
        let mut plane_height = ymax - ymin;

        // Preserve the aspect ratio of the rendered image.
        let aspect = width as f64 / height as f64;

        if plane_width / plane_height > aspect {
            plane_height = plane_width / aspect;
        } else {
            plane_width = plane_height * aspect;
        }

        // Expand around the centre of the selection.
        let cx = (xmin + xmax) / 2.0;
        let cy = (ymin + ymax) / 2.0;

        Self {
            xmin: cx - plane_width / 2.0,
            xmax: cx + plane_width / 2.0,
            ymin: cy - plane_height / 2.0,
            ymax: cy + plane_height / 2.0,
        }
    }
}
