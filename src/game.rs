//! Complete 1981 Atari Tempest arcade gameplay state machine, AI, wave contour,
//! 2-player alternating support, Skill-Step wave selector, Hyperspace Tube Warp,
//! and Quadrascan vector scene rendering.

use crate::audio::{AudioEngine, SoundEffect};
use crate::highscores::HighScoreTable;
use crate::settings::{BindableInput, Difficulty, SpinnerAxis, SpinnerMode, UserSettings};
use crate::video::{Color, Framebuffer};
use crate::webs::{
    BOTTOM_Y, MODEL_CLAW, MODEL_FLIPPER, MODEL_PULSAR, RIM_Y, WavePalette, Well,
    draw_enemy_shot, draw_explosion, draw_fuseball, draw_lane_model, draw_life_icon,
    draw_player_shot, draw_rotated_lane_model, draw_spiker, draw_tanker, palette_for_wave,
};

/// Authentic starting level choices (`ALWELG.MAC:LEVEL`, 1-based wave numbers).
pub const SKILL_LEVELS: [usize; 28] = [
    1, 3, 5, 7, 9, 11, 13, 15, 17, 20, 22, 24, 26, 28, 31, 33, 36, 40, 44, 47, 49, 52, 56, 60, 63,
    65, 73, 81,
];

/// Authentic starting level completion bonuses (`ALWELG.MAC:BONPTM * 100`).
pub const SKILL_BONUSES: [u32; 28] = [
    0, 6_000, 16_000, 32_000, 54_000, 74_000, 94_000, 114_000, 134_000, 152_000, 170_000, 188_000,
    208_000, 226_000, 248_000, 266_000, 300_000, 340_000, 382_000, 415_000, 439_000, 472_000,
    531_000, 581_000, 624_000, 656_000, 766_000, 898_000,
];

const MAX_LIVES: u8 = 6;
const MAX_PLAYER_SHOTS: usize = 8;

/// All 13 authentic Dual-POKEY sound effects for the Self-Test Sound Diagnostic page.
const SELFTEST_SOUNDS: [(&str, SoundEffect); 13] = [
    ("CLAW MOVE (LO)", SoundEffect::ClawMove),
    ("PLAYER FIRE (LA)", SoundEffect::PlayerFire),
    ("ENEMY EXPLODE (EX)", SoundEffect::EnemyExplode),
    ("PLAYER DIE (DI)", SoundEffect::PlayerDie),
    ("BONUS LIFE (WP)", SoundEffect::BonusLife),
    ("WARP TUBE (T2)", SoundEffect::WarpTube),
    ("WARP SPACE (T3)", SoundEffect::WarpSpace),
    ("ENEMY SHOT (ES)", SoundEffect::EnemyFire),
    ("SPIKE HIT (EL)", SoundEffect::SpikeHit),
    ("COUNTDOWN BEEP (S3)", SoundEffect::CountdownBeep),
    ("PULSAR ON (PU)", SoundEffect::PulsarOn),
    ("PULSAR OFF (PO)", SoundEffect::PulsarOff),
    ("SUPERZAPPER", SoundEffect::Superzapper),
];

