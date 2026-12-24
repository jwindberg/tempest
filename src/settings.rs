//! Persistent user settings, arcade DIP-switch options, FightBox R5 spinner configuration,
//! and custom button bindings.
//!
//! Stored as clean human-readable `KEY=VALUE` lines in the OS user data directory:
//! - Linux:   `$XDG_DATA_HOME/tempest/settings.txt` or `~/.local/share/tempest/settings.txt`
//! - macOS:   `~/Library/Application Support/tempest/settings.txt`
//! - Windows: `%APPDATA%\tempest\settings.txt`

use std::fs;
use std::path::PathBuf;

use winit::event::MouseButton;
use winit::keyboard::KeyCode;

/// Authentic 1981 Atari Tempest cabinet DIP difficulty (`ALWELG.MAC:470-518`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "EASY",
            Difficulty::Medium => "MEDIUM",
            Difficulty::Hard => "HARD",
        }
    }

    pub fn cycle(self, dir: i32) -> Self {
        const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];
        let idx = ALL.iter().position(|&d| d == self).unwrap_or(1) as i32;
        ALL[(idx + dir).rem_euclid(3) as usize]
    }

    fn as_str(self) -> &'static str {
        self.label()
    }

    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "EASY" => Difficulty::Easy,
            "HARD" => Difficulty::Hard,
            _ => Difficulty::Medium,
        }
    }
}

/// CRT vector beam brightness preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeamBrightness {
    Low,
    Normal,
    High,
}

impl BeamBrightness {
    pub fn label(self) -> &'static str {
        match self {
            BeamBrightness::Low => "LOW",
            BeamBrightness::Normal => "NORMAL",
            BeamBrightness::High => "HIGH",
        }
    }

    pub fn multiplier(self) -> f32 {
        match self {
            BeamBrightness::Low => 0.78,
            BeamBrightness::Normal => 1.0,
            BeamBrightness::High => 1.25,
        }
    }

    pub fn cycle(self, dir: i32) -> Self {
        const ALL: [BeamBrightness; 3] = [
            BeamBrightness::Low,
            BeamBrightness::Normal,
            BeamBrightness::High,
        ];
        let idx = ALL.iter().position(|&b| b == self).unwrap_or(1) as i32;
        ALL[(idx + dir).rem_euclid(3) as usize]
    }

    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "LOW" => BeamBrightness::Low,
            "HIGH" => BeamBrightness::High,
            _ => BeamBrightness::Normal,
        }
    }
}

/// How rotary/spinner cursor capture behaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinnerMode {
    Off,
    Toggle,
    AlwaysOn,
}

impl SpinnerMode {
    pub fn label(self) -> &'static str {
        match self {
            SpinnerMode::Off => "KEYBOARD ONLY",
            SpinnerMode::Toggle => "HYBRID (R)",
            SpinnerMode::AlwaysOn => "SPINNER (R5)",
        }
    }

    pub fn cycle(self, dir: i32) -> Self {
        const ALL: [SpinnerMode; 3] = [
            SpinnerMode::Off,
            SpinnerMode::Toggle,
            SpinnerMode::AlwaysOn,
        ];
        let idx = ALL.iter().position(|&m| m == self).unwrap_or(1) as i32;
        ALL[(idx + dir).rem_euclid(3) as usize]
    }

    fn as_str(self) -> &'static str {
        match self {
            SpinnerMode::Off => "OFF",
            SpinnerMode::Toggle => "TOGGLE",
            SpinnerMode::AlwaysOn => "ALWAYS",
        }
    }

    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "OFF" => SpinnerMode::Off,
            "ALWAYS" | "ALWAYS ON" => SpinnerMode::AlwaysOn,
            _ => SpinnerMode::Toggle,
        }
    }
}

/// Which relative HID mouse axis drives the spinner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinnerAxis {
    X,
    Y,
    Auto,
}

