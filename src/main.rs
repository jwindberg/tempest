//! Tempest (1981 Atari Arcade) — faithful native cross-platform Rust recreation.
//!
//! Uses the same lightweight native stack as `tempest2k`, `loderunner`, and `bdc`
//! (`winit` + `softbuffer` + `cpal`):
//! - 540×720 vertical 3:4 Color Quadrascan XY vector CRT software renderer with optional phosphor glow
//! - All 16 authentic arcade wells, 6 wave color schemes (including waves 65-80 invisible web),
//!   99-wave skill contour, Ed Logg vector font, and zooming 3D rainbow TEMPEST logo
//! - Authentic Dual-POKEY sound synthesizer executing `ALSOUN.MAC` sequence tables over `cpal`
//! - Home-computer Options / Arcade DIP-Switch UI, FightBox R5 USB Spinner 1-turn auto-calibration,
//!   interactive button remapper, and persistent settings

mod audio;
mod expanded_webs;
mod game;
mod highscores;
mod input;
mod settings;
mod video;
mod webs;

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::audio::AudioEngine;
use crate::game::{FrameInput, Game};
use crate::input::InputState;
use crate::settings::UserSettings;
use crate::video::{Framebuffer, SCREEN_H, SCREEN_W};

/// Default window dimensions (crisp 3:4 portrait Quadrascan CRT window).
const DEFAULT_WIN_W: u32 = 600;
const DEFAULT_WIN_H: u32 = 800;

/// 60 Hz frame cadence.
const FRAME_DURATION: Duration = Duration::from_nanos(16_666_667);

struct CliOpts {
    start_level: usize,
    rotary_mode: bool,
    no_glow: bool,
    expanded: bool,
    screenshot: Option<String>,
    screenshot_title: Option<String>,
    screenshot_select: Option<String>,
    screenshot_options: Option<String>,
    screenshot_spinner: Option<String>,
    screenshot_selftest: Option<String>,
}

impl CliOpts {
    fn parse() -> Self {
        let mut opts = Self {
            start_level: 1,
            rotary_mode: false,
            no_glow: false,
            expanded: false,
            screenshot: None,
            screenshot_title: None,
            screenshot_select: None,
            screenshot_options: None,
            screenshot_spinner: None,
            screenshot_selftest: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--level" => {
                    if let Some(v) = args.next().and_then(|s| s.parse::<usize>().ok()) {
                        opts.start_level = v.clamp(1, 99);
                    }
                }
                "--rotary" => opts.rotary_mode = true,
                "--no-glow" => opts.no_glow = true,
                "--expanded" => opts.expanded = true,
                "--screenshot" => opts.screenshot = args.next(),
                "--screenshot-title" => opts.screenshot_title = args.next(),
                "--screenshot-select" => opts.screenshot_select = args.next(),
                "--screenshot-options" => opts.screenshot_options = args.next(),
                "--screenshot-spinner" => opts.screenshot_spinner = args.next(),
                "--screenshot-selftest" => opts.screenshot_selftest = args.next(),
                "--help" | "-h" => {
                    println!("Tempest (1981 Atari Arcade — Native Rust Recreation)");
                    println!("  --level N               Start directly at wave 1..99 (default 1)");
                    println!("  --rotary                Start with Rotary/Spinner control enabled");
                    println!("  --no-glow               Disable CRT phosphor bloom");
                    println!("  --screenshot PATH       Render gameplay screenshot to PPM and exit");
                    println!("  --screenshot-title P    Render title logo screenshot to PPM and exit");
                    println!("  --screenshot-select P   Render wave select screenshot to PPM and exit");
                    println!("  --screenshot-options P  Render options menu screenshot to PPM and exit");
                    println!("  --screenshot-spinner P  Render spinner calibration screenshot and exit");
                    std::process::exit(0);
                }
                _ => {}
            }
        }
        opts
    }
}

struct App {
    fb: Framebuffer,
    game: Game,
    input: InputState,
    audio: AudioEngine,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    next_tick: Instant,
    cursor_grabbed: bool,
    applied_fullscreen: bool,
}

