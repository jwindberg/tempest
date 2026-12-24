//! All 16 original 1981 Tempest arcade wells, color schemes, Mathbox 3D projection,
//! and authentic vector sprite models extracted from `ALDIS2.MAC` and `ALVROM.MAC`.

use crate::video::{Color, Framebuffer};

/// Well rim depth (`ILINLIY = 0x10`) and well bottom depth (`ILINDDY = 0xF0`).
pub const RIM_Y: f32 = 16.0;
pub const BOTTOM_Y: f32 = 240.0;

/// Atari Mathbox perspective scale factor (maps world coordinates to `-500..+500` VG space).
const PROJ_FACTOR: f32 = 128.0;

/// Definition of one of the 16 authentic Tempest wells (`ALDIS2.MAC:1231-1383`).
#[derive(Clone, Copy, Debug)]
pub struct WellDef {
    #[allow(dead_code)]
    pub id: usize,
    #[allow(dead_code)]
    pub name: &'static str,
    pub xs: [u8; 16],
    pub zs: [u8; 16],
    pub eye_y_pos: u8, // HOLEYL (negated for actual eye Y)
    pub eye_z: u8,     // HOLEZL
    pub z_adj: i16,    // signed 16-bit screen Z offset (HOLZDH:HOLZAD)
    pub open: bool,    // HOLRAP == -1 (true = 15 open lanes, false = 16 closed lanes)
}

/// Wave color scheme (`ALDIS2.MAC:2394-2446`, cycles every 16 waves).
#[derive(Clone, Copy, Debug)]
pub struct WavePalette {
    pub web: Color,
    pub claw: Color,
    pub flipper: Color,
    pub tanker: Color,
    pub pulsar: Color,
    pub spiker: Color,
    pub text: Color,
    #[allow(dead_code)]
    pub invisible_web: bool,
}

/// 6 authentic Atari Tempest color schemes (waves 1-16, 17-32, 33-48, 49-64, 65-80, 81-99).
pub fn palette_for_wave(wave: usize) -> WavePalette {
    let tier = (wave.saturating_sub(1) / 16) % 6;
    match tier {
        // Waves 1-16: Iconic Blue web
        0 => WavePalette {
            web: Color::Blue,
            claw: Color::Yellow,
            flipper: Color::Red,
            tanker: Color::Purple,
            pulsar: Color::Turquoise,
            spiker: Color::Green,
            text: Color::Blue,
            invisible_web: false,
        },
        // Waves 17-32: Red web
        1 => WavePalette {
            web: Color::Red,
            claw: Color::Green,
            flipper: Color::Purple,
            tanker: Color::Blue,
            pulsar: Color::Yellow,
            spiker: Color::Turquoise,
            text: Color::Red,
            invisible_web: false,
        },
        // Waves 33-48: Yellow web
        2 => WavePalette {
            web: Color::Yellow,
            claw: Color::Blue,
            flipper: Color::Green,
            tanker: Color::Turquoise,
            pulsar: Color::Purple,
            spiker: Color::Red,
            text: Color::Yellow,
            invisible_web: false,
        },
        // Waves 49-64: Turquoise/Cyan web
        3 => WavePalette {
            web: Color::Turquoise,
            claw: Color::Blue,
            flipper: Color::Green,
            tanker: Color::Purple,
            pulsar: Color::Yellow,
            spiker: Color::Red,
            text: Color::Turquoise,
            invisible_web: false,
        },
        // Waves 65-80: Black (Invisible!) web — legendary Tempest challenge
        4 => WavePalette {
            web: Color::Black,
            claw: Color::Yellow,
            flipper: Color::Red,
            tanker: Color::Purple,
            pulsar: Color::Turquoise,
            spiker: Color::Green,
            text: Color::Blue,
            invisible_web: true,
        },
        // Waves 81-99+: Green web
        _ => WavePalette {
            web: Color::Green,
            claw: Color::Red,
            flipper: Color::Yellow,
            tanker: Color::Purple,
            pulsar: Color::Turquoise,
            spiker: Color::Blue,
            text: Color::Green,
            invisible_web: false,
        },
    }
}

/// Official `WELSEQ` ordering (`ALDIS2.MAC:1375`) for waves 1..=16.
pub const WELL_SEQ: [usize; 16] = [
    0, 1, 2, 3, 4, 5, 6, 7, 13, 9, 8, 12, 14, 15, 10, 11,
];