impl SpinnerAxis {
    pub fn label(self) -> &'static str {
        match self {
            SpinnerAxis::X => "X-AXIS",
            SpinnerAxis::Y => "Y-AXIS",
            SpinnerAxis::Auto => "AUTO",
        }
    }

    pub fn cycle(self, dir: i32) -> Self {
        const ALL: [SpinnerAxis; 3] = [SpinnerAxis::X, SpinnerAxis::Y, SpinnerAxis::Auto];
        let idx = ALL.iter().position(|&a| a == self).unwrap_or(0) as i32;
        ALL[(idx + dir).rem_euclid(3) as usize]
    }

    fn as_str(self) -> &'static str {
        match self {
            SpinnerAxis::X => "X",
            SpinnerAxis::Y => "Y",
            SpinnerAxis::Auto => "AUTO",
        }
    }

    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "Y" | "Y-AXIS" => SpinnerAxis::Y,
            "AUTO" => SpinnerAxis::Auto,
            _ => SpinnerAxis::X,
        }
    }
}

/// A remappable input binding (keyboard key, mouse button, or USB arcade joystick button).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindableInput {
    Key(KeyCode),
    Mouse(MouseButton),
    Gamepad(u8), // 0-based USB joystick button index (e.g., FightBox R5 b0, b1, b2, b3, b8, b9)
}

impl BindableInput {
    pub fn label(self) -> String {
        match self {
            BindableInput::Key(k) => key_to_str(k).to_string(),
            BindableInput::Mouse(b) => match b {
                MouseButton::Left => "MOUSE LEFT".to_string(),
                MouseButton::Right => "MOUSE RIGHT".to_string(),
                MouseButton::Middle => "MOUSE MID".to_string(),
                MouseButton::Back => "MOUSE BACK".to_string(),
                MouseButton::Forward => "MOUSE FWD".to_string(),
                MouseButton::Other(n) => format!("MOUSE {n}"),
            },
            BindableInput::Gamepad(b) => format!("PAD B{b}"),
        }
    }

    pub fn serialize(self) -> String {
        match self {
            BindableInput::Key(k) => format!("KEY:{}", key_to_str(k)),
            BindableInput::Mouse(b) => match b {
                MouseButton::Left => "MOUSE:LEFT".to_string(),
                MouseButton::Right => "MOUSE:RIGHT".to_string(),
                MouseButton::Middle => "MOUSE:MIDDLE".to_string(),
                MouseButton::Back => "MOUSE:BACK".to_string(),
                MouseButton::Forward => "MOUSE:FORWARD".to_string(),
                MouseButton::Other(n) => format!("MOUSE:{n}"),
            },
            BindableInput::Gamepad(b) => format!("PAD:{b}"),
        }
    }