impl App {
    fn new(opts: &CliOpts) -> Self {
        let mut settings = UserSettings::load();
        if opts.no_glow {
            settings.glow_enabled = false;
        }
        if opts.expanded {
            settings.expanded_32_wells = true;
        }
        let mut fb = Framebuffer::new();
        fb.glow_enabled = settings.glow_enabled;
        fb.beam_brightness = settings.beam_brightness.multiplier();

        let audio = AudioEngine::new();
        audio.set_volume(settings.audio_volume);
        audio.set_muted(settings.muted);

        let mut game = Game::new(opts.start_level, opts.rotary_mode, settings);
        if opts.start_level > 1 {
            game.start_immediately_at_wave(opts.start_level, &audio);
        }
        Self {
            fb,
            game,
            input: InputState::new(),
            audio,
            window: None,
            surface: None,
            next_tick: Instant::now(),
            cursor_grabbed: false,
            applied_fullscreen: false,
        }
    }

    fn sync_window_and_devices(&mut self) {
        self.fb.glow_enabled = self.game.settings.glow_enabled;
        self.fb.beam_brightness = self.game.settings.beam_brightness.multiplier();
        self.input.capture_mode = self.game.remap_waiting;

        let want_fs = self.game.settings.fullscreen;
        if want_fs != self.applied_fullscreen {
            if let Some(win) = &self.window {
                win.set_fullscreen(if want_fs {
                    Some(Fullscreen::Borderless(None))
                } else {
                    None
                });
                self.applied_fullscreen = want_fs;
            }
        }

        let want_grab = self.game.wants_rotary_active();
        if want_grab != self.cursor_grabbed {
            if let Some(win) = &self.window {
                if want_grab {
                    let grabbed = win
                        .set_cursor_grab(CursorGrabMode::Locked)
                        .or_else(|_| win.set_cursor_grab(CursorGrabMode::Confined))
                        .is_ok();
                    if grabbed {
                        win.set_cursor_visible(false);
                        self.cursor_grabbed = true;
                    }
                } else {
                    let _ = win.set_cursor_grab(CursorGrabMode::None);
                    win.set_cursor_visible(true);
                    self.cursor_grabbed = false;
                }
            }
        }
    }

