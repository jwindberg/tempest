//! Atari Color Quadrascan XY Vector CRT Software Renderer (`540 × 720` portrait).
//!
//! Renders additive anti-aliased vector beams with optional CRT phosphor bloom,
//! Ed Logg's authentic vector font (`ANVGAN.MAC`), and Dave Theurer's iconic
//! `TEMPEST` zooming rainbow vector logo (`ALVROM.MAC:VORLIT`).

use std::fs::File;
use std::io::{self, Write};

/// Vertical 3:4 arcade portrait resolution (matches Tempest's upright Quadrascan CRT).
pub const SCREEN_W: usize = 540;
pub const SCREEN_H: usize = 720;

/// Atari VG coordinate half-extents (`ALVROM.MAC`: `MX = 500`, `MY = 540`).
/// We give a tiny margin so edge vectors never clip harshly.
pub const VG_HALF_X: f32 = 520.0;
pub const VG_HALF_Y: f32 = 693.3333; // 520 * (720 / 540) to keep 1:1 square pixels

/// Atari Quadrascan 8-color palette indices (matching `ALVROM.MAC` / `ALDIS2.MAC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Color {
    White = 0,
    Yellow = 1,
    Purple = 2,
    Red = 3,
    Turquoise = 4,
    Green = 5,
    Blue = 6,
    Black = 7,
}

impl Color {
    #[allow(dead_code)]
    pub fn from_index(idx: u8) -> Self {
        match idx & 7 {
            0 => Color::White,
            1 => Color::Yellow,
            2 => Color::Purple,
            3 => Color::Red,
            4 => Color::Turquoise,
            5 => Color::Green,
            6 => Color::Blue,
            _ => Color::Black,
        }
    }

    /// Vivid Quadrascan phosphor RGB (0..255).
    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            Color::White => (255, 255, 255),
            Color::Yellow => (255, 240, 48),
            Color::Purple => (235, 64, 255),
            Color::Red => (255, 42, 42),
            Color::Turquoise => (48, 255, 255),
            Color::Green => (56, 255, 72),
            Color::Blue => (64, 120, 255),
            Color::Black => (0, 0, 0),
        }
    }

    /// Rainbow cycle color (never returns Black, matching `SCARNG` in `ALSCO2.MAC`).
    pub fn rainbow(step: usize) -> Self {
        const CYCLE: [Color; 7] = [
            Color::Red,
            Color::Yellow,
            Color::Green,
            Color::Turquoise,
            Color::Blue,
            Color::Purple,
            Color::White,
        ];
        CYCLE[step % CYCLE.len()]
    }
}

/// Software XRGB8888 framebuffer (`0x00RRGGBB`, ready for `softbuffer`).
pub struct Framebuffer {
    pub pixels: Vec<u32>,
    /// Linear floating-point or u16 accumulation buffer for crisp additive vector glow.
    accum_r: Vec<u16>,
    accum_g: Vec<u16>,
    accum_b: Vec<u16>,
    pub glow_enabled: bool,
    pub beam_brightness: f32,
}

impl Framebuffer {
    pub fn new() -> Self {
        let len = SCREEN_W * SCREEN_H;
        Self {
            pixels: vec![0; len],
            accum_r: vec![0; len],
            accum_g: vec![0; len],
            accum_b: vec![0; len],
            glow_enabled: true,
            beam_brightness: 1.0,
        }
    }

    /// Clear accumulation buffer to deep CRT black (or subtle phosphor persistence decay).
    pub fn clear(&mut self) {
        self.accum_r.fill(0);
        self.accum_g.fill(0);
        self.accum_b.fill(0);
    }

    /// Convert Atari VG coordinates `(vx, vz)` where `+vz` is UP to screen pixel coords.
    #[inline]
    pub fn vg_to_screen(vx: f32, vz: f32) -> (f32, f32) {
        let sx = (vx / VG_HALF_X + 1.0) * 0.5 * (SCREEN_W as f32);
        let sy = (1.0 - vz / VG_HALF_Y) * 0.5 * (SCREEN_H as f32);
        (sx, sy)
    }

