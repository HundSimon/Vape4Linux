//! A small, self-contained line-icon set drawn on a 24x24 grid.
//!
//! Keeping the glyphs as vector paths avoids an icon-font dependency and lets
//! one stroke width and one grid drive the whole interface.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Bolt,
    Terminal,
    Gear,
    Search,
    Clear,
    Refresh,
    Copy,
    Trash,
    Contrast,
    Power,
    Database,
    Keyboard,
    Info,
    Minimize,
    Maximize,
    Restore,
    Close,
    Check,
}

/// Draws an icon centred in the given rect using the 24-unit design grid.
pub fn draw(painter: &Painter, icon: Icon, rect: Rect, color: Color32, width: f32) {
    let pen = Pen {
        painter,
        rect,
        scale: rect.width().min(rect.height()) / 24.0,
        color,
        stroke: Stroke::new(width, color),
    };
    match icon {
        Icon::Bolt => pen.fill(&[
            (13.0, 2.0),
            (4.0, 14.0),
            (11.0, 14.0),
            (10.0, 22.0),
            (20.0, 10.0),
            (13.0, 10.0),
        ]),
        Icon::Terminal => {
            pen.round_rect((3.0, 4.0), (21.0, 20.0), 2.4);
            pen.path(&[(7.0, 9.0), (10.0, 12.0), (7.0, 15.0)], false);
            pen.line((12.5, 16.0), (16.5, 16.0));
        }
        Icon::Gear => {
            pen.circle((12.0, 12.0), 6.6);
            pen.circle((12.0, 12.0), 2.4);
            for step in 0..8 {
                let angle = std::f32::consts::TAU * step as f32 / 8.0;
                let (sin, cos) = angle.sin_cos();
                pen.line(
                    (12.0 + cos * 7.6, 12.0 + sin * 7.6),
                    (12.0 + cos * 10.2, 12.0 + sin * 10.2),
                );
            }
        }
        Icon::Search => {
            pen.circle((10.5, 10.5), 6.2);
            pen.line((15.0, 15.0), (20.0, 20.0));
        }
        Icon::Clear => {
            pen.circle((12.0, 12.0), 8.6);
            pen.line((9.0, 9.0), (15.0, 15.0));
            pen.line((15.0, 9.0), (9.0, 15.0));
        }
        Icon::Refresh => {
            pen.arc((12.0, 12.0), 7.6, 0.7, 4.5, 24);
            pen.fill(&[(19.6, 9.2), (17.2, 12.6), (21.4, 13.4)]);
        }
        Icon::Copy => {
            pen.round_rect((8.0, 3.5), (20.5, 16.0), 2.2);
            pen.round_rect((3.5, 8.0), (16.0, 20.5), 2.2);
        }
        Icon::Trash => {
            pen.line((4.0, 6.6), (20.0, 6.6));
            pen.path(&[(9.0, 6.6), (9.0, 4.0), (15.0, 4.0), (15.0, 6.6)], false);
            pen.path(&[(6.2, 6.6), (6.9, 20.0), (17.1, 20.0), (17.8, 6.6)], false);
            pen.line((10.0, 10.2), (10.3, 16.6));
            pen.line((14.0, 10.2), (13.7, 16.6));
        }
        Icon::Contrast => {
            pen.circle((12.0, 12.0), 8.6);
            pen.half((12.0, 12.0), 8.6, -std::f32::consts::FRAC_PI_2);
        }
        Icon::Power => {
            pen.arc((12.0, 12.0), 8.4, -0.98, 5.10, 30);
            pen.line((12.0, 3.4), (12.0, 11.0));
        }
        Icon::Database => {
            pen.ellipse((12.0, 6.2), 7.4, 3.0, true);
            pen.line((4.6, 6.2), (4.6, 17.8));
            pen.line((19.4, 6.2), (19.4, 17.8));
            pen.ellipse((12.0, 12.0), 7.4, 3.0, false);
            pen.ellipse((12.0, 17.8), 7.4, 3.0, false);
        }
        Icon::Keyboard => {
            pen.round_rect((2.0, 6.0), (22.0, 18.0), 2.6);
            for x in [5.0, 8.4, 11.8, 15.2, 17.6] {
                pen.line((x, 9.6), (x + 1.4, 9.6));
            }
            pen.line((5.6, 14.2), (10.4, 14.2));
            pen.line((12.6, 14.2), (18.4, 14.2));
        }
        Icon::Info => {
            pen.circle((12.0, 12.0), 8.6);
            pen.line((12.0, 11.0), (12.0, 16.6));
            pen.dot((12.0, 8.0), 1.05);
        }
        Icon::Minimize => pen.line((6.0, 12.0), (18.0, 12.0)),
        Icon::Maximize => pen.round_rect((6.0, 6.0), (18.0, 18.0), 2.0),
        Icon::Restore => {
            pen.round_rect((4.5, 8.5), (15.5, 19.5), 2.0);
            pen.path(&[(8.5, 5.0), (19.5, 5.0), (19.5, 16.0)], false);
        }
        Icon::Close => {
            pen.line((7.0, 7.0), (17.0, 17.0));
            pen.line((17.0, 7.0), (7.0, 17.0));
        }
        Icon::Check => {
            pen.path(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)], false);
        }
    }
}