/// Per-frame input snapshot sampled at 60 Hz.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInput {
    pub left: bool,
    pub right: bool,
    pub fire: bool,
    pub fire_pressed: bool,
    pub superzapper_pressed: bool,
    pub start_1p_pressed: bool,
    pub start_2p_pressed: bool,
    pub up_pressed: bool,
    pub down_pressed: bool,
    pub left_pressed: bool,
    pub right_pressed: bool,
    pub options_pressed: bool,
    pub back_pressed: bool,
    pub toggle_rotary_pressed: bool,
    pub rotary_delta: f32,
    pub raw_dx: f32,
    pub raw_dy: f32,
    pub captured_input: Option<BindableInput>,
    pub pad_used: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameState {
    AttractLogoBox,
    AttractLogoZoom,
    AttractHighScores,
    AttractDemo,
    RateSelect,
    WaveZoomIn,
    Playing,
    PlayerDying,
    TubeWarp,
    PlayerSwitch,
    EnterInitials,
    OptionsMenu,
    SpinnerSetup,
    ControlRemap,
    SelfTest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EnemyKind {
    Flipper,
    Tanker { cargo: u8 }, // 0=Flippers, 1=Fuseballs, 2=Pulsars
    Spiker { turning_y: f32, retreating: bool },
    Fuseball { rail: usize, shift_dir: i8, shift_t: f32 },
    Pulsar,
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub lane: usize,
    pub y: f32, // depth: BOTTOM_Y (240) -> RIM_Y (16)
    pub speed: f32,
    pub flip_dir: i8, // -1 or +1 when tumbling across a rail, 0 when upright in lane
    pub flip_progress: f32, // 0.0..1.0 during flip animation
    pub flip_cooldown: u16,
    pub fire_timer: u16,
    pub can_flip_in_well: bool,
    pub capturing: bool, // Flipper dragging player claw down
}

#[derive(Clone, Copy, Debug)]
pub struct PlayerShot {
    pub lane: usize,
    pub y: f32,
    pub hits_remaining: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct EnemyShot {
    pub lane: usize,
    pub y: f32,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Explosion {
    pub lane: usize,
    pub y: f32,
    pub age: u16,
    pub max_age: u16,
    pub color: Color,
    pub score_popup: Option<u16>, // 250 / 500 / 750 for Fuseballs
}

#[derive(Clone, Copy, Debug)]
struct NymphPod {
    lane: usize,
    depth: f32,
    timer: u16,
}

#[derive(Clone, Copy, Debug)]
struct Star {
    x: f32, // -1.0..1.0
    z: f32, // -1.0..1.0
    depth: f32, // 0.1..1.0
    color: Color,
}

/// Per-wave difficulty parameters derived from `ALWELG.MAC:CONTOUR`.
#[derive(Clone, Copy, Debug)]
struct WaveConfig {
    total_enemies: usize,
    max_active: usize,
    invader_speed: f32,
    spiker_speed: f32,
    enemy_shot_speed: f32,
    max_enemy_shots: usize,
    fire_interval: u16,
    max_flippers: usize,
    max_tankers: usize,
    max_spikers: usize,
    max_fuseballs: usize,
    max_pulsars: usize,
    tanker_cargo_pool: [u8; 4], // 0=flipper, 1=fuseball, 2=pulsar
    pulsar_rate: u16,
    pulsar_fire: bool,
    initial_spike_y: f32, // 0.0 = no pre-built spikes, else starting spike tip depth
    flip_in_well: bool,
}

impl WaveConfig {
    fn for_wave(wave: usize, difficulty: Difficulty) -> Self {
        let w = wave.max(1);
        let mut total_enemies = match w {
            1 => 10,
            2 => 12,
            3 => 15,
            4 => 17,
            5 => 20,
            6 => 22,
            7 => 20,
            8 => 24,
            9 => 27,
            10 => 29,
            11 => 27,
            12 => 24,
            13 => 26,
            14 => 28,
            15 => 30,
            16 => 27,
            17..=26 => 20 + (w - 17),
            27..=39 => 27,
            40..=48 => 29 + (w - 40),
            49..=64 => 31 + (w - 49).min(12),
            65..=80 => 35 + (w - 65).min(12),
            _ => 44,
        };

        let mut invader_speed = match w {
            1..=8 => 0.72 + (w - 1) as f32 * 0.075,
            9..=16 => 1.32 + (w - 9) as f32 * 0.04,
            17..=32 => 1.45 + (w - 17) as f32 * 0.035,
            33..=48 => 1.95 + (w - 33) as f32 * 0.025,
            49..=64 => 2.25 + (w - 49) as f32 * 0.02,
            _ => 2.75,
        };

        let spiker_speed_unused_marker = ();
        let _ = spiker_speed_unused_marker;

        let mut max_enemy_shots: usize = match w {
            1..=3 => 2,
            4 => 3,
            5 => 4,
            6..=7 => 3,
            8..=9 => 4,
            10..=64 => 3,
            _ => 4,
        };

        let fire_interval = if w <= 20 {
            (110usize.saturating_sub((w - 1) * 4)).max(32) as u16
        } else if w <= 64 {
            34
        } else {
            22
        };

        let max_flippers = match w {
            1..=4 => 4,
            5..=16 => 5,
            17..=19 => 3,
            20..=25 => 4,
            _ => 5,
        };

        let max_tankers = match w {
            1..=2 | 4 => 0,
            3 | 5 => 1,
            6..=16 => 2,
            17..=32 => 1,
            33..=44 => 2,
            _ => 3,
        };

        let max_spikers = match w {
            1..=3 => 0,
            4 => 2,
            5 => 3,
            6..=10 => 4,
            11..=16 => 3,
            17..=19 => 0,
            20..=32 => 2,
            35..=39 | 43..=99 => 1,
            _ => 0,
        };

        let max_fuseballs = match w {
            11..=16 | 22..=25 | 27..=32 => 1,
            33..=39 => 4,
            40..=99 => 3,
            _ => 0,
        };

        let max_pulsars = match w {
            1..=16 => 0,
            17 => 5,
            18 => 3,
            19..=29 => 2,
            30 => 3,
            31 => 4,
            32 => 2,
            _ => 3,
        };

        let cargo2 = if w <= 32 {
            0
        } else if w <= 40 {
            1
        } else {
            2
        };
        let cargo3 = if w <= 48 { 0 } else { 1 };

        // Pre-existing spikes on higher levels (`TELIHI` from `ALWELG.MAC:695`)
        let initial_spike_y = if w >= 17 && (w % 16) >= 4 {
            (224.0 - ((w % 16) as f32 * 4.5)).max(152.0)
        } else {
            0.0
        };

        let mut pulsar_fire = w >= 60;

        // Faithful 1981 Atari DIP difficulty modifiers (`ALWELG.MAC:470-518`)
        match difficulty {
            Difficulty::Easy => {
                invader_speed *= 0.875;
                max_enemy_shots = max_enemy_shots.saturating_sub(1).max(1);
            }
            Difficulty::Medium => {}
            Difficulty::Hard => {
                invader_speed *= 1.125;
                max_enemy_shots = (max_enemy_shots + 1).min(4);
                total_enemies = total_enemies + (total_enemies / 8);
                pulsar_fire = true;
            }
        }

        let spiker_speed = invader_speed + if w >= 21 { 0.45 } else { 0.0 };
        let enemy_shot_speed = invader_speed + 1.15;

        Self {
            total_enemies,
            max_active: 7,
            invader_speed,
            spiker_speed,
            enemy_shot_speed,
            max_enemy_shots,
            fire_interval,
            max_flippers,
            max_tankers,
            max_spikers,
            max_fuseballs,
            max_pulsars,
            tanker_cargo_pool: [0, 0, cargo2, cargo3],
            pulsar_rate: if w <= 48 {
                2
            } else if w <= 64 {
                3
            } else {
                4
            },
            pulsar_fire,
            initial_spike_y,
            flip_in_well: w >= 2,
        }
    }
}

/// Persistent per-player state for 1P and 2P alternating play.
#[derive(Clone, Debug)]
pub struct PlayerData {
    pub score: u32,
    pub lives: u8,
    pub wave: usize,
    pub pending_start_bonus: u32,
    pub next_extra_life: u32,
    pub has_selected_wave: bool,
    pub spikes: [f32; 16], // 0.0 = no spike; else depth of spike tip (16..240, smaller = closer to rim!)
    pub remaining_to_spawn: usize,
    pub szap_uses: u8,
}

impl PlayerData {
    fn new(start_wave: usize, settings: &UserSettings) -> Self {
        Self {
            score: 0,
            lives: settings.starting_lives.clamp(2, 5),
            wave: start_wave,
            pending_start_bonus: 0,
            next_extra_life: settings.bonus_life_interval,
            has_selected_wave: false,
            spikes: [0.0; 16],
            remaining_to_spawn: 0,
            szap_uses: 2,
        }
    }
}

/// Fast deterministic PRNG (xorshift32) so gameplay & headless screenshots are repeatable.
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn range(&mut self, n: usize) -> usize {
        if n <= 1 {
            0
        } else {
            (self.next_u32() as usize) % n
        }
    }

    fn chance(&mut self, num: u32, den: u32) -> bool {
        (self.next_u32() % den.max(1)) < num
    }
}

pub struct Game {
    pub state: GameState,
    pub paused: bool,
    pub rotary_enabled: bool,
    pub settings: UserSettings,
    pub highscores: HighScoreTable,
    pub num_players: usize, // 1 or 2
    pub active_player: usize, // 0 or 1
    pub players: [PlayerData; 2],

    // Active well & wave state
    pub well: Well,
    pub palette: WavePalette,
    wave_cfg: WaveConfig,
    pub claw_lane_f: f32, // Continuous lane position (supports silky rotary/spinner movement)
    pub claw_lane: usize,
    pub claw_y: f32, // Normally RIM_Y (16.0); rises during capture or TubeWarp
    pub claw_alive: bool,
    pub claw_captured: bool,
    fire_cooldown: u8,
    szap_flash_timer: u16,
    bonus_flash_timer: u16,
    /// Global synchronized pulsar timer: 0..255 (< 140 building/off, >= 140 pulsing!).
    pulsar_phase: u16,
    pulsar_was_active: bool,

    // Entities
    nymphs: Vec<NymphPod>,
    pub enemies: Vec<Enemy>,
    pub player_shots: Vec<PlayerShot>,
    pub enemy_shots: Vec<EnemyShot>,
    explosions: Vec<Explosion>,
    stars: Vec<Star>,

    // Attract / Menu / Transition timers
    pub frame: u64,
    state_timer: u32,
    logo_near: f32,
    logo_far: f32,
    pub rate_cursor: usize,
    rate_scroll: usize,
    rate_max_idx: usize,
    rate_countdown_frames: u32,
    rate_rotary_accum: f32,

    // High score initial entry
    initials_player: usize,
    initials_buf: [char; 3],
    initials_pos: usize,
    initials_rotary_accum: f32,

    // Attract AI state
    attract_target_lane: usize,
    attract_timer: u16,

    // Options / Spinner Calibration / Control Remapping UI
    menu_return_state: GameState,
    menu_from_gameplay: bool,
    options_cursor: usize,
    options_confirm_reset_scores: bool,
    spinner_cursor: usize,
    spinner_test_lane_f: f32,
    spinner_last_dx: f32,
    spinner_last_dy: f32,
    spinner_total_dx: f32,
    spinner_total_dy: f32,
    spinner_calibrating: bool,
    spinner_cal_dx: f32,
    spinner_cal_dy: f32,
    spinner_status_msg: Option<(String, u16)>,
    remap_cursor: usize,
    pub remap_waiting: bool,
    selftest_page: usize, // 0=INTEST color bars, 1=HATCH, 2=CHEKER, 3=POKEY sound test
    selftest_sfx_idx: usize,
    menu_rotary_accum: f32,

    // Connected USB Arcade / FightBox R5 controller status
    pad_connected: bool,
    pad_name: String,
    pad_held_mask: u32,

    // Options
    default_start_wave: usize,
    rng: Rng,
}

impl Game {
    pub fn new(start_wave: usize, rotary_override: bool, mut settings: UserSettings) -> Self {
        let wave = start_wave.clamp(1, 99);
        let highscores = HighScoreTable::load();
        let mut rng = Rng::new(0x1981_0826);
        let stars = Self::make_stars(&mut rng);
        let well = Well::for_wave_pack(wave, settings.expanded_32_wells);
        let palette = palette_for_wave(wave);
        let wave_cfg = WaveConfig::for_wave(wave, settings.difficulty);
        if rotary_override && settings.spinner_mode == SpinnerMode::Off {
            settings.spinner_mode = SpinnerMode::Toggle;
        }
        let rotary_enabled = rotary_override || settings.spinner_mode == SpinnerMode::AlwaysOn;

        let mut g = Self {
            state: GameState::AttractLogoBox,
            paused: false,
            rotary_enabled,
            highscores,
            num_players: 1,
            active_player: 0,
            players: [PlayerData::new(wave, &settings), PlayerData::new(wave, &settings)],
            settings,
            well,
            palette,
            wave_cfg,
            claw_lane_f: 0.5,
            claw_lane: 0,
            claw_y: RIM_Y,
            claw_alive: true,
            claw_captured: false,
            fire_cooldown: 0,
            szap_flash_timer: 0,
            bonus_flash_timer: 0,
            pulsar_phase: 0,
            pulsar_was_active: false,
            nymphs: Vec::new(),
            enemies: Vec::new(),
            player_shots: Vec::new(),
            enemy_shots: Vec::new(),
            explosions: Vec::new(),
            stars,
            frame: 0,
            state_timer: 0,
            logo_near: 24.0,
            logo_far: 25.0,
            rate_cursor: 0,
            rate_scroll: 0,
            rate_max_idx: 4,
            rate_countdown_frames: 600,
            rate_rotary_accum: 0.0,
            initials_player: 0,
            initials_buf: ['A', 'A', 'A'],
            initials_pos: 0,
            initials_rotary_accum: 0.0,
            attract_target_lane: 0,
            attract_timer: 0,
            menu_return_state: GameState::AttractLogoZoom,
            menu_from_gameplay: false,
            options_cursor: 0,
            options_confirm_reset_scores: false,
            spinner_cursor: 0,
            spinner_test_lane_f: 12.5,
            spinner_last_dx: 0.0,
            spinner_last_dy: 0.0,
            spinner_total_dx: 0.0,
            spinner_total_dy: 0.0,
            spinner_calibrating: false,
            spinner_cal_dx: 0.0,
            spinner_cal_dy: 0.0,
            spinner_status_msg: None,
            remap_cursor: 0,
            remap_waiting: false,
            selftest_page: 0,
            selftest_sfx_idx: 0,
            menu_rotary_accum: 0.0,
            pad_connected: false,
            pad_name: String::new(),
            pad_held_mask: 0,
            default_start_wave: wave,
            rng,
        };
        g.enter_attract_logo();
        g
    }

    fn make_stars(rng: &mut Rng) -> Vec<Star> {
        let mut out = Vec::with_capacity(64);
        for i in 0..64 {
            let angle = (i as f32 / 64.0) * std::f32::consts::TAU + (rng.range(100) as f32 * 0.01);
            let r = 0.12 + (rng.range(88) as f32) / 100.0;
            out.push(Star {
                x: angle.cos() * r,
                z: angle.sin() * r,
                depth: 0.1 + (rng.range(90) as f32) / 100.0,
                color: Color::rainbow(i),
            });
        }
        out
    }

    /// Jump immediately into playable action at `wave` (used by `--level` / `--screenshot` / tests).
    pub fn start_immediately_at_wave(&mut self, wave: usize, audio: &AudioEngine) {
        let w = wave.clamp(1, 99);
        self.num_players = 1;
        self.active_player = 0;
        self.players[0] = PlayerData::new(w, &self.settings);
        self.players[0].has_selected_wave = true;
        self.init_new_wave(w, false, audio);
        self.well.eye_y = self.well.rest_eye_y();
        self.state = GameState::Playing;
        // Spawn a couple of initial enemies immediately so action starts right away
        for _ in 0..3 {
            self.spawn_next_enemy();
        }
    }

    /// Jump directly to the Skill-Step Wave Selection screen (used by `--screenshot-select`).
    pub fn enter_rate_select_for_preview(&mut self) {
        self.num_players = 1;
        self.active_player = 0;
        self.players[0] = PlayerData::new(1, &self.settings);
        self.enter_rate_select();
    }

    /// Open the in-game Options / DIP-switch menu (preserving current state to return cleanly).
    pub fn open_options_menu(&mut self, audio: &AudioEngine) {
        if self.is_menu() {
            return;
        }
        self.menu_return_state = self.state;
        self.menu_from_gameplay = !self.is_attract();
        self.options_cursor = 0;
        self.options_confirm_reset_scores = false;
        self.state = GameState::OptionsMenu;
        audio.play(SoundEffect::ClawMove);
    }

    /// Jump directly to the Spinner Calibration screen (used by `--screenshot-spinner`).
    pub fn open_spinner_setup_for_preview(&mut self) {
        self.menu_return_state = GameState::AttractLogoZoom;
        self.menu_from_gameplay = false;
        self.spinner_cursor = 0;
        self.spinner_calibrating = false;
        self.state = GameState::SpinnerSetup;
    }

    /// Jump directly to the Atari Self-Test Diagnostic screen (used by `--screenshot-selftest`).
    pub fn open_selftest_for_preview(&mut self, page: usize) {
        self.menu_return_state = GameState::AttractLogoZoom;
        self.menu_from_gameplay = false;
        self.selftest_page = page % 4;
        self.selftest_sfx_idx = 0;
        self.state = GameState::SelfTest;
    }

    pub fn set_gamepad_status(&mut self, connected: bool, name: Option<&str>, held_mask: u32) {
        self.pad_connected = connected;
        self.pad_held_mask = held_mask;
        if let Some(n) = name {
            if self.pad_name != n {
                self.pad_name = n.to_ascii_uppercase();
            }
        } else {
            self.pad_name.clear();
        }
    }

    pub fn cur_player(&self) -> &PlayerData {
        &self.players[self.active_player]
    }

    pub fn cur_player_mut(&mut self) -> &mut PlayerData {
        &mut self.players[self.active_player]
    }

    pub fn is_attract(&self) -> bool {
        matches!(
            self.state,
            GameState::AttractLogoBox
                | GameState::AttractLogoZoom
                | GameState::AttractHighScores
                | GameState::AttractDemo
        )
    }

    pub fn is_menu(&self) -> bool {
        matches!(
            self.state,
            GameState::OptionsMenu
                | GameState::SpinnerSetup
                | GameState::ControlRemap
                | GameState::SelfTest
        )
    }

    /// Whether raw HID rotary input should currently be active & cursor grabbed.
    pub fn wants_rotary_active(&self) -> bool {
        if self.state == GameState::SpinnerSetup {
            return true;
        }
        if self.settings.spinner_mode == SpinnerMode::Off {
            return false;
        }
        if self.is_menu() {
            // Allow spinning the FightBox R5 knob to browse Options / Remap when in Spinner mode
            return self.rotary_enabled && self.pad_connected;
        }
        self.rotary_enabled && !self.paused && !self.is_attract()
    }

    fn enter_attract_logo(&mut self) {
        self.state = GameState::AttractLogoBox;
        self.state_timer = 0;
        self.logo_near = 24.0;
        self.logo_far = 25.0;
    }

    fn enter_attract_demo(&mut self, audio: &AudioEngine) {
        self.state = GameState::AttractDemo;
        self.state_timer = 0;
        let demo_wave = 1 + self.rng.range(8);
        self.players[0] = PlayerData::new(demo_wave, &self.settings);
        self.active_player = 0;
        self.init_new_wave(demo_wave, false, audio);
        self.well.eye_y = self.well.rest_eye_y();
        for _ in 0..4 {
            self.spawn_next_enemy();
        }
    }

    fn start_new_game(&mut self, num_players: usize, audio: &AudioEngine) {
        audio.stop_all();
        self.num_players = num_players.clamp(1, 2);
        self.active_player = 0;
        self.players[0] = PlayerData::new(self.default_start_wave, &self.settings);
        self.players[1] = PlayerData::new(self.default_start_wave, &self.settings);
        if self.settings.spinner_mode == SpinnerMode::AlwaysOn {
            self.rotary_enabled = true;
        }
        if self.default_start_wave > 1 {
            // If user passed `--level N`, skip skill-step screen and jump right into that wave
            self.players[0].has_selected_wave = true;
            self.players[1].has_selected_wave = true;
            self.init_new_wave(self.default_start_wave, true, audio);
        } else {
            self.enter_rate_select();
        }
    }

    fn enter_rate_select(&mut self) {
        self.state = GameState::RateSelect;
        self.state_timer = 0;
        let max_idx = if self.settings.unlock_all_waves {
            SKILL_LEVELS.len() - 1
        } else {
            // Unlock up to highest wave reached (at least first 5 choices: levels 1, 3, 5, 7, 9)
            let mut m = 4usize;
            for (i, &lvl) in SKILL_LEVELS.iter().enumerate() {
                if lvl <= self.highscores.max_wave_reached + 1 {
                    m = m.max(i);
                }
            }
            m.min(SKILL_LEVELS.len() - 1)
        };
        self.rate_max_idx = max_idx;
        self.rate_cursor = 0;
        self.rate_scroll = 0;
        self.rate_countdown_frames = 10 * 60;
        self.rate_rotary_accum = 0.0;
    }

    fn init_new_wave(&mut self, wave: usize, zoom_in: bool, audio: &AudioEngine) {
        let w = wave.max(1);
        // Authentic 1981 wave 99+ endurance randomizer (`ALDIS2.MAC:LVLWEL` & `ALWELG.MAC:CONTOUR`)
        if w > 98 {
            let rand_contour_wave = 65 + self.rng.range(32);
            self.well = if self.settings.expanded_32_wells {
                let idx = self.rng.range(crate::expanded_webs::EXPANDED_WELLS.len());
                Well::from_def(crate::expanded_webs::EXPANDED_WELLS[idx])
            } else {
                Well::from_id(self.rng.range(16))
            };
            self.palette = palette_for_wave(65 + self.rng.range(32));
            self.wave_cfg = WaveConfig::for_wave(rand_contour_wave, self.settings.difficulty);
        } else {
            self.well = Well::for_wave_pack(w, self.settings.expanded_32_wells);
            self.palette = palette_for_wave(w);
            self.wave_cfg = WaveConfig::for_wave(w, self.settings.difficulty);
        }

        let initial_spike = self.wave_cfg.initial_spike_y;
        let total = self.wave_cfg.total_enemies;
        let is_open = self.well.def.open;
        {
            let p = self.cur_player_mut();
            p.wave = w;
            p.szap_uses = 2;
            p.remaining_to_spawn = total;
            p.spikes = [initial_spike; 16];
            if is_open {
                p.spikes[15] = 0.0;
            }
        }

        self.reset_entities_for_life(audio);
        if zoom_in {
            self.well.eye_y = -240.0;
            self.state = GameState::WaveZoomIn;
            self.state_timer = 0;
            if !self.is_attract() {
                audio.play(SoundEffect::WarpSpace);
            }
        } else {
            self.well.eye_y = self.well.rest_eye_y();
        }
    }

    fn reset_entities_for_life(&mut self, audio: &AudioEngine) {
        audio.play(SoundEffect::PulsarOff);
        self.enemies.clear();
        self.player_shots.clear();
        self.enemy_shots.clear();
        self.explosions.clear();
        self.nymphs.clear();

        // Populate bottom-of-well pulsing nymph pods for remaining enemies
        let rem = self.cur_player().remaining_to_spawn.min(12);
        let num_lanes = self.well.num_lanes;
        for _ in 0..rem {
            self.nymphs.push(NymphPod {
                lane: self.rng.range(num_lanes),
                depth: BOTTOM_Y - (self.rng.range(24) as f32),
                timer: 20,
            });
        }

        let start_lane = if self.well.def.open {
            self.well.num_lanes / 2
        } else {
            // Bottom-center of closed wells (matching ALWELG.MAC `INICUR` lane 14/12)
            12.min(self.well.num_lanes - 1)
        };
        self.claw_lane = start_lane;
        self.claw_lane_f = start_lane as f32 + 0.5;
        self.claw_y = RIM_Y;
        self.claw_alive = true;
        self.claw_captured = false;
        self.fire_cooldown = 0;
        self.szap_flash_timer = 0;
        self.pulsar_phase = 0;
        self.pulsar_was_active = false;
    }

    fn add_score(&mut self, pts: u32, audio: &AudioEngine) {
        if self.is_attract() || pts == 0 {
            return;
        }
        let bonus_step = self.settings.bonus_life_interval;
        let mut earned_extra = false;
        {
            let p = self.cur_player_mut();
            p.score = p.score.saturating_add(pts);
            if bonus_step > 0 && p.next_extra_life > 0 {
                while p.score >= p.next_extra_life {
                    p.next_extra_life += bonus_step;
                    if p.lives < MAX_LIVES {
                        p.lives += 1;
                        earned_extra = true;
                    }
                }
            }
        }
        if earned_extra {
            self.bonus_flash_timer = 36;
            audio.play(SoundEffect::BonusLife);
        }
    }

    fn move_claw(&mut self, delta_lanes: f32, audio: &AudioEngine) {
        if !self.claw_alive || self.claw_captured || delta_lanes.abs() < 1e-5 {
            return;
        }
        let n = self.well.num_lanes as f32;
        let prev_lane = self.claw_lane;
        self.claw_lane_f += delta_lanes;
        if self.well.def.open {
            self.claw_lane_f = self.claw_lane_f.clamp(0.05, n - 0.05);
        } else {
            self.claw_lane_f = self.claw_lane_f.rem_euclid(n);
        }
        let new_lane = (self.claw_lane_f.floor() as usize).min(self.well.num_lanes - 1);
        self.claw_lane = new_lane;
        if new_lane != prev_lane && !self.is_attract() {
            audio.play(SoundEffect::ClawMove);
        }
    }

    fn fire_player_shot(&mut self, audio: &AudioEngine) {
        if !self.claw_alive {
            return;
        }
        if self.fire_cooldown > 0 || self.player_shots.len() >= MAX_PLAYER_SHOTS {
            return;
        }
        self.fire_cooldown = 6; // Crisp rapid-fire arcade cadence
        // Authentic 1981 panic shot: even while being dragged down by a Flipper (`claw_captured`),
        // a well-timed shot spawns right at `claw_y` and can blast the capturing Flipper free!
        let start_y = if self.claw_captured {
            (self.claw_y - 4.0).max(RIM_Y)
        } else {
            self.claw_y + 4.0
        };
        self.player_shots.push(PlayerShot {
            lane: self.claw_lane,
            y: start_y,
            hits_remaining: 2,
        });
        if !self.is_attract() {
            audio.play(SoundEffect::PlayerFire);
        }
    }

    fn trigger_superzapper(&mut self, audio: &AudioEngine) {
        if !self.claw_alive || self.cur_player().szap_uses == 0 {
            return;
        }
        let uses_before = self.cur_player().szap_uses;
        self.cur_player_mut().szap_uses -= 1;
        self.szap_flash_timer = 26;
        if !self.is_attract() {
            audio.play(SoundEffect::Superzapper);
        }

        // Break free from flipper capture!
        if self.claw_captured {
            self.claw_captured = false;
            self.claw_y = RIM_Y;
        }

        if uses_before == 2 {
            // First Superzapper use: zap EVERY active enemy currently on the web!
            let active = std::mem::take(&mut self.enemies);
            for e in active {
                let pts = self.enemy_points(&e.kind);
                let col = self.enemy_color(&e.kind);
                let popup = if matches!(e.kind, EnemyKind::Fuseball { .. }) {
                    Some(pts as u16)
                } else {
                    None
                };
                self.explosions.push(Explosion {
                    lane: e.lane,
                    y: e.y,
                    age: 0,
                    max_age: 20,
                    color: col,
                    score_popup: popup,
                });
                self.add_score(pts, audio);
            }
        } else if !self.enemies.is_empty() {
            // Second Superzapper use: zap ONE random active enemy (classic Tempest rule!)
            let idx = self.rng.range(self.enemies.len());
            let e = self.enemies.swap_remove(idx);
            let pts = self.enemy_points(&e.kind);
            let col = self.enemy_color(&e.kind);
            let popup = if matches!(e.kind, EnemyKind::Fuseball { .. }) {
                Some(pts as u16)
            } else {
                None
            };
            self.explosions.push(Explosion {
                lane: e.lane,
                y: e.y,
                age: 0,
                max_age: 20,
                color: col,
                score_popup: popup,
            });
            self.add_score(pts, audio);
        }
    }

    fn enemy_points(&mut self, kind: &EnemyKind) -> u32 {
        match kind {
            EnemyKind::Flipper => 150,
            EnemyKind::Tanker { .. } => 100,
            EnemyKind::Spiker { .. } => 50,
            EnemyKind::Pulsar => 200,
            EnemyKind::Fuseball { .. } => match self.rng.range(3) {
                0 => 250,
                1 => 500,
                _ => 750,
            },
        }
    }

    fn enemy_color(&self, kind: &EnemyKind) -> Color {
        match kind {
            EnemyKind::Flipper => self.palette.flipper,
            EnemyKind::Tanker { .. } => self.palette.tanker,
            EnemyKind::Spiker { .. } => self.palette.spiker,
            EnemyKind::Pulsar => self.palette.pulsar,
            EnemyKind::Fuseball { .. } => Color::Yellow,
        }
    }

    fn kill_player(&mut self, audio: &AudioEngine) {
        if !self.claw_alive {
            return;
        }
        self.claw_alive = false;
        self.claw_captured = false;
        self.explosions.push(Explosion {
            lane: self.claw_lane,
            y: self.claw_y,
            age: 0,
            max_age: 42,
            color: self.palette.claw,
            score_popup: None,
        });
        if !self.is_attract() {
            audio.play(SoundEffect::PulsarOff);
            audio.play(SoundEffect::PlayerDie);
            self.state = GameState::PlayerDying;
            self.state_timer = 0;
        } else {
            self.enter_attract_logo();
        }
    }

    fn spawn_next_enemy(&mut self) {
        if self.cur_player().remaining_to_spawn == 0 || self.enemies.len() >= self.wave_cfg.max_active {
            return;
        }
        let lane = if !self.nymphs.is_empty() {
            self.nymphs.remove(0).lane % self.well.num_lanes
        } else {
            self.rng.range(self.well.num_lanes)
        };
        self.cur_player_mut().remaining_to_spawn -= 1;

        // Count active enemies by type to respect wave contour caps
        let mut n_flip = 0;
        let mut n_tank = 0;
        let mut n_spik = 0;
        let mut n_fuse = 0;
        let mut n_puls = 0;
        for e in &self.enemies {
            match e.kind {
                EnemyKind::Flipper => n_flip += 1,
                EnemyKind::Tanker { .. } => n_tank += 1,
                EnemyKind::Spiker { .. } => n_spik += 1,
                EnemyKind::Fuseball { .. } => n_fuse += 1,
                EnemyKind::Pulsar => n_puls += 1,
            }
        }

        // Choose eligible enemy type
        let mut choices = Vec::with_capacity(5);
        if n_flip < self.wave_cfg.max_flippers {
            choices.push(0);
            choices.push(0); // Flippers remain the backbone of Tempest waves
        }
        if n_tank < self.wave_cfg.max_tankers {
            choices.push(1);
        }
        if n_spik < self.wave_cfg.max_spikers {
            choices.push(2);
        }
        if n_fuse < self.wave_cfg.max_fuseballs {
            choices.push(3);
        }
        if n_puls < self.wave_cfg.max_pulsars {
            choices.push(4);
        }
        let pick = if choices.is_empty() {
            0
        } else {
            choices[self.rng.range(choices.len())]
        };

        let kind = match pick {
            1 => {
                let cargo = self.wave_cfg.tanker_cargo_pool[self.rng.range(4)];
                EnemyKind::Tanker { cargo }
            }
            2 => {
                let turning_y = 56.0 + (self.rng.range(115) as f32);
                EnemyKind::Spiker {
                    turning_y,
                    retreating: false,
                }
            }
            3 => EnemyKind::Fuseball {
                rail: lane,
                shift_dir: 0,
                shift_t: 0.0,
            },
            4 => EnemyKind::Pulsar,
            _ => EnemyKind::Flipper,
        };

        let speed = match kind {
            EnemyKind::Spiker { .. } => self.wave_cfg.spiker_speed,
            EnemyKind::Fuseball { .. } => self.wave_cfg.invader_speed * 1.65,
            EnemyKind::Pulsar => self.wave_cfg.invader_speed * 0.9,
            _ => self.wave_cfg.invader_speed,
        };

        let fire_timer = (self.wave_cfg.fire_interval / 2)
            + self.rng.range(self.wave_cfg.fire_interval as usize + 1) as u16;

        self.enemies.push(Enemy {
            kind,
            lane,
            y: BOTTOM_Y - 2.0,
            speed,
            flip_dir: 0,
            flip_progress: 0.0,
            flip_cooldown: 24 + self.rng.range(45) as u16,
            fire_timer,
            can_flip_in_well: self.wave_cfg.flip_in_well,
            capturing: false,
        });
    }

    fn split_tanker(&mut self, lane: usize, y: f32, cargo: u8) {
        let n = self.well.num_lanes;
        let left_lane = if self.well.def.open {
            lane.saturating_sub(1)
        } else {
            (lane + n - 1) % n
        };
        let right_lane = if self.well.def.open {
            (lane + 1).min(n - 1)
        } else {
            (lane + 1) % n
        };
        for target_lane in [left_lane, right_lane] {
            let kind = match cargo {
                1 => EnemyKind::Fuseball {
                    rail: target_lane,
                    shift_dir: 0,
                    shift_t: 0.0,
                },
                2 => EnemyKind::Pulsar,
                _ => EnemyKind::Flipper,
            };
            let speed = match kind {
                EnemyKind::Fuseball { .. } => self.wave_cfg.invader_speed * 1.65,
                _ => self.wave_cfg.invader_speed * 1.1,
            };
            self.enemies.push(Enemy {
                kind,
                lane: target_lane,
                y: y.clamp(RIM_Y + 6.0, BOTTOM_Y - 4.0),
                speed,
                flip_dir: 0,
                flip_progress: 0.0,
                flip_cooldown: 20,
                fire_timer: self.wave_cfg.fire_interval,
                can_flip_in_well: true,
                capturing: false,
            });
        }
    }

    fn step_stars(&mut self, speed: f32) {
        for st in &mut self.stars {
            st.depth -= speed;
            if st.depth <= 0.04 {
                st.depth += 0.96;
            }
        }
    }

    fn shortest_lane_dir(&self, from: usize, to: usize) -> i8 {
        if from == to {
            return 0;
        }
        let n = self.well.num_lanes as i32;
        let diff = to as i32 - from as i32;
        if self.well.def.open {
            if diff > 0 { 1 } else { -1 }
        } else {
            let cw = diff.rem_euclid(n);
            let ccw = (-diff).rem_euclid(n);
            if cw <= ccw { 1 } else { -1 }
        }
    }

    /// Advance the game simulation by one 60 Hz frame.
    pub fn update(&mut self, input: FrameInput, audio: &AudioEngine) {
        self.frame = self.frame.wrapping_add(1);

        if input.toggle_rotary_pressed && !self.is_menu() {
            if self.settings.spinner_mode == SpinnerMode::Off {
                self.settings.spinner_mode = SpinnerMode::Toggle;
                self.rotary_enabled = true;
            } else {
                self.rotary_enabled = !self.rotary_enabled;
            }
        }
        if input.options_pressed && !self.is_menu() && self.state != GameState::EnterInitials {
            self.open_options_menu(audio);
            return;
        }
        if self.paused && !self.is_attract() && !self.is_menu() {
            return;
        }

        if self.szap_flash_timer > 0 {
            self.szap_flash_timer -= 1;
        }
        if self.bonus_flash_timer > 0 {
            self.bonus_flash_timer -= 1;
        }

        // Allow starting a 1P or 2P game from any Attract screen
        if self.is_attract() {
            if input.start_2p_pressed {
                if input.pad_used && self.settings.spinner_mode != SpinnerMode::Off {
                    self.rotary_enabled = true;
                }
                self.start_new_game(2, audio);
                return;
            }
            if input.start_1p_pressed || input.fire_pressed {
                if input.pad_used && self.settings.spinner_mode != SpinnerMode::Off {
                    self.rotary_enabled = true;
                }
                self.start_new_game(1, audio);
                return;
            }
        }

        match self.state {
            GameState::AttractLogoBox => {
                self.step_stars(0.004);
                self.state_timer += 1;
                if self.logo_far < 160.0 {
                    self.logo_far += 4.5;
                }
                if self.logo_far >= 80.0 {
                    self.logo_near += 3.0;
                    if self.logo_near >= self.logo_far {
                        self.logo_near = 160.0;
                        self.logo_far = 160.0;
                        self.state = GameState::AttractLogoZoom;
                        self.state_timer = 0;
                    }
                }
            }

            GameState::AttractLogoZoom => {
                self.step_stars(0.005);
                self.state_timer += 1;
                if self.logo_near > 42.0 {
                    self.logo_near -= 1.4;
                }
                if self.logo_near < 128.0 {
                    self.logo_far = (self.logo_far - 1.2).max(self.logo_near);
                }
                if self.state_timer >= 260 {
                    self.state = GameState::AttractHighScores;
                    self.state_timer = 0;
                }
            }

            GameState::AttractHighScores => {
                self.step_stars(0.004);
                self.state_timer += 1;
                if self.state_timer >= 300 {
                    self.enter_attract_demo(audio);
                }
            }

            GameState::AttractDemo => {
                self.state_timer += 1;
                let ai_in = self.compute_attract_ai_input();
                self.update_gameplay(ai_in, audio);
                if self.state_timer >= 480 {
                    self.enter_attract_logo();
                }
            }

            GameState::RateSelect => {
                self.step_stars(0.003);
                self.state_timer += 1;

                // Spinner or arrow keys scroll the starting wave cursor
                let mut move_dir = 0i32;
                if input.left_pressed {
                    move_dir -= 1;
                }
                if input.right_pressed {
                    move_dir += 1;
                }
                self.rate_rotary_accum += input.rotary_delta;
                while self.rate_rotary_accum >= 0.7 {
                    self.rate_rotary_accum -= 0.7;
                    move_dir += 1;
                }
                while self.rate_rotary_accum <= -0.7 {
                    self.rate_rotary_accum += 0.7;
                    move_dir -= 1;
                }
                if move_dir != 0 {
                    let prev = self.rate_cursor;
                    let next = (self.rate_cursor as i32 + move_dir)
                        .clamp(0, self.rate_max_idx as i32) as usize;
                    self.rate_cursor = next;
                    if next != prev {
                        audio.play(SoundEffect::ClawMove);
                    }
                    // Keep visible window of 5 choices scrolled nicely
                    if self.rate_cursor < self.rate_scroll {
                        self.rate_scroll = self.rate_cursor;
                    } else if self.rate_cursor >= self.rate_scroll + 5 {
                        self.rate_scroll = self.rate_cursor - 4;
                    }
                }

                // 10-second countdown timer with authentic 3-second warning beep
                let prev_sec = self.rate_countdown_frames.div_ceil(60);
                self.rate_countdown_frames = self.rate_countdown_frames.saturating_sub(1);
                let cur_sec = self.rate_countdown_frames.div_ceil(60);
                if prev_sec != cur_sec && cur_sec == 3 {
                    audio.play(SoundEffect::CountdownBeep);
                }

                if input.fire_pressed
                    || input.start_1p_pressed
                    || input.superzapper_pressed
                    || self.rate_countdown_frames == 0
                {
                    let chosen_wave = SKILL_LEVELS[self.rate_cursor];
                    let chosen_bonus = SKILL_BONUSES[self.rate_cursor];
                    {
                        let p = self.cur_player_mut();
                        p.wave = chosen_wave;
                        p.pending_start_bonus = chosen_bonus;
                        p.has_selected_wave = true;
                    }
                    self.init_new_wave(chosen_wave, true, audio);
                }
            }

            GameState::WaveZoomIn => {
                self.step_stars(0.025);
                self.state_timer += 1;
                let target = self.well.rest_eye_y();
                self.well.eye_y += (target - self.well.eye_y) * 0.14 + 3.5;
                self.apply_claw_movement(input, audio);
                if self.well.eye_y >= target {
                    self.well.eye_y = target;
                    self.state = GameState::Playing;
                    self.state_timer = 0;
                    // Spawn first pair of enemies briskly
                    self.spawn_next_enemy();
                    self.spawn_next_enemy();
                }
            }

            GameState::Playing => {
                self.update_gameplay(input, audio);
            }

            GameState::PlayerDying => {
                self.state_timer += 1;
                self.update_explosions();
                if self.state_timer >= 72 {
                    self.finish_life_lost(audio);
                }
            }

            GameState::TubeWarp => {
                self.state_timer += 1;
                self.step_stars(0.032);
                self.apply_claw_movement(input, audio);
                if input.fire || input.fire_pressed {
                    self.fire_player_shot(audio);
                }
                self.update_player_shots(audio);
                self.update_explosions();

                // Dive camera and claw smoothly down through the tube!
                let warp_speed = 3.2;
                self.claw_y += warp_speed;
                self.well.eye_y += warp_speed;

                // Lethal collision with any uncleared spike in the player's lane!
                let lane = self.claw_lane;
                let spike_y = self.cur_player().spikes[lane];
                if spike_y > 0.0 && self.claw_y >= spike_y - 4.0 && self.claw_y <= BOTTOM_Y {
                    self.cur_player_mut().spikes[lane] = 0.0;
                    self.kill_player(audio);
                    return;
                }

                if self.claw_y >= BOTTOM_Y + 30.0 {
                    // Award starting skill-step bonus upon completing first wave!
                    let bonus = self.cur_player().pending_start_bonus;
                    if bonus > 0 {
                        self.cur_player_mut().pending_start_bonus = 0;
                        self.add_score(bonus, audio);
                        audio.play(SoundEffect::BonusLife);
                    }
                    let next_wave = self.cur_player().wave + 1;
                    self.highscores.record_wave(self.cur_player().wave);
                    self.init_new_wave(next_wave, true, audio);
                }
            }

            GameState::PlayerSwitch => {
                self.step_stars(0.004);
                self.state_timer += 1;
                if self.state_timer >= 90 || input.fire_pressed || input.start_1p_pressed {
                    let needs_select = !self.cur_player().has_selected_wave;
                    if needs_select {
                        self.enter_rate_select();
                    } else {
                        let w = self.cur_player().wave;
                        self.well = Well::for_wave_pack(w, self.settings.expanded_32_wells);
                        self.palette = palette_for_wave(w);
                        self.wave_cfg = WaveConfig::for_wave(w, self.settings.difficulty);
                        self.reset_entities_for_life(audio);
                        self.well.eye_y = self.well.rest_eye_y();
                        self.state = GameState::Playing;
                    }
                }
            }

            GameState::EnterInitials => {
                self.step_stars(0.004);
                self.state_timer += 1;
                let mut delta = 0i32;
                if input.left_pressed {
                    delta -= 1;
                }
                if input.right_pressed {
                    delta += 1;
                }
                self.initials_rotary_accum += input.rotary_delta;
                while self.initials_rotary_accum >= 0.55 {
                    self.initials_rotary_accum -= 0.55;
                    delta += 1;
                }
                while self.initials_rotary_accum <= -0.55 {
                    self.initials_rotary_accum += 0.55;
                    delta -= 1;
                }
                if delta != 0 {
                    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ ";
                    let cur = self.initials_buf[self.initials_pos] as u8;
                    let idx = ALPHABET.iter().position(|&c| c == cur).unwrap_or(0) as i32;
                    let next = (idx + delta).rem_euclid(ALPHABET.len() as i32) as usize;
                    self.initials_buf[self.initials_pos] = ALPHABET[next] as char;
                    audio.play(SoundEffect::ClawMove);
                }
                if input.fire_pressed || input.start_1p_pressed {
                    audio.play(SoundEffect::PlayerFire);
                    self.initials_pos += 1;
                    if self.initials_pos >= 3 {
                        let score = self.players[self.initials_player].score;
                        self.highscores.insert(self.initials_buf, score);
                        // Check if P2 also qualified for high score
                        if self.num_players == 2 && self.initials_player == 0 {
                            let p2_score = self.players[1].score;
                            if self.highscores.qualifies(p2_score).is_some() {
                                self.initials_player = 1;
                                self.initials_buf = ['A', 'A', 'A'];
                                self.initials_pos = 0;
                                return;
                            }
                        }
                        self.state = GameState::AttractHighScores;
                        self.state_timer = 0;
                    }
                }
            }

            GameState::OptionsMenu => self.update_options_menu(input, audio),
            GameState::SpinnerSetup => self.update_spinner_setup(input, audio),
            GameState::ControlRemap => self.update_control_remap(input, audio),
            GameState::SelfTest => self.update_selftest(input, audio),
        }
    }

    fn update_options_menu(&mut self, input: FrameInput, audio: &AudioEngine) {
        self.step_stars(0.003);
        let row_count = if self.menu_from_gameplay { 18 } else { 17 };

        if input.back_pressed || input.options_pressed {
            self.options_confirm_reset_scores = false;
            self.state = self.menu_return_state;
            audio.play(SoundEffect::ClawMove);
            return;
        }
        let mut up = input.up_pressed;
        let mut down = input.down_pressed;
        if input.rotary_delta.abs() > 1e-5 {
            self.menu_rotary_accum += input.rotary_delta;
            if self.menu_rotary_accum >= 0.7 {
                self.menu_rotary_accum -= 0.7;
                down = true;
            } else if self.menu_rotary_accum <= -0.7 {
                self.menu_rotary_accum += 0.7;
                up = true;
            }
        }
        if up {
            self.options_cursor = (self.options_cursor + row_count - 1) % row_count;
            self.options_confirm_reset_scores = false;
            audio.play(SoundEffect::ClawMove);
        }
        if down {
            self.options_cursor = (self.options_cursor + 1) % row_count;
            self.options_confirm_reset_scores = false;
            audio.play(SoundEffect::ClawMove);
        }

        let dir: i32 = if input.left_pressed {
            -1
        } else if input.right_pressed {
            1
        } else {
            0
        };
        let activate = input.start_1p_pressed || input.fire_pressed;

        if dir == 0 && !activate {
            return;
        }

        let mut changed = false;
        match self.options_cursor {
            // 0: Resume / Back
            0 if activate => {
                self.state = self.menu_return_state;
                audio.play(SoundEffect::ClawMove);
                return;
            }
            // 1: Difficulty DIP (Easy / Medium / Hard)
            1 => {
                let step = if dir != 0 { dir } else { 1 };
                self.settings.difficulty = self.settings.difficulty.cycle(step);
                self.wave_cfg = WaveConfig::for_wave(self.cur_player().wave, self.settings.difficulty);
                changed = true;
            }
            // 2: Starting Lives (2..=5)
            2 => {
                let step = if dir != 0 { dir } else { 1 };
                let next = (self.settings.starting_lives as i32 - 2 + step).rem_euclid(4) + 2;
                self.settings.starting_lives = next as u8;
                changed = true;
            }
            // 3: Bonus Life Interval (10k..70k / None)
            3 => {
                let step = if dir != 0 { dir } else { 1 };
                self.settings.cycle_bonus_interval(step);
                changed = true;
            }
            // 4: Wave Unlock (Progression / All Unlocked)
            4 => {
                self.settings.unlock_all_waves = !self.settings.unlock_all_waves;
                changed = true;
            }
            // 5: Well Pack (Classic 16 / Expanded 32 from tempest_fun)
            5 => {
                self.settings.expanded_32_wells = !self.settings.expanded_32_wells;
                changed = true;
            }
            // 6: Fuseball Rule (Forgiving / Classic 1981 Rail Rule)
            6 => {
                self.settings.classic_fuseballs = !self.settings.classic_fuseballs;
                changed = true;
            }
            // 7: 2P Cocktail Flip (Off / On)
            7 => {
                self.settings.cocktail_mode = !self.settings.cocktail_mode;
                changed = true;
            }
            // 8: CRT Phosphor Glow
            8 => {
                self.settings.glow_enabled = !self.settings.glow_enabled;
                changed = true;
            }
            // 9: Beam Brightness
            9 => {
                let step = if dir != 0 { dir } else { 1 };
                self.settings.beam_brightness = self.settings.beam_brightness.cycle(step);
                changed = true;
            }
            // 10: Audio Volume (0..=100 in steps of 10; Enter toggles mute)
            10 => {
                if dir != 0 {
                    let v = (self.settings.audio_volume as i32 + dir * 10).clamp(0, 100) as u8;
                    self.settings.audio_volume = v;
                    if v > 0 {
                        self.settings.muted = false;
                    }
                    audio.set_muted(self.settings.muted);
                    audio.set_volume(self.settings.audio_volume);
                    changed = true;
                } else if activate {
                    self.settings.muted = !self.settings.muted;
                    audio.set_muted(self.settings.muted);
                    changed = true;
                }
            }
            // 11: Fullscreen
            11 => {
                self.settings.fullscreen = !self.settings.fullscreen;
                changed = true;
            }
            // 12: Spinner Calibration & Setup (FightBox R5)
            12 if activate || dir > 0 => {
                self.spinner_cursor = 0;
                self.spinner_calibrating = false;
                self.spinner_total_dx = 0.0;
                self.spinner_total_dy = 0.0;
                self.spinner_status_msg = None;
                self.state = GameState::SpinnerSetup;
                audio.play(SoundEffect::PlayerFire);
                return;
            }
            // 13: Button Remapping
            13 if activate || dir > 0 => {
                self.remap_cursor = 0;
                self.remap_waiting = false;
                self.state = GameState::ControlRemap;
                audio.play(SoundEffect::PlayerFire);
                return;
            }
            // 14: Atari Self-Test Diagnostics (`ALTEST.MAC` / `ALVROM.MAC`)
            14 if activate || dir > 0 => {
                self.selftest_page = 0;
                self.selftest_sfx_idx = 0;
                self.state = GameState::SelfTest;
                audio.play(SoundEffect::PlayerFire);
                return;
            }
            // 15: Reset High Scores (two-press confirm)
            15 if activate => {
                if self.options_confirm_reset_scores {
                    self.highscores = HighScoreTable::default();
                    self.highscores.save();
                    self.options_confirm_reset_scores = false;
                    audio.play(SoundEffect::BonusLife);
                } else {
                    self.options_confirm_reset_scores = true;
                    audio.play(SoundEffect::CountdownBeep);
                }
                return;
            }
            // 16: Reset Default Settings
            16 if activate => {
                self.settings = UserSettings::default();
                self.rotary_enabled = false;
                audio.set_muted(false);
                audio.set_volume(self.settings.audio_volume);
                changed = true;
            }
            // 17: Quit to Title (only when opened during gameplay)
            17 if activate && self.menu_from_gameplay => {
                audio.stop_all();
                self.paused = false;
                self.enter_attract_logo();
                return;
            }
            _ => {}
        }

        if changed {
            self.settings.save();
            audio.play(SoundEffect::ClawMove);
        }
    }

    fn update_spinner_setup(&mut self, input: FrameInput, audio: &AudioEngine) {
        self.step_stars(0.003);
        if let Some((_, ref mut t)) = self.spinner_status_msg {
            if *t > 0 {
                *t -= 1;
            }
            if *t == 0 {
                self.spinner_status_msg = None;
            }
        }

        // Update live telemetry & test circle claw position
        if input.raw_dx.abs() > 0.01 || input.raw_dy.abs() > 0.01 {
            self.spinner_last_dx = input.raw_dx;
            self.spinner_last_dy = input.raw_dy;
            self.spinner_total_dx += input.raw_dx;
            self.spinner_total_dy += input.raw_dy;
        }
        if input.rotary_delta.abs() > 1e-5 {
            let circle = Well::from_id(0);
            let prev = self.spinner_test_lane_f.floor() as i32;
            self.spinner_test_lane_f =
                (self.spinner_test_lane_f + input.rotary_delta * circle.cw_sign()).rem_euclid(16.0);
            let next = self.spinner_test_lane_f.floor() as i32;
            if next != prev && !self.spinner_calibrating {
                audio.play(SoundEffect::ClawMove);
            }
        }

        // Active 1-turn calibration capture
        if self.spinner_calibrating {
            self.spinner_cal_dx += input.raw_dx;
            self.spinner_cal_dy += input.raw_dy;
            if input.back_pressed {
                self.spinner_calibrating = false;
                self.spinner_status_msg = Some(("CALIBRATION CANCELLED".to_string(), 120));
                audio.play(SoundEffect::ClawMove);
                return;
            }
            if input.fire_pressed || input.start_1p_pressed {
                let ax = self.spinner_cal_dx.abs();
                let ay = self.spinner_cal_dy.abs();
                let total = match self.settings.spinner_axis {
                    SpinnerAxis::X => ax,
                    SpinnerAxis::Y => ay,
                    SpinnerAxis::Auto => {
                        if ay > ax {
                            self.settings.spinner_axis = SpinnerAxis::Y;
                            ay
                        } else {
                            self.settings.spinner_axis = SpinnerAxis::X;
                            ax
                        }
                    }
                };
                self.spinner_calibrating = false;
                if total >= 20.0 {
                    // Auto-detect direction if user spun CW (negative or positive)
                    let signed = if self.settings.spinner_axis == SpinnerAxis::Y {
                        self.spinner_cal_dy
                    } else {
                        self.spinner_cal_dx
                    };
                    self.settings.spinner_invert = signed < 0.0;
                    self.settings.calibrate_from_turn_counts(total);
                    self.settings.save();
                    let cpr = self.settings.estimated_counts_per_rev();
                    self.spinner_status_msg =
                        Some((format!("CALIBRATED: {} CTS/REV", cpr), 210));
                    audio.play(SoundEffect::BonusLife);
                } else {
                    self.spinner_status_msg =
                        Some(("TOO FEW PULSES - TRY AGAIN".to_string(), 150));
                    audio.play(SoundEffect::CountdownBeep);
                }
            }
            return;
        }

        if input.back_pressed {
            self.state = GameState::OptionsMenu;
            audio.play(SoundEffect::ClawMove);
            return;
        }

        const ROWS: usize = 6;
        if input.up_pressed {
            self.spinner_cursor = (self.spinner_cursor + ROWS - 1) % ROWS;
            audio.play(SoundEffect::ClawMove);
        }
        if input.down_pressed {
            self.spinner_cursor = (self.spinner_cursor + 1) % ROWS;
            audio.play(SoundEffect::ClawMove);
        }

        let dir: i32 = if input.left_pressed {
            -1
        } else if input.right_pressed {
            1
        } else {
            0
        };
        let activate = input.start_1p_pressed || input.fire_pressed;

        if dir == 0 && !activate {
            return;
        }

        let mut changed = false;
        match self.spinner_cursor {
            // 0: 1-Turn Auto-Calibrate
            0 if activate => {
                self.spinner_calibrating = true;
                self.spinner_cal_dx = 0.0;
                self.spinner_cal_dy = 0.0;
                self.spinner_status_msg = None;
                audio.play(SoundEffect::PlayerFire);
                return;
            }
            // 1: Spinner Mode (Off / Toggle / Always On)
            1 => {
                let step = if dir != 0 { dir } else { 1 };
                self.settings.spinner_mode = self.settings.spinner_mode.cycle(step);
                self.rotary_enabled = match self.settings.spinner_mode {
                    SpinnerMode::Off => false,
                    SpinnerMode::Toggle => self.rotary_enabled,
                    SpinnerMode::AlwaysOn => true,
                };
                changed = true;
            }
            // 2: Axis (X / Y / Auto)
            2 => {
                let step = if dir != 0 { dir } else { 1 };
                self.settings.spinner_axis = self.settings.spinner_axis.cycle(step);
                changed = true;
            }
            // 3: Sensitivity (logarithmic 15% steps, 0.0005..=0.25)
            3 if dir != 0 => {
                let factor = if dir > 0 { 1.15 } else { 1.0 / 1.15 };
                self.settings.spinner_sensitivity =
                    (self.settings.spinner_sensitivity * factor).clamp(0.0005, 0.25);
                changed = true;
            }
            // 4: Invert direction
            4 => {
                self.settings.spinner_invert = !self.settings.spinner_invert;
                changed = true;
            }
            // 5: Back
            5 if activate => {
                self.state = GameState::OptionsMenu;
                audio.play(SoundEffect::ClawMove);
                return;
            }
            _ => {}
        }

        if changed {
            self.settings.save();
            audio.play(SoundEffect::ClawMove);
        }
    }

    fn update_control_remap(&mut self, input: FrameInput, audio: &AudioEngine) {
        self.step_stars(0.003);

        if self.remap_waiting {
            if input.back_pressed {
                self.remap_waiting = false;
                audio.play(SoundEffect::ClawMove);
                return;
            }
            if let Some(bound) = input.captured_input {
                match self.remap_cursor {
                    0 => self.settings.bind_fire = Some(bound),
                    1 => self.settings.bind_superzapper = Some(bound),
                    2 => self.settings.bind_start_1p = Some(bound),
                    3 => self.settings.bind_start_2p = Some(bound),
                    4 => self.settings.bind_pause = Some(bound),
                    _ => {}
                }
                self.remap_waiting = false;
                self.settings.save();
                audio.play(SoundEffect::BonusLife);
            }
            return;
        }

        if input.back_pressed {
            self.state = GameState::OptionsMenu;
            audio.play(SoundEffect::ClawMove);
            return;
        }

        const ROWS: usize = 7;
        if input.up_pressed {
            self.remap_cursor = (self.remap_cursor + ROWS - 1) % ROWS;
            audio.play(SoundEffect::ClawMove);
        }
        if input.down_pressed {
            self.remap_cursor = (self.remap_cursor + 1) % ROWS;
            audio.play(SoundEffect::ClawMove);
        }

        if input.start_1p_pressed || input.fire_pressed {
            match self.remap_cursor {
                0..=4 => {
                    self.remap_waiting = true;
                    audio.play(SoundEffect::PlayerFire);
                }
                5 => {
                    self.settings.clear_custom_binds();
                    self.settings.save();
                    audio.play(SoundEffect::CountdownBeep);
                }
                6 => {
                    self.state = GameState::OptionsMenu;
                    audio.play(SoundEffect::ClawMove);
                }
                _ => {}
            }
        }
    }

    fn update_selftest(&mut self, input: FrameInput, audio: &AudioEngine) {
        if input.back_pressed {
            audio.stop_all();
            self.state = GameState::OptionsMenu;
            audio.play(SoundEffect::ClawMove);
            return;
        }
        // Up/Down switches between the 4 Atari diagnostic pages
        if input.up_pressed {
            self.selftest_page = (self.selftest_page + 3) % 4;
            audio.play(SoundEffect::ClawMove);
        }
        if input.down_pressed {
            self.selftest_page = (self.selftest_page + 1) % 4;
            audio.play(SoundEffect::ClawMove);
        }
        if self.selftest_page == 3 {
            // Dual-POKEY Sound Test page
            const SFX_COUNT: usize = 13;
            if input.left_pressed {
                self.selftest_sfx_idx = (self.selftest_sfx_idx + SFX_COUNT - 1) % SFX_COUNT;
            }
            if input.right_pressed {
                self.selftest_sfx_idx = (self.selftest_sfx_idx + 1) % SFX_COUNT;
            }
            if input.fire_pressed || input.start_1p_pressed {
                audio.play(SELFTEST_SOUNDS[self.selftest_sfx_idx].1);
            }
        } else if input.left_pressed {
            self.selftest_page = (self.selftest_page + 3) % 4;
            audio.play(SoundEffect::ClawMove);
        } else if input.right_pressed || input.fire_pressed || input.start_1p_pressed {
            self.selftest_page = (self.selftest_page + 1) % 4;
            audio.play(SoundEffect::ClawMove);
        }
    }

    fn apply_claw_movement(&mut self, input: FrameInput, audio: &AudioEngine) {
        // Match `tempest2k`: rotary/spinner uses `well.cw_sign()` so clockwise knob turns always
        // move clockwise around closed webs and left-to-right on open webs, while keyboard/D-pad
        // Left/Right moves directly left/right along the bottom of the web without flipping.
        let mut delta = input.rotary_delta * self.well.cw_sign();
        let kb_speed = 0.24; // Smooth ~14 lanes/sec keyboard control
        if input.left {
            delta -= kb_speed;
        }
        if input.right {
            delta += kb_speed;
        }
        if delta.abs() > 1e-5 {
            self.move_claw(delta, audio);
        } else if !self.rotary_enabled && self.claw_alive && !self.claw_captured {
            // In keyboard mode, gently settle claw to center of current lane when parked
            let center = self.claw_lane as f32 + 0.5;
            self.claw_lane_f += (center - self.claw_lane_f) * 0.3;
        }
    }

    fn compute_attract_ai_input(&mut self) -> FrameInput {
        if self.attract_timer == 0 {
            self.attract_timer = 18;
            // Aim for closest enemy to rim
            if let Some(target) = self
                .enemies
                .iter()
                .min_by(|a, b| a.y.total_cmp(&b.y))
            {
                self.attract_target_lane = target.lane;
            }
        } else {
            self.attract_timer -= 1;
        }

        let dir = self.shortest_lane_dir(self.claw_lane, self.attract_target_lane);
        FrameInput {
            left: dir < 0,
            right: dir > 0,
            fire: dir == 0 || (self.frame % 12 < 3),
            ..Default::default()
        }
    }

    fn update_gameplay(&mut self, input: FrameInput, audio: &AudioEngine) {
        if self.fire_cooldown > 0 {
            self.fire_cooldown -= 1;
        }

        self.apply_claw_movement(input, audio);
        if input.fire || input.fire_pressed {
            self.fire_player_shot(audio);
        }
        if input.superzapper_pressed {
            self.trigger_superzapper(audio);
        }

        // Hatch nymph pods periodically into active enemies
        if self.cur_player().remaining_to_spawn > 0 && self.enemies.len() < self.wave_cfg.max_active
        {
            if let Some(pod) = self.nymphs.first_mut() {
                if pod.timer > 0 {
                    pod.timer -= 1;
                }
            }
            let ready = self.nymphs.first().map(|p| p.timer == 0).unwrap_or(true);
            if ready && (self.frame % 20 == 0 || self.enemies.is_empty()) {
                self.spawn_next_enemy();
            }
        }
        // Keep nymphs gently pulsing at the bottom of the well
        if self.nymphs.len() < self.cur_player().remaining_to_spawn.min(8) {
            let lane = self.rng.range(self.well.num_lanes);
            self.nymphs.push(NymphPod {
                lane,
                depth: BOTTOM_Y - (self.rng.range(18) as f32),
                timer: 35,
            });
        }

        // Global synchronized Pulsar cadence (`ALWELG.MAC:1533-1555`)
        let has_pulsars = self
            .enemies
            .iter()
            .any(|e| matches!(e.kind, EnemyKind::Pulsar));
        if has_pulsars {
            self.pulsar_phase = (self.pulsar_phase + self.wave_cfg.pulsar_rate) & 255;
            let pulsing_now = self.pulsar_phase >= 176;
            if pulsing_now && !self.pulsar_was_active && !self.is_attract() {
                audio.play(SoundEffect::PulsarOn);
            } else if !pulsing_now && self.pulsar_was_active && !self.is_attract() {
                audio.play(SoundEffect::PulsarOff);
            }
            self.pulsar_was_active = pulsing_now;
        } else if self.pulsar_was_active {
            self.pulsar_was_active = false;
            if !self.is_attract() {
                audio.play(SoundEffect::PulsarOff);
            }
        }

        self.update_player_shots(audio);
        self.update_enemies(audio);
        self.update_enemy_shots(audio);
        self.update_explosions();

        // Check if wave is cleared (all enemies & nymphs gone)!
        if !self.is_attract()
            && self.claw_alive
            && self.cur_player().remaining_to_spawn == 0
            && self.enemies.is_empty()
        {
            self.enemy_shots.clear();
            audio.play(SoundEffect::PulsarOff);
            audio.play(SoundEffect::WarpTube);
            self.state = GameState::TubeWarp;
            self.state_timer = 0;
        }
    }

    fn update_player_shots(&mut self, audio: &AudioEngine) {
        let mut i = 0;
        while i < self.player_shots.len() {
            self.player_shots[i].y += 7.5;
            let shot = self.player_shots[i];
            let mut remove_shot = shot.y >= BOTTOM_Y;

            // 1. Check collision with active enemies
            if !remove_shot {
                let mut hit_idx = None;
                for (ei, e) in self.enemies.iter().enumerate() {
                    let lane_match = match e.kind {
                        EnemyKind::Fuseball {
                            rail, shift_dir, ..
                        } => {
                            let (r0, r1) = self.well.lane_rails(shot.lane);
                            let touches_lane = rail == r0 || rail == r1;
                            if self.settings.classic_fuseballs {
                                // Authentic 1981 rule: Fuseballs centered on a rail junction
                                // are invulnerable unless stepping across a rung or at the rim
                                touches_lane && (shift_dir != 0 || e.y <= RIM_Y + 6.0)
                            } else {
                                touches_lane
                            }
                        }
                        _ => e.lane == shot.lane,
                    };
                    if lane_match && (e.y - shot.y).abs() <= 13.0 {
                        hit_idx = Some(ei);
                        break;
                    }
                }
                if let Some(ei) = hit_idx {
                    let e = self.enemies.swap_remove(ei);
                    remove_shot = true;
                    if e.capturing {
                        self.claw_captured = false;
                        self.claw_y = RIM_Y;
                    }
                    let pts = self.enemy_points(&e.kind);
                    let col = self.enemy_color(&e.kind);
                    let popup = if matches!(e.kind, EnemyKind::Fuseball { .. }) {
                        Some(pts as u16)
                    } else {
                        None
                    };
                    self.explosions.push(Explosion {
                        lane: e.lane,
                        y: e.y,
                        age: 0,
                        max_age: 18,
                        color: col,
                        score_popup: popup,
                    });
                    self.add_score(pts, audio);
                    if !self.is_attract() {
                        audio.play(SoundEffect::EnemyExplode);
                    }
                    if let EnemyKind::Tanker { cargo } = e.kind {
                        self.split_tanker(e.lane, e.y, cargo);
                    }
                }
            }

            // 2. Check collision with enemy shots (shooting down enemy pinwheels!)
            if !remove_shot {
                if let Some(esi) = self
                    .enemy_shots
                    .iter()
                    .position(|es| es.lane == shot.lane && (es.y - shot.y).abs() <= 10.0)
                {
                    let es = self.enemy_shots.swap_remove(esi);
                    remove_shot = true;
                    self.explosions.push(Explosion {
                        lane: es.lane,
                        y: es.y,
                        age: 0,
                        max_age: 10,
                        color: Color::White,
                        score_popup: None,
                    });
                    if !self.is_attract() {
                        audio.play(SoundEffect::EnemyExplode);
                    }
                }
            }

            // 3. Check collision with lane Spike (`LIFECT`: push spike back + 1 pt!)
            if !remove_shot {
                let spike_y = self.cur_player().spikes[shot.lane];
                if spike_y > 0.0 && shot.y >= spike_y {
                    let new_tip = spike_y + 14.0;
                    self.cur_player_mut().spikes[shot.lane] = if new_tip >= BOTTOM_Y - 4.0 {
                        0.0
                    } else {
                        new_tip
                    };
                    self.add_score(1, audio);
                    if !self.is_attract() {
                        audio.play(SoundEffect::SpikeHit);
                    }
                    self.player_shots[i].hits_remaining =
                        self.player_shots[i].hits_remaining.saturating_sub(1);
                    if self.player_shots[i].hits_remaining == 0 {
                        remove_shot = true;
                    }
                }
            }

            if remove_shot {
                self.player_shots.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn update_enemies(&mut self, audio: &AudioEngine) {
        let num_lanes = self.well.num_lanes;
        let open = self.well.def.open;
        let pulsing_now = self.pulsar_phase >= 176;
        let mut pending_splits: Vec<(usize, f32, u8)> = Vec::new();
        let mut player_killed = false;

        let mut i = 0;
        while i < self.enemies.len() {
            let mut remove_enemy = false;

            // Handle tumbling flip animation between lanes
            if self.enemies[i].flip_dir != 0 {
                self.enemies[i].flip_progress += 0.12;
                if self.enemies[i].flip_progress >= 1.0 {
                    let dir = self.enemies[i].flip_dir;
                    let cur = self.enemies[i].lane;
                    let next = if open {
                        (cur as i32 + dir as i32).clamp(0, num_lanes as i32 - 1) as usize
                    } else {
                        (cur as i32 + dir as i32).rem_euclid(num_lanes as i32) as usize
                    };
                    self.enemies[i].lane = next;
                    self.enemies[i].flip_dir = 0;
                    self.enemies[i].flip_progress = 0.0;
                    self.enemies[i].flip_cooldown = 18 + self.rng.range(26) as u16;
                }
                i += 1;
                continue;
            }

            if self.enemies[i].flip_cooldown > 0 {
                self.enemies[i].flip_cooldown -= 1;
            }

            let kind = self.enemies[i].kind;
            match kind {
                EnemyKind::Flipper => {
                    if self.enemies[i].capturing {
                        // Dragging captured player down into the well!
                        self.enemies[i].y += 2.2;
                        self.claw_y = self.enemies[i].y;
                        if self.claw_y >= RIM_Y + 48.0 {
                            player_killed = true;
                        }
                    } else if self.enemies[i].y > RIM_Y {
                        self.enemies[i].y = (self.enemies[i].y - self.enemies[i].speed).max(RIM_Y);
                        if self.enemies[i].can_flip_in_well
                            && self.enemies[i].flip_cooldown == 0
                            && self.enemies[i].y < BOTTOM_Y - 30.0
                            && self.rng.chance(1, 35)
                        {
                            let dir = if self.rng.chance(1, 2) { 1 } else { -1 };
                            if !open
                                || (dir > 0 && self.enemies[i].lane + 1 < num_lanes)
                                || (dir < 0 && self.enemies[i].lane > 0)
                            {
                                self.enemies[i].flip_dir = dir;
                                self.enemies[i].flip_progress = 0.0;
                            }
                        }
                    } else {
                        // On the rim! Hunt the player claw by flipping lane-to-lane
                        if self.enemies[i].lane == self.claw_lane && self.claw_alive && !self.claw_captured {
                            self.enemies[i].capturing = true;
                            self.claw_captured = true;
                        } else if self.enemies[i].flip_cooldown == 0 {
                            let dir = self.shortest_lane_dir(self.enemies[i].lane, self.claw_lane);
                            if dir != 0 {
                                self.enemies[i].flip_dir = dir;
                                self.enemies[i].flip_progress = 0.0;
                            }
                        }
                    }
                }

                EnemyKind::Tanker { cargo } => {
                    self.enemies[i].y -= self.enemies[i].speed;
                    if self.enemies[i].y <= RIM_Y + 4.0 {
                        // Tanker splits automatically at rim!
                        pending_splits.push((self.enemies[i].lane, RIM_Y + 12.0, cargo));
                        remove_enemy = true;
                    }
                }

                EnemyKind::Spiker {
                    turning_y,
                    retreating,
                } => {
                    let lane = self.enemies[i].lane;
                    if !retreating {
                        self.enemies[i].y -= self.enemies[i].speed;
                        // Extend spike up to the spiker's current position
                        let cur_spike = self.cur_player().spikes[lane];
                        if cur_spike == 0.0 || self.enemies[i].y < cur_spike {
                            self.cur_player_mut().spikes[lane] = self.enemies[i].y.max(RIM_Y + 28.0);
                        }
                        if self.enemies[i].y <= turning_y {
                            self.enemies[i].kind = EnemyKind::Spiker {
                                turning_y,
                                retreating: true,
                            };
                            // Fire a shot upon turning around
                            self.try_fire_enemy_shot(lane, self.enemies[i].y, audio);
                        }
                    } else {
                        self.enemies[i].y += self.enemies[i].speed * 0.9;
                        if self.enemies[i].y >= BOTTOM_Y {
                            // Spiker turns into a Flipper when returning to bottom if wave still active
                            self.enemies[i].kind = EnemyKind::Flipper;
                            self.enemies[i].y = BOTTOM_Y - 2.0;
                            self.enemies[i].speed = self.wave_cfg.invader_speed;
                        }
                    }
                }

                EnemyKind::Fuseball {
                    mut rail,
                    mut shift_dir,
                    mut shift_t,
                } => {
                    if shift_dir != 0 {
                        shift_t += 0.14;
                        if shift_t >= 1.0 {
                            let next_rail = if open {
                                (rail as i32 + shift_dir as i32).clamp(0, 15) as usize
                            } else {
                                (rail as i32 + shift_dir as i32).rem_euclid(16) as usize
                            };
                            rail = next_rail;
                            shift_dir = 0;
                            shift_t = 0.0;
                        }
                    } else {
                        // Crawl up toward rim (or bounce back down if shot-dodging)
                        if self.enemies[i].y > RIM_Y {
                            self.enemies[i].y =
                                (self.enemies[i].y - self.enemies[i].speed).max(RIM_Y);
                            if self.rng.chance(1, 24) {
                                let d = if self.rng.chance(1, 2) { 1 } else { -1 };
                                if !open || (d > 0 && rail < 15) || (d < 0 && rail > 0) {
                                    shift_dir = d;
                                    shift_t = 0.0;
                                }
                            }
                        } else {
                            // At rim: chase the player along the rim rails!
                            let (cr0, cr1) = self.well.lane_rails(self.claw_lane);
                            if (rail == cr0 || rail == cr1) && self.claw_alive {
                                player_killed = true;
                            } else if self.rng.chance(1, 10) {
                                let target_rail = cr0;
                                let d = self.shortest_lane_dir(
                                    rail.min(num_lanes - 1),
                                    target_rail.min(num_lanes - 1),
                                );
                                if d != 0 {
                                    shift_dir = d;
                                    shift_t = 0.0;
                                }
                            }
                        }
                    }
                    self.enemies[i].lane = rail.min(num_lanes - 1);
                    self.enemies[i].kind = EnemyKind::Fuseball {
                        rail,
                        shift_dir,
                        shift_t,
                    };
                }

                EnemyKind::Pulsar => {
                    if self.enemies[i].y > RIM_Y + 4.0 {
                        self.enemies[i].y =
                            (self.enemies[i].y - self.enemies[i].speed).max(RIM_Y + 4.0);
                    }
                    // Electrified Pulsar zaps player if in the same lane!
                    if pulsing_now
                        && self.enemies[i].y <= 185.0
                        && self.enemies[i].lane == self.claw_lane
                        && self.claw_alive
                    {
                        player_killed = true;
                    }
                    // When NOT pulsing, Pulsar flips toward player
                    if !pulsing_now && self.enemies[i].flip_cooldown == 0 && self.rng.chance(1, 22)
                    {
                        let dir = self.shortest_lane_dir(self.enemies[i].lane, self.claw_lane);
                        if dir != 0 {
                            self.enemies[i].flip_dir = dir;
                            self.enemies[i].flip_progress = 0.0;
                        }
                    }
                }
            }

            // Enemy firing check (Flippers, Tankers, and high-wave Pulsars)
            if !remove_enemy && !self.enemies[i].capturing {
                let can_fire = match self.enemies[i].kind {
                    EnemyKind::Flipper | EnemyKind::Tanker { .. } => true,
                    EnemyKind::Pulsar => self.wave_cfg.pulsar_fire,
                    _ => false,
                };
                if can_fire && self.enemies[i].y > RIM_Y + 32.0 {
                    if self.enemies[i].fire_timer > 0 {
                        self.enemies[i].fire_timer -= 1;
                    } else {
                        self.enemies[i].fire_timer = self.wave_cfg.fire_interval;
                        let lane = self.enemies[i].lane;
                        let ey = self.enemies[i].y;
                        self.try_fire_enemy_shot(lane, ey, audio);
                    }
                }
            }

            if remove_enemy {
                self.enemies.swap_remove(i);
            } else {
                i += 1;
            }
        }

        for (lane, y, cargo) in pending_splits {
            self.split_tanker(lane, y, cargo);
        }

        if player_killed {
            self.kill_player(audio);
        }
    }

    fn try_fire_enemy_shot(&mut self, lane: usize, y: f32, audio: &AudioEngine) {
        if self.enemy_shots.len() >= self.wave_cfg.max_enemy_shots || !self.claw_alive {
            return;
        }
        self.enemy_shots.push(EnemyShot {
            lane,
            y,
            speed: self.wave_cfg.enemy_shot_speed,
        });
        if !self.is_attract() {
            audio.play(SoundEffect::EnemyFire);
        }
    }

    fn update_enemy_shots(&mut self, audio: &AudioEngine) {
        let mut player_hit = false;
        let mut i = 0;
        while i < self.enemy_shots.len() {
            self.enemy_shots[i].y -= self.enemy_shots[i].speed;
            if self.enemy_shots[i].y <= RIM_Y + 4.0 {
                if self.enemy_shots[i].lane == self.claw_lane && self.claw_alive {
                    player_hit = true;
                }
                self.enemy_shots.swap_remove(i);
            } else {
                i += 1;
            }
        }
        if player_hit {
            self.kill_player(audio);
        }
    }

    fn update_explosions(&mut self) {
        for ex in &mut self.explosions {
            ex.age += 1;
        }
        self.explosions.retain(|ex| ex.age < ex.max_age);
    }

    fn finish_life_lost(&mut self, audio: &AudioEngine) {
        // Put surviving enemies back into the wave's remaining spawn budget (classic Tempest!)
        let surviving = self.enemies.len();
        let total_cap = self.wave_cfg.total_enemies;
        {
            let p = self.cur_player_mut();
            p.lives = p.lives.saturating_sub(1);
            p.remaining_to_spawn = (p.remaining_to_spawn + surviving).min(total_cap);
        }
        self.highscores.record_wave(self.cur_player().wave);

        // In 2-player mode, alternate to the other player if they still have lives
        if self.num_players == 2 {
            let other = 1 - self.active_player;
            if self.players[other].lives > 0 {
                self.active_player = other;
                self.state = GameState::PlayerSwitch;
                self.state_timer = 0;
                return;
            }
        }

        if self.cur_player().lives > 0 {
            let w = self.cur_player().wave;
            self.well = Well::for_wave_pack(w, self.settings.expanded_32_wells);
            self.palette = palette_for_wave(w);
            self.wave_cfg = WaveConfig::for_wave(w, self.settings.difficulty);
            self.reset_entities_for_life(audio);
            self.well.eye_y = self.well.rest_eye_y();
            self.state = GameState::Playing;
        } else {
            // Game Over! Check if P1 or P2 qualified for High Score Table
            for idx in 0..self.num_players {
                if self.highscores.qualifies(self.players[idx].score).is_some() {
                    self.initials_player = idx;
                    self.initials_buf = ['A', 'A', 'A'];
                    self.initials_pos = 0;
                    self.initials_rotary_accum = 0.0;
                    self.state = GameState::EnterInitials;
                    self.state_timer = 0;
                    return;
                }
            }
            self.state = GameState::AttractHighScores;
            self.state_timer = 0;
        }
    }

    // ========================================================================
    // Quadrascan Vector Rendering
    // ========================================================================

    pub fn render(&self, fb: &mut Framebuffer) {
        fb.clear();

        match self.state {
            GameState::AttractLogoBox => self.render_attract_logo_box(fb),
            GameState::AttractLogoZoom => self.render_attract_logo_zoom(fb),
            GameState::AttractHighScores => self.render_high_scores(fb),
            GameState::RateSelect => self.render_rate_select(fb),
            GameState::PlayerSwitch => self.render_player_switch(fb),
            GameState::EnterInitials => self.render_enter_initials(fb),
            GameState::AttractDemo
            | GameState::WaveZoomIn
            | GameState::Playing
            | GameState::PlayerDying
            | GameState::TubeWarp => {
                self.render_playfield(fb);
            }
            GameState::OptionsMenu => self.render_options_menu(fb),
            GameState::SpinnerSetup => self.render_spinner_setup(fb),
            GameState::ControlRemap => self.render_control_remap(fb),
            GameState::SelfTest => self.render_selftest(fb),
        }

        if self.paused && !self.is_attract() && !self.is_menu() {
            fb.draw_text_centered("PAUSED", 0.0, 60.0, 1.8, Color::White, 1.3);
            fb.draw_text_centered("P: RESUME   O: OPTIONS", 0.0, -20.0, 0.82, Color::Yellow, 1.0);
        }

        fb.resolve();

        // Authentic 2-Player Cocktail tabletop 180-degree screen flip (`COCFLI`)
        if self.settings.cocktail_mode
            && self.num_players == 2
            && self.active_player == 1
            && !self.is_attract()
            && !self.is_menu()
        {
            fb.rotate_180();
        }
    }

    fn render_starfield(&self, fb: &mut Framebuffer, intensity: f32) {
        for st in &self.stars {
            let scale = 1.0 / st.depth.max(0.08);
            let vx = st.x * 160.0 * scale;
            let vz = st.z * 210.0 * scale;
            if vx.abs() <= 510.0 && vz.abs() <= 660.0 {
                let b = (1.1 - st.depth).clamp(0.25, 1.0) * intensity;
                fb.draw_vg_dot(vx, vz, st.color, b);
            }
        }
    }

    fn render_attract_logo_box(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.7);
        // Rainbow shrinking boxes (`ALSCO2.MAC:BOXPRO`)
        let mut d = self.logo_near;
        let mut step = 0usize;
        while d <= self.logo_far {
            let s = 42.0 / d.max(12.0);
            let mx = 460.0 * s;
            let my = 520.0 * s;
            let col = if step == 0 {
                Color::White
            } else {
                Color::rainbow((d as usize / 6) + (self.frame as usize / 4))
            };
            let inten = if step == 0 { 1.15 } else { 0.7 };
            fb.draw_vg_line(-mx, -my, mx, -my, col, inten);
            fb.draw_vg_line(mx, -my, mx, my, col, inten);
            fb.draw_vg_line(mx, my, -mx, my, col, inten);
            fb.draw_vg_line(-mx, my, -mx, -my, col, inten);
            d += 6.0;
            step += 1;
        }
        self.render_attract_footer(fb);
    }

    fn render_attract_logo_zoom(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.85);
        // Approaching 3D rainbow TEMPEST logo (`ALSCO2.MAC:LOGPRO`)
        let mut d = self.logo_far;
        while d >= self.logo_near {
            let s = 44.0 / d.max(20.0);
            let is_front = (d - self.logo_near).abs() < 3.0;
            let col = if is_front {
                Color::White
            } else {
                Color::rainbow((d as usize / 5) + (self.frame as usize / 6))
            };
            let inten = if is_front { 1.25 } else { 0.65 };
            fb.draw_tempest_logo(s * 0.84, 60.0, col, inten);
            d -= 4.0;
        }

        // Subtle preview of the iconic Circle web underneath once zoomed in
        if self.logo_near < 65.0 {
            let circle = Well::from_id(0);
            circle.draw_mini_preview(fb, 0.0, -145.0, 145.0, Color::Blue);
            fb.draw_text_centered("1981 ATARI ARCADE", 0.0, -340.0, 0.85, Color::Turquoise, 0.95);
        }

        self.render_attract_footer(fb);
    }

    fn render_attract_footer(&self, fb: &mut Framebuffer) {
        self.render_top_scores(fb);
        if (self.frame / 22) % 2 == 0 {
            fb.draw_text_centered("PRESS ENTER OR 1P / 2P", 0.0, -455.0, 0.95, Color::Yellow, 1.15);
        }
        fb.draw_text_centered(
            "ARROWS/SPINNER MOVE  SPACE FIRE  SHIFT ZAP",
            0.0,
            -530.0,
            0.62,
            Color::Green,
            0.85,
        );
        let rot_label = if self.pad_connected {
            if self.rotary_enabled || self.settings.spinner_mode == SpinnerMode::AlwaysOn {
                "FIGHTBOX R5 READY   O/B9: OPTIONS   F11: FULL"
            } else {
                "USB PAD DETECTED   B0/B8: PLAY   O/B9: OPTIONS"
            }
        } else if self.rotary_enabled {
            "O: OPTIONS   R: SPINNER ON   F11: FULL"
        } else {
            "O: OPTIONS   R: SPINNER OFF   F11: FULL"
        };
        fb.draw_text_centered(rot_label, 0.0, -572.0, 0.54, Color::Turquoise, 0.85);
        fb.draw_text_centered("# 1981 ATARI", 0.0, -630.0, 0.75, Color::Blue, 0.9);
    }

    fn render_high_scores(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.6);
        self.render_top_scores(fb);
        fb.draw_tempest_logo(0.45, 340.0, Color::Red, 1.0);
        fb.draw_text_centered("HIGH SCORES", 0.0, 265.0, 1.25, Color::Green, 1.15);

        for (i, entry) in self.highscores.entries.iter().enumerate() {
            let z = 185.0 - i as f32 * 52.0;
            let col = if i == 0 {
                Color::Yellow
            } else if i < 3 {
                Color::Turquoise
            } else {
                Color::Blue
            };
            let rank = format!("{}", i + 1);
            let score = format!("{:>7}", entry.score);
            let ini = entry.initials_str();
            fb.draw_text(&rank, -260.0, z, 0.95, col, 1.0);
            fb.draw_text(&score, -170.0, z, 0.95, col, 1.0);
            fb.draw_text(&ini, 130.0, z, 0.95, Color::Green, 1.05);
        }

        let bonus_msg = if self.settings.bonus_life_interval == 0 {
            "BONUS LIFE: NONE".to_string()
        } else {
            format!("BONUS LIFE EVERY {}", self.settings.bonus_life_interval)
        };
        fb.draw_text_centered(
            &bonus_msg,
            0.0,
            -275.0,
            0.82,
            Color::Red,
            0.95,
        );
        self.render_attract_footer(fb);
    }

    fn render_options_menu(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.35);
        fb.draw_text_centered("OPTIONS / DIP SWITCHES", 0.0, 585.0, 1.05, Color::Yellow, 1.2);
        fb.draw_vg_line(-450.0, 550.0, 450.0, 550.0, Color::Blue, 0.9);

        let bonus_str = if self.settings.bonus_life_interval == 0 {
            "NONE".to_string()
        } else {
            format!("{}", self.settings.bonus_life_interval)
        };
        let vol_str = if self.settings.muted {
            "MUTED".to_string()
        } else {
            format!("{}%", self.settings.audio_volume)
        };

        let mut rows: Vec<(&str, String)> = vec![
            (
                if self.menu_from_gameplay {
                    "RESUME GAME"
                } else {
                    "BACK TO TITLE"
                },
                String::new(),
            ),
            ("DIFFICULTY", self.settings.difficulty.label().to_string()),
            ("STARTING LIVES", format!("{}", self.settings.starting_lives)),
            ("BONUS LIFE", bonus_str),
            (
                "WAVE UNLOCK",
                if self.settings.unlock_all_waves {
                    "ALL OPEN".to_string()
                } else {
                    "PROGRESSION".to_string()
                },
            ),
            (
                "WELL PACK",
                if self.settings.expanded_32_wells {
                    "EXPANDED 32".to_string()
                } else {
                    "CLASSIC 16".to_string()
                },
            ),
            (
                "FUSEBALL RULE",
                if self.settings.classic_fuseballs {
                    "CLASSIC 1981".to_string()
                } else {
                    "FORGIVING".to_string()
                },
            ),
            (
                "2P COCKTAIL FLIP",
                if self.settings.cocktail_mode {
                    "ON".to_string()
                } else {
                    "OFF".to_string()
                },
            ),
            (
                "CRT PHOSPHOR GLOW",
                if self.settings.glow_enabled {
                    "ON".to_string()
                } else {
                    "OFF".to_string()
                },
            ),
            (
                "BEAM BRIGHTNESS",
                self.settings.beam_brightness.label().to_string(),
            ),
            ("AUDIO VOLUME", vol_str),
            (
                "FULLSCREEN",
                if self.settings.fullscreen {
                    "ON".to_string()
                } else {
                    "OFF".to_string()
                },
            ),
            ("SPINNER CALIBRATION", "SETUP >".to_string()),
            ("BUTTON REMAPPING", "CONFIG >".to_string()),
            ("ATARI SELF-TEST", "DIAG >".to_string()),
            (
                "RESET HIGH SCORES",
                if self.options_confirm_reset_scores {
                    "PRESS ENTER!".to_string()
                } else {
                    "-".to_string()
                },
            ),
            ("RESET DEFAULTS", "-".to_string()),
        ];
        if self.menu_from_gameplay {
            rows.push(("QUIT TO TITLE", String::new()));
        }

        for (i, (label, val)) in rows.iter().enumerate() {
            let z = 500.0 - i as f32 * 56.0;
            let sel = i == self.options_cursor;
            let col = if sel {
                Color::White
            } else if (12..=14).contains(&i) {
                Color::Turquoise
            } else if i >= 15 {
                Color::Red
            } else {
                Color::Green
            };
            let inten = if sel { 1.3 } else { 0.88 };

            if sel {
                fb.draw_vg_line_bold(-455.0, z - 8.0, 455.0, z - 8.0, Color::Yellow, 0.85);
                fb.draw_vg_line_bold(-455.0, z + 28.0, 455.0, z + 28.0, Color::Yellow, 0.85);
                fb.draw_text(">", -445.0, z, 0.68, Color::Yellow, 1.3);
            }
            fb.draw_text(label, -405.0, z, 0.68, col, inten);
            if !val.is_empty() {
                let val_col = if sel { Color::Yellow } else { Color::Turquoise };
                fb.draw_text_right(val, 440.0, z, 0.68, val_col, inten);
            }
        }

        fb.draw_text_centered(
            "UP/DOWN SELECT   LEFT/RIGHT CHANGE   ESC BACK",
            0.0,
            -595.0,
            0.55,
            Color::Blue,
            0.95,
        );
    }

    fn render_spinner_setup(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.35);
        fb.draw_text_centered("SPINNER SETUP / FIGHTBOX R5", 0.0, 600.0, 0.92, Color::Yellow, 1.2);
        fb.draw_vg_line(-450.0, 565.0, 450.0, 565.0, Color::Blue, 0.9);

        // Live 16-lane test circle in upper half so you can feel spinner response immediately!
        let circle = Well::from_id(0);
        let cx = 0.0;
        let cz = 355.0;
        let radius = 150.0;
        circle.draw_mini_preview(fb, cx, cz, radius, Color::Blue);

        // Highlight current test lane and draw live yellow claw on the test circle
        let lane = (self.spinner_test_lane_f.floor() as usize) % 16;
        let (r0, r1) = circle.lane_rails(lane);
        let map_pt = |r: usize, scale: f32| -> (f32, f32) {
            let (wx, wz) = circle.rail_world(r);
            let nx = (wx - 128.0) / 112.0;
            let nz = (wz - 128.0) / 112.0;
            (cx + nx * radius * scale, cz + nz * radius * scale)
        };
        let p0 = map_pt(r0, 1.0);
        let p1 = map_pt(r1, 1.0);
        let b0 = map_pt(r0, 0.35);
        let b1 = map_pt(r1, 0.35);
        fb.draw_vg_line_bold(p0.0, p0.1, p1.0, p1.1, Color::Yellow, 1.3);
        fb.draw_vg_line_bold(p0.0, p0.1, b0.0, b0.1 - radius * 0.12, Color::Yellow, 1.15);
        fb.draw_vg_line_bold(p1.0, p1.1, b1.0, b1.1 - radius * 0.12, Color::Yellow, 1.15);
        let u = ((p1.0 - p0.0) / 8.0, (p1.1 - p0.1) / 8.0);
        let perp = (-u.1, u.0);
        let pose = ((self.spinner_test_lane_f.fract().clamp(0.0, 0.999) * 8.0) as usize).min(7);
        draw_lane_model(fb, p0, u, perp, MODEL_CLAW[pose], Color::Yellow, 1.35, true);

        // Live HID telemetry bar (mouse/spinner X/Y + FightBox R5 USB joystick buttons!)
        let telem = format!(
            "DX:{:+.0}  DY:{:+.0}  TOT X:{:.0} Y:{:.0}",
            self.spinner_last_dx, self.spinner_last_dy, self.spinner_total_dx, self.spinner_total_dy
        );
        fb.draw_text_centered(&telem, 0.0, 175.0, 0.58, Color::Turquoise, 1.0);

        // Live FightBox R5 USB controller & button badges (B0, B1, B2, B3, B8, B9)
        let pad_hdr = if self.pad_connected {
            let short = if self.pad_name.len() > 26 {
                &self.pad_name[..26]
            } else {
                &self.pad_name
            };
            format!("PAD: {short}")
        } else {
            "PAD: NOT DETECTED".to_string()
        };
        fb.draw_text_centered(
            &pad_hdr,
            0.0,
            135.0,
            0.52,
            if self.pad_connected { Color::Green } else { Color::Red },
            0.95,
        );
        const R5_BTNS: [u8; 6] = [0, 1, 2, 3, 8, 9];
        for (idx, &b) in R5_BTNS.iter().enumerate() {
            let bx = -250.0 + idx as f32 * 100.0;
            let active = (self.pad_held_mask & (1u32 << b)) != 0;
            let col = if active { Color::Yellow } else { Color::Blue };
            let inten = if active { 1.4 } else { 0.75 };
            fb.draw_text_centered(&format!("[B{b}]"), bx, 95.0, 0.56, col, inten);
        }

        if self.spinner_calibrating {
            let cal_counts = match self.settings.spinner_axis {
                SpinnerAxis::X => self.spinner_cal_dx.abs(),
                SpinnerAxis::Y => self.spinner_cal_dy.abs(),
                SpinnerAxis::Auto => self.spinner_cal_dx.abs().max(self.spinner_cal_dy.abs()),
            };
            fb.draw_text_centered("AUTO CALIBRATING", 0.0, 35.0, 1.25, Color::Yellow, 1.3);
            fb.draw_text_centered(
                "SPIN KNOB 1 FULL TURN CLOCKWISE",
                0.0,
                -45.0,
                0.78,
                Color::White,
                1.15,
            );
            fb.draw_text_centered(
                "THEN PRESS FIRE OR ENTER",
                0.0,
                -105.0,
                0.78,
                Color::Green,
                1.15,
            );
            fb.draw_text_centered(
                &format!("MEASURED PULSES: {:.0}", cal_counts),
                0.0,
                -210.0,
                1.0,
                Color::Turquoise,
                1.25,
            );
            fb.draw_text_centered("PRESS ESC TO CANCEL", 0.0, -320.0, 0.68, Color::Red, 0.95);
            return;
        }

        if let Some((ref msg, _)) = self.spinner_status_msg {
            fb.draw_text_centered(msg, 0.0, 58.0, 0.68, Color::Yellow, 1.25);
        }

        let sens_str = format!(
            "{:.4} ({}/REV)",
            self.settings.spinner_sensitivity,
            self.settings.estimated_counts_per_rev()
        );
        let rows: [(&str, String); 6] = [
            ("1-TURN AUTO CALIBRATE", "START >".to_string()),
            ("SPINNER MODE", self.settings.spinner_mode.label().to_string()),
            ("SPINNER AXIS", self.settings.spinner_axis.label().to_string()),
            ("SENSITIVITY", sens_str),
            (
                "INVERT DIRECTION",
                if self.settings.spinner_invert {
                    "YES".to_string()
                } else {
                    "NO".to_string()
                },
            ),
            ("BACK TO OPTIONS", String::new()),
        ];

        for (i, (label, val)) in rows.iter().enumerate() {
            let z = 15.0 - i as f32 * 82.0;
            let sel = i == self.spinner_cursor;
            let col = if sel {
                Color::White
            } else if i == 0 {
                Color::Yellow
            } else {
                Color::Green
            };
            let inten = if sel { 1.3 } else { 0.9 };
            if sel {
                fb.draw_vg_line_bold(-455.0, z - 12.0, 455.0, z - 12.0, Color::Yellow, 0.85);
                fb.draw_vg_line_bold(-455.0, z + 36.0, 455.0, z + 36.0, Color::Yellow, 0.85);
                fb.draw_text(">", -445.0, z, 0.85, Color::Yellow, 1.3);
            }
            fb.draw_text(label, -405.0, z, 0.78, col, inten);
            if !val.is_empty() {
                fb.draw_text_right(
                    val,
                    440.0,
                    z,
                    0.74,
                    if sel { Color::Yellow } else { Color::Turquoise },
                    inten,
                );
            }
        }

        fb.draw_text_centered(
            "SPIN KNOB TO TEST LIVE   ESC BACK",
            0.0,
            -590.0,
            0.62,
            Color::Blue,
            0.95,
        );
    }

    fn render_control_remap(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.35);
        fb.draw_text_centered("BUTTON REMAPPING", 0.0, 585.0, 1.15, Color::Yellow, 1.2);
        fb.draw_vg_line(-450.0, 550.0, 450.0, 550.0, Color::Blue, 0.9);
        fb.draw_text_centered(
            "BIND FIGHTBOX R5 SANWA OR CUSTOM KEYS",
            0.0,
            490.0,
            0.62,
            Color::Turquoise,
            0.95,
        );

        let fmt = |b: Option<BindableInput>, def: &str| -> String {
            match b {
                Some(x) => x.label(),
                None => format!("DEFAULT ({def})"),
            }
        };

        let rows: [(&str, String); 7] = [
            ("FIRE", fmt(self.settings.bind_fire, "SPACE / B0 / B2")),
            ("SUPERZAPPER", fmt(self.settings.bind_superzapper, "SHIFT / B1 / B3")),
            ("START 1P", fmt(self.settings.bind_start_1p, "ENTER / B8")),
            ("START 2P", fmt(self.settings.bind_start_2p, "2")),
            ("PAUSE", fmt(self.settings.bind_pause, "P / B8")),
            ("CLEAR CUSTOM BINDS", String::new()),
            ("BACK TO OPTIONS", String::new()),
        ];

        for (i, (label, val)) in rows.iter().enumerate() {
            let z = 360.0 - i as f32 * 92.0;
            let sel = i == self.remap_cursor;
            let waiting = sel && self.remap_waiting;
            let col = if waiting {
                Color::Red
            } else if sel {
                Color::White
            } else if i == 5 {
                Color::Red
            } else {
                Color::Green
            };
            let inten = if sel { 1.3 } else { 0.9 };
            if sel {
                fb.draw_vg_line_bold(-455.0, z - 12.0, 455.0, z - 12.0, Color::Yellow, 0.85);
                fb.draw_vg_line_bold(-455.0, z + 38.0, 455.0, z + 38.0, Color::Yellow, 0.85);
                fb.draw_text(">", -445.0, z, 0.85, Color::Yellow, 1.3);
            }
            fb.draw_text(label, -405.0, z, 0.82, col, inten);
            if waiting {
                if (self.frame / 10) % 2 == 0 {
                    fb.draw_text_right("PRESS BUTTON...", 440.0, z, 0.78, Color::Yellow, 1.35);
                }
            } else if !val.is_empty() {
                fb.draw_text_right(
                    &val,
                    440.0,
                    z,
                    0.72,
                    if sel { Color::Yellow } else { Color::Turquoise },
                    inten,
                );
            }
        }

        fb.draw_text_centered(
            "PRESS ENTER TO BIND   ESC CANCEL / BACK",
            0.0,
            -580.0,
            0.6,
            Color::Blue,
            0.95,
        );
    }

    /// Authentic Atari Self-Test Diagnostic Screens (`ALVROM.MAC`: `INTEST`, `HATCH`, `CHEKER` + Dual-POKEY).
    fn render_selftest(&self, fb: &mut Framebuffer) {
        let title = match self.selftest_page {
            0 => "SELF-TEST 1/4: COLOR BARS (INTEST)",
            1 => "SELF-TEST 2/4: CROSSHATCH (HATCH)",
            2 => "SELF-TEST 3/4: GRID (CHEKER)",
            _ => "SELF-TEST 4/4: DUAL-POKEY AUDIO",
        };
        fb.draw_text_centered(title, 0.0, 610.0, 0.72, Color::White, 1.15);

        match self.selftest_page {
            // Page 0: INTEST — 6 intensity levels across all 7 Quadrascan colors (`ALVROM.MAC:195-240`)
            0 => {
                let mx = 470.0;
                let my = 520.0;
                fb.draw_vg_line(-mx, -my, mx, -my, Color::White, 0.9);
                fb.draw_vg_line(mx, -my, mx, my, Color::White, 0.9);
                fb.draw_vg_line(mx, my, -mx, my, Color::White, 0.9);
                fb.draw_vg_line(-mx, my, -mx, -my, Color::White, 0.9);

                const GROUPS: [(Color, &str, f32, f32); 7] = [
                    (Color::Red, "RED", -310.0, 320.0),
                    (Color::Blue, "BLUE", 0.0, 320.0),
                    (Color::Green, "GREEN", 310.0, 320.0),
                    (Color::Yellow, "YELLOW", -310.0, -40.0),
                    (Color::Turquoise, "TURQ", 0.0, -40.0),
                    (Color::Purple, "PURPLE", 310.0, -40.0),
                    (Color::White, "WHITE", 0.0, -340.0),
                ];
                for &(col, name, cx, top_z) in &GROUPS {
                    fb.draw_text_centered(name, cx, top_z + 32.0, 0.65, col, 1.0);
                    for lvl in 0..6 {
                        let inten = 0.25 + (lvl as f32) * 0.21;
                        let z = top_z - lvl as f32 * 24.0;
                        fb.draw_vg_line_bold(cx - 110.0, z, cx + 110.0, z, col, inten);
                    }
                }
            }

            // Page 1: HATCH — Atari linearity/convergence starburst & alphabet (`ALVROM.MAC:247-267`)
            1 => {
                let mx = 460.0;
                let my = 500.0;
                fb.draw_vg_line(-mx, -my, mx, -my, Color::White, 0.9);
                fb.draw_vg_line(mx, -my, mx, my, Color::White, 0.9);
                fb.draw_vg_line(mx, my, -mx, my, Color::White, 0.9);
                fb.draw_vg_line(-mx, my, -mx, -my, Color::White, 0.9);

                let pts: [(f32, f32); 13] = [
                    (-mx, -my),
                    (mx, my * 0.5),
                    (mx / 3.0, my),
                    (-mx, 0.0),
                    (mx / 3.0, -my),
                    (mx, -my * 0.5),
                    (-mx, my),
                    (mx, my),
                    (-mx, -my * 0.5),
                    (-mx / 3.0, -my),
                    (mx, 0.0),
                    (-mx / 3.0, my),
                    (-mx, my * 0.5),
                ];
                for w in pts.windows(2) {
                    fb.draw_vg_line(w[0].0, w[0].1, w[1].0, w[1].1, Color::Turquoise, 0.72);
                }
                fb.draw_text_centered("ABCDEFGHIJKLM", 0.0, -260.0, 0.85, Color::Green, 1.1);
                fb.draw_text_centered("NOPQRSTUVWXYZ", 0.0, -320.0, 0.85, Color::Green, 1.1);
                fb.draw_text_centered("0123456789 - #", 0.0, -380.0, 0.85, Color::Yellow, 1.1);
            }

            // Page 2: CHEKER — 11x15 alignment grid (`ALVROM.MAC:274-293`)
            2 => {
                let mx = 460.0;
                let my = 500.0;
                for row in 0..15 {
                    let z = -my + (row as f32) * (2.0 * my / 14.0);
                    fb.draw_vg_line(-mx, z, mx, z, Color::White, 0.75);
                }
                for col in 0..11 {
                    let x = -mx + (col as f32) * (2.0 * mx / 10.0);
                    fb.draw_vg_line(x, -my, x, my, Color::White, 0.75);
                }
            }

            // Page 3: Dual-POKEY Sound Test
            _ => {
                fb.draw_text_centered(
                    "ATARI DUAL-POKEY 54KHZ SYNTH",
                    0.0,
                    470.0,
                    0.75,
                    Color::Turquoise,
                    1.0,
                );
                for (i, &(name, _)) in SELFTEST_SOUNDS.iter().enumerate() {
                    let z = 370.0 - i as f32 * 64.0;
                    let sel = i == self.selftest_sfx_idx;
                    if sel {
                        fb.draw_vg_line_bold(-380.0, z - 8.0, 380.0, z - 8.0, Color::Yellow, 0.9);
                        fb.draw_vg_line_bold(-380.0, z + 30.0, 380.0, z + 30.0, Color::Yellow, 0.9);
                        fb.draw_text(">", -365.0, z, 0.75, Color::Yellow, 1.3);
                    }
                    fb.draw_text(
                        &format!("{:02}  {}", i + 1, name),
                        -320.0,
                        z,
                        0.75,
                        if sel { Color::White } else { Color::Green },
                        if sel { 1.3 } else { 0.88 },
                    );
                }
                fb.draw_text_centered(
                    "LEFT/RIGHT SELECT SFX   FIRE/ENTER PLAY",
                    0.0,
                    -535.0,
                    0.56,
                    Color::Yellow,
                    1.0,
                );
            }
        }

        fb.draw_text_centered(
            "UP/DOWN SWITCH TEST   ESC BACK TO OPTIONS",
            0.0,
            -600.0,
            0.55,
            Color::Blue,
            0.95,
        );
    }

    fn render_rate_select(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.45);
        self.render_top_scores(fb);

        let pl_title = format!("PLAYER {}", self.active_player + 1);
        fb.draw_text_centered(&pl_title, 0.0, 445.0, 1.1, Color::Yellow, 1.15);
        fb.draw_text_centered("RATE YOURSELF", 0.0, 380.0, 1.25, Color::Red, 1.15);
        fb.draw_text_centered(
            "ROTATE TO SELECT  PRESS FIRE TO START",
            0.0,
            310.0,
            0.66,
            Color::Green,
            0.95,
        );

        fb.draw_text("NOVICE", -430.0, 235.0, 0.72, Color::Turquoise, 0.9);
        fb.draw_text_right("EXPERT", 430.0, 235.0, 0.72, Color::Red, 0.9);

        // Column headers on left
        fb.draw_text("LEVEL", -475.0, 140.0, 0.65, Color::Green, 0.95);
        fb.draw_text("HOLE", -475.0, 0.0, 0.65, Color::Blue, 0.95);
        fb.draw_text("BONUS", -475.0, -145.0, 0.65, Color::Red, 0.95);

        // 5 visible starting level columns (matching `RQRDSP` in `ALSCO2.MAC:1131-1177`)
        const COL_XS: [f32; 5] = [-265.0, -120.0, 25.0, 170.0, 315.0];
        for slot in 0..5 {
            let idx = self.rate_scroll + slot;
            if idx > self.rate_max_idx || idx >= SKILL_LEVELS.len() {
                continue;
            }
            let cx = COL_XS[slot];
            let wave = SKILL_LEVELS[idx];
            let bonus = SKILL_BONUSES[idx];
            let selected = idx == self.rate_cursor;

            // Level #
            fb.draw_text_centered(
                &format!("{wave}"),
                cx,
                140.0,
                0.95,
                if selected { Color::White } else { Color::Green },
                if selected { 1.3 } else { 0.95 },
            );

            // Miniature 3D well preview colored by authentic wave color tier!
            let preview_well = Well::for_wave_pack(wave, self.settings.expanded_32_wells);
            let tier_col = match ((wave - 1) / 16) % 6 {
                0 => Color::Blue,
                1 => Color::Red,
                2 => Color::Yellow,
                3 => Color::Turquoise,
                4 => Color::White, // Invisible wave previewed in white
                _ => Color::Green,
            };
            preview_well.draw_mini_preview(fb, cx, 12.0, 50.0, tier_col);

            // Bonus score
            let bonus_str = if bonus == 0 {
                "0".to_string()
            } else {
                format!("{bonus}")
            };
            fb.draw_text_centered(
                &bonus_str,
                cx,
                -145.0,
                0.68,
                if selected { Color::Yellow } else { Color::Red },
                if selected { 1.2 } else { 0.9 },
            );

            // White selection box around chosen column (`DOBOX`)
            if selected {
                let bx0 = cx - 64.0;
                let bx1 = cx + 64.0;
                let bz0 = -175.0;
                let bz1 = 190.0;
                fb.draw_vg_line_bold(bx0, bz0, bx1, bz0, Color::White, 1.15);
                fb.draw_vg_line_bold(bx1, bz0, bx1, bz1, Color::White, 1.15);
                fb.draw_vg_line_bold(bx1, bz1, bx0, bz1, Color::White, 1.15);
                fb.draw_vg_line_bold(bx0, bz1, bx0, bz0, Color::White, 1.15);
            }
        }

        let secs = self.rate_countdown_frames.div_ceil(60);
        fb.draw_text_centered(
            &format!("TIME  {secs}"),
            0.0,
            -310.0,
            1.15,
            if secs <= 3 { Color::Red } else { Color::Yellow },
            1.2,
        );
        fb.draw_text_centered(
            "COMPLETE FIRST LEVEL TO EARN BONUS",
            0.0,
            -420.0,
            0.65,
            Color::Turquoise,
            0.85,
        );
    }

    fn render_player_switch(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.7);
        self.render_top_scores(fb);
        fb.draw_text_centered(
            &format!("PLAY PLAYER {}", self.active_player + 1),
            0.0,
            40.0,
            1.45,
            Color::Yellow,
            1.25,
        );
        fb.draw_text_centered(
            &format!("LEVEL {}", self.cur_player().wave),
            0.0,
            -45.0,
            1.05,
            Color::Green,
            1.05,
        );
    }

    fn render_enter_initials(&self, fb: &mut Framebuffer) {
        self.render_starfield(fb, 0.55);
        self.render_top_scores(fb);
        fb.draw_text_centered("GREAT SCORE", 0.0, 320.0, 1.35, Color::Yellow, 1.25);
        fb.draw_text_centered(
            &format!("PLAYER {}", self.initials_player + 1),
            0.0,
            240.0,
            1.0,
            Color::Turquoise,
            1.05,
        );
        fb.draw_text_centered(
            &format!("{}", self.players[self.initials_player].score),
            0.0,
            170.0,
            1.2,
            Color::Green,
            1.15,
        );
        fb.draw_text_centered("ENTER YOUR INITIALS", 0.0, 70.0, 0.95, Color::Red, 1.0);

        for i in 0..3 {
            let cx = (i as f32 - 1.0) * 110.0;
            let active = i == self.initials_pos;
            let ch = self.initials_buf[i];
            let s = ch.to_string();
            let col = if active { Color::White } else { Color::Yellow };
            if !active || (self.frame / 10) % 2 == 0 {
                fb.draw_text_centered(&s, cx, -55.0, 2.2, col, 1.3);
            }
            fb.draw_vg_line_bold(cx - 32.0, -75.0, cx + 32.0, -75.0, col, 1.0);
        }

        fb.draw_text_centered(
            "LEFT/RIGHT OR SPINNER TO CHOOSE",
            0.0,
            -220.0,
            0.7,
            Color::Turquoise,
            0.9,
        );
        fb.draw_text_centered(
            "FIRE OR ENTER TO CONFIRM",
            0.0,
            -270.0,
            0.7,
            Color::Green,
            0.9,
        );
    }

    fn render_top_scores(&self, fb: &mut Framebuffer) {
        // Player 1 score (top-left)
        let p1_score = format!("{:06}", self.players[0].score);
        let p1_col = if self.active_player == 0 || self.is_attract() {
            Color::Green
        } else {
            Color::Blue
        };
        fb.draw_text(&p1_score, -460.0, 600.0, 1.1, p1_col, 1.1);

        // High score (top-center)
        let top = self
            .highscores
            .top_score()
            .max(self.players[0].score)
            .max(self.players[1].score);
        fb.draw_text_centered(&format!("{top:06}"), 0.0, 605.0, 0.95, Color::Blue, 1.0);

        // Player 2 score (top-right, shown in 2P mode)
        if self.num_players == 2 {
            let p2_score = format!("{:06}", self.players[1].score);
            let p2_col = if self.active_player == 1 {
                Color::Green
            } else {
                Color::Blue
            };
            fb.draw_text_right(&p2_score, 460.0, 600.0, 1.1, p2_col, 1.1);
        }

        // Active player's life icons & current wave number
        if !self.is_attract() {
            let lives = self.cur_player().lives;
            for l in 0..lives.min(MAX_LIVES) {
                let lx = -438.0 + l as f32 * 36.0;
                draw_life_icon(fb, lx, 565.0, 3.6, self.palette.claw);
            }
            fb.draw_text_centered(
                &format!("{}", self.cur_player().wave),
                0.0,
                548.0,
                0.85,
                self.palette.text,
                1.0,
            );
            // Superzapper indicator (top-right in 1P mode)
            if self.num_players == 1 {
                let sz = self.cur_player().szap_uses;
                let sz_col = match sz {
                    2 => Color::Yellow,
                    1 => Color::Red,
                    _ => Color::Blue,
                };
                let sz_label = match sz {
                    2 => "ZAP FULL",
                    1 => "ZAP X1",
                    _ => "ZAP OUT",
                };
                fb.draw_text_right(sz_label, 460.0, 605.0, 0.72, sz_col, 0.95);
            }
        }
    }

    fn render_playfield(&self, fb: &mut Framebuffer) {
        if matches!(self.state, GameState::WaveZoomIn | GameState::TubeWarp) {
            self.render_starfield(fb, 0.95);
        } else {
            self.render_starfield(fb, 0.28);
        }

        self.render_top_scores(fb);
        self.render_well(fb);
        self.render_spikes(fb);
        self.render_nymphs(fb);
        self.render_enemies(fb);
        self.render_shots(fb);
        self.render_claw(fb);
        self.render_explosions(fb);

        if self.state == GameState::TubeWarp {
            let has_spikes = self.cur_player().spikes.iter().any(|&s| s > 0.0);
            if has_spikes && (self.frame / 8) % 2 == 0 {
                fb.draw_text_centered("AVOID SPIKES", 0.0, 445.0, 0.95, Color::Green, 1.15);
            } else if self.settings.expanded_32_wells {
                let msgs = crate::expanded_webs::EXPANDED_WAVE_MESSAGES;
                let msg = msgs[self.cur_player().wave % msgs.len()];
                let col = Color::rainbow((self.frame / 4) as usize);
                fb.draw_text_centered(msg, 0.0, 445.0, 1.15, col, 1.3);
            }
            if self.cur_player().pending_start_bonus > 0 {
                fb.draw_text_centered(
                    &format!("BONUS {}", self.cur_player().pending_start_bonus),
                    0.0,
                    -490.0,
                    0.95,
                    Color::Yellow,
                    1.1,
                );
            }
        } else if self.state == GameState::AttractDemo {
            fb.draw_text_centered("GAME OVER", 0.0, 440.0, 1.15, Color::Red, 1.15);
            if (self.frame / 20) % 2 == 0 {
                fb.draw_text_centered("PRESS ENTER TO PLAY", 0.0, -520.0, 0.95, Color::Yellow, 1.15);
            }
        }
    }

    fn render_well(&self, fb: &mut Framebuffer) {
        let pulsing_now = self.pulsar_phase >= 176;
        let mut pulsed_lanes = [false; 16];
        if pulsing_now {
            for e in &self.enemies {
                if matches!(e.kind, EnemyKind::Pulsar) && e.y <= 185.0 && e.flip_dir == 0 {
                    pulsed_lanes[e.lane % 16] = true;
                }
            }
        }

        let (active_r0, active_r1) = self.well.lane_rails(self.claw_lane);
        let default_web_col = if self.szap_flash_timer > 0 {
            Color::rainbow(self.frame as usize)
        } else if self.bonus_flash_timer > 0 {
            Color::rainbow((self.frame / 3) as usize)
        } else {
            self.palette.web
        };

        // Precompute projected rim and bottom rail points
        let mut rim_pts = [None; 16];
        let mut bot_pts = [None; 16];
        for r in 0..16 {
            rim_pts[r] = self.well.project_rail(r, RIM_Y);
            bot_pts[r] = self.well.project_rail(r, BOTTOM_Y);
        }

        // Draw the 16 longitudinal spokes (`DSPWEL`)
        for r in 0..16 {
            let (Some(p_rim), Some(p_bot)) = (rim_pts[r], bot_pts[r]) else {
                continue;
            };
            let is_active_rail = self.claw_alive && (r == active_r0 || r == active_r1);
            // Check if either adjacent lane is electrified by a Pulsar
            let lane_prev = if r == 0 {
                if self.well.def.open { None } else { Some(15) }
            } else {
                Some(r - 1)
            };
            let lane_next = if r < self.well.num_lanes { Some(r) } else { None };
            let is_pulsed = lane_prev.is_some_and(|l| pulsed_lanes[l])
                || lane_next.is_some_and(|l| pulsed_lanes[l]);

            let (col, inten, bold) = if is_pulsed {
                let c = if self.frame % 2 == 0 {
                    Color::White
                } else {
                    self.palette.pulsar
                };
                (c, 1.35, true)
            } else if is_active_rail {
                (self.palette.claw, 1.15, true)
            } else {
                (default_web_col, 0.82, false)
            };

            if bold {
                fb.draw_vg_line_bold(p_rim.0, p_rim.1, p_bot.0, p_bot.1, col, inten);
            } else {
                fb.draw_vg_line(p_rim.0, p_rim.1, p_bot.0, p_bot.1, col, inten);
            }
        }

        // Draw rim segments and bottom segments for each lane
        for lane in 0..self.well.num_lanes {
            let (r0, r1) = self.well.lane_rails(lane);
            let is_active = self.claw_alive && lane == self.claw_lane;
            let is_pulsed = pulsed_lanes[lane];

            let (rim_col, rim_inten, bold) = if is_pulsed {
                (Color::White, 1.35, true)
            } else if is_active {
                (self.palette.claw, 1.25, true)
            } else {
                (default_web_col, 1.0, false)
            };

            if let (Some(a), Some(b)) = (rim_pts[r0], rim_pts[r1]) {
                if bold {
                    fb.draw_vg_line_bold(a.0, a.1, b.0, b.1, rim_col, rim_inten);
                } else {
                    fb.draw_vg_line(a.0, a.1, b.0, b.1, rim_col, rim_inten);
                }
            }
            if let (Some(a), Some(b)) = (bot_pts[r0], bot_pts[r1]) {
                let bot_col = if is_pulsed {
                    self.palette.pulsar
                } else {
                    default_web_col
                };
                fb.draw_vg_line(a.0, a.1, b.0, b.1, bot_col, 0.55);
            }
        }
    }

    fn render_spikes(&self, fb: &mut Framebuffer) {
        let spikes = &self.cur_player().spikes;
        for lane in 0..self.well.num_lanes {
            let tip_y = spikes[lane];
            if tip_y <= 0.0 || tip_y >= BOTTOM_Y {
                continue;
            }
            if let (Some((x0, z0, _)), Some((x1, z1, _))) = (
                self.well.project_lane_center(lane, BOTTOM_Y),
                self.well.project_lane_center(lane, tip_y),
            ) {
                fb.draw_vg_line_bold(x0, z0, x1, z1, self.palette.spiker, 1.0);
                // Bright white gleaming tip (`DSPENL`)
                fb.draw_vg_dot(x1, z1, Color::White, 1.35);
            }
        }
    }

    fn render_nymphs(&self, fb: &mut Framebuffer) {
        let pulse = 0.7 + 0.4 * ((self.frame as f32 * 0.25).sin());
        for (idx, pod) in self.nymphs.iter().enumerate() {
            if let Some((vx, vz, _)) = self.well.project_lane_center(pod.lane, pod.depth) {
                let col = if (self.frame / 6 + idx as u64) % 2 == 0 {
                    Color::Red
                } else {
                    Color::Yellow
                };
                fb.draw_vg_dot(vx, vz, col, pulse);
            }
        }
    }

    fn render_enemies(&self, fb: &mut Framebuffer) {
        let pulsar_frame = match self.pulsar_phase {
            0..=95 => 0,
            96..=127 => 1,
            128..=151 => 2,
            152..=175 => 3,
            _ => 4,
        };
        let pulsing_now = self.pulsar_phase >= 176;

        for e in &self.enemies {
            let depth_inten = (1.15 - (e.y - RIM_Y) / (BOTTOM_Y * 1.4)).clamp(0.45, 1.2);
            match e.kind {
                EnemyKind::Flipper => {
                    if let Some((p0, u, perp)) = self.well.lane_basis(e.lane, e.y) {
                        if e.flip_dir != 0 {
                            let angle = e.flip_progress * std::f32::consts::PI * (e.flip_dir as f32);
                            let pivot = if e.flip_dir > 0 {
                                (p0.0 + u.0 * 8.0, p0.1 + u.1 * 8.0)
                            } else {
                                p0
                            };
                            let (ru, rp) = if e.flip_dir > 0 {
                                ((-u.0, -u.1), (-perp.0, -perp.1))
                            } else {
                                (u, perp)
                            };
                            draw_rotated_lane_model(
                                fb,
                                pivot,
                                ru,
                                rp,
                                -angle,
                                MODEL_FLIPPER,
                                self.palette.flipper,
                                depth_inten,
                            );
                        } else {
                            draw_lane_model(
                                fb,
                                p0,
                                u,
                                perp,
                                MODEL_FLIPPER,
                                self.palette.flipper,
                                depth_inten,
                                false,
                            );
                        }
                    }
                }

                EnemyKind::Tanker { cargo } => {
                    if let Some((vx, vz, scale)) = self.well.project_lane_center(e.lane, e.y) {
                        draw_tanker(
                            fb,
                            vx,
                            vz,
                            scale,
                            self.palette.tanker,
                            cargo,
                            depth_inten,
                        );
                    }
                }

                EnemyKind::Spiker { .. } => {
                    if let Some((vx, vz, scale)) = self.well.project_lane_center(e.lane, e.y) {
                        draw_spiker(
                            fb,
                            vx,
                            vz,
                            scale,
                            (self.frame / 3) as usize,
                            self.palette.spiker,
                            depth_inten,
                        );
                    }
                }

                EnemyKind::Fuseball {
                    rail,
                    shift_dir,
                    shift_t,
                } => {
                    let (x0, z0) = self.well.rail_world(rail);
                    let (wx, wz) = if shift_dir != 0 {
                        let next_r = if self.well.def.open {
                            (rail as i32 + shift_dir as i32).clamp(0, 15) as usize
                        } else {
                            (rail as i32 + shift_dir as i32).rem_euclid(16) as usize
                        };
                        let (x1, z1) = self.well.rail_world(next_r);
                        (x0 + (x1 - x0) * shift_t, z0 + (z1 - z0) * shift_t)
                    } else {
                        (x0, z0)
                    };
                    if let Some((vx, vz)) = self.well.project(wx, e.y, wz) {
                        let scale = 128.0 / (e.y - self.well.eye_y).max(6.0);
                        draw_fuseball(fb, vx, vz, scale * 0.48, (self.frame / 2) as usize, depth_inten * 1.15);
                    }
                }

                EnemyKind::Pulsar => {
                    if let Some((p0, u, perp)) = self.well.lane_basis(e.lane, e.y) {
                        let col = if pulsing_now {
                            Color::White
                        } else {
                            self.palette.pulsar
                        };
                        if e.flip_dir != 0 {
                            let angle = e.flip_progress * std::f32::consts::PI * (e.flip_dir as f32);
                            let pivot = if e.flip_dir > 0 {
                                (p0.0 + u.0 * 8.0, p0.1 + u.1 * 8.0)
                            } else {
                                p0
                            };
                            draw_rotated_lane_model(
                                fb,
                                pivot,
                                u,
                                perp,
                                angle,
                                MODEL_PULSAR[pulsar_frame],
                                col,
                                depth_inten * 1.1,
                            );
                        } else {
                            draw_lane_model(
                                fb,
                                p0,
                                u,
                                perp,
                                MODEL_PULSAR[pulsar_frame],
                                col,
                                depth_inten * 1.1,
                                pulsing_now,
                            );
                        }
                    }
                }
            }
        }
    }

    fn render_shots(&self, fb: &mut Framebuffer) {
        for s in &self.player_shots {
            if let Some((vx, vz, scale)) = self.well.project_lane_center(s.lane, s.y) {
                draw_player_shot(fb, vx, vz, scale * 0.45, 1.25);
            }
        }
        for s in &self.enemy_shots {
            if let Some((vx, vz, scale)) = self.well.project_lane_center(s.lane, s.y) {
                draw_enemy_shot(fb, vx, vz, scale * 0.55, (self.frame / 2) as usize, 1.15);
            }
        }
    }

    fn render_claw(&self, fb: &mut Framebuffer) {
        if !self.claw_alive {
            return;
        }
        if let Some((p0, u, perp)) = self.well.lane_basis(self.claw_lane, self.claw_y) {
            // Select one of Dave Theurer's 8 authentic walking poses (`NCRS1S..NCRS8S`)
            // based on sub-lane fractional position!
            let frac = self.claw_lane_f.fract().clamp(0.0, 0.999);
            let pose = ((frac * 8.0) as usize).min(7);
            let col = if self.claw_captured && (self.frame / 3) % 2 == 0 {
                Color::White
            } else {
                self.palette.claw
            };
            draw_lane_model(fb, p0, u, perp, MODEL_CLAW[pose], col, 1.3, true);
        }
    }

    fn render_explosions(&self, fb: &mut Framebuffer) {
        for ex in &self.explosions {
            if let Some((vx, vz, scale)) = self.well.project_lane_center(ex.lane, ex.y) {
                let t = ex.age as f32 / ex.max_age.max(1) as f32;
                let inten = (1.2 - t).clamp(0.15, 1.2);
                if let Some(score) = ex.score_popup {
                    fb.draw_text_centered(
                        &format!("{score}"),
                        vx,
                        vz - 8.0,
                        (0.45 * scale).clamp(0.55, 1.1),
                        Color::White,
                        inten,
                    );
                } else {
                    let radius = (8.0 + t * 44.0) * (scale * 0.35).clamp(0.4, 1.4);
                    draw_explosion(fb, vx, vz, radius, ex.color, inten);
                    draw_explosion(fb, vx, vz, radius * 0.55, Color::White, inten * 0.9);
                }
            }
        }
    }
}