    /// Add weighted RGB energy to a single pixel in the accumulation buffer.
    #[inline]
    fn add_pixel(&mut self, x: i32, y: i32, r: f32, g: f32, b: f32) {
        if x < 0 || y < 0 || x >= SCREEN_W as i32 || y >= SCREEN_H as i32 {
            return;
        }
        let idx = (y as usize) * SCREEN_W + (x as usize);
        self.accum_r[idx] = self.accum_r[idx].saturating_add(r as u16);
        self.accum_g[idx] = self.accum_g[idx].saturating_add(g as u16);
        self.accum_b[idx] = self.accum_b[idx].saturating_add(b as u16);
    }

    /// Draw a glowing beam dot in Atari VG space.
    pub fn draw_vg_dot(&mut self, vx: f32, vz: f32, color: Color, intensity: f32) {
        if color == Color::Black || intensity <= 0.01 {
            return;
        }
        let (sx, sy) = Self::vg_to_screen(vx, vz);
        self.draw_screen_dot(sx, sy, color, intensity);
    }

    pub fn draw_screen_dot(&mut self, sx: f32, sy: f32, color: Color, intensity: f32) {
        if color == Color::Black || intensity <= 0.01 {
            return;
        }
        let (cr, cg, cb) = color.rgb();
        let ix = sx.round() as i32;
        let iy = sy.round() as i32;
        let s = (intensity * self.beam_brightness).clamp(0.0, 2.4);
        // Bright hot core + soft 4-neighbor halo
        self.add_pixel(ix, iy, cr as f32 * s * 1.15, cg as f32 * s * 1.15, cb as f32 * s * 1.15);
        let h = s * 0.45;
        self.add_pixel(ix - 1, iy, cr as f32 * h, cg as f32 * h, cb as f32 * h);
        self.add_pixel(ix + 1, iy, cr as f32 * h, cg as f32 * h, cb as f32 * h);
        self.add_pixel(ix, iy - 1, cr as f32 * h, cg as f32 * h, cb as f32 * h);
        self.add_pixel(ix, iy + 1, cr as f32 * h, cg as f32 * h, cb as f32 * h);
    }

    /// Draw an anti-aliased vector beam line in Atari VG coordinates.
    pub fn draw_vg_line(
        &mut self,
        x0: f32,
        z0: f32,
        x1: f32,
        z1: f32,
        color: Color,
        intensity: f32,
    ) {
        if color == Color::Black || intensity <= 0.01 {
            return;
        }
        let (sx0, sy0) = Self::vg_to_screen(x0, z0);
        let (sx1, sy1) = Self::vg_to_screen(x1, z1);
        self.draw_screen_line(sx0, sy0, sx1, sy1, color, intensity);
    }

    /// Draw a thicker/brighter hero vector line (e.g. claw, active lane, bolts).
    pub fn draw_vg_line_bold(
        &mut self,
        x0: f32,
        z0: f32,
        x1: f32,
        z1: f32,
        color: Color,
        intensity: f32,
    ) {
        if color == Color::Black || intensity <= 0.01 {
            return;
        }
        let (sx0, sy0) = Self::vg_to_screen(x0, z0);
        let (sx1, sy1) = Self::vg_to_screen(x1, z1);
        self.draw_screen_line(sx0, sy0, sx1, sy1, color, intensity);
        // Subtle 0.6px perpendicular double-stroke for hot CRT beam feel
        let dx = sx1 - sx0;
        let dy = sy1 - sy0;
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let nx = -dy / len * 0.65;
        let ny = dx / len * 0.65;
        self.draw_screen_line(
            sx0 + nx,
            sy0 + ny,
            sx1 + nx,
            sy1 + ny,
            color,
            intensity * 0.45,
        );
        self.draw_screen_line(
            sx0 - nx,
            sy0 - ny,
            sx1 - nx,
            sy1 - ny,
            color,
            intensity * 0.45,
        );
    }

