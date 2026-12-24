//! Authentic Dual-POKEY sound synthesizer for Tempest (1981 Atari Arcade) over `cpal`.
//!
//! Executes the exact 4-byte channel sequence tables from `reference/tempest/src/ALSOUN.MAC`
//! at Atari Tempest's 250 Hz IRQ cadence, driving 8 software POKEY channels (pure square,
//! 4-bit poly buzz, 5-bit poly grit, and 17-bit white noise at the 54 kHz POKEY base clock).
//!
//! Gracefully degrades to silent mode if no audio device is available or when muted (`M`).

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Atari Tempest 6502 clock (1.512 MHz) / 28 = 54,000 Hz POKEY base clock.
const POKEY_BASE_HZ: f64 = 54_000.0;
/// Atari Tempest IRQ rate (~250 Hz -> 4 ms per `MODSND` sound frame).
const MODSND_HZ: f64 = 250.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SoundEffect {
    ClawMove = 0,       // SIDLO: cursor crossed a lane
    PlayerFire = 1,     // SIDLA: player shot launch
    EnemyExplode = 2,   // SIDEX: enemy explosion
    PlayerDie = 3,      // SIDDI: player claw destroyed
    BonusLife = 4,      // SIDWP: special score / extra life chime
    WarpTube = 5,       // SIDT2: thrust down the tube
    WarpSpace = 6,      // SIDT3: zoom through starfield
    EnemyFire = 7,      // SIDES: enemy shot
    SpikeHit = 8,       // SIDEL: enemy spike segment destroyed
    CountdownBeep = 9,  // SIDS3: 3-second warning beep
    PulsarOn = 10,      // SIDPU: pulsar electric hum on
    PulsarOff = 11,     // SIDPO: pulsar electric hum off
    Superzapper = 12,   // High-energy rainbow zap sweep
}

impl SoundEffect {
    const ALL: [SoundEffect; 13] = [
        SoundEffect::ClawMove,
        SoundEffect::PlayerFire,
        SoundEffect::EnemyExplode,
        SoundEffect::PlayerDie,
        SoundEffect::BonusLife,
        SoundEffect::WarpTube,
        SoundEffect::WarpSpace,
        SoundEffect::EnemyFire,
        SoundEffect::SpikeHit,
        SoundEffect::CountdownBeep,
        SoundEffect::PulsarOn,
        SoundEffect::PulsarOff,
        SoundEffect::Superzapper,
    ];
}

/// One 4-byte sequence step from `ALSOUN.MAC`: `(start_val, frames_per_step, delta, count)`.
#[derive(Clone, Copy)]
struct SeqStep {
    start: u8,
    frcnt: u8,
    delta: i8,
    count: u8,
}

const fn s(start: u8, frcnt: u8, delta: u8, count: u8) -> SeqStep {
    SeqStep {
        start,
        frcnt,
        delta: delta as i8,
        count,
    }
}

// ============================================================================
// Exact Sound Sequence Tables from `reference/tempest/src/ALSOUN.MAC`
// ============================================================================

const LA3F: &[SeqStep] = &[s(0x10, 1, 7, 0x20)];
const LA3A: &[SeqStep] = &[s(0xA2, 1, 0xF8, 0x20)];

const DI1F: &[SeqStep] = &[
    s(0x08, 4, 0x20, 0x0A),
    s(0x08, 4, 1, 9),
    s(0x10, 0x0D, 4, 0x0C),
];
const DI1A: &[SeqStep] = &[
    s(0x08, 4, 0, 0x0A),
    s(0x68, 4, 0, 9),
    s(0x68, 0x12, 0xFF, 9),
];

const WP4F: &[SeqStep] = &[
    s(0x40, 1, 0, 1),
    s(0x40, 1, 0xFF, 0x40),
    s(0x30, 1, 0xFF, 0x30),
    s(0x20, 1, 0xFF, 0x20),
    s(0x18, 1, 0xFF, 0x18),
    s(0x14, 1, 0xFF, 0x14),
    s(0x12, 1, 0xFF, 0x12),
    s(0x10, 1, 0xFF, 0x10),
];
const WP4A: &[SeqStep] = &[s(0xA8, 0x93, 0, 2)];