/// All 16 original Tempest arcade wells verbatim from `ALDIS2.MAC`.
pub const WELLS: [WellDef; 16] = [
    // 0: Circle
    WellDef {
        id: 0,
        name: "CIRCLE",
        xs: [
            0xF0, 0xE7, 0xCF, 0xAA, 0x80, 0x56, 0x31, 0x19, 0x10, 0x19, 0x31, 0x56, 0x80, 0xAA,
            0xCF, 0xE7,
        ],
        zs: [
            0x80, 0xAA, 0xCF, 0xE7, 0xF0, 0xE7, 0xCF, 0xAA, 0x80, 0x56, 0x31, 0x19, 0x10, 0x19,
            0x31, 0x56,
        ],
        eye_y_pos: 0x18,
        eye_z: 0x50,
        z_adj: -192, // 0xFF40
        open: false,
    },
    // 1: Square
    WellDef {
        id: 1,
        name: "SQUARE",
        xs: [
            0xF0, 0xF0, 0xF0, 0xB8, 0x80, 0x48, 0x10, 0x10, 0x10, 0x10, 0x10, 0x48, 0x80, 0xB8,
            0xF0, 0xF0,
        ],
        zs: [
            0x80, 0xB8, 0xF0, 0xF0, 0xF0, 0xF0, 0xF0, 0xB8, 0x80, 0x48, 0x10, 0x10, 0x10, 0x10,
            0x10, 0x48,
        ],
        eye_y_pos: 0x1C,
        eye_z: 0x50,
        z_adj: -224, // 0xFF20
        open: false,
    },
    // 2: Cross / Plus
    WellDef {
        id: 2,
        name: "PLUS",
        xs: [
            0xF0, 0xF0, 0xB8, 0xB8, 0x80, 0x48, 0x48, 0x10, 0x10, 0x10, 0x48, 0x48, 0x80, 0xB8,
            0xB8, 0xF0,
        ],
        zs: [
            0x80, 0xB8, 0xB8, 0xF0, 0xF0, 0xF0, 0xB8, 0xB8, 0x80, 0x48, 0x48, 0x10, 0x10, 0x10,
            0x48, 0x48,
        ],
        eye_y_pos: 0x18,
        eye_z: 0x50,
        z_adj: -192, // 0xFF40
        open: false,
    },
    // 3: Peanut / Bowtie
    WellDef {
        id: 3,
        name: "BOWTIE",
        xs: [
            0xEC, 0xD5, 0xB1, 0x90, 0x70, 0x4F, 0x2B, 0x14, 0x14, 0x2B, 0x4F, 0x70, 0x90, 0xB1,
            0xD5, 0xEC,
        ],
        zs: [
            0x94, 0xB0, 0xB8, 0xA7, 0xA7, 0xB8, 0xB0, 0x94, 0x6C, 0x50, 0x48, 0x59, 0x59, 0x48,
            0x50, 0x6C,
        ],
        eye_y_pos: 0x0F,
        eye_z: 0x68,
        z_adj: -128, // 0xFF80
        open: false,
    },
    // 4: 4-Key / Crosshair
    WellDef {
        id: 4,
        name: "CROSS",
        xs: [
            0xF0, 0xC0, 0xA0, 0x94, 0x6C, 0x60, 0x40, 0x10, 0x10, 0x40, 0x60, 0x6C, 0x94, 0xA0,
            0xC0, 0xF0,
        ],
        zs: [
            0x96, 0xA3, 0xC5, 0xF0, 0xF0, 0xC5, 0xA3, 0x96, 0x6A, 0x5D, 0x3B, 0x10, 0x10, 0x3B,
            0x5D, 0x6A,
        ],
        eye_y_pos: 0x18,
        eye_z: 0x50,
        z_adj: -192, // 0xFF40
        open: false,
    },
    // 5: Triangle
    WellDef {
        id: 5,
        name: "TRIANGLE",
        xs: [
            0xD9, 0xC2, 0xAC, 0x97, 0x80, 0x69, 0x52, 0x3C, 0x27, 0x10, 0x35, 0x5A, 0x80, 0xA6,
            0xCA, 0xF0,
        ],
        zs: [
            0x3D, 0x6A, 0x97, 0xC4, 0xF0, 0xC4, 0x97, 0x6A, 0x3D, 0x10, 0x10, 0x10, 0x10, 0x10,
            0x10, 0x10,
        ],
        eye_y_pos: 0x18,
        eye_z: 0x50,
        z_adj: -192, // 0xFF40
        open: false,
    },
    // 6: Clover
    WellDef {
        id: 6,
        name: "CLOVER",
        xs: [
            0xEA, 0xE0, 0x9C, 0x80, 0x64, 0x20, 0x16, 0x50, 0x16, 0x20, 0x64, 0x80, 0x9C, 0xE0,
            0xEA, 0xB0,
        ],
        zs: [
            0xA0, 0xE0, 0xEA, 0xB0, 0xEA, 0xE0, 0xA0, 0x80, 0x60, 0x20, 0x16, 0x50, 0x16, 0x20,
            0x60, 0x80,
        ],
        eye_y_pos: 0x18,
        eye_z: 0x68,
        z_adj: -144, // 0xFF70
        open: false,
    },
    // 7: V (Open)
    WellDef {
        id: 7,
        name: "VEE",
        xs: [
            0x10, 0x1E, 0x2C, 0x3A, 0x48, 0x56, 0x64, 0x70, 0x90, 0x9E, 0xAC, 0xBA, 0xC8, 0xD6,
            0xE4, 0xF0,
        ],
        zs: [
            0xF0, 0xD0, 0xB0, 0x90, 0x70, 0x50, 0x30, 0x10, 0x10, 0x30, 0x50, 0x70, 0x90, 0xB0,
            0xD0, 0xF0,
        ],
        eye_y_pos: 0x18,
        eye_z: 0xB0,
        z_adj: 96, // 0x0060
        open: true,
    },
    // 8: Flat Plane (Open)
    WellDef {
        id: 8,
        name: "FLAT",
        xs: [
            0x10, 0x1E, 0x2D, 0x3C, 0x4B, 0x5A, 0x69, 0x78, 0x87, 0x96, 0xA5, 0xB4, 0xC3, 0xD2,
            0xE1, 0xF0,
        ],
        zs: [0x40; 16],
        eye_y_pos: 0x0A,
        eye_z: 0xA0,
        z_adj: 256, // 0x0100
        open: true,
    },
    // 9: U (Open)
    WellDef {
        id: 9,
        name: "U-TUBE",
        xs: [
            0x10, 0x10, 0x10, 0x10, 0x16, 0x29, 0x46, 0x69, 0x97, 0xBA, 0xD7, 0xEA, 0xF0, 0xF0,
            0xF0, 0xF0,
        ],
        zs: [
            0xF0, 0xCB, 0xA6, 0x80, 0x5C, 0x39, 0x20, 0x12, 0x12, 0x20, 0x39, 0x5C, 0x80, 0xA6,
            0xCB, 0xF0,
        ],
        eye_y_pos: 0x18,
        eye_z: 0x50,
        z_adj: -224, // 0xFF20
        open: true,
    },
    // 10: Jagged / Topo (Open)
    WellDef {
        id: 10,
        name: "STEPS",
        xs: [
            0x10, 0x24, 0x30, 0x36, 0x3E, 0x49, 0x5A, 0x75, 0x94, 0xA4, 0xAC, 0xBA, 0xDA, 0xE2,
            0xEA, 0xF0,
        ],
        zs: [
            0xC0, 0xA6, 0x8A, 0x6A, 0x4A, 0x2F, 0x14, 0x24, 0x20, 0x39, 0x59, 0x75, 0x72, 0x90,
            0xB0, 0xD0,
        ],
        eye_y_pos: 0x10,
        eye_z: 0x90,
        z_adj: 64, // 0x0040
        open: true,
    },
    // 11: Lying 8 / Infinity (Closed)
    WellDef {
        id: 11,
        name: "INFINITY",
        xs: [
            0x80, 0x70, 0x48, 0x20, 0x10, 0x20, 0x48, 0x70, 0x80, 0x90, 0xB8, 0xE0, 0xF0, 0xE0,
            0xB8, 0x90,
        ],
        zs: [
            0x80, 0x57, 0x48, 0x57, 0x80, 0xA9, 0xBA, 0xA9, 0x80, 0x57, 0x48, 0x57, 0x80, 0xA9,
            0xBA, 0xA9,
        ],
        eye_y_pos: 0x0F,
        eye_z: 0x80,
        z_adj: 0, // 0x0000
        open: false,
    },
    // 12: Heart (Closed)
    WellDef {
        id: 12,
        name: "HEART",
        xs: [
            0xDA, 0xA4, 0x87, 0x80, 0x79, 0x5C, 0x26, 0x10, 0x10, 0x20, 0x48, 0x80, 0xB8, 0xE0,
            0xF0, 0xF0,
        ],
        zs: [
            0xE4, 0xE8, 0xB7, 0x80, 0xB7, 0xE8, 0xE4, 0xB2, 0x7A, 0x47, 0x20, 0x10, 0x20, 0x47,
            0x7A, 0xB2,
        ],
        eye_y_pos: 0x18,
        eye_z: 0x20,
        z_adj: -352, // 0xFEA0
        open: false,
    },
    // 13: Staircase (Open)
    WellDef {
        id: 13,
        name: "STAIRS",
        xs: [
            0x10, 0x10, 0x30, 0x30, 0x50, 0x50, 0x70, 0x70, 0x90, 0x90, 0xB0, 0xB0, 0xD0, 0xD0,
            0xF0, 0xF0,
        ],
        zs: [
            0x90, 0x70, 0x70, 0x50, 0x50, 0x30, 0x30, 0x10, 0x10, 0x30, 0x30, 0x50, 0x50, 0x70,
            0x70, 0x90,
        ],
        eye_y_pos: 0x0C,
        eye_z: 0xB0,
        z_adj: 320, // 0x0140
        open: true,
    },
    // 14: Star (Closed)
    WellDef {
        id: 14,
        name: "STAR",
        xs: [
            0xB0, 0x80, 0x50, 0x47, 0x18, 0x30, 0x18, 0x47, 0x50, 0x80, 0xB0, 0xB9, 0xE8, 0xD4,
            0xE8, 0xB9,
        ],
        zs: [
            0xE6, 0xD0, 0xE6, 0xB9, 0xAE, 0x80, 0x52, 0x47, 0x14, 0x30, 0x14, 0x47, 0x52, 0x80,
            0xAE, 0xB9,
        ],
        eye_y_pos: 0x14,
        eye_z: 0x60,
        z_adj: -192, // 0xFF40
        open: false,
    },
    // 15: Wave / W (Open)
    WellDef {
        id: 15,
        name: "WAVE",
        xs: [
            0x10, 0x1E, 0x21, 0x28, 0x3C, 0x55, 0x66, 0x73, 0x8D, 0x9A, 0xAB, 0xC4, 0xD8, 0xDF,
            0xE2, 0xF0,
        ],
        zs: [
            0x7E, 0x6A, 0x51, 0x3A, 0x2C, 0x2C, 0x38, 0x4E, 0x4E, 0x38, 0x2C, 0x2C, 0x3A, 0x51,
            0x6A, 0x7E,
        ],
        eye_y_pos: 0x0A,
        eye_z: 0xA0,
        z_adj: 256, // 0x0100
        open: true,
    },
];

