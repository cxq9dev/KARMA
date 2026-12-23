//! Authentic KARMA DX12 / frontend sound engine (`HUD_FRONTEND_DEFAULT_SOUNDSET`,
//! `HintCamSounds`, `Phone_SoundSet_Default`).
//!
//! Uses a lightweight pure-Win32 `winmm.dll` (`waveOut`) polyphonic stereo mixer
//! at 44.1 kHz (zero external crate dependencies, zero audio clipping during fast
//! scrolling, sleeps with 0% CPU when idle).
//!
//! Automatically loads optional user-supplied PCM `.wav` overrides from
//! `<karmaStuff>/Sounds/{focus_in,nav_up_down,nav_left_right,select,back,text_arrive,error}.wav`
//! and falls back cleanly to a studio-tuned synthesized target engine UI sound bank.
//!
//! KARMA DX12 design & soundset cues.

use std::f32::consts::TAU;
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

/// All seven frontend cues used by original KARMA DX12 (`Menu.cpp` & `Game.cpp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum MenuSound {
    /// `HintCamSounds` / `"FocusIn"` — menu opened (F8 / RB+Left).
    FocusIn = 0,
    /// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"NAV_UP_DOWN"` — scroll up/down.
    NavUpDown = 1,
    /// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"NAV_LEFT_RIGHT"` — slider/texter step.
    NavLeftRight = 2,
    /// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"SELECT"` — confirm / toggle.
    Select = 3,
    /// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"BACK"` — submenu back / menu close.
    Back = 4,
    /// `Phone_SoundSet_Default` / `"Text_Arrive_Tone"` — bottom-left feed toast.
    TextArrive = 5,
    /// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"ERROR"` — invalid/locked feedback.
    Error = 6,
}

impl MenuSound {
    pub const COUNT: usize = 7;

    pub const fn file_stem(self) -> &'static str {
        match self {
            Self::FocusIn => "focus_in",
            Self::NavUpDown => "nav_up_down",
            Self::NavLeftRight => "nav_left_right",
            Self::Select => "select",
            Self::Back => "back",
            Self::TextArrive => "text_arrive",
            Self::Error => "error",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::FocusIn => "FocusIn (Menu Open)",
            Self::NavUpDown => "NAV_UP_DOWN (Scroll)",
            Self::NavLeftRight => "NAV_LEFT_RIGHT (Adjust)",
            Self::Select => "SELECT (Confirm)",
            Self::Back => "BACK (Cancel / Close)",
            Self::TextArrive => "Text_Arrive_Tone (Toast)",
            Self::Error => "ERROR (Denied)",
        }
    }
}

const SAMPLE_RATE: u32 = 44_100;
const CHANNELS: u16 = 2;
const CHUNK_FRAMES: usize = 512; // ~11.6 ms low-latency stereo slice
const NUM_BUFFERS: usize = 4;
const MAX_VOICES: usize = 8;
/// Close the WinMM `waveOut` handle cleanly after 20 seconds of complete silence so idle gameplay
/// carries zero active WinMM/MMCSS audio session overhead (reopens seamlessly on the next chime).
const IDLE_CLOSE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
/// Subtle 0.72 ms fade-in ramp applied on the first chunk after a fresh `waveOutOpen` so even
/// custom user `.wav` files with a non-zero initial sample never click or pop on lazy reopen.
const REOPEN_FADE_FRAMES: usize = 32;

static SOUND_ENABLED: AtomicBool = AtomicBool::new(true);
/// Master volume scaled 0..=100.
static SOUND_VOLUME: AtomicU32 = AtomicU32::new(75);
/// True strictly while a live WinMM `HWAVEOUT` handle is open on the mixer thread.
static AUDIO_DEVICE_OPEN: AtomicBool = AtomicBool::new(false);

pub fn is_device_open() -> bool {
    AUDIO_DEVICE_OPEN.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    SOUND_ENABLED.store(on, Ordering::Relaxed);
    if !on
        && AUDIO_DEVICE_OPEN.load(Ordering::Relaxed)
        && let Some(engine) = ENGINE.get()
    {
        // Lock `queue` briefly before notifying so `mixer_thread` cannot miss the wake between
        // reading `SOUND_ENABLED` and entering `wait_timeout(IDLE_CLOSE_TIMEOUT)`.
        let _guard = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
        engine.wake.notify_one();
    }
}

pub fn is_enabled() -> bool {
    SOUND_ENABLED.load(Ordering::Relaxed)
}

pub fn set_volume(percent: u32) {
    let clamped = percent.min(100);
    SOUND_VOLUME.store(clamped, Ordering::Relaxed);
    if clamped == 0
        && AUDIO_DEVICE_OPEN.load(Ordering::Relaxed)
        && let Some(engine) = ENGINE.get()
    {
        let _guard = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
        engine.wake.notify_one();
    }
}

pub fn volume() -> u32 {
    SOUND_VOLUME.load(Ordering::Relaxed)
}

/// Returns true when `exe_path` is a Cargo/libtest harness binary under `target/<profile>/deps/`.
fn is_deps_test_harness_path(exe_path: &Path) -> bool {
    exe_path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("deps")
}