const LO5F: &[SeqStep] = &[s(0x0F, 4, 0, 1)];
const LO5A: &[SeqStep] = &[s(0xA2, 4, 0x40, 1)];

const ES8F: &[SeqStep] = &[s(0x00, 3, 2, 9)];
const ES8A: &[SeqStep] = &[s(0x08, 3, 0xFF, 9)];

const EL7F: &[SeqStep] = &[s(0x80, 1, 0xE8, 5)];
const EL7A: &[SeqStep] = &[s(0xA1, 1, 1, 5)];

const EX2F: &[SeqStep] = &[s(0x01, 8, 2, 0x10)];
const EX2A: &[SeqStep] = &[s(0x86, 0x20, 0, 4)];

const T26F: &[SeqStep] = &[s(0xC0, 2, 0xFF, 0xFF)];
const T26A: &[SeqStep] = &[s(0x28, 2, 0, 0xF0)];

const T36F: &[SeqStep] = &[s(0x10, 0x0B, 1, 0x40)];
const T36A: &[SeqStep] = &[s(0x86, 0x40, 0, 0x0B)];

const S31F: &[SeqStep] = &[s(0x20, 0x30, 0, 3)];
const S31A: &[SeqStep] = &[s(0xA8, 0x18, 0xF8, 6)];

const PU6F: &[SeqStep] = &[s(0xB0, 2, 0, 0xFF)];
const PU6A: &[SeqStep] = &[s(0xC8, 1, 2, 0xFF), s(0xC8, 1, 2, 0xFF)];

const PO6F: &[SeqStep] = &[s(0x00, 1, 0, 1)];
const PO6A: &[SeqStep] = &[s(0xC0, 1, 0, 1)];

// Superzapper electric sweep (uses channels 1 & 2 simultaneously for dramatic crackle)
const SZ1F: &[SeqStep] = &[s(0x08, 2, 3, 0x30), s(0x60, 2, 0xFD, 0x28)];
const SZ1A: &[SeqStep] = &[s(0x0C, 3, 0xFF, 0x20), s(0x8A, 3, 0xFF, 0x20)];
const SZ2F: &[SeqStep] = &[s(0x20, 1, 5, 0x38)];
const SZ2A: &[SeqStep] = &[s(0xA9, 4, 0xFF, 0x18)];

/// One half-channel sequencer (either `AUDF` or `AUDC` of a POKEY channel).
#[derive(Clone)]
struct HalfChannel {
    seq: &'static [SeqStep],
    step_idx: usize,
    frames: u8,
    count: u8,
    current: u8,
    active: bool,
    is_amp: bool,
}

impl HalfChannel {
    fn new(is_amp: bool) -> Self {
        Self {
            seq: &[],
            step_idx: 0,
            frames: 0,
            count: 0,
            current: 0,
            active: false,
            is_amp,
        }
    }

    fn trigger(&mut self, seq: &'static [SeqStep]) {
        self.seq = seq;
        self.step_idx = 0;
        self.frames = 1;
        self.count = 1;
        self.active = !seq.is_empty();
    }

    fn stop(&mut self) {
        self.active = false;
        self.current = 0;
    }

    /// Execute one 250 Hz `MODSND` tick (`ALSOUN.MAC:270-346`).
    fn tick(&mut self) {
        if !self.active {
            return;
        }
        self.frames = self.frames.saturating_sub(1);
        if self.frames > 0 {
            return;
        }
        self.count = self.count.saturating_sub(1);
        if self.count == 0 {
            if self.step_idx >= self.seq.len() {
                self.active = false;
                if self.is_amp {
                    self.current = 0;
                }
                return;
            }
            let st = self.seq[self.step_idx];
            self.step_idx += 1;
            self.current = st.start;
            self.frames = st.frcnt.max(1);
            self.count = st.count.max(1);
        } else if self.step_idx > 0 {
            let st = self.seq[self.step_idx - 1];
            self.frames = st.frcnt.max(1);
            let next = self.current.wrapping_add(st.delta as u8);
            if self.is_amp {
                // Authentic ALSOUN.MAC masking: preserve upper 4 noise/distortion bits
                self.current = (self.current & 0xF0) | (next & 0x0F);
            } else {
                self.current = next;
            }
        }
    }
}