struct Pen<'a> {
    painter: &'a Painter,
    rect: Rect,
    scale: f32,
    color: Color32,
    stroke: Stroke,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(
            self.rect.left() + x * self.scale,
            self.rect.top() + y * self.scale,
        )
    }

    fn line(&self, a: (f32, f32), b: (f32, f32)) {
        self.painter
            .line_segment([self.at(a.0, a.1), self.at(b.0, b.1)], self.stroke);
    }

    fn path(&self, points: &[(f32, f32)], closed: bool) {
        let mapped: Vec<Pos2> = points.iter().map(|p| self.at(p.0, p.1)).collect();
        if closed {
            self.painter.add(Shape::closed_line(mapped, self.stroke));
        } else {
            self.painter.add(Shape::line(mapped, self.stroke));
        }
    }

    fn fill(&self, points: &[(f32, f32)]) {
        let mapped: Vec<Pos2> = points.iter().map(|p| self.at(p.0, p.1)).collect();
        self.painter
            .add(Shape::convex_polygon(mapped, self.color, Stroke::NONE));
    }

    fn circle(&self, center: (f32, f32), radius: f32) {
        self.painter.circle_stroke(
            self.at(center.0, center.1),
            radius * self.scale,
            self.stroke,
        );
    }

    fn dot(&self, center: (f32, f32), radius: f32) {
        self.painter
            .circle_filled(self.at(center.0, center.1), radius * self.scale, self.color);
    }

    fn round_rect(&self, min: (f32, f32), max: (f32, f32), radius: f32) {
        let rect = Rect::from_min_max(self.at(min.0, min.1), self.at(max.0, max.1));
        let corner = (radius * self.scale).round().max(1.0) as u8;
        self.painter.rect_stroke(
            rect,
            egui::CornerRadius::same(corner),
            self.stroke,
            egui::StrokeKind::Middle,
        );
    }

    fn arc(&self, center: (f32, f32), radius: f32, start: f32, sweep: f32, segments: usize) {
        let mut points = Vec::with_capacity(segments + 1);
        for index in 0..=segments {
            let angle = start + sweep * (index as f32 / segments as f32);
            points.push((
                center.0 + radius * angle.cos(),
                center.1 + radius * angle.sin(),
            ));
        }
        self.path(&points, false);
    }

    /// A full ring when whole is set, otherwise only the front (lower) arc.
    fn ellipse(&self, center: (f32, f32), rx: f32, ry: f32, whole: bool) {
        let segments = 32;
        let sweep = if whole {
            std::f32::consts::TAU
        } else {
            std::f32::consts::PI
        };
        let mut points = Vec::with_capacity(segments + 1);
        for index in 0..=segments {
            let angle = sweep * (index as f32 / segments as f32);
            points.push((center.0 + rx * angle.cos(), center.1 + ry * angle.sin()));
        }
        self.path(&points, false);
    }

    /// Fills the right half of a circle, used for the contrast glyph.
    fn half(&self, center: (f32, f32), radius: f32, start: f32) {
        let segments = 24;
        let mut points = vec![(center.0, center.1 - radius)];
        for index in 0..=segments {
            let angle = start + std::f32::consts::PI * (index as f32 / segments as f32);
            points.push((
                center.0 + radius * angle.cos(),
                center.1 + radius * angle.sin(),
            ));
        }
        self.fill(&points);
    }
}