/// Runtime well instance with projection helpers.
#[derive(Clone, Debug)]
pub struct Well {
    pub def: WellDef,
    pub num_lanes: usize,
    pub eye_y: f32,
    pub eye_z: f32,
    pub z_adj: f32,
}

impl Well {
    #[allow(dead_code)]
    pub fn for_wave(wave: usize) -> Self {
        Self::for_wave_pack(wave, false)
    }

    /// Build the well for `wave`, selecting either the pure 1981 16-well arcade set
    /// (`expanded == false`) or the optional 32-well `tempest_fun` pack (`expanded == true`).
    pub fn for_wave_pack(wave: usize, expanded: bool) -> Self {
        if expanded {
            let idx = (wave.saturating_sub(1)) % crate::expanded_webs::EXPANDED_WELLS.len();
            Self::from_def(crate::expanded_webs::EXPANDED_WELLS[idx])
        } else {
            let idx = (wave.saturating_sub(1)) % WELL_SEQ.len();
            let id = WELL_SEQ[idx];
            Self::from_id(id)
        }
    }

    pub fn from_id(id: usize) -> Self {
        Self::from_def(WELLS[id % WELLS.len()])
    }

    pub fn from_def(def: WellDef) -> Self {
        Self {
            def,
            num_lanes: if def.open { 15 } else { 16 },
            eye_y: -(def.eye_y_pos as f32),
            eye_z: def.eye_z as f32,
            z_adj: def.z_adj as f32,
        }
    }