    /// Xiaolin Wu anti-aliased additive line in screen pixel coordinates with clipping.
    pub fn draw_screen_line(
        &mut self,
        mut x0: f32,
        mut y0: f32,
        mut x1: f32,
        mut y1: f32,
        color: Color,
        intensity: f32,
    ) {
        if color == Color::Black || intensity <= 0.01 {
            return;
        }
        // Cohen-Sutherland / Liang-Barsky bounding clip to screen + 2px margin
        let min_x = -2.0;
        let max_x = SCREEN_W as f32 + 2.0;
        let min_y = -2.0;
        let max_y = SCREEN_H as f32 + 2.0;
        if !clip_line(&mut x0, &mut y0, &mut x1, &mut y1, min_x, min_y, max_x, max_y) {
            return;
        }

        let (cr, cg, cb) = color.rgb();
        let eff = intensity * self.beam_brightness;
        let rf = cr as f32 * eff;
        let gf = cg as f32 * eff;
        let bf = cb as f32 * eff;

        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        if steep {
            std::mem::swap(&mut x0, &mut y0);
            std::mem::swap(&mut x1, &mut y1);
        }
        if x0 > x1 {
            std::mem::swap(&mut x0, &mut x1);
            std::mem::swap(&mut y0, &mut y1);
        }

        let dx = x1 - x0;
        let dy = y1 - y0;
        if dx < 0.5 && dy.abs() < 0.5 {
            if steep {
                self.add_pixel(y0.round() as i32, x0.round() as i32, rf, gf, bf);
            } else {
                self.add_pixel(x0.round() as i32, y0.round() as i32, rf, gf, bf);
            }
            return;
        }
        let gradient = if dx.abs() < 1e-4 { 0.0 } else { dy / dx };

        // First endpoint
        let xend = x0.round();
        let yend = y0 + gradient * (xend - x0);
        let xgap = 1.0 - (x0 + 0.5).fract().abs();
        let xpxl1 = xend as i32;
        let ypxl1 = yend.floor() as i32;
        let fpart = yend - ypxl1 as f32;
        let rfpart = 1.0 - fpart;
        if steep {
            self.add_pixel(ypxl1, xpxl1, rf * rfpart * xgap, gf * rfpart * xgap, bf * rfpart * xgap);
            self.add_pixel(ypxl1 + 1, xpxl1, rf * fpart * xgap, gf * fpart * xgap, bf * fpart * xgap);
        } else {
            self.add_pixel(xpxl1, ypxl1, rf * rfpart * xgap, gf * rfpart * xgap, bf * rfpart * xgap);
            self.add_pixel(xpxl1, ypxl1 + 1, rf * fpart * xgap, gf * fpart * xgap, bf * fpart * xgap);
        }
        let mut intery = yend + gradient;

        // Second endpoint
        let xend2 = x1.round();
        let yend2 = y1 + gradient * (xend2 - x1);
        let xgap2 = (x1 + 0.5).fract().abs();
        let xpxl2 = xend2 as i32;
        let ypxl2 = yend2.floor() as i32;
        let fpart2 = yend2 - ypxl2 as f32;
        let rfpart2 = 1.0 - fpart2;
        if steep {
            self.add_pixel(ypxl2, xpxl2, rf * rfpart2 * xgap2, gf * rfpart2 * xgap2, bf * rfpart2 * xgap2);
            self.add_pixel(ypxl2 + 1, xpxl2, rf * fpart2 * xgap2, gf * fpart2 * xgap2, bf * fpart2 * xgap2);
        } else {
            self.add_pixel(xpxl2, ypxl2, rf * rfpart2 * xgap2, gf * rfpart2 * xgap2, bf * rfpart2 * xgap2);
            self.add_pixel(xpxl2, ypxl2 + 1, rf * fpart2 * xgap2, gf * fpart2 * xgap2, bf * fpart2 * xgap2);
        }

        // Main loop
        for x in (xpxl1 + 1)..xpxl2 {
            let iy = intery.floor() as i32;
            let f = intery - iy as f32;
            let rf_p = 1.0 - f;
            if steep {
                self.add_pixel(iy, x, rf * rf_p, gf * rf_p, bf * rf_p);
                self.add_pixel(iy + 1, x, rf * f, gf * f, bf * f);
            } else {
                self.add_pixel(x, iy, rf * rf_p, gf * rf_p, bf * rf_p);
                self.add_pixel(x, iy + 1, rf * f, gf * f, bf * f);
            }
            intery += gradient;
        }
    }