    pub fn deserialize(s: &str) -> Option<Self> {
        let s = s.trim();
        if let Some(rest) = s.strip_prefix("KEY:") {
            str_to_key(rest).map(BindableInput::Key)
        } else if let Some(rest) = s.strip_prefix("MOUSE:") {
            let b = match rest {
                "LEFT" => MouseButton::Left,
                "RIGHT" => MouseButton::Right,
                "MIDDLE" => MouseButton::Middle,
                "BACK" => MouseButton::Back,
                "FORWARD" => MouseButton::Forward,
                other => MouseButton::Other(other.parse::<u16>().ok()?),
            };
            Some(BindableInput::Mouse(b))
        } else if let Some(rest) = s.strip_prefix("PAD:") {
            rest.parse::<u8>()
                .ok()
                .filter(|&b| b < 32)
                .map(BindableInput::Gamepad)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UserSettings {
    // Arcade DIP-Switch Settings
    pub difficulty: Difficulty,
    pub starting_lives: u8,         // 2..=5 (default 3)
    pub bonus_life_interval: u32,   // 0 (None), or 10000..=70000 in 10k steps
    pub unlock_all_waves: bool,     // Home practice mode (all 28 Skill-Step levels open)
    pub expanded_32_wells: bool,    // Optional tempest_fun 32-well pack + between-wave messages
    pub classic_fuseballs: bool,    // Classic 1981 rule: Fuseballs invulnerable while centered on a rail
    pub cocktail_mode: bool,        // 2P tabletop cocktail mode (flips display 180 deg for Player 2)

    // Display & Audio
    pub glow_enabled: bool,
    pub beam_brightness: BeamBrightness,
    pub audio_volume: u8,           // 0..=100
    pub muted: bool,
    pub fullscreen: bool,

    // FightBox R5 / USB Spinner Configuration
    pub spinner_mode: SpinnerMode,
    pub spinner_axis: SpinnerAxis,
    /// Lanes moved per raw HID count (`0.0005..=0.25`; 16.0 / counts_per_rev).
    pub spinner_sensitivity: f32,
    pub spinner_invert: bool,

    // Optional Custom Bindings (work alongside built-in defaults)
    pub bind_fire: Option<BindableInput>,
    pub bind_superzapper: Option<BindableInput>,
    pub bind_start_1p: Option<BindableInput>,
    pub bind_start_2p: Option<BindableInput>,
    pub bind_pause: Option<BindableInput>,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Medium,
            starting_lives: 3,
            bonus_life_interval: 20_000,
            unlock_all_waves: false,
            expanded_32_wells: false,
            classic_fuseballs: false,
            cocktail_mode: false,
            glow_enabled: true,
            beam_brightness: BeamBrightness::Normal,
            audio_volume: 80,
            muted: false,
            fullscreen: false,
            spinner_mode: SpinnerMode::Off,
            spinner_axis: SpinnerAxis::X,
            spinner_sensitivity: 0.025,
            spinner_invert: false,
            bind_fire: None,
            bind_superzapper: None,
            bind_start_1p: None,
            bind_start_2p: None,
            bind_pause: None,
        }
    }
}

impl UserSettings {
    fn save_path() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        let base = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support"))?;

        #[cfg(target_os = "windows")]
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)?;

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;

        Some(base.join("tempest").join("settings.txt"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::save_path() else {
            return Self::default();
        };
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_str(&text)
    }

    pub fn save(&self) {
        let Some(path) = Self::save_path() else {
            return;
        };
        let payload = self.to_file_string();
        std::thread::spawn(move || {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, payload);
        });
    }