    /// Return `+1.0` or `-1.0` so positive input (spinning clockwise / pressing Right)
    /// ALWAYS moves clockwise around closed wells and left-to-right across open wells.
    pub fn cw_sign(&self) -> f32 {
        if self.def.open {
            if self.def.xs[15] >= self.def.xs[0] {
                1.0
            } else {
                -1.0
            }
        } else {
            // Shoelace signed area in Atari (+X right, +Z up) coordinates:
            // positive area = CCW rail winding -> clockwise is -1.0; negative = CW -> +1.0.
            let mut area2 = 0.0f32;
            for i in 0..16 {
                let j = (i + 1) % 16;
                let x0 = self.def.xs[i] as f32;
                let z0 = self.def.zs[i] as f32;
                let x1 = self.def.xs[j] as f32;
                let z1 = self.def.zs[j] as f32;
                area2 += x0 * z1 - x1 * z0;
            }
            if area2 >= 0.0 { -1.0 } else { 1.0 }
        }
    }

    /// Return the default resting eye Y (negative).
    pub fn rest_eye_y(&self) -> f32 {
        -(self.def.eye_y_pos as f32)
    }

    /// Return the two rail indices `(r0, r1)` bordering `lane`.
    #[inline]
    pub fn lane_rails(&self, lane: usize) -> (usize, usize) {
        let r0 = lane % 16;
        let r1 = (lane + 1) % 16;
        (r0, r1)
    }

    /// World `(x, z)` of rail vertex `r` (`0..16`).
    #[inline]
    pub fn rail_world(&self, r: usize) -> (f32, f32) {
        let idx = r & 15;
        (self.def.xs[idx] as f32, self.def.zs[idx] as f32)
    }

    /// Midpoint world `(x, z)` of `lane`.
    #[inline]
    pub fn lane_mid_world(&self, lane: usize) -> (f32, f32) {
        let (r0, r1) = self.lane_rails(lane);
        let (x0, z0) = self.rail_world(r0);
        let (x1, z1) = self.rail_world(r1);
        ((x0 + x1) * 0.5, (z0 + z1) * 0.5)
    }

    /// Project a 3D world point `(wx, wy, wz)` into Atari VG coordinates `(vx, vz)`.
    /// Returns `None` if behind the eye plane.
    #[inline]
    pub fn project(&self, wx: f32, wy: f32, wz: f32) -> Option<(f32, f32)> {
        let dy = wy - self.eye_y;
        if dy <= 2.5 {
            return None;
        }
        let scale = PROJ_FACTOR / dy;
        let vx = (wx - 128.0) * scale;
        let vz = (wz - self.eye_z) * scale + self.z_adj;
        Some((vx, vz))
    }

