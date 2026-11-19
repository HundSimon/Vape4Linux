//! 2D shapes on a `DrawContext`, in GUI pixels. Vape's shader-drawn rounded rectangles become
//! quads here.

use mod_api::DrawContext;

/// A rectangle `[x, y, w, h]` with corners of `radius`, filled with `argb`.
pub fn rounded_rect(draw: &mut dyn DrawContext, rect: [f32; 4], radius: f32, argb: u32) {
    let [x, y, w, h] = rect;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 0.5 {
        draw.fill(rect, argb);
        return;
    }
    // Middle band, then the top and bottom bands between the corners.
    draw.fill([x, y + r, w, h - 2.0 * r], argb);
    draw.fill([x + r, y, w - 2.0 * r, r], argb);
    draw.fill([x + r, y + h - r, w - 2.0 * r, r], argb);
    let corners = [
        ([x + r, y + r], 180.0_f32),
        ([x + w - r, y + r], 270.0),
        ([x + w - r, y + h - r], 0.0),
        ([x + r, y + h - r], 90.0),
    ];
    for (center, start) in corners {
        corner(draw, center, r, start, argb);
    }
}

/// A quarter disc of `radius` at `center`, from `start` degrees through 90 (0 = +x, 90 = +y).
fn corner(draw: &mut dyn DrawContext, center: [f32; 2], radius: f32, start: f32, argb: u32) {
    let segments = ((radius * 1.5).ceil() as usize).clamp(2, 12);
    let step = 90.0 / segments as f32;
    let point = |deg: f32| {
        let rad = deg.to_radians();
        [center[0] + rad.cos() * radius, center[1] + rad.sin() * radius]
    };
    // Each pair of segments is one quad fanned from the centre.
    let mut i = 0;
    while i < segments {
        let a = start + step * i as f32;
        let b = start + step * (i + 1).min(segments) as f32;
        let c = start + step * (i + 2).min(segments) as f32;
        draw.quad([center, point(a), point(b), point(c)], argb);
        i += 2;
    }
}

/// A one-pixel-wide (or `width`) outline of a rectangle.
pub fn outline(draw: &mut dyn DrawContext, rect: [f32; 4], width: f32, argb: u32) {
    let [x, y, w, h] = rect;
    draw.fill([x, y, w, width], argb);
    draw.fill([x, y + h - width, w, width], argb);
    draw.fill([x, y + width, width, h - 2.0 * width], argb);
    draw.fill([x + w - width, y + width, width, h - 2.0 * width], argb);
}

/// A line between two points, `width` wide.
pub fn line(draw: &mut dyn DrawContext, from: [f32; 2], to: [f32; 2], width: f32, argb: u32) {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len < f32::EPSILON {
        return;
    }
    let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
    draw.quad(
        [
            [from[0] + nx, from[1] + ny],
            [to[0] + nx, to[1] + ny],
            [to[0] - nx, to[1] - ny],
            [from[0] - nx, from[1] - ny],
        ],
        argb,
    );
}

/// A horizontal bar filled to `fraction` (0..1): health bars and progress.
pub fn bar(draw: &mut dyn DrawContext, rect: [f32; 4], fraction: f32, back: u32, front: u32) {
    let [x, y, w, h] = rect;
    draw.fill(rect, back);
    draw.fill([x, y, w * fraction.clamp(0.0, 1.0), h], front);
}