/// True while running inside any unit/integration test harness, so `sound::play` never opens
/// WinMM or emits audible cues during `cargo test`. `cfg!(test)` alone is not enough: the proxy
/// crate's tests link `karma-dx12` as a regular dependency (where `cfg(test)` is false) yet
/// drive the real menu open/navigation code through `feed_gamepad_buttons`!
fn running_under_test_harness() -> bool {
    if cfg!(test) {
        return true;
    }
    static IS_HARNESS: OnceLock<bool> = OnceLock::new();
    *IS_HARNESS.get_or_init(|| {
        std::env::current_exe()
            .map(|p| is_deps_test_harness_path(&p))
            .unwrap_or(false)
    })
}

/// Triggers a KARMA frontend cue asynchronously on the polyphonic mixer.
pub fn play(sound: MenuSound) {
    // Unit/integration tests open/crawl the menu hundreds of times; never open a WinMM output
    // device or play audible cues during `cargo test` runs.
    if running_under_test_harness() {
        let _ = sound;
        return;
    }
    if !SOUND_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let vol = SOUND_VOLUME.load(Ordering::Relaxed);
    if vol == 0 {
        return;
    }
    let gain = (vol as f32 / 100.0).clamp(0.0, 1.0);
    let engine = ENGINE.get_or_init(AudioEngine::start);
    engine.trigger(sound, gain);
}

/// Reloads custom `.wav` overrides from `<sounds_dir>` (e.g. `karmaStuff/Sounds/`).
pub fn load_custom_bank(sounds_dir: &Path) {
    load_bank(sounds_dir, false);
}

/// Construct the replacement bank before locking: the mixer must not wait on disk I/O.
pub(crate) fn load_bank(sounds_dir: &Path, classic: bool) {
    // Never spawn the audio mixer thread / open WinMM from a test harness binary.
    if running_under_test_harness() {
        return;
    }
    let engine = ENGINE.get_or_init(AudioEngine::start);
    let mut bank = if classic {
        std::array::from_fn(classic_cue)
    } else {
        default_bank()
    };
    let mut loaded = 0usize;
    for (idx, cue) in [
        MenuSound::FocusIn,
        MenuSound::NavUpDown,
        MenuSound::NavLeftRight,
        MenuSound::Select,
        MenuSound::Back,
        MenuSound::TextArrive,
        MenuSound::Error,
    ]
    .into_iter()
    .enumerate()
    {
        let path = sounds_dir.join(format!("{}.wav", cue.file_stem()));
        if let Ok(bytes) = std::fs::read(&path)
            && let Some(pcm) = decode_wav_stereo_f32(&bytes)
        {
            bank[idx] = pcm;
            loaded += 1;
        }
    }
    *engine.bank.lock().unwrap_or_else(|e| e.into_inner()) = bank;
    if loaded > 0 {
        tracing::info!(
            dir = %sounds_dir.display(),
            count = loaded,
            "KARMA loaded custom WAV frontend sound overrides"
        );
    }
}

struct Voice {
    cue: usize,
    pos: usize,
    gain: f32,
}

struct MixerQueue {
    voices: Vec<Voice>,
}

struct AudioEngine {
    bank: Mutex<[Vec<[f32; 2]>; MenuSound::COUNT]>,
    queue: Mutex<MixerQueue>,
    wake: Condvar,
}

static ENGINE: OnceLock<&'static AudioEngine> = OnceLock::new();

impl AudioEngine {
    fn start() -> &'static AudioEngine {
        let bank = default_bank();
        let engine: &'static AudioEngine = Box::leak(Box::new(AudioEngine {
            bank: Mutex::new(bank),
            queue: Mutex::new(MixerQueue {
                voices: Vec::with_capacity(MAX_VOICES),
            }),
            wake: Condvar::new(),
        }));
        let _ = std::thread::Builder::new()
            .name("karma-dx12-audio".into())
            .spawn(move || mixer_thread(engine));
        engine
    }

    fn trigger(&self, sound: MenuSound, gain: f32) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if q.voices.len() >= MAX_VOICES {
            q.voices.remove(0);
        }
        q.voices.push(Voice {
            cue: sound as usize,
            pos: 0,
            gain,
        });
        self.wake.notify_one();
    }
}

// ---------------------------------------------------------------------------
// Studio-tuned classic sandbox / KARMA frontend sound synthesis (44.1 kHz stereo)
// ---------------------------------------------------------------------------

/// Deterministic xorshift PRNG for clean repeatable percussive click transients.
fn next_noise(seed: &mut u32) -> f32 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *seed = x;
    ((x as i32) as f32) / (i32::MAX as f32)
}