    /// Project a rail vertex `r` at depth `wy`.
    #[inline]
    pub fn project_rail(&self, r: usize, wy: f32) -> Option<(f32, f32)> {
        let (wx, wz) = self.rail_world(r);
        self.project(wx, wy, wz)
    }

    /// Project the center of `lane` at depth `wy`, plus the perspective scale factor.
    #[inline]
    pub fn project_lane_center(&self, lane: usize, wy: f32) -> Option<(f32, f32, f32)> {
        let dy = wy - self.eye_y;
        if dy <= 2.5 {
            return None;
        }
        let scale = PROJ_FACTOR / dy;
        let (wx, wz) = self.lane_mid_world(lane);
        let vx = (wx - 128.0) * scale;
        let vz = (wz - self.eye_z) * scale + self.z_adj;
        Some((vx, vz, scale))
    }

    /// Project a miniature 2D/3D preview of this well centered at `(cx, cz)` for the
    /// Skill-Step Wave Selection screen (`RQRDSP` / `DSPHOL`).
    pub fn draw_mini_preview(&self, fb: &mut Framebuffer, cx: f32, cz: f32, radius: f32, color: Color) {
        let mut rim_pts = [(0.0f32, 0.0f32); 16];
        let mut bot_pts = [(0.0f32, 0.0f32); 16];
        for r in 0..16 {
            let (wx, wz) = self.rail_world(r);
            let nx = (wx - 128.0) / 112.0;
            let nz = (wz - 128.0) / 112.0;
            rim_pts[r] = (cx + nx * radius, cz + nz * radius);
            bot_pts[r] = (cx + nx * radius * 0.35, cz + nz * radius * 0.35 - radius * 0.12);
        }
        let segs = self.num_lanes;
        for i in 0..segs {
            let (r0, r1) = self.lane_rails(i);
            fb.draw_vg_line(
                rim_pts[r0].0,
                rim_pts[r0].1,
                rim_pts[r1].0,
                rim_pts[r1].1,
                color,
                0.95,
            );
            fb.draw_vg_line(
                bot_pts[r0].0,
                bot_pts[r0].1,
                bot_pts[r1].0,
                bot_pts[r1].1,
                color,
                0.5,
            );
        }
        for r in 0..16 {
            fb.draw_vg_line(
                rim_pts[r].0,
                rim_pts[r].1,
                bot_pts[r].0,
                bot_pts[r].1,
                color,
                0.6,
            );
        }
    }

    /// Compute lane basis in Atari VG screen space at `(lane, wy)`:
    /// returns `(p0, u_vec, perp_inward)` where `p0` is rail 0, `p0 + 8*u_vec = rail 1`,
    /// and `perp_inward` has the same length as `u_vec` pointing inward into the well.
    pub fn lane_basis(&self, lane: usize, wy: f32) -> Option<((f32, f32), (f32, f32), (f32, f32))> {
        let (r0, r1) = self.lane_rails(lane);
        let p0 = self.project_rail(r0, wy)?;
        let p1 = self.project_rail(r1, wy)?;
        let ux = (p1.0 - p0.0) / 8.0;
        let uz = (p1.1 - p0.1) / 8.0;
        // Inward normal in VG space (+Z is up): (-uz, ux)
        let px = -uz;
        let pz = ux;
        Some((p0, (ux, uz), (px, pz)))
    }
}

/// Draw a relative `VEC(ux, uz, on)` model anchored between two rails of a lane
/// (matching `ALDIS2.MAC:ONELIN`).
pub fn draw_lane_model(
    fb: &mut Framebuffer,
    p0: (f32, f32),
    u: (f32, f32),
    perp: (f32, f32),
    vecs: &[(i8, i8, bool)],
    color: Color,
    intensity: f32,
    bold: bool,
) {
    let mut x = p0.0;
    let mut z = p0.1;
    for &(du, dp, on) in vecs {
        let nx = x + du as f32 * u.0 + dp as f32 * perp.0;
        let nz = z + du as f32 * u.1 + dp as f32 * perp.1;
        if on {
            if bold {
                fb.draw_vg_line_bold(x, z, nx, nz, color, intensity);
            } else {
                fb.draw_vg_line(x, z, nx, nz, color, intensity);
            }
        }
        x = nx;
        z = nz;
    }
}

/// Draw a lane-aligned model rotated by `angle_rad` around one pivot rail (for tumbling Flippers
/// and Pulsars flipping between lanes!).
pub fn draw_rotated_lane_model(
    fb: &mut Framebuffer,
    pivot: (f32, f32),
    u: (f32, f32),
    perp: (f32, f32),
    angle_rad: f32,
    vecs: &[(i8, i8, bool)],
    color: Color,
    intensity: f32,
) {
    let (sa, ca) = angle_rad.sin_cos();
    let ru = (u.0 * ca - u.1 * sa, u.0 * sa + u.1 * ca);
    let rp = (perp.0 * ca - perp.1 * sa, perp.0 * sa + perp.1 * ca);
    draw_lane_model(fb, pivot, ru, rp, vecs, color, intensity, false);
}