    /// Resolve the additive vector accumulation buffer into XRGB8888 pixels with optional
    /// Quadrascan CRT phosphor bloom (fast 2-pass separable halo + hot-core tone mapping).
    pub fn resolve(&mut self) {
        let len = SCREEN_W * SCREEN_H;
        if !self.glow_enabled {
            for i in 0..len {
                let r = self.accum_r[i].min(255) as u32;
                let g = self.accum_g[i].min(255) as u32;
                let b = self.accum_b[i].min(255) as u32;
                self.pixels[i] = (r << 16) | (g << 8) | b;
            }
            return;
        }

        // Fast 1/2-res phosphor glow halo (3x3 tent blur on downsampled buffer)
        let gw = SCREEN_W / 2;
        let gh = SCREEN_H / 2;
        let mut gr = vec![0u16; gw * gh];
        let mut gg = vec![0u16; gw * gh];
        let mut gb = vec![0u16; gw * gh];

        for y in 0..gh {
            let sy = y * 2;
            let row0 = sy * SCREEN_W;
            let row1 = (sy + 1) * SCREEN_W;
            let grow = y * gw;
            for x in 0..gw {
                let sx = x * 2;
                let sr = self.accum_r[row0 + sx]
                    + self.accum_r[row0 + sx + 1]
                    + self.accum_r[row1 + sx]
                    + self.accum_r[row1 + sx + 1];
                let sg = self.accum_g[row0 + sx]
                    + self.accum_g[row0 + sx + 1]
                    + self.accum_g[row1 + sx]
                    + self.accum_g[row1 + sx + 1];
                let sb = self.accum_b[row0 + sx]
                    + self.accum_b[row0 + sx + 1]
                    + self.accum_b[row1 + sx]
                    + self.accum_b[row1 + sx + 1];
                gr[grow + x] = (sr >> 2).min(400);
                gg[grow + x] = (sg >> 2).min(400);
                gb[grow + x] = (sb >> 2).min(400);
            }
        }

        // Horizontal blur pass
        let mut hr = vec![0u16; gw * gh];
        let mut hg = vec![0u16; gw * gh];
        let mut hb = vec![0u16; gw * gh];
        for y in 0..gh {
            let row = y * gw;
            for x in 1..(gw - 1) {
                let i = row + x;
                hr[i] = (gr[i - 1] + (gr[i] << 1) + gr[i + 1]) >> 2;
                hg[i] = (gg[i - 1] + (gg[i] << 1) + gg[i + 1]) >> 2;
                hb[i] = (gb[i - 1] + (gb[i] << 1) + gb[i + 1]) >> 2;
            }
        }

        // Vertical blur pass into gr/gg/gb
        for y in 1..(gh - 1) {
            let row = y * gw;
            for x in 0..gw {
                let i = row + x;
                gr[i] = (hr[i - gw] + (hr[i] << 1) + hr[i + gw]) >> 2;
                gg[i] = (hg[i - gw] + (hg[i] << 1) + hg[i + gw]) >> 2;
                gb[i] = (hb[i - gw] + (hb[i] << 1) + hb[i + gw]) >> 2;
            }
        }

        // Composite core + phosphor halo + hot white-core bloom
        for y in 0..SCREEN_H {
            let gy = (y >> 1).min(gh - 1);
            let grow = gy * gw;
            let row = y * SCREEN_W;
            for x in 0..SCREEN_W {
                let i = row + x;
                let gi = grow + (x >> 1).min(gw - 1);
                let mut r = self.accum_r[i] + ((gr[gi] * 3) >> 2);
                let mut g = self.accum_g[i] + ((gg[gi] * 3) >> 2);
                let mut b = self.accum_b[i] + ((gb[gi] * 3) >> 2);
                // Overdriven CRT beam bleeds slightly toward white
                let over_r = r.saturating_sub(255) >> 2;
                let over_g = g.saturating_sub(255) >> 2;
                let over_b = b.saturating_sub(255) >> 2;
                let spill = over_r + over_g + over_b;
                r = (r + spill).min(255);
                g = (g + spill).min(255);
                b = (b + spill).min(255);
                self.pixels[i] = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            }
        }
    }