/// One POKEY sound channel (oscillator + polynomial LFSR noise).
struct PokeyChannel {
    freq_seq: HalfChannel,
    amp_seq: HalfChannel,
    phase: f64,
    out_high: bool,
    lfsr4: u8,
    lfsr5: u8,
    lfsr17: u32,
}

impl PokeyChannel {
    fn new(seed: u32) -> Self {
        Self {
            freq_seq: HalfChannel::new(false),
            amp_seq: HalfChannel::new(true),
            phase: 0.0,
            out_high: false,
            lfsr4: 0x0F,
            lfsr5: 0x1F,
            lfsr17: (seed ^ 0x1A55D) & 0x1FFFF | 1,
        }
    }

    fn trigger(&mut self, freq_seq: &'static [SeqStep], amp_seq: &'static [SeqStep]) {
        self.freq_seq.trigger(freq_seq);
        self.amp_seq.trigger(amp_seq);
    }

    fn stop(&mut self) {
        self.freq_seq.stop();
        self.amp_seq.stop();
    }

    fn tick_sequencer(&mut self) {
        self.freq_seq.tick();
        self.amp_seq.tick();
    }

    fn step_lfsr4(&mut self) -> bool {
        let bit = ((self.lfsr4 >> 3) ^ (self.lfsr4 >> 2)) & 1;
        self.lfsr4 = ((self.lfsr4 << 1) | bit) & 0x0F;
        if self.lfsr4 == 0 {
            self.lfsr4 = 0x0F;
        }
        (self.lfsr4 & 1) != 0
    }

    fn step_lfsr5(&mut self) -> bool {
        let bit = ((self.lfsr5 >> 4) ^ (self.lfsr5 >> 2)) & 1;
        self.lfsr5 = ((self.lfsr5 << 1) | bit) & 0x1F;
        if self.lfsr5 == 0 {
            self.lfsr5 = 0x1F;
        }
        (self.lfsr5 & 1) != 0
    }

    fn step_lfsr17(&mut self) -> bool {
        let bit = ((self.lfsr17 >> 16) ^ (self.lfsr17 >> 11)) & 1;
        self.lfsr17 = ((self.lfsr17 << 1) | bit) & 0x1FFFF;
        if self.lfsr17 == 0 {
            self.lfsr17 = 0x1FFFF;
        }
        (self.lfsr17 & 1) != 0
    }

    /// Generate one audio sample at `sample_rate`.
    fn next_sample(&mut self, sample_rate: f64) -> f32 {
        let audc = self.amp_seq.current;
        let vol = (audc & 0x0F) as f32 / 15.0;
        if vol <= 0.0 || (!self.amp_seq.active && !self.freq_seq.active) {
            return 0.0;
        }
        let dist = audc >> 5; // POKEY distortion bits D7..D5
        let audf = self.freq_seq.current as f64;
        // Toggle rate = POKEY_BASE_HZ / (AUDF + 1)
        let toggle_hz = POKEY_BASE_HZ / (audf + 1.0);
        self.phase += toggle_hz / sample_rate;
        let ticks = self.phase as u32;
        if ticks > 0 {
            self.phase -= ticks as f64;
            let clamped = ticks.min(8);
            for _ in 0..clamped {
                let p5 = self.step_lfsr5();
                let p4 = self.step_lfsr4();
                let p17 = self.step_lfsr17();
                match dist {
                    // 0xA0 / 0xE0: Pure tone square wave
                    5 | 7 => self.out_high = !self.out_high,
                    // 0x80: 17-bit white noise
                    4 => self.out_high = p17,
                    // 0xC0: 4-bit metallic buzz / bass
                    6 => self.out_high = p4,
                    // 0x40 / 0x60: 5-bit gated pure tone
                    2 | 3 => {
                        if p5 {
                            self.out_high = !self.out_high;
                        }
                    }
                    // 0x20: 5-bit + 4-bit harsh metallic
                    1 => {
                        if p5 {
                            self.out_high = p4;
                        }
                    }
                    // 0x00: 5-bit + 17-bit crunchy noise
                    _ => {
                        if p5 {
                            self.out_high = p17;
                        }
                    }
                }
            }
        }
        if self.out_high {
            vol
        } else {
            -vol
        }
    }
}

struct DualPokeyState {
    channels: [PokeyChannel; 8],
    tick_accum: f64,
    muted: bool,
    volume: f32,
}