// ============================================================================
// Exact Vector Models from `ALDIS2.MAC:1898-2026` & `ALVROM.MAC`
// ============================================================================

/// Flipper (`INVA1S` in `ALDIS2.MAC:1898-1907`)
pub const MODEL_FLIPPER: &[(i8, i8, bool)] = &[
    (4, 1, true),
    (4, -1, true),
    (-2, 1, true),
    (1, 1, true),
    (-3, -1, true),
    (-3, 1, true),
    (1, -1, true),
    (-2, -1, true),
];

/// 8-pose walking Player Claw (`NCRS1S..NCRS8S` in `ALDIS2.MAC:1908-1988`)
pub const MODEL_CLAW: [&[(i8, i8, bool)]; 8] = [
    &[
        (0, -2, true),
        (2, -1, true),
        (3, 4, true),
        (-3, -3, true),
        (-1, 0, true),
        (0, 2, true),
        (2, 1, true),
        (-3, -1, true),
    ],
    &[
        (1, -2, true),
        (7, 2, true),
        (-3, 1, true),
        (2, -1, true),
        (-6, -1, true),
        (0, 1, true),
        (2, 1, true),
        (-3, -1, true),
    ],
    &[
        (2, -2, true),
        (6, 2, true),
        (-3, 1, true),
        (2, -1, true),
        (-5, -1, true),
        (-1, 1, true),
        (2, 1, true),
        (-3, -1, true),
    ],
    &[
        (3, -2, true),
        (5, 2, true),
        (-3, 1, true),
        (2, -1, true),
        (-4, -1, true),
        (-2, 1, true),
        (2, 1, true),
        (-3, -1, true),
    ],
    &[
        (5, -2, true),
        (3, 2, true),
        (-3, 1, true),
        (2, -1, true),
        (-2, -1, true),
        (-4, 1, true),
        (2, 1, true),
        (-3, -1, true),
    ],
    &[
        (6, -2, true),
        (2, 2, true),
        (-3, 1, true),
        (2, -1, true),
        (-1, -1, true),
        (-5, 1, true),
        (2, 1, true),
        (-3, -1, true),
    ],
    &[
        (7, -2, true),
        (1, 2, true),
        (-3, 1, true),
        (2, -1, true),
        (0, -1, true),
        (-6, 1, true),
        (2, 1, true),
        (-3, -1, true),
    ],
    &[
        (3, 1, false),
        (3, -4, true),
        (2, 1, true),
        (0, 2, true),
        (-3, 1, true),
        (2, -1, true),
        (0, -2, true),
        (-1, 0, true),
        (-3, 3, true),
    ],
];

/// 5-frame Pulsar expanding electric wave (`PULS0S..PULS4S` in `ALDIS2.MAC:1992-2026`)
pub const MODEL_PULSAR: [&[(i8, i8, bool)]; 5] = [
    &[(1, 0, false), (6, 0, true)],
    &[(1, 0, false), (2, -1, true), (2, 2, true), (2, -1, true)],
    &[
        (1, 0, false),
        (1, -1, true),
        (1, 2, true),
        (1, -2, true),
        (1, 2, true),
        (1, -2, true),
        (1, 1, true),
    ],
    &[
        (1, 0, false),
        (1, -2, true),
        (1, 4, true),
        (1, -4, true),
        (1, 4, true),
        (1, -4, true),
        (1, 2, true),
    ],
    &[
        (2, -3, true),
        (1, 6, true),
        (1, -6, true),
        (1, 6, true),
        (1, -6, true),
        (2, 3, true),
    ],
];

/// Draw a life icon (mini claw) for the HUD (`ALVROM.MAC:LIFE1`).
pub fn draw_life_icon(fb: &mut Framebuffer, cx: f32, cz: f32, scale: f32, color: Color) {
    const PTS: [(f32, f32); 9] = [
        (0.0, 0.0),
        (4.0, -2.0),
        (1.0, -3.0),
        (3.0, -2.0),
        (0.0, -1.0),
        (-3.0, -2.0),
        (-1.0, -3.0),
        (-4.0, -2.0),
        (0.0, 0.0),
    ];
    for w in PTS.windows(2) {
        fb.draw_vg_line(
            cx + w[0].0 * scale,
            cz + w[0].1 * scale,
            cx + w[1].0 * scale,
            cz + w[1].1 * scale,
            color,
            1.0,
        );
    }
}