    fn present(&mut self) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let size = window.inner_size();
        let (Some(win_w), Some(win_h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        if surface.resize(win_w, win_h).is_err() {
            return;
        }
        let Ok(mut buf) = surface.buffer_mut() else {
            return;
        };

        let dst_w = win_w.get() as usize;
        let dst_h = win_h.get() as usize;

        // Aspect-preserving letterbox/pillarbox scaling (3:4 vertical arcade CRT)
        let scale_x = dst_w as f32 / SCREEN_W as f32;
        let scale_y = dst_h as f32 / SCREEN_H as f32;
        let scale = scale_x.min(scale_y);
        let draw_w = ((SCREEN_W as f32 * scale).round() as usize).clamp(1, dst_w);
        let draw_h = ((SCREEN_H as f32 * scale).round() as usize).clamp(1, dst_h);
        let off_x = (dst_w - draw_w) / 2;
        let off_y = (dst_h - draw_h) / 2;

        buf.fill(0x00000000);
        for dy in 0..draw_h {
            let sy = (dy * SCREEN_H) / draw_h;
            let src_row = sy * SCREEN_W;
            let dst_row = (off_y + dy) * dst_w + off_x;
            for dx in 0..draw_w {
                let sx = (dx * SCREEN_W) / draw_w;
                buf[dst_row + dx] = self.fb.pixels[src_row + sx];
            }
        }
        let _ = buf.present();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("TEMPEST (1981)")
            .with_inner_size(LogicalSize::new(DEFAULT_WIN_W, DEFAULT_WIN_H));
        let window = Rc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create window"),
        );
        let context = softbuffer::Context::new(window.clone()).expect("softbuffer context");
        let surface = softbuffer::Surface::new(&context, window.clone()).expect("softbuffer surface");
        self.window = Some(window);
        self.surface = Some(surface);
        self.next_tick = Instant::now();
        self.sync_window_and_devices();
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if self.game.wants_rotary_active() {
                self.input.handle_rotary_motion(dx, dy);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key,
                        state,
                        repeat,
                        ..
                    },
                ..
            } => {
                if state == ElementState::Pressed
                    && !repeat
                    && matches!(physical_key, PhysicalKey::Code(KeyCode::Escape))
                {
                    if self.game.is_menu() {
                        // Menus handle Escape internally (back / cancel calibration / cancel remap)
                        self.input
                            .handle_key(physical_key, state, repeat, &self.game.settings);
                    } else if self.cursor_grabbed {
                        self.game.rotary_enabled = false;
                        self.sync_window_and_devices();
                    } else if self.game.is_attract() {
                        event_loop.exit();
                    } else {
                        self.game.open_options_menu(&self.audio);
                    }
                    return;
                }
                self.input
                    .handle_key(physical_key, state, repeat, &self.game.settings);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.input
                    .handle_mouse_button(button, state, &self.game.settings);
            }
            WindowEvent::RedrawRequested => {
                self.game.render(&mut self.fb);
                self.present();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_tick {
            if self.input.take_pause_pressed() && !self.game.is_attract() && !self.game.is_menu() {
                self.game.paused = !self.game.paused;
            }
            if self.input.take_toggle_glow_pressed() {
                self.game.settings.glow_enabled = !self.game.settings.glow_enabled;
                self.game.settings.save();
            }
            if self.input.take_toggle_mute_pressed() {
                let muted = self.audio.toggle_mute();
                self.game.settings.muted = muted;
                self.game.settings.save();
            }
            if self.input.take_toggle_fullscreen_pressed() {
                self.game.settings.fullscreen = !self.game.settings.fullscreen;
                self.game.settings.save();
            }
            let sens_d = self.input.take_sens_delta();
            if sens_d != 0 {
                let factor = if sens_d > 0 { 1.2 } else { 1.0 / 1.2 };
                self.game.settings.spinner_sensitivity =
                    (self.game.settings.spinner_sensitivity * factor).clamp(0.0005, 0.25);
                self.game.settings.save();
            }

            let rotary_active = self.game.wants_rotary_active();
            let frame_in = self.input.sample_frame(&self.game.settings, rotary_active);
            self.game.update(frame_in, &self.audio);
            self.sync_window_and_devices();
            if let Some(win) = &self.window {
                win.request_redraw();
            }
            self.next_tick += FRAME_DURATION;
            if now > self.next_tick + FRAME_DURATION * 4 {
                self.next_tick = now + FRAME_DURATION;
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
    }
}

fn main() {
    let opts = CliOpts::parse();

    // Headless screenshot modes for visual verification (matching tempest2k, loderunner, bdc)
    if let Some(path) = opts.screenshot_title {
        let audio = AudioEngine::new_silent();
        let mut fb = Framebuffer::new();
        fb.glow_enabled = !opts.no_glow;
        let mut game = Game::new(opts.start_level, opts.rotary_mode, UserSettings::default());
        for _ in 0..145 {
            game.update(FrameInput::default(), &audio);
        }
        game.render(&mut fb);
        fb.save_ppm(&path).expect("save title screenshot");
        println!("Saved title screenshot to {path}");
        return;
    }

    if let Some(path) = opts.screenshot_select {
        let audio = AudioEngine::new_silent();
        let mut fb = Framebuffer::new();
        fb.glow_enabled = !opts.no_glow;
        let mut game = Game::new(1, opts.rotary_mode, UserSettings::default());
        game.enter_rate_select_for_preview();
        game.update(
            FrameInput {
                right_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        game.render(&mut fb);
        fb.save_ppm(&path).expect("save wave select screenshot");
        println!("Saved wave select screenshot to {path}");
        return;
    }

    if let Some(path) = opts.screenshot_options {
        let audio = AudioEngine::new_silent();
        let mut fb = Framebuffer::new();
        fb.glow_enabled = !opts.no_glow;
        let mut game = Game::new(1, opts.rotary_mode, UserSettings::default());
        game.open_options_menu(&audio);
        game.update(
            FrameInput {
                down_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        game.render(&mut fb);
        fb.save_ppm(&path).expect("save options screenshot");
        println!("Saved options screenshot to {path}");
        return;
    }

    if let Some(path) = opts.screenshot_spinner {
        let mut fb = Framebuffer::new();
        fb.glow_enabled = !opts.no_glow;
        let mut game = Game::new(1, true, UserSettings::default());
        game.open_spinner_setup_for_preview();
        game.render(&mut fb);
        fb.save_ppm(&path).expect("save spinner screenshot");
        println!("Saved spinner calibration screenshot to {path}");
        return;
    }

    if let Some(path) = opts.screenshot_selftest {
        let mut fb = Framebuffer::new();
        fb.glow_enabled = !opts.no_glow;
        let mut game = Game::new(1, false, UserSettings::default());
        game.open_selftest_for_preview(0);
        game.render(&mut fb);
        fb.save_ppm(&path).expect("save selftest screenshot");
        println!("Saved self-test screenshot to {path}");
        return;
    }

    if let Some(path) = opts.screenshot {
        let audio = AudioEngine::new_silent();
        let mut fb = Framebuffer::new();
        fb.glow_enabled = !opts.no_glow;
        let mut settings = UserSettings::default();
        settings.expanded_32_wells = opts.expanded;
        let mut game = Game::new(opts.start_level, opts.rotary_mode, settings);
        game.start_immediately_at_wave(opts.start_level, &audio);
        for step in 0..75 {
            let fi = FrameInput {
                fire: step % 10 == 0,
                right: step > 20 && step < 32,
                ..Default::default()
            };
            game.update(fi, &audio);
        }
        game.render(&mut fb);
        fb.save_ppm(&path).expect("save gameplay screenshot");
        println!("Saved gameplay screenshot to {path}");
        return;
    }

    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = App::new(&opts);
    event_loop.run_app(&mut app).expect("run app");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{EnemyKind, SKILL_BONUSES, SKILL_LEVELS};
    use crate::highscores::HighScoreTable;
    use crate::settings::{BeamBrightness, BindableInput, Difficulty, SpinnerAxis, SpinnerMode};
    use crate::video::Color;
    use crate::webs::{BOTTOM_Y, RIM_Y, WELLS, Well, palette_for_wave};

    #[test]
    fn all_16_original_wells_project_cleanly() {
        assert_eq!(WELLS.len(), 16);
        for id in 0..16 {
            let w = Well::from_id(id);
            let expected_lanes = if w.def.open { 15 } else { 16 };
            assert_eq!(w.num_lanes, expected_lanes, "well {} lane count", w.def.name);
            for lane in 0..w.num_lanes {
                let rim = w.project_lane_center(lane, RIM_Y).expect("rim visible");
                let bot = w.project_lane_center(lane, BOTTOM_Y).expect("bottom visible");
                assert!(rim.0.is_finite() && rim.1.is_finite());
                assert!(bot.0.is_finite() && bot.1.is_finite());
                assert!(rim.0.abs() < 600.0 && rim.1.abs() < 720.0);
            }
        }
    }

    #[test]
    fn six_color_tiers_include_invisible_web_waves_65_to_80() {
        assert_eq!(palette_for_wave(1).web, Color::Blue);
        assert_eq!(palette_for_wave(17).web, Color::Red);
        assert_eq!(palette_for_wave(33).web, Color::Yellow);
        assert_eq!(palette_for_wave(49).web, Color::Turquoise);
        assert_eq!(palette_for_wave(65).web, Color::Black);
        assert!(palette_for_wave(65).invisible_web);
        assert_eq!(palette_for_wave(81).web, Color::Green);
    }

    #[test]
    fn rotary_input_wraps_closed_web_and_clamps_open_web() {
        let audio = AudioEngine::new_silent();

        let mut g_closed = Game::new(1, true, UserSettings::default());
        g_closed.start_immediately_at_wave(1, &audio);
        g_closed.claw_lane_f = 15.5;
        g_closed.update(
            FrameInput {
                rotary_delta: 1.0,
                ..Default::default()
            },
            &audio,
        );
        assert!(
            g_closed.claw_lane_f < 1.0,
            "closed web should wrap past lane 15, got {}",
            g_closed.claw_lane_f
        );

        let mut g_open = Game::new(11, true, UserSettings::default());
        g_open.start_immediately_at_wave(11, &audio);
        assert!(g_open.well.def.open);
        g_open.claw_lane_f = 0.2;
        g_open.update(
            FrameInput {
                rotary_delta: -5.0,
                ..Default::default()
            },
            &audio,
        );
        assert!(
            g_open.claw_lane_f >= 0.0 && g_open.claw_lane_f < 0.2,
            "open web should clamp at left edge, got {}",
            g_open.claw_lane_f
        );
    }

    #[test]
    fn two_stage_superzapper_clears_all_then_one() {
        let audio = AudioEngine::new_silent();
        let mut g = Game::new(1, false, UserSettings::default());
        g.start_immediately_at_wave(1, &audio);
        assert_eq!(g.cur_player().szap_uses, 2);
        assert!(!g.enemies.is_empty());

        let before = g.cur_player().score;
        g.update(
            FrameInput {
                superzapper_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        assert_eq!(g.cur_player().szap_uses, 1);
        assert!(g.enemies.is_empty(), "1st superzapper should clear all active enemies");
        assert!(g.cur_player().score > before);

        for _ in 0..90 {
            if g.enemies.len() >= 2 {
                break;
            }
            g.update(FrameInput::default(), &audio);
        }
        let count_before = g.enemies.len();
        assert!(count_before >= 2);
        g.update(
            FrameInput {
                superzapper_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        assert_eq!(g.cur_player().szap_uses, 0);
        assert_eq!(
            g.enemies.len(),
            count_before - 1,
            "2nd superzapper should destroy exactly one active enemy"
        );
    }

    #[test]
    fn player_shot_chips_spikes_and_scores() {
        let audio = AudioEngine::new_silent();
        let mut g = Game::new(4, false, UserSettings::default());
        g.start_immediately_at_wave(4, &audio);
        let lane = g.claw_lane;
        g.enemies.clear();
        g.cur_player_mut().spikes[lane] = 60.0;
        let score_before = g.cur_player().score;

        g.update(
            FrameInput {
                fire_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        for _ in 0..20 {
            g.update(FrameInput::default(), &audio);
        }
        assert!(g.cur_player().spikes[lane] > 60.0 || g.cur_player().spikes[lane] == 0.0);
        assert!(g.cur_player().score > score_before);
    }

    #[test]
    fn skill_step_tables_align_and_high_scores_sort() {
        assert_eq!(SKILL_LEVELS.len(), SKILL_BONUSES.len());
        let mut hs = HighScoreTable::default();
        assert_eq!(hs.entries.len(), 8);
        assert!(hs.qualifies(99999).is_some());
        hs.entries.clear();
        hs.entries.push(crate::highscores::HighScoreEntry {
            initials: ['T', 'F', 'D'],
            score: 12000,
        });
        assert_eq!(hs.qualifies(25000), Some(0));
        assert_eq!(hs.qualifies(5000), Some(1));
    }

    #[test]
    fn tanker_splits_into_two_enemies_when_shot() {
        let audio = AudioEngine::new_silent();
        let mut g = Game::new(3, false, UserSettings::default());
        g.start_immediately_at_wave(3, &audio);
        let lane = g.claw_lane;
        g.enemies.clear();
        g.enemies.push(crate::game::Enemy {
            kind: EnemyKind::Tanker { cargo: 0 },
            lane,
            y: 50.0,
            speed: 0.5,
            flip_dir: 0,
            flip_progress: 0.0,
            flip_cooldown: 30,
            fire_timer: 99,
            can_flip_in_well: false,
            capturing: false,
        });
        g.update(
            FrameInput {
                fire_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        for _ in 0..10 {
            g.update(FrameInput::default(), &audio);
        }
        assert_eq!(g.enemies.len(), 2, "shooting a Tanker must split it into 2 Flippers");
        assert!(g.enemies.iter().all(|e| matches!(e.kind, EnemyKind::Flipper)));
    }

    #[test]
    fn settings_roundtrip_and_fightbox_r5_calibration() {
        let mut s = UserSettings::default();
        s.difficulty = Difficulty::Hard;
        s.starting_lives = 5;
        s.bonus_life_interval = 30_000;
        s.unlock_all_waves = true;
        s.beam_brightness = BeamBrightness::High;
        s.audio_volume = 60;
        s.spinner_mode = SpinnerMode::AlwaysOn;
        s.spinner_axis = SpinnerAxis::Y;
        s.spinner_invert = true;
        // Simulate FightBox R5 Omron E6B2-CWZ6C 2400 counts/revolution calibration
        s.calibrate_from_turn_counts(2400.0);
        assert_eq!(s.estimated_counts_per_rev(), 2400);
        s.bind_fire = Some(BindableInput::Key(KeyCode::ControlLeft));
        s.bind_superzapper = Some(BindableInput::Mouse(winit::event::MouseButton::Right));

        let serialized = s.to_file_string();
        let parsed = UserSettings::parse_str(&serialized);
        assert_eq!(parsed.difficulty, Difficulty::Hard);
        assert_eq!(parsed.starting_lives, 5);
        assert_eq!(parsed.bonus_life_interval, 30_000);
        assert!(parsed.unlock_all_waves);
        assert_eq!(parsed.beam_brightness, BeamBrightness::High);
        assert_eq!(parsed.audio_volume, 60);
        assert_eq!(parsed.spinner_mode, SpinnerMode::AlwaysOn);
        assert_eq!(parsed.spinner_axis, SpinnerAxis::Y);
        assert!(parsed.spinner_invert);
        assert_eq!(parsed.estimated_counts_per_rev(), 2400);
        assert_eq!(parsed.bind_fire, Some(BindableInput::Key(KeyCode::ControlLeft)));
        assert_eq!(
            parsed.bind_superzapper,
            Some(BindableInput::Mouse(winit::event::MouseButton::Right))
        );
    }

    #[test]
    fn spinner_calibration_wizard_measures_pulses_and_sets_sensitivity() {
        let audio = AudioEngine::new_silent();
        let mut g = Game::new(1, true, UserSettings::default());
        g.open_spinner_setup_for_preview();
        // Start calibration (cursor 0)
        g.update(
            FrameInput {
                start_1p_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        // Simulate spinning FightBox R5 one full clockwise revolution (600 counts)
        for _ in 0..10 {
            g.update(
                FrameInput {
                    raw_dx: 60.0,
                    ..Default::default()
                },
                &audio,
            );
        }
        // Confirm calibration
        g.update(
            FrameInput {
                fire_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        assert_eq!(g.settings.estimated_counts_per_rev(), 600);
        assert!(!g.settings.spinner_invert);
    }

    #[test]
    fn panic_shot_can_free_claw_from_flipper_capture() {
        let audio = AudioEngine::new_silent();
        let mut g = Game::new(1, false, UserSettings::default());
        g.start_immediately_at_wave(1, &audio);
        let lane = g.claw_lane;
        g.enemies.clear();
        g.claw_captured = true;
        g.claw_y = RIM_Y + 12.0;
        g.enemies.push(crate::game::Enemy {
            kind: EnemyKind::Flipper,
            lane,
            y: RIM_Y + 14.0,
            speed: 1.0,
            flip_dir: 0,
            flip_progress: 0.0,
            flip_cooldown: 30,
            fire_timer: 99,
            can_flip_in_well: false,
            capturing: true,
        });
        g.update(
            FrameInput {
                fire_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        for _ in 0..3 {
            g.update(FrameInput::default(), &audio);
        }
        assert!(g.claw_alive);
        assert!(!g.claw_captured, "panic shot should destroy capturing Flipper and free claw");
        assert!(g.enemies.is_empty());
    }

    #[test]
    fn classic_fuseball_rule_protects_stationary_rail_fuseball() {
        let audio = AudioEngine::new_silent();
        let mut s = UserSettings::default();
        s.classic_fuseballs = true;
        let mut g = Game::new(11, false, s);
        g.start_immediately_at_wave(11, &audio);
        let lane = g.claw_lane;
        let (r0, _) = g.well.lane_rails(lane);
        g.enemies.clear();
        g.enemies.push(crate::game::Enemy {
            kind: EnemyKind::Fuseball {
                rail: r0,
                shift_dir: 0,
                shift_t: 0.0,
            },
            lane,
            y: 80.0,
            speed: 0.0,
            flip_dir: 0,
            flip_progress: 0.0,
            flip_cooldown: 99,
            fire_timer: 99,
            can_flip_in_well: false,
            capturing: false,
        });
        g.update(
            FrameInput {
                fire_pressed: true,
                ..Default::default()
            },
            &audio,
        );
        for _ in 0..14 {
            // Keep fuseball pinned on the rail junction to test classic rule
            if let Some(e) = g.enemies.first_mut() {
                e.kind = EnemyKind::Fuseball {
                    rail: r0,
                    shift_dir: 0,
                    shift_t: 0.0,
                };
                e.y = 80.0;
            }
            g.update(FrameInput::default(), &audio);
        }
        assert_eq!(
            g.enemies.len(),
            1,
            "classic 1981 rule: Fuseball stationary on rail junction should survive shot"
        );
    }

    #[test]
    fn cocktail_mode_rotates_framebuffer_180_for_player_2() {
        let audio = AudioEngine::new_silent();
        let mut s = UserSettings::default();
        s.cocktail_mode = true;
        let mut g = Game::new(1, false, s);
        g.start_immediately_at_wave(1, &audio);
        g.num_players = 2;

        let mut fb_p1 = Framebuffer::new();
        g.active_player = 0;
        g.render(&mut fb_p1);

        let mut fb_p2 = Framebuffer::new();
        g.active_player = 1;
        g.render(&mut fb_p2);

        // Top-left score pixels for P1 should appear at bottom-right when flipped for P2
        let p1_top_lit: usize = fb_p1.pixels[..SCREEN_W * 80].iter().filter(|&&p| p != 0).count();
        let p2_bot_lit: usize = fb_p2.pixels[fb_p2.pixels.len() - SCREEN_W * 80..]
            .iter()
            .filter(|&&p| p != 0)
            .count();
        assert!(p1_top_lit > 100);
        assert!(p2_bot_lit > 100, "Player 2 cocktail display should be rotated 180 degrees");
    }

    #[test]
    fn all_32_expanded_wells_project_cleanly() {
        assert_eq!(crate::expanded_webs::EXPANDED_WELLS.len(), 32);
        for wave in 1..=32 {
            let w = Well::for_wave_pack(wave, true);
            let expected_lanes = if w.def.open { 15 } else { 16 };
            assert_eq!(w.num_lanes, expected_lanes, "expanded well {} lanes", w.def.name);
            for lane in 0..w.num_lanes {
                let rim = w.project_lane_center(lane, RIM_Y).expect("rim visible");
                let bot = w.project_lane_center(lane, BOTTOM_Y).expect("bottom visible");
                assert!(rim.0.is_finite() && rim.1.is_finite());
                assert!(bot.0.is_finite() && bot.1.is_finite());
                assert!(rim.0.abs() < 620.0 && rim.1.abs() < 740.0);
            }
        }
    }
}