/// `HintCamSounds` / `"FocusIn"` — soft cinematic low-mid camera focus whoosh-thump.
fn synth_focus_in() -> Vec<[f32; 2]> {
    let n = (SAMPLE_RATE as f32 * 0.195) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase1 = 0.0f32;
    let mut phase2 = 0.0f32;
    let mut lp = 0.0f32;
    let mut lp2 = 0.0f32;
    let mut seed = 0x51A7_9C31u32;

    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let u = i as f32 / n as f32;
        // Rising warm resonant sweep (135 Hz -> 270 Hz) with smooth bell envelope.
        let freq1 = 135.0 + 135.0 * (1.0 - (-t * 18.0).exp());
        let freq2 = 310.0 + 210.0 * (1.0 - (-t * 14.0).exp());
        phase1 += TAU * freq1 / SAMPLE_RATE as f32;
        phase2 += TAU * freq2 / SAMPLE_RATE as f32;

        let attack = (t / 0.012).min(1.0);
        let decay = (-t * 17.5).exp() * (1.0 - u * u * 0.35);
        let env = attack * decay;

        // Subtle airy focus swoosh (two-pole low-passed noise).
        let raw_noise = next_noise(&mut seed);
        lp += 0.075 * (raw_noise - lp);
        lp2 += 0.095 * (lp - lp2);
        let air_env = (t / 0.025).min(1.0) * (-t * 14.0).exp();

        // Crisp initial mechanical focus lock click.
        let click = (phase2 * 2.2).sin() * (-t * 180.0).exp() * 0.14;

        let body = phase1.sin() * 0.44 + phase2.sin() * 0.16;
        let sample = (body * env + lp2 * air_env * 0.36 + click) * 0.65;
        let l = (sample * 1.02).clamp(-0.95, 0.95);
        let r = (sample * 0.98).clamp(-0.95, 0.95);
        out.push([l, r]);
    }
    out
}

/// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"NAV_UP_DOWN"` — iconic short tactile target engine scroll tick.
fn synth_nav_up_down() -> Vec<[f32; 2]> {
    let n = (SAMPLE_RATE as f32 * 0.036) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p_body = 0.0f32;
    let mut p_ping = 0.0f32;
    let mut seed = 0x1B87_3593u32;
    let mut hp_prev = 0.0f32;

    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        // Quick downward-settling woody/tactile resonant body (~860 Hz -> 620 Hz).
        let f_body = 620.0 + 260.0 * (-t * 95.0).exp();
        let f_ping = 2180.0 + 420.0 * (-t * 240.0).exp();
        p_body += TAU * f_body / SAMPLE_RATE as f32;
        p_ping += TAU * f_ping / SAMPLE_RATE as f32;

        let att = (t / 0.0012).min(1.0);
        let body = p_body.sin() * (-t * 115.0).exp() * 0.46;
        let ping = p_ping.sin() * (-t * 260.0).exp() * 0.24;

        let noise = next_noise(&mut seed);
        let hp = noise - hp_prev * 0.72;
        hp_prev = noise;
        let tap = hp * (-t * 420.0).exp() * 0.16;

        let s = (body + ping + tap) * att * 0.72;
        out.push([s, s]);
    }
    out
}

/// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"NAV_LEFT_RIGHT"` — crisp slightly higher side-step tick.
fn synth_nav_left_right() -> Vec<[f32; 2]> {
    let n = (SAMPLE_RATE as f32 * 0.032) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p_body = 0.0f32;
    let mut p_ping = 0.0f32;
    let mut seed = 0x9E37_79B9u32;

    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let f_body = 880.0 + 280.0 * (-t * 110.0).exp();
        let f_ping = 2640.0 + 360.0 * (-t * 280.0).exp();
        p_body += TAU * f_body / SAMPLE_RATE as f32;
        p_ping += TAU * f_ping / SAMPLE_RATE as f32;

        let att = (t / 0.0010).min(1.0);
        let body = p_body.sin() * (-t * 130.0).exp() * 0.42;
        let ping = p_ping.sin() * (-t * 290.0).exp() * 0.26;
        let tap = next_noise(&mut seed) * (-t * 500.0).exp() * 0.10;

        let s = (body + ping + tap) * att * 0.68;
        out.push([s, s]);
    }
    out
}

/// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"SELECT"` — punchy target engine confirmation blip.
fn synth_select() -> Vec<[f32; 2]> {
    let n = (SAMPLE_RATE as f32 * 0.095) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0f32;
    let mut p2 = 0.0f32;
    let mut p3 = 0.0f32;
    let mut seed = 0xC2B2_AE35u32;

    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        // Subtle upward confirm lift (960 Hz -> 1180 Hz) + bright fifth harmonic.
        let f1 = 960.0 + 220.0 * (1.0 - (-t * 85.0).exp());
        let f2 = 1440.0 + 280.0 * (1.0 - (-t * 75.0).exp());
        let f3 = 2880.0;
        p1 += TAU * f1 / SAMPLE_RATE as f32;
        p2 += TAU * f2 / SAMPLE_RATE as f32;
        p3 += TAU * f3 / SAMPLE_RATE as f32;

        let att = (t / 0.0014).min(1.0);
        let main_env = (-t * 48.0).exp();
        let hi_env = (-t * 110.0).exp();
        let click = next_noise(&mut seed) * (-t * 460.0).exp() * 0.14;

        let s = (p1.sin() * 0.44 * main_env
            + p2.sin() * 0.28 * main_env
            + p3.sin() * 0.12 * hi_env
            + click)
            * att
            * 0.72;
        out.push([s, s]);
    }
    out
}

/// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"BACK"` — lower descending dismiss click.
fn synth_back() -> Vec<[f32; 2]> {
    let n = (SAMPLE_RATE as f32 * 0.082) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0f32;
    let mut p2 = 0.0f32;
    let mut seed = 0x85EB_CA6Bu32;

    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        // Descending pitch (710 Hz -> 425 Hz) with soft muted decay.
        let f1 = 425.0 + 285.0 * (-t * 58.0).exp();
        let f2 = 640.0 + 360.0 * (-t * 75.0).exp();
        p1 += TAU * f1 / SAMPLE_RATE as f32;
        p2 += TAU * f2 / SAMPLE_RATE as f32;

        let att = (t / 0.0018).min(1.0);
        let env = (-t * 52.0).exp();
        let click = next_noise(&mut seed) * (-t * 440.0).exp() * 0.11;

        let s = (p1.sin() * 0.50 * env + p2.sin() * 0.18 * (-t * 95.0).exp() + click) * att * 0.72;
        out.push([s, s]);
    }
    out
}

/// `Phone_SoundSet_Default` / `"Text_Arrive_Tone"` — clean two-note feed chime.
fn synth_text_arrive() -> Vec<[f32; 2]> {
    let n = (SAMPLE_RATE as f32 * 0.19) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0f32;
    let mut p2 = 0.0f32;

    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        // First soft bell note at t=0 (A5 = 880 Hz), second note at t=0.055s (E6 = 1318.5 Hz).
        p1 += TAU * 880.0 / SAMPLE_RATE as f32;
        p2 += TAU * 1318.5 / SAMPLE_RATE as f32;

        let n1 = (t / 0.003).min(1.0) * (-t * 28.0).exp() * (p1.sin() * 0.7 + (p1 * 2.0).sin() * 0.15);
        let t2 = (t - 0.055).max(0.0);
        let n2 = if t >= 0.055 {
            (t2 / 0.003).min(1.0) * (-t2 * 24.0).exp() * (p2.sin() * 0.75 + (p2 * 2.0).sin() * 0.16)
        } else {
            0.0
        };
        let s = (n1 * 0.34 + n2 * 0.42) * 0.72;
        out.push([s * 0.96, s * 1.04]);
    }
    out
}

/// `HUD_FRONTEND_DEFAULT_SOUNDSET` / `"ERROR"` — muted double low-buzz.
fn synth_error() -> Vec<[f32; 2]> {
    let n = (SAMPLE_RATE as f32 * 0.155) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0f32;
    let mut p2 = 0.0f32;

    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        p1 += TAU * 185.0 / SAMPLE_RATE as f32;
        p2 += TAU * 277.0 / SAMPLE_RATE as f32;

        // Two short bursts: [0..0.052s] and [0.070..0.145s].
        let pulse = if t < 0.052 {
            (t / 0.003).min(1.0) * (-t * 42.0).exp()
        } else if t >= 0.070 {
            let t2 = t - 0.070;
            (t2 / 0.003).min(1.0) * (-t2 * 38.0).exp()
        } else {
            0.0
        };
        let raw = (p1.sin() * 0.65 + p2.sin() * 0.35 + (p1 * 3.0).sin() * 0.20).tanh();
        let s = raw * pulse * 0.55;
        out.push([s, s]);
    }
    out
}

// ---------------------------------------------------------------------------
// Minimal PCM WAV decoder for optional custom `karmaStuff/Sounds/*.wav`
// ---------------------------------------------------------------------------

fn decode_wav_stereo_f32(bytes: &[u8]) -> Option<Vec<[f32; 2]>> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut audio_fmt = 0u16;
    let mut data: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize;
        pos += 8;
        if pos + size > bytes.len() {
            break;
        }
        let chunk = &bytes[pos..pos + size];
        if id == b"fmt " && chunk.len() >= 16 {
            audio_fmt = u16::from_le_bytes([chunk[0], chunk[1]]);
            channels = u16::from_le_bytes([chunk[2], chunk[3]]);
            sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);
        } else if id == b"data" {
            data = Some(chunk);
        }
        pos += size + (size & 1);
    }

    let raw = data?;
    if sample_rate == 0 || (channels != 1 && channels != 2) {
        return None;
    }
    let ch = channels as usize;
    let frames: Vec<[f32; 2]> = match (audio_fmt, bits_per_sample) {
        (1, 16) => {
            let step = ch * 2;
            raw.chunks_exact(step)
                .map(|f| {
                    let l = i16::from_le_bytes([f[0], f[1]]) as f32 / 32768.0;
                    let r = if ch == 2 {
                        i16::from_le_bytes([f[2], f[3]]) as f32 / 32768.0
                    } else {
                        l
                    };
                    [l, r]
                })
                .collect()
        }
        (1, 8) => raw
            .chunks_exact(ch)
            .map(|f| {
                let l = (f[0] as f32 - 128.0) / 128.0;
                let r = if ch == 2 { (f[1] as f32 - 128.0) / 128.0 } else { l };
                [l, r]
            })
            .collect(),
        (3, 32) => {
            let step = ch * 4;
            raw.chunks_exact(step)
                .map(|f| {
                    let l = f32::from_le_bytes([f[0], f[1], f[2], f[3]]).clamp(-1.0, 1.0);
                    let r = if ch == 2 {
                        f32::from_le_bytes([f[4], f[5], f[6], f[7]]).clamp(-1.0, 1.0)
                    } else {
                        l
                    };
                    [l, r]
                })
                .collect()
        }
        _ => return None,
    };

    if frames.is_empty() {
        return None;
    }
    if sample_rate == SAMPLE_RATE {
        return Some(frames);
    }
    // Linear resample to 44.1 kHz.
    let ratio = sample_rate as f64 / SAMPLE_RATE as f64;
    let out_len = ((frames.len() as f64) / ratio).round().max(1.0) as usize;
    let mut resampled = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src = i as f64 * ratio;
        let idx = (src as usize).min(frames.len() - 1);
        let next = (idx + 1).min(frames.len() - 1);
        let frac = (src - idx as f64) as f32;
        let l = frames[idx][0] + (frames[next][0] - frames[idx][0]) * frac;
        let r = frames[idx][1] + (frames[next][1] - frames[idx][1]) * frac;
        resampled.push([l, r]);
    }
    Some(resampled)
}