    /// Flip the resolved framebuffer 180 degrees in-place for 2-Player Cocktail tabletop mode (`COCFLI`).
    pub fn rotate_180(&mut self) {
        self.pixels.reverse();
    }

    /// Draw a string using Ed Logg's authentic Atari vector font (`ANVGAN.MAC`).
    /// `vx, vz` is the bottom-left baseline of the first character in Atari VG space.
    /// `scale` = 1.0 corresponds to native 24×24 VG units per character advance.
    pub fn draw_text(
        &mut self,
        text: &str,
        vx: f32,
        vz: f32,
        scale: f32,
        color: Color,
        intensity: f32,
    ) {
        let mut cx = vx;
        for ch in text.chars() {
            let strokes = glyph_strokes(ch.to_ascii_uppercase());
            let mut px = cx;
            let mut pz = vz;
            for &(dx, dz, draw) in strokes {
                let nx = px + dx as f32 * scale;
                let nz = pz + dz as f32 * scale;
                if draw {
                    self.draw_vg_line(px, pz, nx, nz, color, intensity);
                }
                px = nx;
                pz = nz;
            }
            cx += 24.0 * scale;
        }
    }

    /// Draw centered vector text at Atari VG coordinate `(center_x, vz)`.
    pub fn draw_text_centered(
        &mut self,
        text: &str,
        center_x: f32,
        vz: f32,
        scale: f32,
        color: Color,
        intensity: f32,
    ) {
        let total_w = (text.chars().count() as f32 * 24.0 - 8.0).max(0.0) * scale;
        self.draw_text(text, center_x - total_w * 0.5, vz, scale, color, intensity);
    }

    /// Draw right-aligned vector text ending at Atari VG coordinate `(right_x, vz)`.
    pub fn draw_text_right(
        &mut self,
        text: &str,
        right_x: f32,
        vz: f32,
        scale: f32,
        color: Color,
        intensity: f32,
    ) {
        let total_w = (text.chars().count() as f32 * 24.0 - 8.0).max(0.0) * scale;
        self.draw_text(text, right_x - total_w, vz, scale, color, intensity);
    }