/// Draw a Tanker (`ALVROM.MAC:GENTNK` + `TANKR`/`TANKF`/`TANKP` inner cargo icon).
/// `cargo`: 0 = Flippers (purple diamond), 1 = Fuseballs (4-color cross), 2 = Pulsars (turquoise zigzag).
pub fn draw_tanker(
    fb: &mut Framebuffer,
    cx: f32,
    cz: f32,
    scale: f32,
    body_color: Color,
    cargo: u8,
    intensity: f32,
) {
    // Outer diamond + inner cross-diamond shell from GENTNK (`ALVROM.MAC:650-669`)
    const SHELL: [(f32, f32); 18] = [
        (32.0, 0.0),
        (0.0, 32.0),
        (0.0, 12.0),
        (32.0, 0.0),
        (12.0, 0.0),
        (0.0, 12.0),
        (-12.0, 0.0),
        (0.0, 32.0),
        (-32.0, 0.0),
        (-12.0, 0.0),
        (0.0, -12.0),
        (-32.0, 0.0),
        (0.0, -32.0),
        (0.0, -12.0),
        (12.0, 0.0),
        (0.0, -32.0),
        (32.0, 0.0),
        (12.0, 0.0),
    ];
    let s = scale * 0.55;
    for w in SHELL.windows(2) {
        fb.draw_vg_line(
            cx + w[0].0 * s,
            cz + w[0].1 * s,
            cx + w[1].0 * s,
            cz + w[1].1 * s,
            body_color,
            intensity,
        );
    }

    match cargo {
        1 => {
            // Fuseball tanker (`TANKF`): 4-color glowing cross inside
            fb.draw_vg_line(cx, cz, cx - 12.0 * s, cz, Color::Blue, intensity);
            fb.draw_vg_line(cx, cz + 12.0 * s, cx, cz, Color::Red, intensity);
            fb.draw_vg_line(cx, cz, cx, cz - 12.0 * s, Color::Green, intensity);
            fb.draw_vg_line(cx, cz, cx + 12.0 * s, cz, Color::Yellow, intensity);
        }
        2 => {
            // Pulsar tanker (`TANKP`): turquoise zigzag inside
            const ZIG: [(f32, f32); 5] = [
                (-10.0, -4.0),
                (-6.0, 12.0),
                (0.0, -12.0),
                (6.0, 12.0),
                (10.0, -4.0),
            ];
            for w in ZIG.windows(2) {
                fb.draw_vg_line(
                    cx + w[0].0 * s,
                    cz + w[0].1 * s,
                    cx + w[1].0 * s,
                    cz + w[1].1 * s,
                    Color::Turquoise,
                    intensity,
                );
            }
        }
        _ => {
            // Flipper tanker: inner bright diamond
            fb.draw_vg_line(cx - 10.0 * s, cz, cx, cz + 10.0 * s, Color::Red, intensity * 0.9);
            fb.draw_vg_line(cx, cz + 10.0 * s, cx + 10.0 * s, cz, Color::Red, intensity * 0.9);
            fb.draw_vg_line(cx + 10.0 * s, cz, cx, cz - 10.0 * s, Color::Red, intensity * 0.9);
            fb.draw_vg_line(cx, cz - 10.0 * s, cx - 10.0 * s, cz, Color::Red, intensity * 0.9);
        }
    }
}

/// Draw a Spiker rotating spiral (`ALVROM.MAC:SPIRA1..SPIRA4`).
pub fn draw_spiker(
    fb: &mut Framebuffer,
    cx: f32,
    cz: f32,
    scale: f32,
    frame: usize,
    color: Color,
    intensity: f32,
) {
    // 22-point Archimedean spiral from SPIRA1 rotated by frame * 90 deg
    const SPIRAL: [(f32, f32); 22] = [
        (0.0, 0.0),
        (1.0, -1.0),
        (0.0, -2.0),
        (-2.0, -2.0),
        (-4.0, 0.0),
        (-4.0, 4.0),
        (0.0, 6.0),
        (5.0, 5.0),
        (8.0, 0.0),
        (7.0, -7.0),
        (0.0, -10.0),
        (-8.0, -8.0),
        (-12.0, 0.0),
        (-9.0, 9.0),
        (0.0, 14.0),
        (11.0, 11.0),
        (16.0, 0.0),
        (12.0, -12.0),
        (0.0, -18.0),
        (-14.0, -14.0),
        (-20.0, 0.0),
        (-15.0, 15.0),
    ];
    let s = scale * 0.85;
    let rot = frame & 3;
    let map = |(x, z): (f32, f32)| -> (f32, f32) {
        let (rx, rz) = match rot {
            0 => (x, z),
            1 => (-z, x),
            2 => (-x, -z),
            _ => (z, -x),
        };
        (cx + rx * s, cz + rz * s)
    };
    for w in SPIRAL.windows(2) {
        let p0 = map(w[0]);
        let p1 = map(w[1]);
        fb.draw_vg_line(p0.0, p0.1, p1.0, p1.1, color, intensity);
    }
}

