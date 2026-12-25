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
mod gamepad;
mod highscores;
mod input;
mod settings;
mod video;
mod webs;

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::audio::AudioEngine;
use crate::game::{FrameInput, Game};
use crate::gamepad::GamepadPoller;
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
    perf: bool,
    bench_frames: Option<usize>,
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
            perf: false,
            bench_frames: None,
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
                "--rotary" | "--spinner" => opts.rotary_mode = true,
                "--no-glow" => opts.no_glow = true,
                "--expanded" => opts.expanded = true,
                "--perf" => opts.perf = true,
                "--bench" => {
                    let n = args
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(600);
                    opts.bench_frames = Some(n.max(10));
                }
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
                    println!("  --expanded              Start with Expanded 32-Well pack enabled");
                    println!("  --perf                  Log frame timing spikes to stderr");
                    println!("  --bench N               Run N-frame headless performance benchmark");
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
    gamepad: GamepadPoller,
    audio: AudioEngine,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    last_surface_size: Option<(NonZeroU32, NonZeroU32)>,
    next_tick: Instant,
    perf_enabled: bool,
    last_frame_instant: Instant,
    last_update_ms: f32,
    perf_window_start: Instant,
    perf_frames: u32,
    perf_max_gap: f32,
    perf_max_ren: f32,
    perf_max_blit: f32,
    perf_max_swap: f32,
    perf_dx_accum: f32,
    cursor_grabbed: bool,
    cursor_confined_fallback: bool,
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

        let gamepad = GamepadPoller::new();
        let mut game = Game::new(opts.start_level, opts.rotary_mode, settings);
        game.set_gamepad_status(
            gamepad.is_connected(),
            gamepad.device_name(),
            gamepad.held_mask(),
        );
        if opts.start_level > 1 {
            game.start_immediately_at_wave(opts.start_level, &audio);
        }
        Self {
            fb,
            game,
            input: InputState::new(),
            gamepad,
            audio,
            window: None,
            surface: None,
            last_surface_size: None,
            next_tick: Instant::now(),
            perf_enabled: opts.perf,
            last_frame_instant: Instant::now(),
            last_update_ms: 0.0,
            perf_window_start: Instant::now(),
            perf_frames: 0,
            perf_max_gap: 0.0,
            perf_max_ren: 0.0,
            perf_max_blit: 0.0,
            perf_max_swap: 0.0,
            perf_dx_accum: 0.0,
            cursor_grabbed: false,
            cursor_confined_fallback: false,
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
                    if win.set_cursor_grab(CursorGrabMode::Locked).is_ok() {
                        win.set_cursor_visible(false);
                        self.cursor_grabbed = true;
                        self.cursor_confined_fallback = false;
                    } else if win.set_cursor_grab(CursorGrabMode::Confined).is_ok() {
                        win.set_cursor_visible(false);
                        self.cursor_grabbed = true;
                        self.cursor_confined_fallback = true;
                    }
                } else {
                    let _ = win.set_cursor_grab(CursorGrabMode::None);
                    win.set_cursor_visible(true);
                    self.cursor_grabbed = false;
                    self.cursor_confined_fallback = false;
                }
            }
        }
        // On X11, `Locked` falls back to `Confined`: keep the hidden pointer centered so
        // continuous spinning in one direction never hits a window/monitor barrier.
        if self.cursor_grabbed && self.cursor_confined_fallback {
            if let Some(win) = &self.window {
                let sz = win.inner_size();
                if sz.width > 4 && sz.height > 4 {
                    let _ = win.set_cursor_position(PhysicalPosition::new(
                        (sz.width / 2) as i32,
                        (sz.height / 2) as i32,
                    ));
                }
            }
        }
    }

    fn present(&mut self) -> (f32, f32) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return (0.0, 0.0);
        };
        let size = window.inner_size();
        let (Some(win_w), Some(win_h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return (0.0, 0.0);
        };
        let t0 = Instant::now();
        if self.last_surface_size != Some((win_w, win_h)) {
            if surface.resize(win_w, win_h).is_err() {
                return (0.0, 0.0);
            }
            self.last_surface_size = Some((win_w, win_h));
        }
        let Ok(mut buf) = surface.buffer_mut() else {
            return (0.0, 0.0);
        };
        let t1 = Instant::now();

        let dst_w = win_w.get() as usize;
        let dst_h = win_h.get() as usize;
        blit_scaled(&self.fb.pixels, &mut buf, dst_w, dst_h);
        let t2 = Instant::now();
        let _ = buf.present();
        let t3 = Instant::now();
        let blit_ms = t2.duration_since(t1).as_secs_f32() * 1000.0;
        let swap_ms =
            (t1.duration_since(t0) + t3.duration_since(t2)).as_secs_f32() * 1000.0;
        (blit_ms, swap_ms)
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
        self.last_surface_size = None;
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
                if self.perf_enabled {
                    self.perf_dx_accum += dx.abs() as f32;
                }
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
            WindowEvent::Resized(_) => {
                self.last_surface_size = None;
            }
            WindowEvent::Focused(focused) => {
                if !focused && self.cursor_grabbed {
                    if let Some(win) = &self.window {
                        let _ = win.set_cursor_grab(CursorGrabMode::None);
                        win.set_cursor_visible(true);
                    }
                    self.cursor_grabbed = false;
                    self.cursor_confined_fallback = false;
                }
            }
            WindowEvent::RedrawRequested => {
                let t0 = Instant::now();
                let gap_ms = t0.duration_since(self.last_frame_instant).as_secs_f32() * 1000.0;
                self.last_frame_instant = t0;
                self.game.render(&mut self.fb);
                let t1 = Instant::now();
                let (blit_ms, swap_ms) = self.present();
                if self.perf_enabled {
                    let render_ms = t1.duration_since(t0).as_secs_f32() * 1000.0;
                    self.perf_frames += 1;
                    if self.perf_frames > 1 {
                        self.perf_max_gap = self.perf_max_gap.max(gap_ms);
                    }
                    self.perf_max_ren = self.perf_max_ren.max(render_ms);
                    self.perf_max_blit = self.perf_max_blit.max(blit_ms);
                    self.perf_max_swap = self.perf_max_swap.max(swap_ms);

                    if (self.perf_frames > 1 && gap_ms > 19.5)
                        || render_ms > 6.0
                        || blit_ms > 4.0
                        || swap_ms > 8.0
                        || self.last_update_ms > 3.0
                    {
                        eprintln!(
                            "[SPIKE] gap={:5.1}ms  upd={:4.2}ms  ren={:5.2}ms  blit={:4.2}ms  swap={:5.2}ms  state={:?}",
                            gap_ms,
                            self.last_update_ms,
                            render_ms,
                            blit_ms,
                            swap_ms,
                            self.game.state
                        );
                    }
                    let elapsed = self.perf_window_start.elapsed().as_secs_f32();
                    if elapsed >= 2.0 {
                        let fps = self.perf_frames as f32 / elapsed;
                        eprintln!(
                            "[PERF 2s] fps={:5.1}  max_gap={:5.1}ms  max_ren={:4.2}ms  max_blit={:4.2}ms  max_swap={:4.2}ms  dx={:.0}  state={:?}",
                            fps,
                            self.perf_max_gap,
                            self.perf_max_ren,
                            self.perf_max_blit,
                            self.perf_max_swap,
                            self.perf_dx_accum,
                            self.game.state
                        );
                        self.perf_window_start = Instant::now();
                        self.perf_frames = 0;
                        self.perf_max_gap = 0.0;
                        self.perf_max_ren = 0.0;
                        self.perf_max_blit = 0.0;
                        self.perf_max_swap = 0.0;
                        self.perf_dx_accum = 0.0;
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_tick {
            let upd_t0 = Instant::now();
            // Poll USB joystick / gamepad / FightBox R5 Sanwa buttons & axes
            let pad_events = self.gamepad.poll();
            let pad_axes = self.gamepad.axes();
            let pad_mask = self.gamepad.held_mask();
            self.game.set_gamepad_status(
                self.gamepad.is_connected(),
                self.gamepad.device_name(),
                pad_mask,
            );
            self.input.handle_gamepad_axes(pad_axes);
            self.input.handle_gamepad_events(
                &pad_events,
                pad_mask,
                &self.game.settings,
                self.game.is_menu(),
            );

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
            self.last_update_ms = upd_t0.elapsed().as_secs_f32() * 1000.0;
            if let Some(win) = &self.window {
                win.request_redraw();
            }
            self.next_tick += FRAME_DURATION;
            if now > self.next_tick + FRAME_DURATION {
                self.next_tick = now + FRAME_DURATION;
            }
        }
        // Precision frame pacing on X11/Wayland: `WaitUntil` uses coarse ms timeouts,
        // so wake 2ms early and yield/poll cleanly to hit exact 16.667ms intervals (<0.05ms jitter).
        let now2 = Instant::now();
        if let Some(rem) = self.next_tick.checked_duration_since(now2) {
            if rem > Duration::from_millis(2) {
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    self.next_tick - Duration::from_millis(2),
                ));
            } else {
                std::thread::yield_now();
                event_loop.set_control_flow(ControlFlow::Poll);
            }
        } else {
            event_loop.set_control_flow(ControlFlow::Poll);
        }
    }
}