impl DualPokeyState {
    fn new() -> Self {
        Self {
            channels: std::array::from_fn(|i| PokeyChannel::new((i as u32 + 1) * 7919)),
            tick_accum: 0.0,
            muted: false,
            volume: 0.8,
        }
    }

    fn stop_all(&mut self) {
        for ch in &mut self.channels {
            ch.stop();
        }
    }

    fn play(&mut self, sfx: SoundEffect) {
        if self.muted {
            return;
        }
        // Channel mapping mirrors ALSOUN.MAC (channels 1..=8 -> index 0..=7)
        match sfx {
            SoundEffect::PlayerDie => self.channels[0].trigger(DI1F, DI1A),
            SoundEffect::EnemyExplode => self.channels[1].trigger(EX2F, EX2A),
            SoundEffect::PlayerFire => self.channels[2].trigger(LA3F, LA3A),
            SoundEffect::BonusLife => self.channels[3].trigger(WP4F, WP4A),
            SoundEffect::ClawMove => self.channels[4].trigger(LO5F, LO5A),
            SoundEffect::WarpTube => self.channels[5].trigger(T26F, T26A),
            SoundEffect::WarpSpace => self.channels[5].trigger(T36F, T36A),
            SoundEffect::PulsarOn => self.channels[5].trigger(PU6F, PU6A),
            SoundEffect::PulsarOff => self.channels[5].trigger(PO6F, PO6A),
            SoundEffect::SpikeHit => self.channels[6].trigger(EL7F, EL7A),
            SoundEffect::EnemyFire => self.channels[7].trigger(ES8F, ES8A),
            SoundEffect::CountdownBeep => self.channels[0].trigger(S31F, S31A),
            SoundEffect::Superzapper => {
                self.channels[0].trigger(SZ1F, SZ1A);
                self.channels[1].trigger(SZ2F, SZ2A);
            }
        }
    }

    fn render_into(&mut self, out: &mut [f32], channels: usize, sample_rate: f64) {
        out.fill(0.0);
        if self.muted || sample_rate <= 1.0 {
            return;
        }
        let frames = out.len() / channels.max(1);
        let tick_inc = MODSND_HZ / sample_rate;
        for f in 0..frames {
            self.tick_accum += tick_inc;
            while self.tick_accum >= 1.0 {
                self.tick_accum -= 1.0;
                for ch in &mut self.channels {
                    ch.tick_sequencer();
                }
            }
            let mut mix = 0.0f32;
            for ch in &mut self.channels {
                mix += ch.next_sample(sample_rate);
            }
            // Gentle headroom scaling + master volume + soft limiting
            let sample = (mix * 0.16 * self.volume).clamp(-0.9, 0.9);
            let base = f * channels;
            for c in 0..channels {
                out[base + c] = sample;
            }
        }
    }
}

/// Lock-free atomic mailbox between the 60 Hz game thread and the real-time `cpal` audio thread.
/// Neither thread ever blocks on a mutex!
struct AudioMailbox {
    pending_sfx: AtomicU32,
    stop_requested: AtomicBool,
    muted: AtomicBool,
    volume_pct: AtomicU8,
}

impl AudioMailbox {
    fn new(muted: bool) -> Self {
        Self {
            pending_sfx: AtomicU32::new(0),
            stop_requested: AtomicBool::new(false),
            muted: AtomicBool::new(muted),
            volume_pct: AtomicU8::new(80),
        }
    }
}