// ---------------------------------------------------------------------------
// Pure Win32 `System32\winmm.dll` waveOut polyphonic output thread
// (100% dynamically resolved from System32 — ZERO static `WINMM.dll` PE import
// so third-party `winmm.dll` mods / ASI loaders in `bin\` NEVER break `dxgi.dll`!)
// ---------------------------------------------------------------------------

type HWAVEOUT = *mut c_void;
const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
const WAVE_FORMAT_PCM: u16 = 1;
const WHDR_DONE: u32 = 0x0000_0001;

#[repr(C)]
struct WaveFormatEx {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WaveHdr {
    lp_data: *mut i16,
    dw_buffer_length: u32,
    dw_bytes_recorded: u32,
    dw_user: usize,
    dw_flags: u32,
    dw_loops: u32,
    lp_next: *mut WaveHdr,
    reserved: usize,
}

type WaveOutOpenFn = unsafe extern "system" fn(
    *mut HWAVEOUT,
    u32,
    *const WaveFormatEx,
    usize,
    usize,
    u32,
) -> u32;
type WaveOutHeaderFn = unsafe extern "system" fn(HWAVEOUT, *mut WaveHdr, u32) -> u32;
type WaveOutHandleFn = unsafe extern "system" fn(HWAVEOUT) -> u32;
type GetSystemDirectoryWFn = unsafe extern "system" fn(*mut u16, u32) -> u32;

#[derive(Clone, Copy)]
struct WaveOutApi {
    open: WaveOutOpenFn,
    prepare_header: WaveOutHeaderFn,
    write: WaveOutHeaderFn,
    unprepare_header: WaveOutHeaderFn,
    reset: WaveOutHandleFn,
    close: WaveOutHandleFn,
}

/// Loads genuine `%SystemRoot%\System32\winmm.dll` directly (bypassing any partial third-party
/// `winmm.dll` proxy or ASI loader dropped next to the host `.exe`!) and caches the handle.
pub(crate) fn load_system32_winmm() -> *mut c_void {
    static SYS_WINMM: OnceLock<usize> = OnceLock::new();
    let raw = *SYS_WINMM.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{
            GetModuleHandleA, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
            LoadLibraryW,
        };
        const WINMM_W: &[u16] = &[
            b'w' as u16, b'i' as u16, b'n' as u16, b'm' as u16, b'm' as u16, b'.' as u16,
            b'd' as u16, b'l' as u16, b'l' as u16, 0,
        ];
        let h = LoadLibraryExW(
            WINMM_W.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if !h.is_null() {
            return h as usize;
        }
        // Fallback: build explicit `<System32>\winmm.dll` path via `kernel32!GetSystemDirectoryW`.
        let k32 = GetModuleHandleA(b"kernel32.dll\0".as_ptr());
        if !k32.is_null()
            && let Some(get_sys_dir_raw) = GetProcAddress(k32, b"GetSystemDirectoryW\0".as_ptr())
        {
            let get_sys_dir: GetSystemDirectoryWFn = std::mem::transmute(get_sys_dir_raw);
            let mut sys_buf = [0u16; 512];
            let n = get_sys_dir(sys_buf.as_mut_ptr(), sys_buf.len() as u32) as usize;
            if n > 0 && n < sys_buf.len() - 12 {
                let mut full: Vec<u16> = Vec::with_capacity(n + 12);
                full.extend_from_slice(&sys_buf[..n]);
                if full.last().copied() != Some(b'\\' as u16) {
                    full.push(b'\\' as u16);
                }
                full.extend_from_slice(WINMM_W);
                let fh = LoadLibraryW(full.as_ptr());
                if !fh.is_null() {
                    return fh as usize;
                }
            }
        }
        0
    });
    raw as *mut c_void
}