    /// Draw Dave Theurer's authentic `TEMPEST` vector logo (`ALVROM.MAC:VORLIT`)
    /// at the given scale (1.0 = full screen width) and vertical VG offset.
    pub fn draw_tempest_logo(
        &mut self,
        scale: f32,
        offset_z: f32,
        color: Color,
        intensity: f32,
    ) {
        // Exact relative vectors from ALVROM.MAC lines 1298-1348 (centered nicely in VG X)
        let mut x = (-0x1B0 as f32 - 56.0) * scale;
        let mut z = 0x100 as f32 * scale + offset_z;

        let draw_letter = |fb: &mut Framebuffer,
                           x: &mut f32,
                           z: &mut f32,
                           vecs: &[(i16, i16, bool)]| {
            for &(dx, dz, on) in vecs {
                let nx = *x + dx as f32 * scale;
                let nz = *z + dz as f32 * scale;
                if on {
                    fb.draw_vg_line(*x, *z, nx, nz, color, intensity);
                }
                *x = nx;
                *z = nz;
            }
        };

        // T
        draw_letter(self, &mut x, &mut z, LOGO_T);
        x += 0x60 as f32 * scale;
        // E
        draw_letter(self, &mut x, &mut z, LOGO_E);
        x += 0x24 as f32 * scale;
        // M
        draw_letter(self, &mut x, &mut z, LOGO_M);
        x += 0x34 as f32 * scale;
        // P
        draw_letter(self, &mut x, &mut z, LOGO_P);
        x += 0xF8 as f32 * scale;
        z += 0x48 as f32 * scale;
        // E
        draw_letter(self, &mut x, &mut z, LOGO_E);
        x += 0x16 as f32 * scale;
        z += 0x28 as f32 * scale;
        // S
        draw_letter(self, &mut x, &mut z, LOGO_S);
        x += 0x60 as f32 * scale;
        z += -0x60 as f32 * scale;
        // T
        draw_letter(self, &mut x, &mut z, LOGO_T);
    }

    /// Save the resolved framebuffer as a binary PPM (`P6`) image for headless verification.
    pub fn save_ppm(&self, path: &str) -> io::Result<()> {
        let mut f = File::create(path)?;
        write!(f, "P6\n{} {}\n255\n", SCREEN_W, SCREEN_H)?;
        let mut bytes = Vec::with_capacity(SCREEN_W * SCREEN_H * 3);
        for &px in &self.pixels {
            bytes.push(((px >> 16) & 0xFF) as u8);
            bytes.push(((px >> 8) & 0xFF) as u8);
            bytes.push((px & 0xFF) as u8);
        }
        f.write_all(&bytes)
    }
}