    pub fn to_file_string(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("DIFFICULTY={}\n", self.difficulty.as_str()));
        out.push_str(&format!("STARTING_LIVES={}\n", self.starting_lives));
        out.push_str(&format!("BONUS_LIFE_INTERVAL={}\n", self.bonus_life_interval));
        out.push_str(&format!("UNLOCK_ALL_WAVES={}\n", self.unlock_all_waves));
        out.push_str(&format!("EXPANDED_32_WELLS={}\n", self.expanded_32_wells));
        out.push_str(&format!("CLASSIC_FUSEBALLS={}\n", self.classic_fuseballs));
        out.push_str(&format!("COCKTAIL_MODE={}\n", self.cocktail_mode));
        out.push_str(&format!("GLOW_ENABLED={}\n", self.glow_enabled));
        out.push_str(&format!("BEAM_BRIGHTNESS={}\n", self.beam_brightness.label()));
        out.push_str(&format!("AUDIO_VOLUME={}\n", self.audio_volume));
        out.push_str(&format!("MUTED={}\n", self.muted));
        out.push_str(&format!("FULLSCREEN={}\n", self.fullscreen));
        out.push_str(&format!("SPINNER_MODE={}\n", self.spinner_mode.as_str()));
        out.push_str(&format!("SPINNER_AXIS={}\n", self.spinner_axis.as_str()));
        out.push_str(&format!("SPINNER_SENSITIVITY={:.6}\n", self.spinner_sensitivity));
        out.push_str(&format!("SPINNER_INVERT={}\n", self.spinner_invert));
        if let Some(b) = self.bind_fire {
            out.push_str(&format!("BIND_FIRE={}\n", b.serialize()));
        }
        if let Some(b) = self.bind_superzapper {
            out.push_str(&format!("BIND_SUPERZAPPER={}\n", b.serialize()));
        }
        if let Some(b) = self.bind_start_1p {
            out.push_str(&format!("BIND_START_1P={}\n", b.serialize()));
        }
        if let Some(b) = self.bind_start_2p {
            out.push_str(&format!("BIND_START_2P={}\n", b.serialize()));
        }
        if let Some(b) = self.bind_pause {
            out.push_str(&format!("BIND_PAUSE={}\n", b.serialize()));
        }
        out
    }

    pub fn parse_str(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            match k {
                "DIFFICULTY" => s.difficulty = Difficulty::from_str(v),
                "STARTING_LIVES" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.starting_lives = n.clamp(2, 5);
                    }
                }
                "BONUS_LIFE_INTERVAL" => {
                    if let Ok(n) = v.parse::<u32>() {
                        s.bonus_life_interval = if n == 0 {
                            0
                        } else {
                            ((n / 10_000) * 10_000).clamp(10_000, 70_000)
                        };
                    }
                }
                "UNLOCK_ALL_WAVES" => s.unlock_all_waves = parse_bool(v, s.unlock_all_waves),
                "EXPANDED_32_WELLS" => s.expanded_32_wells = parse_bool(v, s.expanded_32_wells),
                "CLASSIC_FUSEBALLS" => s.classic_fuseballs = parse_bool(v, s.classic_fuseballs),
                "COCKTAIL_MODE" => s.cocktail_mode = parse_bool(v, s.cocktail_mode),
                "GLOW_ENABLED" => s.glow_enabled = parse_bool(v, s.glow_enabled),
                "BEAM_BRIGHTNESS" => s.beam_brightness = BeamBrightness::from_str(v),
                "AUDIO_VOLUME" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.audio_volume = n.min(100);
                    }
                }
                "MUTED" => s.muted = parse_bool(v, s.muted),
                "FULLSCREEN" => s.fullscreen = parse_bool(v, s.fullscreen),
                "SPINNER_MODE" => s.spinner_mode = SpinnerMode::from_str(v),
                "SPINNER_AXIS" => s.spinner_axis = SpinnerAxis::from_str(v),
                "SPINNER_SENSITIVITY" => {
                    if let Ok(f) = v.parse::<f32>() {
                        if f.is_finite() {
                            s.spinner_sensitivity = f.clamp(0.0005, 0.25);
                        }
                    }
                }
                "SPINNER_INVERT" => s.spinner_invert = parse_bool(v, s.spinner_invert),
                "BIND_FIRE" => s.bind_fire = BindableInput::deserialize(v),
                "BIND_SUPERZAPPER" => s.bind_superzapper = BindableInput::deserialize(v),
                "BIND_START_1P" => s.bind_start_1p = BindableInput::deserialize(v),
                "BIND_START_2P" => s.bind_start_2p = BindableInput::deserialize(v),
                "BIND_PAUSE" => s.bind_pause = BindableInput::deserialize(v),
                _ => {}
            }
        }
        s
    }

    /// Cycle bonus life interval (`10000 -> 20000 -> ... -> 70000 -> 0 (NONE)`).
    pub fn cycle_bonus_interval(&mut self, dir: i32) {
        const OPTIONS: [u32; 8] = [
            10_000, 20_000, 30_000, 40_000, 50_000, 60_000, 70_000, 0,
        ];
        let idx = OPTIONS
            .iter()
            .position(|&x| x == self.bonus_life_interval)
            .unwrap_or(1) as i32;
        self.bonus_life_interval = OPTIONS[(idx + dir).rem_euclid(OPTIONS.len() as i32) as usize];
    }

    /// Compute sensitivity from a measured 1-full-revolution raw pulse count
    /// so 1 full knob turn = 16 lanes (one full Tempest circle).
    pub fn calibrate_from_turn_counts(&mut self, total_counts: f32) {
        let c = total_counts.abs().max(20.0);
        self.spinner_sensitivity = (16.0 / c).clamp(0.0005, 0.25);
    }

    /// Estimated raw counts per full 16-lane revolution at current sensitivity.
    pub fn estimated_counts_per_rev(&self) -> u32 {
        (16.0 / self.spinner_sensitivity.max(0.0005)).round() as u32
    }

    pub fn clear_custom_binds(&mut self) {
        self.bind_fire = None;
        self.bind_superzapper = None;
        self.bind_start_1p = None;
        self.bind_start_2p = None;
        self.bind_pause = None;
    }
}