fn wave_out_api() -> Option<WaveOutApi> {
    static API: OnceLock<Option<WaveOutApi>> = OnceLock::new();
    *API.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
        let h = load_system32_winmm();
        if h.is_null() {
            return None;
        }
        let open = GetProcAddress(h, b"waveOutOpen\0".as_ptr())?;
        let prepare_header = GetProcAddress(h, b"waveOutPrepareHeader\0".as_ptr())?;
        let write = GetProcAddress(h, b"waveOutWrite\0".as_ptr())?;
        let unprepare_header = GetProcAddress(h, b"waveOutUnprepareHeader\0".as_ptr())?;
        let reset = GetProcAddress(h, b"waveOutReset\0".as_ptr())?;
        let close = GetProcAddress(h, b"waveOutClose\0".as_ptr())?;
        Some(WaveOutApi {
            open: std::mem::transmute::<unsafe extern "system" fn() -> isize, WaveOutOpenFn>(open),
            prepare_header: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                WaveOutHeaderFn,
            >(prepare_header),
            write: std::mem::transmute::<unsafe extern "system" fn() -> isize, WaveOutHeaderFn>(
                write,
            ),
            unprepare_header: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                WaveOutHeaderFn,
            >(unprepare_header),
            reset: std::mem::transmute::<unsafe extern "system" fn() -> isize, WaveOutHandleFn>(
                reset,
            ),
            close: std::mem::transmute::<unsafe extern "system" fn() -> isize, WaveOutHandleFn>(
                close,
            ),
        })
    })
}

#[inline]
fn apply_reopen_fade_in(mix: &mut [[f32; 2]; CHUNK_FRAMES]) {
    let n = REOPEN_FADE_FRAMES.min(CHUNK_FRAMES);
    for (i, frame) in mix.iter_mut().take(n).enumerate() {
        let gain = (i as f32 + 1.0) / (n as f32);
        frame[0] *= gain;
        frame[1] *= gain;
    }
}

