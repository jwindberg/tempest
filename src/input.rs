//! Keyboard, mouse, and USB arcade spinner (FightBox R5 / Omron optical encoder) input handler.
//!
//! Features:
//! - Standard Tempest keyboard + mouse controls
//! - Dual-axis raw HID relative motion (`raw_dx`, `raw_dy`) for X/Y/Auto spinner axis selection,
//!   ultra-fine CPR sensitivity (`0.0005..=0.25`), direction invert, and live calibration telemetry
//! - Custom press-to-bind remapping for FightBox R5 Sanwa buttons (keyboard keys & mouse buttons)
//! - Menu navigation (`Up`/`Down`/`Left`/`Right`, `O`/`Tab` for Options, `F11` for Fullscreen)

use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::game::FrameInput;
use crate::gamepad::{GamepadAxes, GamepadButtonEvent, PadLayout};
use crate::settings::{BindableInput, SpinnerAxis, UserSettings};

pub struct InputState {
    left: bool,
    right: bool,
    pad_left: bool,
    pad_right: bool,
    pad_layout: PadLayout,
    fire_key: bool,
    fire_mouse: bool,
    fire_custom: bool,
    fire_pad: bool,
    fire_pressed: bool,
    superzapper_pressed: bool,
    start_1p_pressed: bool,
    start_2p_pressed: bool,
    up_pressed: bool,
    down_pressed: bool,
    left_pressed: bool,
    right_pressed: bool,
    options_pressed: bool,
    back_pressed: bool,
    toggle_rotary_pressed: bool,
    toggle_glow_pressed: bool,
    toggle_mute_pressed: bool,
    toggle_fullscreen_pressed: bool,
    pause_pressed: bool,
    sens_dec_pressed: bool,
    sens_inc_pressed: bool,
    alt_held: bool,
    pad_used_this_frame: bool,

    /// Raw relative HID motion accumulated since the previous 60 Hz frame.
    raw_dx_accum: f32,
    raw_dy_accum: f32,