fn parse_bool(s: &str, default: bool) -> bool {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => true,
        "false" | "0" | "no" | "off" => false,
        _ => default,
    }
}

/// Compact string serializer/parser for all common keyboard & FightBox R5 HID keys.
fn key_to_str(k: KeyCode) -> &'static str {
    match k {
        KeyCode::KeyA => "A",
        KeyCode::KeyB => "B",
        KeyCode::KeyC => "C",
        KeyCode::KeyD => "D",
        KeyCode::KeyE => "E",
        KeyCode::KeyF => "F",
        KeyCode::KeyG => "G",
        KeyCode::KeyH => "H",
        KeyCode::KeyI => "I",
        KeyCode::KeyJ => "J",
        KeyCode::KeyK => "K",
        KeyCode::KeyL => "L",
        KeyCode::KeyM => "M",
        KeyCode::KeyN => "N",
        KeyCode::KeyO => "O",
        KeyCode::KeyP => "P",
        KeyCode::KeyQ => "Q",
        KeyCode::KeyR => "R",
        KeyCode::KeyS => "S",
        KeyCode::KeyT => "T",
        KeyCode::KeyU => "U",
        KeyCode::KeyV => "V",
        KeyCode::KeyW => "W",
        KeyCode::KeyX => "X",
        KeyCode::KeyY => "Y",
        KeyCode::KeyZ => "Z",
        KeyCode::Digit0 => "0",
        KeyCode::Digit1 => "1",
        KeyCode::Digit2 => "2",
        KeyCode::Digit3 => "3",
        KeyCode::Digit4 => "4",
        KeyCode::Digit5 => "5",
        KeyCode::Digit6 => "6",
        KeyCode::Digit7 => "7",
        KeyCode::Digit8 => "8",
        KeyCode::Digit9 => "9",
        KeyCode::Space => "SPACE",
        KeyCode::Enter => "ENTER",
        KeyCode::Tab => "TAB",
        KeyCode::Backspace => "BACKSPACE",
        KeyCode::ShiftLeft => "LSHIFT",
        KeyCode::ShiftRight => "RSHIFT",
        KeyCode::ControlLeft => "LCTRL",
        KeyCode::ControlRight => "RCTRL",
        KeyCode::AltLeft => "LALT",
        KeyCode::AltRight => "RALT",
        KeyCode::ArrowUp => "UP",
        KeyCode::ArrowDown => "DOWN",
        KeyCode::ArrowLeft => "LEFT",
        KeyCode::ArrowRight => "RIGHT",
        KeyCode::Comma => "COMMA",
        KeyCode::Period => "PERIOD",
        KeyCode::Slash => "SLASH",
        KeyCode::Semicolon => "SEMICOLON",
        KeyCode::Quote => "QUOTE",
        KeyCode::BracketLeft => "LBRACKET",
        KeyCode::BracketRight => "RBRACKET",
        KeyCode::Minus => "MINUS",
        KeyCode::Equal => "EQUAL",
        KeyCode::F1 => "F1",
        KeyCode::F2 => "F2",
        KeyCode::F3 => "F3",
        KeyCode::F4 => "F4",
        KeyCode::F5 => "F5",
        KeyCode::F6 => "F6",
        KeyCode::F7 => "F7",
        KeyCode::F8 => "F8",
        KeyCode::F9 => "F9",
        KeyCode::F10 => "F10",
        KeyCode::F12 => "F12",
        KeyCode::Numpad0 => "NUM0",
        KeyCode::Numpad1 => "NUM1",
        KeyCode::Numpad2 => "NUM2",
        KeyCode::Numpad3 => "NUM3",
        KeyCode::Numpad4 => "NUM4",
        KeyCode::Numpad5 => "NUM5",
        KeyCode::Numpad6 => "NUM6",
        KeyCode::Numpad7 => "NUM7",
        KeyCode::Numpad8 => "NUM8",
        KeyCode::Numpad9 => "NUM9",
        KeyCode::NumpadEnter => "NUMENTER",
        _ => "KEY",
    }
}