fn close_wave_out_clean(
    handle: &mut HWAVEOUT,
    headers: &mut [Box<WaveHdr>],
    prepared: &mut [bool; NUM_BUFFERS],
) {
    if handle.is_null() {
        return;
    }
    // Tail-silence chunks (~23 ms of pure zeros) were already queued after the last active voice;
    // wait briefly for every prepared buffer to finish playback (`WHDR_DONE`) so `waveOutClose`
    // is 100% click/pop-free without cutting off any decaying envelope.
    let mut all_done = true;
    for _ in 0..24 {
        all_done = headers
            .iter()
            .enumerate()
            .all(|(i, h)| !prepared[i] || (h.dw_flags & WHDR_DONE) != 0);
        if all_done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    // SAFETY: valid open `HWAVEOUT` handle owned exclusively by this mixer thread.
    if let Some(api) = wave_out_api() {
        unsafe {
            if !all_done {
                let _ = (api.reset)(*handle);
            }
            for (i, hdr) in headers.iter_mut().enumerate() {
                if prepared[i] {
                    let _ = (api.unprepare_header)(*handle, &mut **hdr, size_of::<WaveHdr>() as u32);
                    prepared[i] = false;
                }
                hdr.dw_flags = WHDR_DONE;
            }
            let _ = (api.close)(*handle);
        }
    }
    *handle = std::ptr::null_mut();
    AUDIO_DEVICE_OPEN.store(false, Ordering::Release);
}

fn mixer_thread(engine: &'static AudioEngine) {
    let wfx = WaveFormatEx {
        format_tag: WAVE_FORMAT_PCM,
        channels: CHANNELS,
        samples_per_sec: SAMPLE_RATE,
        avg_bytes_per_sec: SAMPLE_RATE * u32::from(CHANNELS) * 2,
        block_align: CHANNELS * 2,
        bits_per_sample: 16,
        cb_size: 0,
    };

    // Lazy device open: keep `handle == null` until the first chime actually fires (zero audio
    // session overhead on boot & after `IDLE_CLOSE_TIMEOUT` of silence!).
    let mut handle: HWAVEOUT = std::ptr::null_mut();
    let mut open_warned = false;

    let mut pcm_bufs: Vec<Box<[i16; CHUNK_FRAMES * 2]>> = (0..NUM_BUFFERS)
        .map(|_| Box::new([0i16; CHUNK_FRAMES * 2]))
        .collect();
    let mut headers: Vec<Box<WaveHdr>> = pcm_bufs
        .iter_mut()
        .map(|buf| {
            Box::new(WaveHdr {
                lp_data: buf.as_mut_ptr(),
                dw_buffer_length: (CHUNK_FRAMES * 2 * size_of::<i16>()) as u32,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: WHDR_DONE,
                dw_loops: 0,
                lp_next: std::ptr::null_mut(),
                reserved: 0,
            })
        })
        .collect();
    let mut prepared = [false; NUM_BUFFERS];

    let mut next_slot = 0usize;
    let mut tail_silence = 0u8;
    let mut fresh_open = false;

    loop {
        // Sleep with 0% CPU when idle; if `waveOut` is open, release it cleanly after 20s idle.
        {
            let mut q = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
            while q.voices.is_empty() && tail_silence == 0 {
                if handle.is_null() {
                    q = engine.wake.wait(q).unwrap_or_else(|e| e.into_inner());
                } else if !SOUND_ENABLED.load(Ordering::Relaxed)
                    || SOUND_VOLUME.load(Ordering::Relaxed) == 0
                {
                    // Sound disabled or muted: close `HWAVEOUT` immediately instead of waiting 20s!
                    drop(q);
                    close_wave_out_clean(&mut handle, &mut headers, &mut prepared);
                    next_slot = 0;
                    fresh_open = false;
                    q = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
                } else {
                    let (next_q, wait_res) = engine
                        .wake
                        .wait_timeout(q, IDLE_CLOSE_TIMEOUT)
                        .unwrap_or_else(|e| e.into_inner());
                    q = next_q;
                    let muted = !SOUND_ENABLED.load(Ordering::Relaxed)
                        || SOUND_VOLUME.load(Ordering::Relaxed) == 0;
                    if (wait_res.timed_out() || muted) && q.voices.is_empty() && tail_silence == 0 {
                        drop(q);
                        close_wave_out_clean(&mut handle, &mut headers, &mut prepared);
                        next_slot = 0;
                        fresh_open = false;
                        q = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
                    }
                }
            }
        }

        // Lazily resolve System32\winmm.dll and open `waveOut` on demand (graceful silent no-op if unavailable).
        let Some(api) = wave_out_api() else {
            if !open_warned {
                open_warned = true;
                tracing::warn!("KARMA audio: System32\\winmm.dll unavailable (running in silent mode)");
            }
            let mut q = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.voices.clear();
            tail_silence = 0;
            continue;
        };
        if handle.is_null() {
            // SAFETY: standard `waveOutOpen` resolved from System32\winmm.dll with valid PCM format descriptor.
            let res = unsafe { (api.open)(&mut handle, WAVE_MAPPER, &wfx, 0, 0, 0) };
            if res != 0 || handle.is_null() {
                handle = std::ptr::null_mut();
                if !open_warned {
                    open_warned = true;
                    tracing::warn!(
                        code = res,
                        "KARMA audio: waveOutOpen unavailable (silent mode until audio device available)"
                    );
                }
                let mut q = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
                q.voices.clear();
                tail_silence = 0;
                continue;
            }
            open_warned = false;
            AUDIO_DEVICE_OPEN.store(true, Ordering::Release);
            next_slot = 0;
            fresh_open = true;
        }

        // Wait briefly for the ring slot to finish playback before refilling.
        let hdr = &mut *headers[next_slot];
        // `dw_flags` is written asynchronously by the waveOut driver through this raw header
        // pointer, so the condition does change even though clippy cannot see it.
        #[allow(clippy::while_immutable_condition)]
        while prepared[next_slot] && (hdr.dw_flags & WHDR_DONE) == 0 {
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        if prepared[next_slot] {
            // SAFETY: header finished playing (`WHDR_DONE`).
            unsafe {
                let _ = (api.unprepare_header)(handle, hdr, size_of::<WaveHdr>() as u32);
            }
            prepared[next_slot] = false;
        }

        // Mix active polyphonic voices into this stereo chunk.
        let mut mix = [[0.0f32; 2]; CHUNK_FRAMES];
        let active_any = {
            let bank = engine.bank.lock().unwrap_or_else(|e| e.into_inner());
            let mut q = engine.queue.lock().unwrap_or_else(|e| e.into_inner());
            for voice in &mut q.voices {
                let clip = &bank[voice.cue];
                let avail = clip.len().saturating_sub(voice.pos).min(CHUNK_FRAMES);
                for i in 0..avail {
                    let s = clip[voice.pos + i];
                    mix[i][0] += s[0] * voice.gain;
                    mix[i][1] += s[1] * voice.gain;
                }
                voice.pos += avail;
            }
            q.voices.retain(|v| v.pos < bank[v.cue].len());
            !q.voices.is_empty()
        };

        if fresh_open {
            apply_reopen_fade_in(&mut mix);
            fresh_open = false;
        }

        if active_any {
            tail_silence = 2;
        } else {
            tail_silence = tail_silence.saturating_sub(1);
        }

        let buf = &mut *pcm_bufs[next_slot];
        for i in 0..CHUNK_FRAMES {
            // Soft-limit polyphonic peaks so rapid scrolling never clips harshly.
            let l = (mix[i][0].tanh() * 32767.0) as i16;
            let r = (mix[i][1].tanh() * 32767.0) as i16;
            buf[i * 2] = l;
            buf[i * 2 + 1] = r;
        }

        hdr.dw_flags = 0;
        // SAFETY: valid device handle, pinned boxed buffer & header.
        unsafe {
            if (api.prepare_header)(handle, hdr, size_of::<WaveHdr>() as u32) == 0 {
                prepared[next_slot] = true;
                let _ = (api.write)(handle, hdr, size_of::<WaveHdr>() as u32);
            }
        }
        next_slot = (next_slot + 1) % NUM_BUFFERS;
    }

    #[allow(unreachable_code)]
    close_wave_out_clean(&mut handle, &mut headers, &mut prepared);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_synthesized_cues_are_nonempty_and_bounded() {
        let clips = [
            synth_focus_in(),
            synth_nav_up_down(),
            synth_nav_left_right(),
            synth_select(),
            synth_back(),
            synth_text_arrive(),
            synth_error(),
        ];
        for (i, clip) in clips.iter().enumerate() {
            assert!(!clip.is_empty(), "clip {i} empty");
            let peak = clip
                .iter()
                .flat_map(|s| s.iter())
                .fold(0.0f32, |m, &v| m.max(v.abs()));
            assert!(peak > 0.05 && peak <= 1.0, "clip {i} peak out of range: {peak}");
        }
    }

    #[test]
    fn reopen_fade_in_ramps_smoothly_and_preserves_steady_body() {
        let mut mix = [[0.8f32, -0.6f32]; CHUNK_FRAMES];
        apply_reopen_fade_in(&mut mix);
        assert!(mix[0][0].abs() < 0.05 && mix[0][1].abs() < 0.05, "sample 0 starts near zero");
        assert!(mix[REOPEN_FADE_FRAMES / 2][0] > mix[0][0], "ramp increases monotonically");
        assert!((mix[REOPEN_FADE_FRAMES - 1][0] - 0.8).abs() < 1e-6);
        assert!((mix[REOPEN_FADE_FRAMES][0] - 0.8).abs() < 1e-6);
        assert!((mix[CHUNK_FRAMES - 1][1] + 0.6).abs() < 1e-6);
    }

    #[test]
    fn test_harness_paths_never_trigger_audio_device() {
        assert!(is_deps_test_harness_path(Path::new(
            r"D:\KARMA\target\release\deps\dxgi-0123abcd.exe"
        )));
        assert!(is_deps_test_harness_path(Path::new(
            r"D:\KARMA\target\debug\deps\karma_dx12-0123abcd.exe"
        )));
        assert!(!is_deps_test_harness_path(Path::new(
            r"D:\Grand Theft Auto VI\game_scarlett_master.exe"
        )));
        assert!(!is_deps_test_harness_path(Path::new(
            r"D:\KARMA\target\release\dxgi.dll"
        )));
        assert!(running_under_test_harness());
    }

    #[test]
    fn close_wave_out_clean_is_noop_on_null_handle() {
        let mut handle: HWAVEOUT = std::ptr::null_mut();
        let mut headers: Vec<Box<WaveHdr>> = Vec::new();
        let mut prepared = [false; NUM_BUFFERS];
        close_wave_out_clean(&mut handle, &mut headers, &mut prepared);
        assert!(handle.is_null());
        assert_eq!(prepared, [false; NUM_BUFFERS]);
        assert!(IDLE_CLOSE_TIMEOUT >= std::time::Duration::from_secs(10));
        assert!((1..CHUNK_FRAMES).contains(&REOPEN_FADE_FRAMES));
    }

    #[test]
    fn system32_winmm_waveout_resolves_dynamically_without_static_import() {
        let h = load_system32_winmm();
        assert!(!h.is_null(), "System32\\winmm.dll must load dynamically");
        let api = wave_out_api().expect("all 6 waveOut* entrypoints must resolve from System32\\winmm.dll");
        assert_ne!(api.open as usize, 0);
        assert_ne!(api.prepare_header as usize, 0);
        assert_ne!(api.write as usize, 0);
        assert_ne!(api.unprepare_header as usize, 0);
        assert_ne!(api.reset as usize, 0);
        assert_ne!(api.close as usize, 0);
    }

    #[test]
    fn classic_cues_roundtrip_and_have_silent_endpoints() {
        use crate::config::KARMAConfig;
        let cfg = KARMAConfig::default();
        assert!(!cfg.classic_cues);
        let cfg = KARMAConfig::parse_ini("[audio]\nclassic_cues = true\n");
        assert!(KARMAConfig::parse_ini(&cfg.format_ini()).classic_cues);
        for i in 0..MenuSound::COUNT {
            let pcm = classic_cue(i);
            assert_eq!(pcm.first(), Some(&[0.0; 2]));
            assert_eq!(pcm.last(), Some(&[0.0; 2]));
            assert!(pcm.iter().any(|v| v[0].abs() > 0.1));
            assert!(pcm.iter().flatten().all(|v| v.is_finite() && v.abs() < 1.0));
        }
    }
}

fn default_bank() -> [Vec<[f32; 2]>; MenuSound::COUNT] {
    [
        synth_focus_in(),
        synth_nav_up_down(),
        synth_nav_left_right(),
        synth_select(),
        synth_back(),
        synth_text_arrive(),
        synth_error(),
    ]
}

/// Optional two-partial classic UI cues. Each gesture has its own pitch contour.
fn classic_cue(index: usize) -> Vec<[f32; 2]> {
    let (from, to, ms, echo): (f32, f32, u32, f32) = [
        (420.0, 770.0, 147, 0.32),  // open
        (720.0, 390.0, 38, 0.0),    // vertical
        (890.0, 580.0, 42, 0.0),    // horizontal
        (550.0, 990.0, 95, 0.18),   // accept
        (520.0, 270.0, 112, 0.0),   // back
        (750.0, 1120.0, 184, 0.45), // notification
        (205.0, 141.0, 156, 0.28),  // invalid
    ][index];
    let count = (SAMPLE_RATE * ms / 1000) as usize;
    let length = (count - 1) as f32 / SAMPLE_RATE as f32;
    (0..count)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let chime = |t: f32, pitch: f32| {
                let x = (t / length).clamp(0.0, 1.0);
                let env = (t * 970.0).clamp(0.0, 1.0) * (1.0 - x).powi(3);
                let phase =
                    std::f32::consts::TAU * pitch * t * (from + (to - from) * x * 0.5);
                env * (phase.sin() + 0.22 * (phase * 2.71).sin())
            };
            let v = 0.44
                * (chime(t, 1.0) + echo * chime(t - length * 0.38, 1.5) * (1.0 - t / length));
            [v, v]
        })
        .collect()
}
