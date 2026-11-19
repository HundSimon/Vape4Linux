pub mod gui;
pub mod screen;
pub mod world;

/// `0xAARRGGBB` with its alpha replaced.
pub fn with_alpha(argb: u32, alpha: u8) -> u32 {
    (argb & 0x00FF_FFFF) | (u32::from(alpha) << 24)
}

/// Linear blend of two ARGB colours, `t` in 0..=1.
pub fn lerp_color(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let x = ((a >> shift) & 0xFF) as f32;
        let y = ((b >> shift) & 0xFF) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// A colour from hue (0..1), saturation and brightness, opaque: the rainbow themes use it.
pub fn hsb(hue: f32, saturation: f32, brightness: f32) -> u32 {
    let h = (hue.rem_euclid(1.0)) * 6.0;
    let c = brightness * saturation;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = brightness - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| (((v + m) * 255.0).round() as u32).min(255);
    0xFF00_0000 | (to(r) << 16) | (to(g) << 8) | to(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(with_alpha(0xFF12_3456, 0x80), 0x8012_3456);
        assert_eq!(lerp_color(0xFF00_0000, 0xFFFF_FFFF, 1.0), 0xFFFF_FFFF);
        assert_eq!(hsb(0.0, 1.0, 1.0), 0xFFFF_0000);
        assert_eq!(hsb(1.0 / 3.0, 1.0, 1.0), 0xFF00_FF00);
    }
}