    /// When true, the next non-Escape key or mouse button press is captured for button remapping.
    pub capture_mode: bool,
    captured_input: Option<BindableInput>,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            left: false,
            right: false,
            pad_left: false,
            pad_right: false,
            pad_layout: PadLayout::ArcadeSpinner,
            fire_key: false,
            fire_mouse: false,
            fire_custom: false,
            fire_pad: false,
            fire_pressed: false,
            superzapper_pressed: false,
            start_1p_pressed: false,
            start_2p_pressed: false,
            up_pressed: false,
            down_pressed: false,
            left_pressed: false,
            right_pressed: false,
            options_pressed: false,
            back_pressed: false,
            toggle_rotary_pressed: false,
            toggle_glow_pressed: false,
            toggle_mute_pressed: false,
            toggle_fullscreen_pressed: false,
            pause_pressed: false,
            sens_dec_pressed: false,
            sens_inc_pressed: false,
            alt_held: false,
            pad_used_this_frame: false,
            raw_dx_accum: 0.0,
            raw_dy_accum: 0.0,
            capture_mode: false,
            captured_input: None,
        }
    }

    pub fn handle_key(
        &mut self,
        key: PhysicalKey,
        state: ElementState,
        repeat: bool,
        settings: &UserSettings,
    ) {
        let PhysicalKey::Code(code) = key else {
            return;
        };
        let down = state == ElementState::Pressed;
        let fresh = down && !repeat;

        if matches!(code, KeyCode::AltLeft | KeyCode::AltRight) {
            self.alt_held = down;
        }

        // Capture mode for interactive button remapping
        if self.capture_mode {
            if fresh {
                if code == KeyCode::Escape {
                    self.back_pressed = true;
                } else {
                    self.captured_input = Some(BindableInput::Key(code));
                }
            }
            return;
        }

        // Fullscreen shortcut: F11 or Alt+Enter
        if fresh && (code == KeyCode::F11 || (code == KeyCode::Enter && self.alt_held)) {
            self.toggle_fullscreen_pressed = true;
            return;
        }

        // Custom user bindings (FightBox R5 Sanwa keys, etc.)
        let bind = BindableInput::Key(code);
        if settings.bind_fire == Some(bind) {
            self.fire_custom = down;
            if fresh {
                self.fire_pressed = true;
            }
        }
        if fresh && settings.bind_superzapper == Some(bind) {
            self.superzapper_pressed = true;
        }
        if fresh && settings.bind_start_1p == Some(bind) {
            self.start_1p_pressed = true;
        }
        if fresh && settings.bind_start_2p == Some(bind) {
            self.start_2p_pressed = true;
        }
        if fresh && settings.bind_pause == Some(bind) {
            self.pause_pressed = true;
        }

        match code {
            KeyCode::ArrowLeft | KeyCode::KeyA => {
                self.left = down;
                if fresh {
                    self.left_pressed = true;
                }
            }
            KeyCode::ArrowRight | KeyCode::KeyD => {
                self.right = down;
                if fresh {
                    self.right_pressed = true;
                }
            }
            KeyCode::ArrowUp | KeyCode::KeyW => {
                if fresh {
                    self.up_pressed = true;
                }
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                if fresh {
                    self.down_pressed = true;
                }
            }
            KeyCode::Space | KeyCode::KeyZ => {
                self.fire_key = down;
                if fresh {
                    self.fire_pressed = true;
                }
            }
            KeyCode::KeyX | KeyCode::KeyC | KeyCode::ShiftLeft | KeyCode::ShiftRight => {
                if fresh {
                    self.superzapper_pressed = true;
                }
            }
            KeyCode::Enter | KeyCode::Digit1 => {
                if fresh {
                    self.start_1p_pressed = true;
                }
            }
            KeyCode::Digit2 => {
                if fresh {
                    self.start_2p_pressed = true;
                }
            }
            KeyCode::KeyO | KeyCode::Tab => {
                if fresh {
                    self.options_pressed = true;
                }
            }
            KeyCode::Escape => {
                if fresh {
                    self.back_pressed = true;
                }
            }
            KeyCode::KeyR => {
                if fresh {
                    self.toggle_rotary_pressed = true;
                }
            }
            KeyCode::KeyG => {
                if fresh {
                    self.toggle_glow_pressed = true;
                }
            }
            KeyCode::KeyM => {
                if fresh {
                    self.toggle_mute_pressed = true;
                }
            }
            KeyCode::KeyP => {
                if fresh {
                    self.pause_pressed = true;
                }
            }
            KeyCode::BracketLeft => {
                if fresh {
                    self.sens_dec_pressed = true;
                }
            }
            KeyCode::BracketRight => {
                if fresh {
                    self.sens_inc_pressed = true;
                }
            }
            _ => {}
        }
    }

    pub fn handle_mouse_button(
        &mut self,
        button: MouseButton,
        state: ElementState,
        settings: &UserSettings,
    ) {
        let down = state == ElementState::Pressed;

        if self.capture_mode {
            if down {
                self.captured_input = Some(BindableInput::Mouse(button));
            }
            return;
        }

        let bind = BindableInput::Mouse(button);
        if settings.bind_fire == Some(bind) {
            self.fire_custom = down;
            if down {
                self.fire_pressed = true;
            }
        }
        if down && settings.bind_superzapper == Some(bind) {
            self.superzapper_pressed = true;
        }
        if down && settings.bind_start_1p == Some(bind) {
            self.start_1p_pressed = true;
        }
        if down && settings.bind_start_2p == Some(bind) {
            self.start_2p_pressed = true;
        }
        if down && settings.bind_pause == Some(bind) {
            self.pause_pressed = true;
        }

        match button {
            MouseButton::Left => {
                self.fire_mouse = down;
                if down {
                    self.fire_pressed = true;
                }
            }
            MouseButton::Right | MouseButton::Middle => {
                if down {
                    self.superzapper_pressed = true;
                }
            }
            _ => {}
        }
    }

    /// Process USB gamepad D-pad / analog stick axes and update detected controller layout.
    pub fn handle_gamepad_axes(&mut self, axes: GamepadAxes) {
        self.pad_layout = axes.layout;
        self.pad_left = axes.left;
        self.pad_right = axes.right;
        if axes.menu_left {
            self.left_pressed = true;
        }
        if axes.menu_right {
            self.right_pressed = true;
        }
        if axes.menu_up {
            self.up_pressed = true;
        }
        if axes.menu_down {
            self.down_pressed = true;
        }
    }

    /// Process USB joystick / gamepad / FightBox R5 Sanwa button events.
    pub fn handle_gamepad_events(
        &mut self,
        events: &[GamepadButtonEvent],
        held_mask: u32,
        settings: &UserSettings,
        in_menu: bool,
    ) {
        for &ev in events {
            if ev.pressed && self.pad_layout == PadLayout::ArcadeSpinner {
                self.pad_used_this_frame = true;
            }
            if self.capture_mode {
                if ev.pressed {
                    self.captured_input = Some(BindableInput::Gamepad(ev.button));
                }
                continue;
            }

            let bind = BindableInput::Gamepad(ev.button);
            let mut handled_by_custom = false;

            if settings.bind_fire == Some(bind) {
                self.fire_custom = ev.pressed;
                if ev.pressed {
                    self.fire_pressed = true;
                }
                handled_by_custom = true;
            }
            if settings.bind_superzapper == Some(bind) {
                if ev.pressed {
                    self.superzapper_pressed = true;
                }
                handled_by_custom = true;
            }
            if settings.bind_start_1p == Some(bind) {
                if ev.pressed {
                    self.start_1p_pressed = true;
                }
                handled_by_custom = true;
            }
            if settings.bind_start_2p == Some(bind) {
                if ev.pressed {
                    self.start_2p_pressed = true;
                }
                handled_by_custom = true;
            }
            if settings.bind_pause == Some(bind) {
                if ev.pressed {
                    self.pause_pressed = true;
                }
                handled_by_custom = true;
            }

            if handled_by_custom {
                continue;
            }

            match self.pad_layout {
                PadLayout::ArcadeSpinner => {
                    // Default FightBox R5 Sanwa button layout (`b0, b1, b2, b3, b8, b9`):
                    // - b0 / b2: Fire (also Confirm / Start 1P)
                    // - b1 / b3: Superzapper (also Back / Cancel in menus)
                    // - b8:      Start 1P (or Pause during gameplay)
                    // - b9:      Options menu (or Back from menus)
                    match ev.button {
                        0 | 2 => {
                            if ev.pressed {
                                self.fire_pressed = true;
                            }
                        }
                        1 | 3 => {
                            if ev.pressed {
                                if in_menu {
                                    self.back_pressed = true;
                                } else {
                                    self.superzapper_pressed = true;
                                }
                            }
                        }
                        8 => {
                            if ev.pressed {
                                self.start_1p_pressed = true;
                                if !in_menu {
                                    self.pause_pressed = true;
                                }
                            }
                        }
                        9 => {
                            if ev.pressed {
                                if in_menu {
                                    self.back_pressed = true;
                                } else {
                                    self.options_pressed = true;
                                }
                            }
                        }
                        4 => {
                            if ev.pressed {
                                self.start_1p_pressed = true;
                            }
                        }
                        5 => {
                            if ev.pressed {
                                self.start_2p_pressed = true;
                            }
                        }
                        _ => {}
                    }
                }
                PadLayout::Retro10Btn => {
                    // Retro-Bit Sega / SNES / SWITCH CO.,LTD. 10-button USB pad (0079:0011):
                    // - b2 (B) / b3 (Y) / b4 (L): Fire (also Confirm / Start 1P)
                    // - b1 (A) / b0 (X) / b5 (R): Superzapper (b1 = Back in menus)
                    // - b9 (Start):               Start 1P (or Pause during gameplay)
                    // - b8 (Select / Mode):       Options menu (or Back from menus)
                    match ev.button {
                        2 | 3 | 4 => {
                            if ev.pressed {
                                self.fire_pressed = true;
                            }
                        }
                        1 => {
                            if ev.pressed {
                                if in_menu {
                                    self.back_pressed = true;
                                } else {
                                    self.superzapper_pressed = true;
                                }
                            }
                        }
                        0 | 5 => {
                            if ev.pressed && !in_menu {
                                self.superzapper_pressed = true;
                            }
                        }
                        9 => {
                            if ev.pressed {
                                self.start_1p_pressed = true;
                                if !in_menu {
                                    self.pause_pressed = true;
                                }
                            }
                        }
                        8 => {
                            if ev.pressed {
                                if in_menu {
                                    self.back_pressed = true;
                                } else {
                                    self.options_pressed = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                PadLayout::Modern => {
                    // Standard Xbox / PlayStation / Switch Pro USB gamepad:
                    // - b0 (A/Cross) / b2 (X/Square) / b4 (LB): Fire (also Confirm / Start 1P)
                    // - b1 (B/Circle) / b3 (Y/Triangle) / b5 (RB): Superzapper (b1 = Back in menus)
                    // - b7 / b9 (Start/Menu):                   Start 1P (or Pause during gameplay)
                    // - b6 / b8 (Back/Select):                  Options menu (or Back from menus)
                    match ev.button {
                        0 | 2 | 4 => {
                            if ev.pressed {
                                self.fire_pressed = true;
                            }
                        }
                        1 => {
                            if ev.pressed {
                                if in_menu {
                                    self.back_pressed = true;
                                } else {
                                    self.superzapper_pressed = true;
                                }
                            }
                        }
                        3 | 5 => {
                            if ev.pressed && !in_menu {
                                self.superzapper_pressed = true;
                            }
                        }
                        7 | 9 => {
                            if ev.pressed {
                                self.start_1p_pressed = true;
                                if !in_menu {
                                    self.pause_pressed = true;
                                }
                            }
                        }
                        6 | 8 => {
                            if ev.pressed {
                                if in_menu {
                                    self.back_pressed = true;
                                } else {
                                    self.options_pressed = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        // Continuous held-fire state for default Fire buttons of the active controller layout
        // unless those buttons were explicitly bound to another action.
        let is_default_fire_btn = |b: u8| -> bool {
            let bind = Some(BindableInput::Gamepad(b));
            settings.bind_superzapper != bind
                && settings.bind_start_1p != bind
                && settings.bind_start_2p != bind
                && settings.bind_pause != bind
        };
        let default_fire_btns: &[u8] = match self.pad_layout {
            PadLayout::ArcadeSpinner => &[0, 2],
            PadLayout::Retro10Btn => &[2, 3, 4],
            PadLayout::Modern => &[0, 2, 4],
        };
        let default_fire_held = default_fire_btns
            .iter()
            .any(|&b| is_default_fire_btn(b) && (held_mask & (1u32 << b)) != 0);
        let custom_fire_held = match settings.bind_fire {
            Some(BindableInput::Gamepad(b)) if b < 32 => (held_mask & (1u32 << b)) != 0,
            _ => false,
        };
        self.fire_pad = default_fire_held || custom_fire_held;
    }

    /// Feed raw relative HID mouse/spinner motion `(dx, dy)` from `DeviceEvent::MouseMotion`.
    pub fn handle_rotary_motion(&mut self, dx: f64, dy: f64) {
        self.raw_dx_accum += dx as f32;
        self.raw_dy_accum += dy as f32;
    }

    pub fn take_pause_pressed(&mut self) -> bool {
        std::mem::take(&mut self.pause_pressed)
    }

    pub fn take_toggle_glow_pressed(&mut self) -> bool {
        std::mem::take(&mut self.toggle_glow_pressed)
    }

    pub fn take_toggle_mute_pressed(&mut self) -> bool {
        std::mem::take(&mut self.toggle_mute_pressed)
    }

    pub fn take_toggle_fullscreen_pressed(&mut self) -> bool {
        std::mem::take(&mut self.toggle_fullscreen_pressed)
    }

    pub fn take_sens_delta(&mut self) -> i32 {
        let mut d = 0;
        if std::mem::take(&mut self.sens_dec_pressed) {
            d -= 1;
        }
        if std::mem::take(&mut self.sens_inc_pressed) {
            d += 1;
        }
        d
    }

    pub fn sample_frame(&mut self, settings: &UserSettings, rotary_active: bool) -> FrameInput {
        let raw_dx = std::mem::take(&mut self.raw_dx_accum);
        let raw_dy = std::mem::take(&mut self.raw_dy_accum);

        let rotary_delta = if rotary_active {
            let raw = match settings.spinner_axis {
                SpinnerAxis::X => raw_dx,
                SpinnerAxis::Y => raw_dy,
                SpinnerAxis::Auto => {
                    if raw_dx.abs() >= raw_dy.abs() {
                        raw_dx
                    } else {
                        raw_dy
                    }
                }
            };
            let sign = if settings.spinner_invert { -1.0 } else { 1.0 };
            raw * settings.spinner_sensitivity * sign
        } else {
            0.0
        };

        FrameInput {
            left: self.left || self.pad_left,
            right: self.right || self.pad_right,
            fire: self.fire_key || self.fire_mouse || self.fire_custom || self.fire_pad,
            fire_pressed: std::mem::take(&mut self.fire_pressed),
            superzapper_pressed: std::mem::take(&mut self.superzapper_pressed),
            start_1p_pressed: std::mem::take(&mut self.start_1p_pressed),
            start_2p_pressed: std::mem::take(&mut self.start_2p_pressed),
            up_pressed: std::mem::take(&mut self.up_pressed),
            down_pressed: std::mem::take(&mut self.down_pressed),
            left_pressed: std::mem::take(&mut self.left_pressed),
            right_pressed: std::mem::take(&mut self.right_pressed),
            options_pressed: std::mem::take(&mut self.options_pressed),
            back_pressed: std::mem::take(&mut self.back_pressed),
            toggle_rotary_pressed: std::mem::take(&mut self.toggle_rotary_pressed),
            rotary_delta,
            raw_dx,
            raw_dy,
            captured_input: self.captured_input.take(),
            pad_used: std::mem::take(&mut self.pad_used_this_frame),
        }
    }
}
