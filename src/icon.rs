//! The app icon (docs/logo/terranos-icon.svg), drawn in code so the window
//! and Dock can show it without an image decoder: a dark rounded square
//! holding a blue ring around one wave cycle. Both skins use it.

/// The icon as `n`×`n` straight-alpha RGBA.
pub fn rgba(n: u32) -> Vec<u8> {
    let k = 512.0 / n as f32; // icon units per pixel
    let cov = |d: f32| (0.5 - d / k).clamp(0.0, 1.0);
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let hex = |c: u32| [(c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32];
    // one sine cycle across the ring, as points
    let wave: Vec<(f32, f32)> = (0..=160)
        .map(|i| {
            let t = i as f32 / 160.0;
            (-105.0 + 210.0 * t, -73.0 * (t * std::f32::consts::TAU).sin())
        })
        .collect();
    let mut rgba = Vec::with_capacity((n * n * 4) as usize);
    for py in 0..n {
        for px in 0..n {
            let (x, y) = ((px as f32 + 0.5) * k, (py as f32 + 0.5) * k);
            // rounded square, 16..496 with corner radius 108
            let (qx, qy) = ((x - 256.0).abs() - 240.0 + 108.0, (y - 256.0).abs() - 240.0 + 108.0);
            let sq = (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)) - 108.0;
            let a = cov(sq);
            let mut c = lerp(hex(0x34363D), hex(0x1C1D21), (y - 16.0) / 480.0);
            let over = |c: &mut [f32; 3], col: [f32; 3], al: f32| *c = lerp(*c, col, al);
            over(&mut c, [255.0; 3], 0.08 * cov((sq + 1.0).abs() - 1.0)); // rim
            let (cx, cy) = (x - 256.0, y - 256.0);
            let ring = (cx.hypot(cy) - 150.0).abs() - 15.0;
            over(&mut c, hex(0x6E96FF), 0.35 * (-(ring.max(0.0) / 16.0).powi(2)).exp() * (1.0 - cov(ring))); // glow
            over(&mut c, lerp(hex(0x9DB8FF), hex(0x5A7BF0), (cx + cy + 212.0) / 424.0), cov(ring));
            let w = wave.iter().map(|&(wx, wy)| (cx - wx).hypot(cy - wy)).fold(f32::MAX, f32::min) - 10.0;
            over(&mut c, hex(0xE9ECF3), cov(w));
            rgba.extend_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, (a * 255.0) as u8]);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    #[test]
    fn size_and_transparent_corners() {
        let px = super::rgba(64);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert_eq!(px[3], 0, "corner outside the rounded square");
        assert_eq!(px[(32 * 64 + 32) * 4 + 3], 255, "centre is opaque");
    }
}