/// Draw a multi-color crackling Fuseball (`ALVROM.MAC:FUSE0..FUSE3`).
pub fn draw_fuseball(
    fb: &mut Framebuffer,
    cx: f32,
    cz: f32,
    scale: f32,
    frame: usize,
    intensity: f32,
) {
    // 5 colorful electric tendrils radiating from the center, jittering over 4 frames
    const ARMS: [(&[(f32, f32)], Color); 5] = [
        (
            &[(0.0, 0.0), (-4.0, 6.0), (1.0, 12.0), (-5.0, 14.0), (1.0, 18.0), (-1.0, 24.0)],
            Color::Red,
        ),
        (
            &[(0.0, 0.0), (8.0, 8.0), (6.0, 12.0), (12.0, 16.0), (10.0, 20.0), (8.0, 23.0)],
            Color::Yellow,
        ),
        (
            &[(0.0, 0.0), (10.0, 2.0), (8.0, -6.0), (14.0, -6.0), (8.0, -12.0), (16.0, -19.0)],
            Color::Green,
        ),
        (
            &[(0.0, 0.0), (-3.0, -8.0), (-9.0, -6.0), (-7.0, -13.0), (-10.0, -20.0), (-4.0, -26.0)],
            Color::Purple,
        ),
        (
            &[(0.0, 0.0), (-8.0, -2.0), (-10.0, 3.0), (-14.0, -1.0), (-16.0, 4.0), (-28.0, -4.0)],
            Color::Turquoise,
        ),
    ];
    let angle = (frame & 3) as f32 * std::f32::consts::FRAC_PI_2 * 0.5;
    let (sa, ca) = angle.sin_cos();
    let s = scale * 0.9;
    for &(pts, col) in &ARMS {
        for w in pts.windows(2) {
            let x0 = (w[0].0 * ca - w[0].1 * sa) * s;
            let z0 = (w[0].0 * sa + w[0].1 * ca) * s;
            let x1 = (w[1].0 * ca - w[1].1 * sa) * s;
            let z1 = (w[1].0 * sa + w[1].1 * ca) * s;
            fb.draw_vg_line(cx + x0, cz + z0, cx + x1, cz + z1, col, intensity);
        }
    }
    fb.draw_vg_dot(cx, cz, Color::White, intensity * 1.3);
}

/// Draw a Player Charge bolt (`ALVROM.MAC:DIARA2` — bright white core + yellow outer ring).
pub fn draw_player_shot(fb: &mut Framebuffer, cx: f32, cz: f32, scale: f32, intensity: f32) {
    let r_inner = (5.0 * scale).clamp(2.5, 11.0);
    let r_outer = (10.0 * scale).clamp(4.5, 19.0);
    // Bright diamond core + outer yellow halo
    fb.draw_vg_line_bold(cx - r_outer, cz, cx, cz + r_outer, Color::Yellow, intensity);
    fb.draw_vg_line_bold(cx, cz + r_outer, cx + r_outer, cz, Color::Yellow, intensity);
    fb.draw_vg_line_bold(cx + r_outer, cz, cx, cz - r_outer, Color::Yellow, intensity);
    fb.draw_vg_line_bold(cx, cz - r_outer, cx - r_outer, cz, Color::Yellow, intensity);
    fb.draw_vg_line(cx - r_inner, cz, cx + r_inner, cz, Color::White, intensity * 1.2);
    fb.draw_vg_line(cx, cz - r_inner, cx, cz + r_inner, Color::White, intensity * 1.2);
}

/// Draw a spinning Enemy Shot pinwheel (`ALVROM.MAC:ESHOT1..ESHOT4`).
pub fn draw_enemy_shot(
    fb: &mut Framebuffer,
    cx: f32,
    cz: f32,
    scale: f32,
    frame: usize,
    intensity: f32,
) {
    let base_angle = (frame & 3) as f32 * (std::f32::consts::FRAC_PI_4 * 0.5);
    let r1 = (7.0 * scale).clamp(3.0, 14.0);
    let r2 = (14.0 * scale).clamp(6.0, 26.0);
    for k in 0..4 {
        let a = base_angle + k as f32 * std::f32::consts::FRAC_PI_2;
        let (sa, ca) = a.sin_cos();
        fb.draw_vg_line(
            cx + ca * r1,
            cz + sa * r1,
            cx + ca * r2,
            cz + sa * r2,
            Color::White,
            intensity,
        );
        let a2 = a + std::f32::consts::FRAC_PI_4;
        fb.draw_vg_dot(
            cx + a2.cos() * (r1 * 0.7),
            cz + a2.sin() * (r1 * 0.7),
            Color::Red,
            intensity * 1.1,
        );
    }
}

/// Draw a 16-spoke starburst explosion (`ALVROM.MAC:EXPL1..EXPL4`).
pub fn draw_explosion(
    fb: &mut Framebuffer,
    cx: f32,
    cz: f32,
    radius: f32,
    color: Color,
    intensity: f32,
) {
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::FRAC_PI_4 * 0.5;
        let (sa, ca) = a.sin_cos();
        let inner = radius * 0.25;
        fb.draw_vg_line(
            cx + ca * inner,
            cz + sa * inner,
            cx + ca * radius,
            cz + sa * radius,
            color,
            intensity,
        );
        fb.draw_vg_line(
            cx - ca * inner,
            cz - sa * inner,
            cx - ca * radius,
            cz - sa * radius,
            color,
            intensity,
        );
    }
}