fn str_to_key(s: &str) -> Option<KeyCode> {
    Some(match s {
        "A" => KeyCode::KeyA,
        "B" => KeyCode::KeyB,
        "C" => KeyCode::KeyC,
        "D" => KeyCode::KeyD,
        "E" => KeyCode::KeyE,
        "F" => KeyCode::KeyF,
        "G" => KeyCode::KeyG,
        "H" => KeyCode::KeyH,
        "I" => KeyCode::KeyI,
        "J" => KeyCode::KeyJ,
        "K" => KeyCode::KeyK,
        "L" => KeyCode::KeyL,
        "M" => KeyCode::KeyM,
        "N" => KeyCode::KeyN,
        "O" => KeyCode::KeyO,
        "P" => KeyCode::KeyP,
        "Q" => KeyCode::KeyQ,
        "R" => KeyCode::KeyR,
        "S" => KeyCode::KeyS,
        "T" => KeyCode::KeyT,
        "U" => KeyCode::KeyU,
        "V" => KeyCode::KeyV,
        "W" => KeyCode::KeyW,
        "X" => KeyCode::KeyX,
        "Y" => KeyCode::KeyY,
        "Z" => KeyCode::KeyZ,
        "0" => KeyCode::Digit0,
        "1" => KeyCode::Digit1,
        "2" => KeyCode::Digit2,
        "3" => KeyCode::Digit3,
        "4" => KeyCode::Digit4,
        "5" => KeyCode::Digit5,
        "6" => KeyCode::Digit6,
        "7" => KeyCode::Digit7,
        "8" => KeyCode::Digit8,
        "9" => KeyCode::Digit9,
        "SPACE" => KeyCode::Space,
        "ENTER" => KeyCode::Enter,
        "TAB" => KeyCode::Tab,
        "BACKSPACE" => KeyCode::Backspace,
        "LSHIFT" => KeyCode::ShiftLeft,
        "RSHIFT" => KeyCode::ShiftRight,
        "LCTRL" => KeyCode::ControlLeft,
        "RCTRL" => KeyCode::ControlRight,
        "LALT" => KeyCode::AltLeft,
        "RALT" => KeyCode::AltRight,
        "UP" => KeyCode::ArrowUp,
        "DOWN" => KeyCode::ArrowDown,
        "LEFT" => KeyCode::ArrowLeft,
        "RIGHT" => KeyCode::ArrowRight,
        "COMMA" => KeyCode::Comma,
        "PERIOD" => KeyCode::Period,
        "SLASH" => KeyCode::Slash,
        "SEMICOLON" => KeyCode::Semicolon,
        "QUOTE" => KeyCode::Quote,
        "LBRACKET" => KeyCode::BracketLeft,
        "RBRACKET" => KeyCode::BracketRight,
        "MINUS" => KeyCode::Minus,
        "EQUAL" => KeyCode::Equal,
        "F1" => KeyCode::F1,
        "F2" => KeyCode::F2,
        "F3" => KeyCode::F3,
        "F4" => KeyCode::F4,
        "F5" => KeyCode::F5,
        "F6" => KeyCode::F6,
        "F7" => KeyCode::F7,
        "F8" => KeyCode::F8,
        "F9" => KeyCode::F9,
        "F10" => KeyCode::F10,
        "F12" => KeyCode::F12,
        "NUM0" => KeyCode::Numpad0,
        "NUM1" => KeyCode::Numpad1,
        "NUM2" => KeyCode::Numpad2,
        "NUM3" => KeyCode::Numpad3,
        "NUM4" => KeyCode::Numpad4,
        "NUM5" => KeyCode::Numpad5,
        "NUM6" => KeyCode::Numpad6,
        "NUM7" => KeyCode::Numpad7,
        "NUM8" => KeyCode::Numpad8,
        "NUM9" => KeyCode::Numpad9,
        "NUMENTER" => KeyCode::NumpadEnter,
        _ => return None,
    })
}