/// Liang-Barsky line clipping against `[min_x, max_x] × [min_y, max_y]`.
fn clip_line(
    x0: &mut f32,
    y0: &mut f32,
    x1: &mut f32,
    y1: &mut f32,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> bool {
    let dx = *x1 - *x0;
    let dy = *y1 - *y0;
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;

    let checks = [
        (-dx, *x0 - min_x),
        (dx, max_x - *x0),
        (-dy, *y0 - min_y),
        (dy, max_y - *y0),
    ];

    for (p, q) in checks {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }

    let nx0 = *x0 + t0 * dx;
    let ny0 = *y0 + t0 * dy;
    let nx1 = *x0 + t1 * dx;
    let ny1 = *y0 + t1 * dy;
    *x0 = nx0;
    *y0 = ny0;
    *x1 = nx1;
    *y1 = ny1;
    true
}

// ============================================================================
// Exact TEMPEST Vector Logo strokes (`ALVROM.MAC:1315-1348`)
// ============================================================================

const LOGO_T: &[(i16, i16, bool)] = &[
    (0, 0x80, true),
    (-0x50, 0, false),
    (0xA0, 0, true),
];

const LOGO_E: &[(i16, i16, bool)] = &[
    (-0x50, 0, true),
    (-0x14, -0x40, true),
    (0x70, 0, true),
    (-0x70, 0, false),
    (-0x14, -0x40, true),
    (0x84, 0, true),
];

const LOGO_M: &[(i16, i16, bool)] = &[
    (-0x20, 0, true),
    (0x30, 0x80, true),
    (0x10, 0, true),
    (0x20, -0x58, true),
    (0x20, 0x58, true),
    (0x10, 0, true),
    (0x30, -0x80, true),
    (-0x20, 0, true),
];

const LOGO_P: &[(i16, i16, bool)] = &[
    (-0x10, 0, true),
    (0, 0x80, true),
    (0x5C, 0, true),
    (0x1A, -0x48, true),
    (-0x76, 0, true),
];

const LOGO_S: &[(i16, i16, bool)] = &[
    (-0x10, -0x28, true),
    (0x90, 0, true),
    (0, 0x38, true),
    (-0x70, 0x20, true),
    (0x10, 0x28, true),
    (0x64, 0, true),
    (-0x0C, -0x20, true),
];

// ============================================================================
// Exact Ed Logg Atari Vector Font (`ANVGAN.MAC`) — relative (dx, dz, beam_on)
// ============================================================================

fn glyph_strokes(ch: char) -> &'static [(i8, i8, bool)] {
    match ch {
        'A' => &[
            (0, 16, true),
            (8, 8, true),
            (8, -8, true),
            (0, -16, true),
            (-16, 8, false),
            (16, 0, true),
        ],
        'B' => &[
            (0, 24, true),
            (12, 0, true),
            (4, -4, true),
            (0, -4, true),
            (-4, -4, true),
            (-12, 0, true),
            (12, 0, false),
            (4, -4, true),
            (0, -4, true),
            (-4, -4, true),
            (-12, 0, true),
        ],
        'C' => &[(0, 24, true), (16, 0, true), (-16, -24, false), (16, 0, true)],
        'D' => &[
            (0, 24, true),
            (8, 0, true),
            (8, -8, true),
            (0, -8, true),
            (-8, -8, true),
            (-8, 0, true),
        ],
        'E' => &[
            (0, 24, true),
            (16, 0, true),
            (-4, -12, false),
            (-12, 0, true),
            (0, -12, false),
            (16, 0, true),
        ],
        'F' => &[(0, 24, true), (16, 0, true), (-4, -12, false), (-12, 0, true)],
        'G' => &[
            (0, 24, true),
            (16, 0, true),
            (0, -8, true),
            (-8, -8, false),
            (8, 0, true),
            (0, -8, true),
            (-16, 0, true),
        ],
        'H' => &[
            (0, 24, true),
            (0, -12, false),
            (16, 0, true),
            (0, 12, false),
            (0, -24, true),
        ],
        'I' => &[
            (16, 0, true),
            (-8, 0, false),
            (0, 24, true),
            (8, 0, false),
            (-16, 0, true),
        ],
        'J' => &[(0, 8, false), (8, -8, true), (8, 0, true), (0, 24, true)],
        'K' => &[(0, 24, true), (12, 0, false), (-12, -12, true), (12, -12, true)],
        'L' => &[(0, 24, false), (0, -24, true), (16, 0, true)],
        'M' => &[(0, 24, true), (8, -8, true), (8, 8, true), (0, -24, true)],
        'N' => &[(0, 24, true), (16, -24, true), (0, 24, true)],
        'O' | '0' => &[(0, 24, true), (16, 0, true), (0, -24, true), (-16, 0, true)],
        'P' => &[(0, 24, true), (16, 0, true), (0, -12, true), (-16, 0, true)],
        'Q' => &[
            (0, 24, true),
            (16, 0, true),
            (0, -16, true),
            (-8, -8, true),
            (-8, 0, true),
            (8, 8, false),
            (8, -8, true),
        ],
        'R' => &[
            (0, 24, true),
            (16, 0, true),
            (0, -12, true),
            (-16, 0, true),
            (4, 0, false),
            (12, -12, true),
        ],
        'S' | '5' => &[
            (16, 0, true),
            (0, 12, true),
            (-16, 0, true),
            (0, 12, true),
            (16, 0, true),
        ],
        'T' => &[(8, 0, false), (0, 24, true), (-8, 0, false), (16, 0, true)],
        'U' => &[(0, 24, false), (0, -24, true), (16, 0, true), (0, 24, true)],
        'V' => &[(0, 24, false), (8, -24, true), (8, 24, true)],
        'W' => &[
            (0, 24, false),
            (0, -24, true),
            (8, 8, true),
            (8, -8, true),
            (0, 24, true),
        ],
        'X' => &[(16, 24, true), (-16, 0, false), (16, -24, true)],
        'Y' => &[
            (8, 0, false),
            (0, 16, true),
            (-8, 8, true),
            (16, 0, false),
            (-8, -8, true),
        ],
        'Z' => &[(0, 24, false), (16, 0, true), (-16, -24, true), (16, 0, true)],
        '1' => &[(8, 0, false), (0, 24, true)],
        '2' => &[
            (0, 24, false),
            (16, 0, true),
            (0, -12, true),
            (-16, 0, true),
            (0, -12, true),
            (16, 0, true),
        ],
        '3' => &[
            (16, 0, true),
            (0, 24, true),
            (-16, 0, true),
            (0, -12, false),
            (16, 0, true),
        ],
        '4' => &[
            (0, 24, false),
            (0, -12, true),
            (16, 0, true),
            (0, 12, false),
            (0, -24, true),
        ],
        '6' => &[
            (0, 12, false),
            (16, 0, true),
            (0, -12, true),
            (-16, 0, true),
            (0, 24, true),
        ],
        '7' => &[(0, 24, false), (16, 0, true), (0, -24, true)],
        '8' => &[
            (16, 0, true),
            (0, 24, true),
            (-16, 0, true),
            (0, -24, true),
            (0, 12, false),
            (16, 0, true),
        ],
        '9' => &[
            (16, 0, false),
            (0, 24, true),
            (-16, 0, true),
            (0, -12, true),
            (16, 0, true),
        ],
        '-' => &[(0, 12, false), (16, 0, true)],
        '+' => &[
            (0, 12, false),
            (16, 0, true),
            (-8, -8, false),
            (0, 16, true),
        ],
        '.' => &[(6, 0, false), (4, 0, true), (0, 4, true), (-4, 0, true), (0, -4, true)],
        ':' => &[
            (6, 4, false),
            (4, 0, true),
            (0, 4, true),
            (-4, 0, true),
            (0, -4, true),
            (0, 12, false),
            (4, 0, true),
            (0, 4, true),
            (-4, 0, true),
            (0, -4, true),
        ],
        '!' => &[
            (8, 24, false),
            (0, -16, true),
            (0, -4, false),
            (0, -4, true),
        ],
        '/' => &[(0, 0, false), (16, 24, true)],
        '(' => &[(12, 24, false), (-6, -6, true), (0, -12, true), (6, -6, true)],
        ')' => &[(4, 24, false), (6, -6, true), (0, -12, true), (-6, -6, true)],
        '[' => &[(12, 24, false), (-6, 0, true), (0, -24, true), (6, 0, true)],
        ']' => &[(4, 24, false), (6, 0, true), (0, -24, true), (-6, 0, true)],
        '>' => &[(2, 22, false), (12, -10, true), (-12, -10, true)],
        '<' => &[(14, 22, false), (-12, -10, true), (12, -10, true)],
        '%' => &[
            (0, 0, false),
            (16, 24, true),
            (-16, 0, false),
            (4, 0, true),
            (0, -4, true),
            (-4, 0, true),
            (0, 4, true),
            (12, -20, false),
            (4, 0, true),
            (0, -4, true),
            (-4, 0, true),
            (0, 4, true),
        ],
        ',' => &[(8, 4, false), (2, 0, true), (-4, -8, true)],
        '?' => &[
            (0, 18, false),
            (4, 6, true),
            (8, 0, true),
            (4, -6, true),
            (-8, -6, true),
            (0, -4, true),
            (0, -4, false),
            (0, -4, true),
        ],
        '©' | '#' => &[
            (0, 4, false),
            (0, 16, true),
            (4, 4, true),
            (8, 0, true),
            (4, -4, true),
            (0, -16, true),
            (-4, -4, true),
            (-8, 0, true),
            (-4, 4, true),
            (12, 4, false),
            (-8, 0, true),
            (0, 8, true),
            (8, 0, true),
        ],
        _ => &[],
    }
}