pub struct AudioEngine {
    mailbox: Arc<AudioMailbox>,
    stream: RefCell<Option<cpal::Stream>>,
    stream_failed: Arc<AtomicBool>,
    muted: RefCell<bool>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let mailbox = Arc::new(AudioMailbox::new(false));
        let stream_failed = Arc::new(AtomicBool::new(false));
        let stream = Self::open_stream(&mailbox, &stream_failed);
        Self {
            mailbox,
            stream: RefCell::new(stream),
            stream_failed,
            muted: RefCell::new(false),
        }
    }

    pub fn new_silent() -> Self {
        let mailbox = Arc::new(AudioMailbox::new(true));
        Self {
            mailbox,
            stream: RefCell::new(None),
            stream_failed: Arc::new(AtomicBool::new(false)),
            muted: RefCell::new(true),
        }
    }

    pub fn play(&self, sfx: SoundEffect) {
        if *self.muted.borrow() {
            return;
        }
        if self.stream_failed.swap(false, Ordering::Relaxed) {
            *self.stream.borrow_mut() = Self::open_stream(&self.mailbox, &self.stream_failed);
        }
        // Wait-free atomic bitmask set: zero mutex contention, zero main-thread stalls!
        self.mailbox
            .pending_sfx
            .fetch_or(1u32 << (sfx as u8), Ordering::Release);
    }

    pub fn stop_all(&self) {
        self.mailbox.pending_sfx.store(0, Ordering::Release);
        self.mailbox.stop_requested.store(true, Ordering::Release);
    }

    pub fn set_volume(&self, volume_0_to_100: u8) {
        self.mailbox
            .volume_pct
            .store(volume_0_to_100.min(100), Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        *self.muted.borrow_mut() = muted;
        self.mailbox.muted.store(muted, Ordering::Release);
        if muted {
            self.stop_all();
        }
    }

    pub fn toggle_mute(&self) -> bool {
        let next = !*self.muted.borrow();
        self.set_muted(next);
        next
    }

    #[allow(dead_code)]
    pub fn is_muted(&self) -> bool {
        *self.muted.borrow()
    }

    fn drain_mailbox(mailbox: &AudioMailbox, state: &mut DualPokeyState) {
        state.muted = mailbox.muted.load(Ordering::Acquire);
        state.volume = (mailbox.volume_pct.load(Ordering::Relaxed) as f32) / 100.0;
        if mailbox.stop_requested.swap(false, Ordering::AcqRel) {
            state.stop_all();
        }
        let bits = mailbox.pending_sfx.swap(0, Ordering::AcqRel);
        if bits != 0 {
            for sfx in SoundEffect::ALL {
                if (bits & (1u32 << (sfx as u8))) != 0 {
                    state.play(sfx);
                }
            }
        }
    }

    fn open_stream(
        mailbox: &Arc<AudioMailbox>,
        stream_failed: &Arc<AtomicBool>,
    ) -> Option<cpal::Stream> {
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let config = device.default_output_config().ok()?;
        let sample_rate = config.sample_rate().0 as f64;
        let channels = config.channels() as usize;
        let mailbox_cb = Arc::clone(mailbox);
        let failed_cb = Arc::clone(stream_failed);

        let err_fn = move |err| {
            eprintln!("audio stream error (will auto-recover): {err}");
            failed_cb.store(true, Ordering::Relaxed);
        };

        let mut synth = DualPokeyState::new();

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device
                .build_output_stream(
                    &config.into(),
                    move |data: &mut [f32], _| {
                        Self::drain_mailbox(&mailbox_cb, &mut synth);
                        synth.render_into(data, channels, sample_rate);
                    },
                    err_fn,
                    None,
                )
                .ok(),
            cpal::SampleFormat::I16 => {
                let mut scratch = Vec::<f32>::new();
                device
                    .build_output_stream(
                        &config.into(),
                        move |data: &mut [i16], _| {
                            if scratch.len() < data.len() {
                                scratch.resize(data.len(), 0.0);
                            }
                            Self::drain_mailbox(&mailbox_cb, &mut synth);
                            synth.render_into(&mut scratch[..data.len()], channels, sample_rate);
                            for (o, &s) in data.iter_mut().zip(scratch.iter()) {
                                *o = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                            }
                        },
                        err_fn,
                        None,
                    )
                    .ok()
            }
            cpal::SampleFormat::U16 => {
                let mut scratch = Vec::<f32>::new();
                device
                    .build_output_stream(
                        &config.into(),
                        move |data: &mut [u16], _| {
                            if scratch.len() < data.len() {
                                scratch.resize(data.len(), 0.0);
                            }
                            Self::drain_mailbox(&mailbox_cb, &mut synth);
                            synth.render_into(&mut scratch[..data.len()], channels, sample_rate);
                            for (o, &s) in data.iter_mut().zip(scratch.iter()) {
                                *o = ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16;
                            }
                        },
                        err_fn,
                        None,
                    )
                    .ok()
            }
            _ => None,
        };

        if let Some(ref s) = stream {
            let _ = s.play();
        }
        stream
    }
}