fn main() {
    let opts = CliOpts::parse();

    if let Some(frames) = opts.bench_frames {
        run_perf_benchmark(frames);
        return;
    }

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
        let mut pad = GamepadPoller::new();
        let _ = pad.poll();
        let mut game = Game::new(1, true, UserSettings::default());
        game.set_gamepad_status(pad.is_connected(), pad.device_name(), pad.held_mask());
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

fn run_perf_benchmark(frames: usize) {
    println!("=== Tempest (1981) Performance Benchmark ({frames} frames/scenario) ===");
    let audio = AudioEngine::new_silent();

    let summarize = |label: &str, mut samples_us: Vec<f64>| {
        samples_us.sort_by(|a, b| a.total_cmp(b));
        let avg = samples_us.iter().sum::<f64>() / samples_us.len().max(1) as f64;
        let p95 = samples_us[(samples_us.len() * 95 / 100).min(samples_us.len() - 1)];
        let p99 = samples_us[(samples_us.len() * 99 / 100).min(samples_us.len() - 1)];
        let max = *samples_us.last().unwrap_or(&0.0);
        println!(
            "  {:<32} avg={:6.3}ms  p95={:6.3}ms  p99={:6.3}ms  max={:6.3}ms",
            label,
            avg / 1000.0,
            p95 / 1000.0,
            p99 / 1000.0,
            max / 1000.0
        );
    };

    // Scenario 1: Title Logo Rainbow Zoom (heavy overdraw)
    {
        let mut fb = Framebuffer::new();
        let mut game = Game::new(1, false, UserSettings::default());
        let mut upd = Vec::with_capacity(frames);
        let mut ren = Vec::with_capacity(frames);
        for _ in 0..frames {
            let t0 = Instant::now();
            game.update(FrameInput::default(), &audio);
            let t1 = Instant::now();
            game.render(&mut fb);
            let t2 = Instant::now();
            upd.push(t1.duration_since(t0).as_secs_f64() * 1e6);
            ren.push(t2.duration_since(t1).as_secs_f64() * 1e6);
        }
        summarize("Title/Attract update", upd);
        summarize("Title/Attract render (glow ON)", ren);
    }

    // Scenario 2: Wave 17 Heavy Combat (Pulsars + Tankers + Flippers + Shots, glow ON)
    {
        let mut fb = Framebuffer::new();
        fb.glow_enabled = true;
        let mut game = Game::new(17, false, UserSettings::default());
        game.start_immediately_at_wave(17, &audio);
        let mut upd = Vec::with_capacity(frames);
        let mut ren = Vec::with_capacity(frames);
        for i in 0..frames {
            let fi = FrameInput {
                right: (i / 15) % 2 == 0,
                left: (i / 15) % 2 == 1,
                fire: true,
                ..Default::default()
            };
            let t0 = Instant::now();
            game.update(fi, &audio);
            let t1 = Instant::now();
            game.render(&mut fb);
            let t2 = Instant::now();
            upd.push(t1.duration_since(t0).as_secs_f64() * 1e6);
            ren.push(t2.duration_since(t1).as_secs_f64() * 1e6);
        }
        summarize("Wave 17 combat update", upd);
        summarize("Wave 17 combat render (glow ON)", ren);
    }

    // Scenario 3: Wave 17 Heavy Combat (glow OFF)
    {
        let mut fb = Framebuffer::new();
        fb.glow_enabled = false;
        let mut game = Game::new(17, false, UserSettings::default());
        game.start_immediately_at_wave(17, &audio);
        let mut ren = Vec::with_capacity(frames);
        for i in 0..frames {
            let fi = FrameInput {
                right: (i / 15) % 2 == 0,
                fire: true,
                ..Default::default()
            };
            game.update(fi, &audio);
            let t0 = Instant::now();
            game.render(&mut fb);
            ren.push(t0.elapsed().as_secs_f64() * 1e6);
        }
        summarize("Wave 17 combat render (glow OFF)", ren);
    }

    // Scenario 4: Software Present Blit at 1920x1080 (typical desktop fullscreen)
    {
        let mut fb = Framebuffer::new();
        let mut game = Game::new(17, false, UserSettings::default());
        game.start_immediately_at_wave(17, &audio);
        game.render(&mut fb);
        let dst_w = 1920usize;
        let dst_h = 1080usize;
        let mut dst = vec![0u32; dst_w * dst_h];
        let mut times = Vec::with_capacity(frames);
        for _ in 0..frames {
            let t0 = Instant::now();
            blit_scaled(&fb.pixels, &mut dst, dst_w, dst_h);
            times.push(t0.elapsed().as_secs_f64() * 1e6);
        }
        summarize("Present blit 1920x1080", times);
        std::hint::black_box(&dst);
    }
}

/// Aspect-preserving nearest-neighbor letterbox/pillarbox blit from 540x720 to `dst_w x dst_h`.
/// Zero inner-loop divisions (16.16 fixed-point stepping) and only clears letterbox/pillarbox bars.
fn blit_scaled(src: &[u32], buf: &mut [u32], dst_w: usize, dst_h: usize) {
    let scale_x = dst_w as f32 / SCREEN_W as f32;
    let scale_y = dst_h as f32 / SCREEN_H as f32;
    let scale = scale_x.min(scale_y);
    let draw_w = ((SCREEN_W as f32 * scale).round() as usize).clamp(1, dst_w);
    let draw_h = ((SCREEN_H as f32 * scale).round() as usize).clamp(1, dst_h);
    let off_x = (dst_w - draw_w) / 2;
    let off_y = (dst_h - draw_h) / 2;
    let right_x = off_x + draw_w;

    // Clear top/bottom letterbox margins only if present
    if off_y > 0 {
        buf[..off_y * dst_w].fill(0);
    }
    let bot_start = (off_y + draw_h) * dst_w;
    if bot_start < buf.len() {
        buf[bot_start..].fill(0);
    }

    let step_x_fp = ((SCREEN_W as u64) << 16) / (draw_w as u64);
    let step_y_fp = ((SCREEN_H as u64) << 16) / (draw_h as u64);
    let mut sy_fp = 0u64;

    if draw_w == SCREEN_W {
        for dy in 0..draw_h {
            let sy = ((sy_fp >> 16) as usize).min(SCREEN_H - 1);
            sy_fp += step_y_fp;
            let dst_base = (off_y + dy) * dst_w;
            if off_x > 0 {
                buf[dst_base..dst_base + off_x].fill(0);
            }
            if right_x < dst_w {
                buf[dst_base + right_x..dst_base + dst_w].fill(0);
            }
            let src_row = sy * SCREEN_W;
            buf[dst_base + off_x..dst_base + right_x]
                .copy_from_slice(&src[src_row..src_row + SCREEN_W]);
        }
    } else {
        for dy in 0..draw_h {
            let sy = ((sy_fp >> 16) as usize).min(SCREEN_H - 1);
            sy_fp += step_y_fp;
            let dst_base = (off_y + dy) * dst_w;
            if off_x > 0 {
                buf[dst_base..dst_base + off_x].fill(0);
            }
            if right_x < dst_w {
                buf[dst_base + right_x..dst_base + dst_w].fill(0);
            }
            let src_slice = &src[sy * SCREEN_W..(sy + 1) * SCREEN_W];
            let dst_slice = &mut buf[dst_base + off_x..dst_base + right_x];
            let mut sx_fp = 0u64;
            for px in dst_slice.iter_mut() {
                *px = src_slice[(sx_fp >> 16) as usize];
                sx_fp += step_x_fp;
            }
        }
    }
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
        // Circle winds CCW, so clockwise (+rotary_delta) decrements lane index and wraps 0 -> 15
        g_closed.claw_lane_f = 0.5;
        g_closed.update(
            FrameInput {
                rotary_delta: 1.0,
                ..Default::default()
            },
            &audio,
        );
        assert!(
            g_closed.claw_lane_f > 15.0,
            "closed CCW web should move clockwise and wrap past lane 0 to 15.5, got {}",
            g_closed.claw_lane_f
        );

        // Keyboard Right at bottom of Circle (lane 12, 6 o'clock) should move visually RIGHT (+lane)
        let mut g_kb = Game::new(1, false, UserSettings::default());
        g_kb.start_immediately_at_wave(1, &audio);
        let before = g_kb.claw_lane_f;
        g_kb.update(
            FrameInput {
                right: true,
                ..Default::default()
            },
            &audio,
        );
        assert!(
            g_kb.claw_lane_f > before,
            "keyboard Right at bottom of Circle should move right (+lane), got {} vs {}",
            g_kb.claw_lane_f,
            before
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

    #[test]
    fn fightbox_r5_gamepad_buttons_and_bindings_work() {
        use crate::gamepad::GamepadButtonEvent;

        let mut s = UserSettings::default();
        s.bind_fire = Some(BindableInput::Gamepad(0));
        s.bind_superzapper = Some(BindableInput::Gamepad(1));
        s.bind_start_1p = Some(BindableInput::Gamepad(8));
        let roundtrip = UserSettings::parse_str(&s.to_file_string());
        assert_eq!(roundtrip.bind_fire, Some(BindableInput::Gamepad(0)));
        assert_eq!(roundtrip.bind_superzapper, Some(BindableInput::Gamepad(1)));
        assert_eq!(roundtrip.bind_start_1p, Some(BindableInput::Gamepad(8)));

        // Default FightBox R5 buttons without custom overrides: b0=Fire, b1=Zap, b8=Start, b9=Options
        let def = UserSettings::default();
        let mut inp = InputState::new();
        inp.handle_gamepad_events(
            &[
                GamepadButtonEvent { button: 0, pressed: true },
                GamepadButtonEvent { button: 1, pressed: true },
                GamepadButtonEvent { button: 9, pressed: true },
            ],
            (1 << 0) | (1 << 1) | (1 << 9),
            &def,
            false,
        );
        let fi = inp.sample_frame(&def, true);
        assert!(fi.fire && fi.fire_pressed, "b0 should fire");
        assert!(fi.superzapper_pressed, "b1 should trigger superzapper");
        assert!(fi.options_pressed, "b9 should open Options menu");
        assert!(fi.pad_used);
    }

    #[test]
    fn usb_gamepad_axes_and_retro10btn_modern_layouts_work() {
        use crate::gamepad::{GamepadAxes, GamepadButtonEvent, PadLayout};

        let def = UserSettings::default();

        // Retro 2-axis 10-button pad (SWITCH CO.,LTD. USB Gamepad 0079:0011):
        // D-pad left/right + b2 Fire, b1 Superzapper, b9 Start, b8 Options (does NOT force rotary mode)
        let mut inp = InputState::new();
        inp.handle_gamepad_axes(GamepadAxes {
            left: true,
            menu_left: true,
            layout: PadLayout::Retro10Btn,
            ..Default::default()
        });
        inp.handle_gamepad_events(
            &[
                GamepadButtonEvent { button: 2, pressed: true },
                GamepadButtonEvent { button: 1, pressed: true },
                GamepadButtonEvent { button: 9, pressed: true },
                GamepadButtonEvent { button: 8, pressed: true },
            ],
            (1 << 2) | (1 << 1) | (1 << 9) | (1 << 8),
            &def,
            false,
        );
        let fi = inp.sample_frame(&def, false);
        assert!(fi.left && fi.left_pressed, "D-pad left should steer and step menus");
        assert!(fi.fire && fi.fire_pressed, "Retro b2 (B) should fire");
        assert!(fi.superzapper_pressed, "Retro b1 (A) should trigger superzapper");
        assert!(fi.start_1p_pressed, "Retro b9 (Start) should start 1P");
        assert!(fi.options_pressed, "Retro b8 (Select) should open Options");
        assert!(!fi.pad_used, "Standard gamepad should not force FightBox rotary mode");

        // Modern dual-stick pad (Xbox/PlayStation/Switch Pro):
        let mut inp2 = InputState::new();
        inp2.handle_gamepad_axes(GamepadAxes {
            right: true,
            menu_up: true,
            layout: PadLayout::Modern,
            ..Default::default()
        });
        inp2.handle_gamepad_events(
            &[
                GamepadButtonEvent { button: 0, pressed: true },
                GamepadButtonEvent { button: 1, pressed: true },
                GamepadButtonEvent { button: 7, pressed: true },
                GamepadButtonEvent { button: 6, pressed: true },
            ],
            (1 << 0) | (1 << 1) | (1 << 7) | (1 << 6),
            &def,
            false,
        );
        let fi2 = inp2.sample_frame(&def, false);
        assert!(fi2.right && fi2.up_pressed, "Modern stick/hat should steer and navigate menus");
        assert!(fi2.fire && fi2.fire_pressed, "Modern b0 (A) should fire");
        assert!(fi2.superzapper_pressed, "Modern b1 (B) should trigger superzapper");
        assert!(fi2.start_1p_pressed, "Modern b7 (Start) should start 1P");
        assert!(fi2.options_pressed, "Modern b6 (Back) should open Options");
        assert!(!fi2.pad_used, "Modern gamepad should not force FightBox rotary mode");
    }
}
