#![allow(deprecated)]
//! Grain — audio pitch & time lab + video editor.
//!
//! Faithful Rust/egui port of `index.html`: an Audio / Video mode toggle, the
//! full audio FX rack (pitch shift, time stretch, vibrato, speed+pitch,
//! bitcrush, vocoder, tremolo, invert, multi-pitch, more FX, studio FX) and the
//! video editor (per-pixel color grade, color curves, color wheels, HSL, mask,
//! keyframes, text overlays, sequence / overlay / music tracks, a multi-lane
//! timeline with split/delete/group/nudge/zoom, and transport).
//!
//! Brand chrome (Grain splash + loading screen, Marlett caption buttons) is
//! retained from the earlier shell. See README for what is simulated.

use eframe::egui;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use egui::{
    pos2, vec2, Align, CollapsingHeader, Color32, ColorImage, ComboBox, FontId, Id, Layout, Rect,
    RichText, Rounding, Sense, Slider, Stroke, TextureHandle, Ui,
};

// Real media / DSP / OFX engines. These are reusable library modules; not every
// variant/field is exercised by the GUI yet, so dead_code is allowed per-module.
#[allow(dead_code)]
mod audio_dsp;
#[allow(dead_code)]
mod audio_plugins;
#[allow(dead_code)]
mod bananav_suite;

mod cursor;

mod lua;
mod elastique_cli;

mod goose;
#[allow(dead_code)]
mod gpui_ui;
#[allow(dead_code)]
mod media_engine;
#[allow(dead_code)]
mod ofx_host;
#[allow(dead_code)]
mod realtime_av;
#[allow(dead_code)]
mod timeline;
use audio_dsp::{AudioLabState, AudioTab as LabTab, CarrierWave, MoreFxType as LabMore, StretchTech as LabTech, StudioFxType as LabStudio, TremoloWave as LabTrem};
use audio_plugins::{PluginChain, PluginFormat};
use timeline::{DragMode as TlDragMode, ItemDrag, TimelineItem, TimelineTool, TrackHeader, TrackKind, TimelineUi};

// ===========================================================================
// Palette — blend of Vegas Pro 2027 / Vegas Pro 17 / Filmora / BananaV
// (sampled from the reference screenshots: dark gray #303030/#101010/#505050,
//  Vegas 2027 cyan accent #50b0d0, Vegas 17 selection blue #3070f0, multi-track
//  clip blocks blue/green/purple, amber playhead).
// ===========================================================================
// CapCut-dark palette: near-black seamless panels, hairline borders, blue
// accent. Layout mirrors CapCut desktop: slim top bar, left icon rail +
// content panel, center player, right properties panel, bottom timeline.
const BG: Color32 = Color32::from_rgb(0x17, 0x17, 0x17);
const PANEL: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
const PANEL2: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
const TLBG: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
const INK: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
const SUB: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
const LINE: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
const ACCENT: Color32 = Color32::from_rgb(0x3b, 0x82, 0xf6);
const ACCENT2: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb);
const AMBER: Color32 = Color32::from_rgb(0xf7, 0xc9, 0x48);
const BANANA: Color32 = Color32::from_rgb(0xf7, 0xc9, 0x48);
const BANANA_DIM: Color32 = Color32::from_rgb(0x8a, 0x70, 0x22);
const PANEL_DARK: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
const TBBG: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
const CLIP_TXT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
const CLIP_V: Color32 = Color32::from_rgb(0x2f, 0x6f, 0xa8);
const CLIP_CMP: Color32 = Color32::from_rgb(0x8e, 0x6a, 0xd8);
const CLIP_A: Color32 = Color32::from_rgb(0x3f, 0x8c, 0x5a);
const CLIP_O: Color32 = Color32::from_rgb(0x8e, 0x44, 0xad);
const CLIP_M: Color32 = Color32::from_rgb(0x16, 0xa0, 0x85);


// ===========================================================================
// Enums
// ===========================================================================
#[derive(Clone, Copy, PartialEq, Debug)]
enum AppPhase {
    Splash,
    Loading,
    Ready,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum MarlettGlyph {
    Minimize,
    Maximize,
    #[allow(dead_code)]
    Restore,
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
enum DockTab {
    ProjectMedia,
    MediaGenerator,
    Transitions,
    VideoFx,
    ColorGrading,
    AudioFx,
    Titles,
    Ofx,
    Plugins,
    Export,
    Properties,
    Mixer,
}
impl DockTab {
    const ALL: &'static [DockTab] = &[
        DockTab::ProjectMedia, DockTab::MediaGenerator, DockTab::Transitions,
        DockTab::VideoFx, DockTab::ColorGrading, DockTab::AudioFx,
        DockTab::Titles, DockTab::Ofx, DockTab::Plugins, DockTab::Export, DockTab::Properties, DockTab::Mixer,
    ];
    fn label(self) -> &'static str {
        match self {
            DockTab::ProjectMedia => "Project Bin",
            DockTab::MediaGenerator => "Generators",
            DockTab::Transitions => "Transitions",
            DockTab::VideoFx => "Effects",
            DockTab::ColorGrading => "Color",
            DockTab::AudioFx => "Audio Effects",
            DockTab::Titles => "Titles",
            DockTab::Ofx => "OpenFX",
            DockTab::Plugins => "Plugins",
            DockTab::Export => "Export",
            DockTab::Properties => "Properties",
            DockTab::Mixer => "Mixer",
        }
    }
}

/// A saved editing workspace. Panel sizes are captured from the real egui
/// panels every frame, so "Save Layout" persists exactly what the user sees.
#[derive(Clone)]
struct WorkspaceLayout {
    name: String,
    dock: DockTab,
    left_width: f32,
    right_width: f32,
    timeline_height: f32,
    left_open: bool,
    right_open: bool,
    timeline_open: bool,
}

impl WorkspaceLayout {
    fn preset(name: &str, dock: DockTab, lw: f32, rw: f32, th: f32, lo: bool, ro: bool, to: bool) -> Self {
        Self { name: name.into(), dock, left_width: lw, right_width: rw, timeline_height: th, left_open: lo, right_open: ro, timeline_open: to }
    }
    fn defaults() -> Vec<Self> {
        vec![
            Self::preset("Editing", DockTab::ProjectMedia, 290.0, 324.0, 236.0, true, true, true),
            Self::preset("Color", DockTab::ColorGrading, 220.0, 420.0, 210.0, true, true, true),
            Self::preset("Audio", DockTab::AudioFx, 320.0, 280.0, 300.0, true, false, true),
            Self::preset("Effects", DockTab::VideoFx, 280.0, 320.0, 230.0, true, true, true),
            Self::preset("Delivery", DockTab::Export, 260.0, 300.0, 200.0, true, true, true),
            Self::preset("Preview", DockTab::ProjectMedia, 0.0, 0.0, 0.0, false, false, false),
            Self::preset("Kdenlive+Shotcut", DockTab::ProjectMedia, 300.0, 340.0, 260.0, true, true, true),
            // Full-UI presets: fixed panel sizes, never auto-resized.
            Self::preset("CapCut", DockTab::VideoFx, 330.0, 300.0, 300.0, true, true, true),
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum FxTab {
    Pitch,
    Time,
    Vibrato,
    SpeedPitch,
    Bitcrush,
    Vocoder,
    Tremolo,
    Invert,
    MultiPitch,
    More,
    Studio,
}
impl FxTab {
    const ALL: &'static [FxTab] = &[
        FxTab::Pitch,
        FxTab::Time,
        FxTab::Vibrato,
        FxTab::SpeedPitch,
        FxTab::Bitcrush,
        FxTab::Vocoder,
        FxTab::Tremolo,
        FxTab::Invert,
        FxTab::MultiPitch,
        FxTab::More,
        FxTab::Studio,
    ];
    fn label(self) -> &'static str {
        match self {
            FxTab::Pitch => "Pitch shift",
            FxTab::Time => "Time stretch",
            FxTab::Vibrato => "Vibrato",
            FxTab::SpeedPitch => "Speed + pitch",
            FxTab::Bitcrush => "Bitcrush",
            FxTab::Vocoder => "Vocoder",
            FxTab::Tremolo => "Tremolo",
            FxTab::Invert => "Invert",
            FxTab::MultiPitch => "Multi-pitch",
            FxTab::More => "More FX",
            FxTab::Studio => "Studio FX",
        }
    }
    fn note(self) -> &'static str {
        match self {
            FxTab::Pitch => "Changes pitch only; duration is preserved by re-stretching after the shift.",
            FxTab::Time => "Changes duration only; pitch is preserved.",
            FxTab::Vibrato => "Oscillates pitch (mode a) or pitch+speed together (mode b) at an LFO rate.",
            FxTab::SpeedPitch => "Pitch rises/falls with speed — the free, zero-DSP option.",
            FxTab::Bitcrush => "Quantizes bit depth and holds samples to emulate a lower sample rate.",
            FxTab::Vocoder => "Imposes the input's spectral envelope onto a generated carrier tone, band by band.",
            FxTab::Tremolo => "Modulates amplitude with the chosen waveform — sine through to noise.",
            FxTab::Invert => "Flips polarity; inaudible alone but useful for cancellation and layering.",
            FxTab::MultiPitch => "Shifts the source by several intervals at once and mixes them into a chord.",
            FxTab::More => "Reverse, echo, or soft-clip distortion.",
            FxTab::Studio => "Wah-wah, flanger, phaser, chorus, reverb, fades and normalize.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum PitchTech {
    ElastiquePro,
    ElastiqueA17,
    Fft,
    Wsola,
    Rb,
    Bungee,
}
impl PitchTech {
    fn label(self) -> &'static str {
        match self {
            PitchTech::ElastiquePro => "Élastique Pro V3 (phase-coherent transient + formant)",
            PitchTech::ElastiqueA17 => "Élastique A17 Drums (transient lock)",
            PitchTech::Fft => "FFT phase vocoder",
            PitchTech::Wsola => "WSOLA (similarity)",
            PitchTech::Rb => "Rubberband-style (refined WSOLA)",
            PitchTech::Bungee => "Bungee granular-phase hybrid",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum VibMode {
    A,
    B,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum MoreFx {
    Reverse,
    Echo,
    Distortion,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum StudioFx {
    Wah,
    Flanger,
    Phaser,
    Chorus,
    Reverb,
    Fade,
    Normalize,
    Lowpass,
    Highpass,
    Ringmod,
    Autopan,
    Compressor,
    Gain,
    Bassboost,
    Telephone,
    Gate,
    Stutter,
    Vinyl,
    Octaver,
}
impl StudioFx {
    fn label(self) -> &'static str {
        match self {
            StudioFx::Wah => "Wah-wah",
            StudioFx::Flanger => "Flanger",
            StudioFx::Phaser => "Phaser",
            StudioFx::Chorus => "Chorus",
            StudioFx::Reverb => "Reverb",
            StudioFx::Fade => "Fade in / out",
            StudioFx::Normalize => "Normalize",
            StudioFx::Lowpass => "Low-pass filter",
            StudioFx::Highpass => "High-pass filter",
            StudioFx::Ringmod => "Ring modulator",
            StudioFx::Autopan => "Auto-pan",
            StudioFx::Compressor => "Compressor",
            StudioFx::Gain => "Gain",
            StudioFx::Bassboost => "Bass boost",
            StudioFx::Telephone => "Telephone",
            StudioFx::Gate => "Noise gate",
            StudioFx::Stutter => "Stutter",
            StudioFx::Vinyl => "Vinyl crackle",
            StudioFx::Octaver => "Octaver (−12 st)",
        }
    }
    fn fields(self) -> StudioFields {
        use StudioFx::*;
        let modw = matches!(
            self,
            Wah | Flanger | Phaser | Chorus | Autopan | Compressor | Gate | Stutter | Vinyl
        );
        let rev = matches!(self, Reverb);
        let fade = matches!(self, Fade);
        let mixw = matches!(
            self,
            Fade | Normalize | Gain | Lowpass | Highpass | Compressor | Autopan | Bassboost
                | Telephone | Gate | Stutter
        );
        let fcw = matches!(self, Lowpass | Highpass | Ringmod);
        let gainw = matches!(self, Gain | Bassboost);
        StudioFields { modw, rev, fade, mixw, fcw, gainw }
    }
}
struct StudioFields {
    modw: bool,
    rev: bool,
    fade: bool,
    mixw: bool,
    fcw: bool,
    gainw: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum VocWave { Saw, Square, Pulse, Sine }

#[derive(Clone, Copy, PartialEq, Debug)]
enum TremWave { Sine, Triangle, Square, Saw, Isaw, Noise, Snoise }

#[derive(Clone, Copy, PartialEq, Debug)]
enum LookType { None, Grayscale, Sepia, Invert }

#[derive(Clone, Copy, PartialEq, Debug)]
enum MirrorType { None, Left, Right, Top, Bottom }

#[derive(Clone, Copy, PartialEq, Debug)]
enum TransType { None, Fade, Wipe, Slide, Zoom, DipToWhite, Dissolve, CubeTurn, CardFlip, WhipPan }


#[derive(Clone, Copy, PartialEq, Debug)]
enum CodecType { Vp9, H264, Vp8, Av1, Hevc }

#[derive(Clone, Copy, PartialEq, Debug)]
enum MaskType { None, Ellipse, Rect, Linear }

#[derive(Clone, Copy, PartialEq, Debug)]
enum CurveCh { Rgb, R, G, B }

// ===========================================================================
// Data structs
// ===========================================================================
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct TextOverlay {
    uid: u64,
    t: String,
    size: f32,
    x: f32,
    y: f32,
    a: f32,
    b: f32, // 1e9 => to end
    col: Color32,
    /// Video track this title is merged into (0=V1, 1=V2, ...). No separate title track.
    track: usize,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct OverlayClip {
    uid: u64,
    nm: String,
    dur: f32,
    start: f32,
    x: f32,
    y: f32,
    s: f32,
    o: f32,
    /// Imported media used as the actual PiP image/video poster frame.
    path: Option<std::path::PathBuf>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct MusicClip {
    uid: u64,
    nm: String,
    dur: f32,
    start: f32,
    vol: f32,
    /// 0 = A2, 1 = A3, ... (A1 is the master waveform lane).
    track: usize,
    /// Real source for timeline playback. `None` is only used by the demo score.
    path: Option<std::path::PathBuf>,
    /// Playback speed for timeline length (audio resampling is best-effort/limited).
    #[serde(default = "default_music_speed")]
    speed: f32,
}

fn default_music_speed() -> f32 { 1.0 }

impl MusicClip {
    fn len(&self) -> f32 { self.dur / self.speed.max(0.01) }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct VideoClip {
    /// Stable identity used by egui widget IDs so drags survive reorders.
    uid: u64,
    name: String,
    /// Explicit timeline start in seconds (used by V2+ tracks; V1 stays
    /// sequential and ignores this during layout).
    start: f32,
    /// Video track index: 0 = V1, 1 = V2, ...
    track: usize,
    a: f32, // trim start fraction 0..1
    b: f32, // trim end fraction 0..1
    dur: f32,
    speed: f32,
    compound: Option<Vec<VideoClip>>, // Some => nested original clips (lossless ungroup)
    path: Option<std::path::PathBuf>,
    /// Procedural BananaV source (demo project / generator clips). `None` uses `path`.
    gen: Option<bananav_suite::GeneratorKind>,
    /// Adjustable source parameters (Center X/Y, corner colors, etc.).
    #[serde(default)]
    gen_params: bananav_suite::GeneratorParams,
    /// Play clip source backwards.
    #[serde(default)]
    reversed: bool,
    /// Optional per-clip OFX/effect (legacy single; migrated into ofx_chain).
    #[serde(default)]
    ofx: Option<OfxFx>,
    /// Per-clip OFX/effect chain.
    #[serde(default)]
    ofx_chain: Vec<OfxFx>,
}

impl VideoClip {
    fn new(name: String, dur: f32, path: Option<std::path::PathBuf>) -> Self {
        Self {
            uid: fresh_clip_uid(),
            name,
            start: 0.0,
            track: 0,
            a: 0.0,
            b: 1.0,
            dur,
            speed: 1.0,
            compound: None,
            path,
            gen: None,
            gen_params: bananav_suite::GeneratorParams::default(),
            reversed: false,
            ofx: None,
            ofx_chain: Vec::new(),
        }
    }

    fn normalize_ofx(&mut self) {
        if let Some(fx) = self.ofx.take() {
            if self.ofx_chain.is_empty() { self.ofx_chain.push(fx); }
            else { self.ofx_chain.insert(0, fx); }
        }
        if let Some(children) = self.compound.as_mut() {
            for ch in children { ch.normalize_ofx(); }
        }
    }

    fn effective_ofx_chain(&self) -> Vec<OfxFx> {
        if !self.ofx_chain.is_empty() { return self.ofx_chain.clone(); }
        self.ofx.clone().into_iter().collect()
    }

    fn len(&self) -> f32 {
        (self.b - self.a) * self.dur / self.speed.max(0.01)
    }

    /// Set the visible timeline length without changing the trim or speed.
    /// Callers edit `Duration` in seconds; the source duration is derived so
    /// the value always matches the clip length drawn on the timeline.
    fn set_timeline_len(&mut self, target_len: f32, min_span: f32) {
        let span = (self.b - self.a).max(0.001);
        self.dur = (target_len.max(min_span) * self.speed.max(0.01) / span).max(min_span);
    }
}

static NEXT_CLIP_UID: AtomicU64 = AtomicU64::new(1);
fn fresh_clip_uid() -> u64 {
    NEXT_CLIP_UID.fetch_add(1, AtomicOrdering::Relaxed)
}

/// Duplicated compounds must not retain their children's UIDs. Snapshot refs
/// are keyed by UID, so reusing a nested UID makes later edits ambiguous.
fn reassign_nested_uids(c: &mut VideoClip) {
    if let Some(children) = c.compound.as_mut() {
        for ch in children.iter_mut() {
            ch.uid = fresh_clip_uid();
            reassign_nested_uids(ch);
        }
    }
}

/// The built-in demo score: a short, real PCM signal (not a fake waveform).
fn make_demo_samples(duration: f32, sr: u32) -> Vec<f32> {
    let n = (duration.max(0.1) * sr.max(1) as f32) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    for i in 0..n {
        let t = i as f32 / sr.max(1) as f32;
        let phrase = (t / 2.0).floor();
        let note = [220.0_f32, 277.18, 329.63, 246.94][(phrase as usize) % 4];
        let env = (1.0 - (t % 2.0) / 2.0).max(0.0) * 0.85 + 0.15;
        seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
        let noise = ((seed as f32) / (u32::MAX as f32) * 2.0 - 1.0) * 0.015;
        let s = (2.0 * std::f32::consts::PI * note * t).sin() * 0.22
            + (2.0 * std::f32::consts::PI * note * 2.0 * t).sin() * 0.07
            + (2.0 * std::f32::consts::PI * 55.0 * t).sin() * 0.09
            + noise;
        samples.push(s * env);
    }
    samples
}

/// Duplicate a mono score into interleaved L/R samples for the Audio FX rack.
fn make_demo_stereo_samples(duration: f32, sr: u32) -> Vec<f32> {
    let mono = make_demo_samples(duration, sr);
    let mut stereo = Vec::with_capacity(mono.len() * 2);
    for s in mono {
        stereo.push(s);
        stereo.push(s);
    }
    stereo
}

fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

/// Preview render quality. `Source` renders at real source/project resolution
/// (no downscale); `Medium` caps 960x540; `Low` caps 480x270 for smoother editing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreviewQuality { Low, Medium, Source }
impl PreviewQuality {
    pub fn label(self) -> &'static str { match self { Self::Low=>"Low", Self::Medium=>"Medium", Self::Source=>"Source" } }
    pub const ALL: &'static [(Self,&'static str)] = &[(Self::Low,"Low"),(Self::Medium,"Medium"),(Self::Source,"Source")];
}

/// Preview frame-rate. `Source` uses `video.fps`; `Medium`=60; `Low`=24.
/// App does **not** force vsync (`vsync=false`); `request_repaint_after` uses
/// selected preview fps. This is *not* a measured 120 FPS guarantee.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreviewFps { Low, Medium, Source, Unlimited }
impl PreviewFps {
    pub fn label(self) -> &'static str { match self { Self::Low=>"Low (24)", Self::Medium=>"Medium (60)", Self::Source=>"Source", Self::Unlimited=>"Unlimited" } }
    pub const ALL: &'static [(Self,&'static str)] = &[(Self::Low,"Low"),(Self::Medium,"Medium"),(Self::Source,"Source"),(Self::Unlimited,"Unlimited")];
    pub fn target_fps(self, source_fps: f32) -> f32 { match self { Self::Low=>24.0, Self::Medium=>60.0, Self::Source=>source_fps.max(1.0), Self::Unlimited=>1000.0 } }
}

/// Creative-limit escape hatches. These were previously hard ceilings that
/// silently clamped what users could push (16x clip speed, 8x music speed, 4x
/// realtime audio, 400pt timeline zoom, 800% preview zoom). They are now
/// generous and configurable-by-construction: render/export paths resample, so
/// extreme values stay honest instead of erroring.
pub const CLIP_SPEED_MIN: f32 = 0.01;
pub const CLIP_SPEED_MAX: f32 = 200.0;
pub const MUSIC_SPEED_MIN: f32 = 0.01;
pub const MUSIC_SPEED_MAX: f32 = 100.0;
pub const PREVIEW_ZOOM_MIN: f32 = 0.05;
pub const PREVIEW_ZOOM_MAX: f32 = 10.0;

/// Upper bounds for the floating Audio FX windows (rack + popup). egui grows
/// resizable windows toward their content's minimum size every frame; these caps
/// stop the automatic growth and let the (window-native scroll) content take over
/// instead, so the window never auto-grows past these bounds.
pub const AUDIO_FX_POPUP_MAX: egui::Vec2 = egui::vec2(760.0, 1240.0);
pub const AUDIO_FX_RACK_MAX: egui::Vec2 = egui::vec2(920.0, 1600.0);

/// Keep the per-pixel grade interactive by previewing at a capped resolution,
/// while `VideoState.source_w/source_h` retain the real source dimensions.
/// `Source` disables downscaling.
/// Common project resolution presets (label, width, height).
fn resolution_presets() -> [(&'static str, u32, u32); 8] {
    [
        ("1280 × 720", 1280, 720),
        ("1920 × 1080", 1920, 1080),
        ("2560 × 1440", 2560, 1440),
        ("3840 × 2160 (4K)", 3840, 2160),
        ("720 × 1280 (9:16)", 720, 1280),
        ("1080 × 1920 (9:16)", 1080, 1920),
        ("1024 × 1024 (1:1)", 1024, 1024),
        ("640 × 480", 640, 480),
    ]
}

fn preview_dims(w: u32, h: u32, quality: PreviewQuality) -> (usize, usize) {
    let (max_w, max_h) = match quality {
        PreviewQuality::Low => (480_u32, 270_u32),
        PreviewQuality::Medium => (960_u32, 540_u32),
        PreviewQuality::Source => (w.max(1), h.max(1)),
    };
    let scale = (max_w.max(1) as f32 / w.max(1) as f32)
        .min(max_h.max(1) as f32 / h.max(1) as f32)
        .min(1.0);
    let pw = ((w.max(16) as f32 * scale).round() as usize).max(16);
    let ph = ((h.max(9) as f32 * scale).round() as usize).max(9);
    (pw, ph)
}

/// Before/after compare split fraction for a pointer x over the monitor
/// picture, clamped so neither side collapses (CapCut compare slider).
fn ba_split_fraction(x: f32, img_left: f32, img_width: f32) -> f32 {
    ((x - img_left) / img_width.max(1.0)).clamp(0.05, 0.95)
}

/// Where a timeline item lives in `VideoState`. The timeline UI works purely
/// with UIDs and resolves through this map only when an edit is committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemRef {
    V1(usize),
    Video { track: usize, index: usize },
    Overlay(usize),
    Music(usize),
    Text(usize),
}

/// A track lane as drawn by the new timeline. `state_idx` maps to the legacy
/// mute/solo arrays where applicable (-1 means the lane uses extended state).
#[derive(Clone)]
struct TlTrack {
    header: TrackHeader,
    state_idx: isize,
}

/// Fully resolved source for the current preview frame. Compounds are expanded
/// recursively so grouped clips still show their real nested media.
#[derive(Clone)]
struct SourceRef {
    path: Option<std::path::PathBuf>,
    uid: Option<u64>,
    gen: Option<bananav_suite::GeneratorKind>,
    gen_params: bananav_suite::GeneratorParams,
    time: f32,
    ofx: Option<OfxFx>,
    ofx_chain: Vec<OfxFx>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Keyframe {
    t: f32,
    v: [f32; 20],
}

fn default_marker_color() -> [u8; 3] { [255, 176, 0] }

#[derive(Clone, Debug, serde::Serialize)]
struct Marker { t: f32, #[serde(default = "default_marker_color")] color: [u8; 3] }

impl<'de> serde::Deserialize<'de> for Marker {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where D: serde::Deserializer<'de> {
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Repr { F(f32), Obj { t: f32, #[serde(default = "default_marker_color")] color: [u8;3] } }
        match Repr::deserialize(deserializer)? {
            Repr::F(t) => Ok(Marker { t, color: default_marker_color() }),
            Repr::Obj { t, color } => Ok(Marker { t, color }),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Keymap {
    pub undo: String,
    pub redo: String,
    pub marker: String,
    pub snap: String,
    pub split: String,
    pub duplicate: String,
    pub delete: String,
    pub select_all: String,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            undo: "Z".into(),
            redo: "Y".into(),
            marker: "M".into(),
            snap: "S".into(),
            split: "B".into(),
            duplicate: "D".into(),
            delete: "Delete".into(),
            select_all: "A".into(),
        }
    }
}

fn key_from_name(s: &str) -> Option<egui::Key> {
    let k = s.trim();
    if k.is_empty() { return None; }
    // single letters/digits
    if k.chars().count() == 1 {
        let c = k.chars().next().unwrap().to_ascii_uppercase();
        return match c {
            'A' => Some(egui::Key::A), 'B' => Some(egui::Key::B), 'C' => Some(egui::Key::C),
            'D' => Some(egui::Key::D), 'E' => Some(egui::Key::E), 'F' => Some(egui::Key::F),
            'G' => Some(egui::Key::G), 'H' => Some(egui::Key::H), 'I' => Some(egui::Key::I),
            'J' => Some(egui::Key::J), 'K' => Some(egui::Key::K), 'L' => Some(egui::Key::L),
            'M' => Some(egui::Key::M), 'N' => Some(egui::Key::N), 'O' => Some(egui::Key::O),
            'P' => Some(egui::Key::P), 'Q' => Some(egui::Key::Q), 'R' => Some(egui::Key::R),
            'S' => Some(egui::Key::S), 'T' => Some(egui::Key::T), 'U' => Some(egui::Key::U),
            'V' => Some(egui::Key::V), 'W' => Some(egui::Key::W), 'X' => Some(egui::Key::X),
            'Y' => Some(egui::Key::Y), 'Z' => Some(egui::Key::Z),
            '0' => Some(egui::Key::Num0), '1' => Some(egui::Key::Num1), '2' => Some(egui::Key::Num2),
            '3' => Some(egui::Key::Num3), '4' => Some(egui::Key::Num4), '5' => Some(egui::Key::Num5),
            '6' => Some(egui::Key::Num6), '7' => Some(egui::Key::Num7), '8' => Some(egui::Key::Num8),
            '9' => Some(egui::Key::Num9),
            _ => None,
        };
    }
    match k.to_ascii_lowercase().as_str() {
        "delete" => Some(egui::Key::Delete),
        "backspace" => Some(egui::Key::Backspace),
        "space" => Some(egui::Key::Space),
        "enter" => Some(egui::Key::Enter),
        "escape" | "esc" => Some(egui::Key::Escape),
        "left" => Some(egui::Key::ArrowLeft),
        "right" => Some(egui::Key::ArrowRight),
        "up" => Some(egui::Key::ArrowUp),
        "down" => Some(egui::Key::ArrowDown),
        "home" => Some(egui::Key::Home),
        "end" => Some(egui::Key::End),
        "plus" => Some(egui::Key::Plus),
        "minus" => Some(egui::Key::Minus),
        "equals" => Some(egui::Key::Equals),
        _ => None,
    }
}

/// Per-property animation tracks. Keys are strings such as `gen:42:center_x`,
/// `live:title_size`, or `text:7:size`; numeric and string values are stored
/// separately so colors and text content can be animated independently.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct PropertyKeyframes {
    numbers: HashMap<String, Vec<PropertyNumberKey>>,
    strings: HashMap<String, Vec<PropertyStringKey>>,
    /// Cheap invalidation counter used by frame cache keys.
    #[serde(skip)]
    rev: u64,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct PropertyNumberKey { t: f32, v: f32 }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct PropertyStringKey { t: f32, v: String }

impl PropertyKeyframes {
    fn bump(&mut self) { self.rev = self.rev.wrapping_add(1); }
    fn rev(&self) -> u64 { self.rev }
    fn set_number(&mut self, key: &str, t: f32, v: f32) {
        {
            let track = self.numbers.entry(key.to_string()).or_default();
            if let Some(k) = track.iter_mut().find(|k| (k.t - t).abs() < 0.0001) { k.v = v; }
            else { track.push(PropertyNumberKey { t, v }); }
            track.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        }
        self.bump();
    }
    fn remove_number(&mut self, key: &str, t: f32) {
        let mut changed = false;
        if let Some(track) = self.numbers.get_mut(key) {
            let before = track.len();
            track.retain(|k| (k.t - t).abs() >= 0.0001);
            changed = track.len() != before;
            if track.is_empty() { self.numbers.remove(key); }
        }
        if changed { self.bump(); }
    }
    fn has_number(&self, key: &str, t: f32) -> bool {
        self.numbers.get(key).map(|tr| tr.iter().any(|k| (k.t - t).abs() < 0.0001)).unwrap_or(false)
    }
    fn number_at(&self, key: &str, t: f32) -> Option<f32> {
        let track = self.numbers.get(key)?;
        if track.is_empty() { return None; }
        if t <= track[0].t { return Some(track[0].v); }
        if t >= track[track.len() - 1].t { return Some(track[track.len() - 1].v); }
        for i in 0..track.len() - 1 {
            let a = &track[i]; let b = &track[i + 1];
            if t >= a.t && t <= b.t {
                let span = (b.t - a.t).max(0.0001);
                let f = ((t - a.t) / span).clamp(0.0, 1.0);
                return Some(a.v + (b.v - a.v) * f);
            }
        }
        Some(track[track.len() - 1].v)
    }
    fn set_string(&mut self, key: &str, t: f32, v: String) {
        {
            let track = self.strings.entry(key.to_string()).or_default();
            if let Some(k) = track.iter_mut().find(|k| (k.t - t).abs() < 0.0001) { k.v = v; }
            else { track.push(PropertyStringKey { t, v }); }
            track.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        }
        self.bump();
    }
    fn remove_string(&mut self, key: &str, t: f32) {
        let mut changed = false;
        if let Some(track) = self.strings.get_mut(key) {
            let before = track.len();
            track.retain(|k| (k.t - t).abs() >= 0.0001);
            changed = track.len() != before;
            if track.is_empty() { self.strings.remove(key); }
        }
        if changed { self.bump(); }
    }
    fn has_string(&self, key: &str, t: f32) -> bool {
        self.strings.get(key).map(|tr| tr.iter().any(|k| (k.t - t).abs() < 0.0001)).unwrap_or(false)
    }
    fn string_at(&self, key: &str, t: f32) -> Option<String> {
        let track = self.strings.get(key)?;
        if track.is_empty() { return None; }
        let mut chosen = &track[0];
        for k in track { if k.t <= t { chosen = k; } else { break; } }
        if track[0].t > t { chosen = &track[0]; }
        Some(chosen.v.clone())
    }
}

#[derive(Clone, Copy)]
struct CurvePts {
    p0: [f32; 2],
    p1: [f32; 2],
}
impl Default for CurvePts {
    fn default() -> Self {
        CurvePts { p0: [1.0 / 3.0, 1.0 / 3.0], p1: [2.0 / 3.0, 2.0 / 3.0] }
    }
}

// An OFX effect staged on the selected clip. `kind` is derived from the plugin
// identifier (glow / blur / warp / vignette / sharpen / generic) and the param
// values drive the real per-pixel pass in `recompute_frame`.
fn ofx_default_enabled() -> bool { true }

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct OfxFx {
    #[allow(dead_code)] ident: String,
    kind: OfxKind,
    mix: f32,
    intensity: f32,
    p_a: f32, // threshold / blur_amount / amplitude
    p_b: f32, // radius / frequency
    /// Full OFX plugin parameters (not just the four mapped render fields).
    params: Vec<ofx_host::OfxParamProperty>,
    /// Filter-stack enable/bypass (Kdenlive/Shotcut parity). Disabled
    /// effects stay in the chain but are skipped at render.
    #[serde(default = "ofx_default_enabled")]
    enabled: bool,
    /// Real .ofx bundle binary this effect came from (third-party OFX).
    /// Rendered by the real bv-ofx host in a worker subprocess; None for
    /// built-in grades/BananaV pack effects (rendered by their kernels).
    #[serde(default)]
    binary_path: Option<std::path::PathBuf>,
    /// Index of the plug-in inside `binary_path`.
    #[serde(default)]
    plugin_index: u32,
    /// Real plug-in parameter values by name (full vectors, all dims).
    #[serde(default)]
    num_values: std::collections::BTreeMap<String, Vec<f64>>,
    /// Real plug-in text parameter values by name.
    #[serde(default)]
    text_values: std::collections::BTreeMap<String, String>,
    /// The plug-in offers a Transition context (rendered as a transition).
    #[serde(default)]
    is_transition_plugin: bool,
}

impl Default for OfxFx {
    fn default() -> Self {
        Self {
            ident: String::new(),
            kind: OfxKind::Generic,
            mix: 100.0,
            intensity: 1.0,
            p_a: 0.5,
            p_b: 25.0,
            params: Vec::new(),
            enabled: true,
            binary_path: None,
            plugin_index: 0,
            num_values: Default::default(),
            text_values: Default::default(),
            is_transition_plugin: false,
        }
    }
}

/// Property-keyframe track key for one OFX parameter of one clip effect.
fn ofx_pk_key(uid: Option<u64>, ident: &str, param: &str) -> String {
    match uid {
        Some(u) => format!("ofx:{u}:{param}@{ident}"),
        None => format!("ofx:live:{param}@{ident}"),
    }
}

/// Find a scanned plug-in by browser label ("OFX · <identifier>") or bare
/// identifier. Only plug-ins with a real binary file qualify for real
/// rendering (hand-named presets have no file and stay approximate).
fn ofx_plugin_by_label<'a>(plugins: &'a [ofx_host::OfxPluginInfo], label: &str) -> Option<&'a ofx_host::OfxPluginInfo> {
    let bare = label.trim_start_matches("OFX · ").trim_start_matches("fx · ").trim();
    plugins.iter().find(|p| p.identifier == bare && p.enabled && p.binarypath.is_file())
}

/// Project-bin folder for a path: the user's assigned folder if any, else
/// an extension category (Video/Audio/Image/OFX/Other).
fn bin_folder_of(path: &std::path::Path, folders: &HashMap<std::path::PathBuf, String>) -> String {
    if let Some(f) = folders.get(path) {
        if !f.trim().is_empty() {
            return f.trim().to_string();
        }
    }
    let s = path.to_string_lossy().to_lowercase();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if s.ends_with(".ofx.bundle") || ext == "ofx" {
        "OFX".into()
    } else if matches!(ext.as_str(), "wav" | "mp3" | "flac" | "ogg" | "oga" | "m4a" | "aac" | "aif" | "aiff") {
        "Audio".into()
    } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "tif" | "tiff" | "svg") {
        "Image".into()
    } else if matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "flv" | "ts" | "mpg" | "mpeg" | "mxf") {
        "Video".into()
    } else {
        "Other".into()
    }
}

/// Build a clip effect from a discovered third-party OFX plug-in: real
/// binary + index, real parameter defaults (all dimensions), slider params.
fn ofx_fx_from_plugin(info: &ofx_host::OfxPluginInfo) -> OfxFx {
    let mut num_values = std::collections::BTreeMap::new();
    let mut text_values = std::collections::BTreeMap::new();
    for rp in &info.real_params {
        if rp.secret {
            continue;
        }
        if ofx_host::ofx_real_param_is_numeric(&rp.ty) {
            num_values.insert(rp.name.clone(), rp.default_num.clone());
        } else if !rp.default_text.is_empty() || matches!(rp.ty.as_str(), "String" | "StrChoice" | "Custom") {
            text_values.insert(rp.name.clone(), rp.default_text.clone());
        }
    }
    OfxFx {
        ident: info.identifier.clone(),
        kind: OfxFx::classify(&info.identifier),
        mix: 100.0,
        intensity: 1.0,
        p_a: 0.5,
        p_b: 25.0,
        params: info.params.clone(),
        enabled: true,
        binary_path: Some(info.binarypath.clone()),
        plugin_index: info.plugin_index,
        num_values,
        text_values,
        is_transition_plugin: info.contexts.iter().any(|c| c == "Transition"),
    }
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
enum OfxKind { Generic, Glow, Blur, Warp, Vignette, Sharpen }

impl OfxFx {
    /// Classify a plugin by its identifier (matches ofx_host::default_ofx_plugin_params).
    fn classify(ident: &str) -> OfxKind {
        let s = ident.to_lowercase();
        if s.contains("glow") || s.contains("flare") || s.contains("ray") || s.contains("light") { OfxKind::Glow }
        else if s.contains("blur") || s.contains("defocus") { OfxKind::Blur }
        else if s.contains("warp") || s.contains("distort") || s.contains("wave") { OfxKind::Warp }
        else if s.contains("vignette") { OfxKind::Vignette }
        else if s.contains("sharpen") { OfxKind::Sharpen }
        else { OfxKind::Generic }
    }
}

// 20 keyframable video params, kfIds order:
//  vb vc vs vh vbl vv | vwh vwv vtilt vyaw vcube vrgb | vpx vgr vsc vgl vpo | vkl vsk vtl
struct VideoState {
    #[allow(dead_code)] loaded: bool,
    #[allow(dead_code)] filename: String,
    duration: f32,
    trim_start: f32,
    trim_end: f32,
    playhead: f32,
    is_playing: bool,
    loop_playback: bool,
    /// Real source dimensions from `ffprobe`; preview canvas is downscaled.
    source_w: u32,
    source_h: u32,
    fps: f32,
    fw: usize,
    fh: usize,
    src_pix: Vec<u8>,
    out_tex: Option<TextureHandle>,
    /// Cached textures for PiP overlays added from imported media.
    overlay_tex: HashMap<std::path::PathBuf, TextureHandle>,
    /// Last preview-rate frame bucket per overlay video (avoids re-decoding every UI frame).
    overlay_frame_key: HashMap<std::path::PathBuf, i64>,
    /// Dedicated ffmpeg pipe for video overlays (keeps poster frames live).
    overlay_stream: Option<realtime_av::ContinuousVideoStream>,
    /// Set when pixels need recomputing; cleared after a successful frame.
    dirty: bool,
    /// Cheap signature of everything that affects the graded source frame.
    /// While paused with no changes, the already-uploaded texture is reused.
    last_frame_key: String,
    // basic color
    vb: f32, vc: f32, vs: f32, vh: f32, vbl: f32, vv: f32,
    look: LookType,
    speed: f32,
    // distort
    vwh: f32, vwv: f32, vtilt: f32, vyaw: f32, vcube: f32, vrgb: f32,
    mirror: MirrorType,
    vpx: f32, vgr: f32, vsc: f32, vgl: f32, vpo: f32,
    vkl: f32, vsk: f32, vtl: f32,
    // transition
    vtr_type: TransType,
    /// BananaV transition id when a pack transition is selected (carrier vtr_type=Dissolve).
    vtr_banana: Option<String>,
    vtr_dur: f32,
    // curves
    vcv_ch: CurveCh,
    curves: [CurvePts; 4],
    // text
    vtx_text: String,
    vtx_size: f32, vtx_x: f32, vtx_y: f32, vtx_a: f32, vtx_b: f32,
    vtx_col: Color32,
    texts: Vec<TextOverlay>,
    // encoder

    venc_codec: CodecType,
    venc_br: f32,
    export_pcm_audio: bool,
    // color wheels (dx, dy in -1..1)
    wheel_sh: [f32; 2],
    wheel_mid: [f32; 2],
    wheel_hi: [f32; 2],
    // hsl
    vhsl_b: u8,
    vhsl_h: f32, vhsl_s: f32, vhsl_l: f32,
    // mask
    vmk_type: MaskType,
    vmk_x: f32, vmk_y: f32, vmk_s: f32, vmk_f: f32,
    vmk_i: bool,
    // keyframes
    keyframes: Vec<Keyframe>,
    // sequence
    /// Primary V1 track: contiguous clips (legacy sequential layout).
    seq: Vec<VideoClip>,
    /// Extra video tracks V2..Vn. Each clip carries an explicit `start` time.
    extra_tracks: Vec<Vec<VideoClip>>,
    extra_track_mute: Vec<bool>,
    extra_track_solo: Vec<bool>,
    /// Per-state-index visibility (V1/V2+/Overlay/Text); audio lanes stay audible.
    track_visible: Vec<bool>,
    /// A2 is always present; A3+ reuse `music` clips with `track >= 1`.
    extra_audio_mute: Vec<bool>,
    extra_audio_solo: Vec<bool>,
    /// Ruler markers (Premiere-style `M`).
    markers: Vec<Marker>,
    sel: Vec<usize>,
    /// Selected clip uid on a V2+ track (V1 selection stays index-based).
    extra_sel: Option<u64>,
    cmp_n: u32,
    // overlay + music
    overlays: Vec<OverlayClip>,
    music: Vec<MusicClip>,
    vov_t: f32, vov_x: f32, vov_y: f32, vov_s: f32, vov_o: f32,
    vmu_t: f32, vmu_v: f32,
    tl_zoom: f32,
    grp_open: [bool; 6],
    track_mute: [bool; 5],
    track_solo: [bool; 5],
    /// Per-state-index track fader gain (1.0 = unity), used in A2 mixing.
    track_gain: Vec<f32>,
    processing: bool,
    progress: f32,
    done: bool,
    status: String,
    // imported media + real-time video stream (ffmpeg subprocess) + staged OFX effect
    media_path: Option<std::path::PathBuf>,
    video_stream: Option<realtime_av::ContinuousVideoStream>,
    ofx_active: Option<OfxFx>,
    /// OFX resolved from the current clip at playhead (per-clip effect).
    last_source_ofx: Option<OfxFx>,
    /// Per-clip OFX chain resolved from current clip.
    last_source_ofx_chain: Vec<OfxFx>,
    /// Uid of the clip the current frame came from (for OFX param keyframes).
    last_source_uid: Option<u64>,
    /// Live real-OFX render workers, keyed by "binary|identifier|index".
    /// Each is a `--ofx-render` subprocess running the real bv-ofx host;
    /// a crashing plug-in kills only its worker.
    ofx_workers: HashMap<String, ofx_host::OfxRenderWorker>,
    /// Plug-in keys whose worker failed this session (no retry storms).
    ofx_worker_failed: HashMap<String, String>,
    last_rgba: Vec<u8>,
    /// Frame pacing: preview pixels are recomputed at source rate while the UI
    /// repaints at 120 Hz. Prevents lag from per-pixel work every UI frame.
    last_render_instant: Option<std::time::Instant>,
    last_render_ms: f32,
    /// Cached procedural generator frames (static generators only).
    generator_cache: HashMap<String, Vec<u8>>,
    glsl_cache: HashMap<String, Result<std::rc::Rc<GlslProgram>, String>>,
    /// Cache key for the last graded frame without playhead/time changes.
    last_static_frame_key: String,
    /// True while the built-in generated demo timeline is loaded.
    is_demo: bool,
    /// Seek requested from preview/timeline widgets, applied by GrainApp.
    seek_request: Option<f32>,
    timeline_drop_rect: Option<Rect>,
    drag_marker: Option<usize>,
    // BananaV v0.3.0 suite fields
    aces_enabled: bool,
    aces_view: bananav_suite::AcesViewTransform,
    lgg_lift: [f32; 3],
    lgg_gamma: [f32; 3],
    lgg_gain: [f32; 3],
    lgg_offset: [f32; 3],
    generator_kind: bananav_suite::GeneratorKind,
    /// Live-preview generator parameters; generator clips carry their own copy.
    generator_params: bananav_suite::GeneratorParams,
    /// Per-property animation tracks for generator params, text overlays and the
    /// live generator preview.
    property_keyframes: PropertyKeyframes,
    fx_chain_level: bananav_suite::FxChainLevel,
    scope_kind: bananav_suite::VideoScopeKind,
    show_scopes: bool,
    preview_transform_mode: bool,
    fx_search: String,
    fx_cat_filter: String,
    /// Preview quality: Low / Medium / Source.
    preview_quality: PreviewQuality,
    /// Preview fps: Low / Medium / Source.
    preview_fps: PreviewFps,
    /// Use generated proxy media for preview when available.
    use_proxies: bool,
    proxy_paths: HashMap<std::path::PathBuf, std::path::PathBuf>,
    proxy_generate_requested: bool,
    proxy_cancel_requested: bool,
    proxy_running: bool,
    proxy_status_msg: String,
    proxy_done: usize,
    proxy_total: usize,
    /// Lua script buffer (real `mlua` when `lua` feature; no fake).
    lua_script: String,
    /// Preview zoom. `preview_zoom` 1.0=fit, 0.5=half, 2.0=200%. Not render resolution.
    preview_zoom: f32,
    /// Before/after compare split (shows ungraded source on left).
    preview_before_after: bool,
    /// Draggable before/after split fraction (0.05..=0.95), CapCut-style
    /// compare slider handle on the monitor.
    preview_ba_split: f32,
    /// Clip-monitor tab (Kdenlive parity): when on, the preview shows the
    /// monitor clip's source at `monitor_src_t` instead of the program.
    monitor_clip: bool,
    monitor_clip_uid: Option<u64>,
    /// Source time (seconds in the clip's source media) for the clip monitor.
    monitor_src_t: f32,
    monitor_last_tl_t: f32,
    /// True while export renders frames (plug-ins get sequential, non-
    /// interactive renders instead of preview ones).
    render_for_file: bool,
    /// Temporary before-preview while hovering an effect (Vegas-style bypass hover).
    fx_hover_bypass: bool,
    before_tex: Option<TextureHandle>,
}

/// Result of an asynchronous Audio FX source load.
#[derive(Clone)]
struct AudioFxLoad {
    name: String,
    path: std::path::PathBuf,
    samples: Vec<f32>,
    sample_rate: u32,
    duration: f32,
}

struct AudioState {
    loaded: bool,
    is_demo: bool,
    filename: String,
    duration: f32,
    sample_rate: u32,
    channels: u32,
    samples: Vec<f32>,
    playhead: f32,
    is_playing: bool,
    mute: bool,
    solo: bool,
    track_gain_db: f32,
    track_pan: f32,
    sel_start: f32,
    sel_end: f32,
    tempo_bpm: u32,
    time_sig_num: u8,
    time_sig_den: u8,
    snap_enabled: bool,
    active_tool: u8, // 0=Select(I), 1=Envelope, 2=Draw, 3=Zoom, 4=TimeShift, 5=Multi
    fx_tab: FxTab,
    p_tech: PitchTech, p_amt: f32, fft_size: u32, fm_amt: f32, fm_keep: bool,
    t_tech: PitchTech, t_amt: f32,
    v_mode: VibMode, v_tech: PitchTech, v_rate: f32, v_depth: f32,
    s_amt: f32, s_start: f32, s_end: f32, s_sliding: bool,
    b_bits: i32, b_sr: i32,
    vc_wave: VocWave, vc_freq: f32, vc_bands: i32,
    tr_wave: TremWave, tr_rate: f32, tr_depth: f32,
    mp_tech: PitchTech, mp_intervals: [bool; 9],
    mf_type: MoreFx, mf_delay: f32, mf_fb: f32, mf_drive: f32,
    sf_type: StudioFx, sf_rate: f32, sf_depth: f32, sf_decay: f32, sf_mix: f32, sf_fc: f32, sf_gain: f32, sf_in: f32, sf_out: f32,
    processing: bool, progress: f32, done: bool, status: String,
    /// Async Audio FX loading with cancel/pause.
    fx_loading: bool,
    fx_paused: bool,
    fx_cancel_requested: bool,
    fx_loading_status: String,
    fx_rx: Option<std::sync::mpsc::Receiver<Result<AudioFxLoad, String>>>,
    /// Separate Audio FX popup window.
    audio_fx_popup_open: bool,
    /// Locked window sizes for the floating Audio FX rack and popup. egui
    /// cannot auto-grow them to content; only the in-window grip resizes them.
    audio_fx_rack_size: egui::Vec2,
    audio_fx_popup_size: egui::Vec2,
}

/// Vegas-style New Project properties.
#[derive(Clone)]
struct NewProjectDraft {
    name: String,
    width: u32,
    height: u32,
    fps: f32,
    sample_rate: u32,
    save_path: String,
}

impl Default for NewProjectDraft {
    fn default() -> Self {
        Self { name: "Untitled Project".into(), width: 1920, height: 1080, fps: 30.0, sample_rate: 48_000, save_path: String::new() }
    }
}

/// Reversible snapshot of editable project + timeline state. Runtime caches
/// (textures, ffmpeg streams, audio samples, async channels) are NOT snapshotted.
#[derive(Clone, Default)]
struct UndoSnapshot {
    seq: Vec<VideoClip>,
    extra_tracks: Vec<Vec<VideoClip>>,
    extra_track_mute: Vec<bool>,
    extra_track_solo: Vec<bool>,
    track_visible: Vec<bool>,
    extra_audio_mute: Vec<bool>,
    extra_audio_solo: Vec<bool>,
    markers: Vec<Marker>,
    sel: Vec<usize>,
    extra_sel: Option<u64>,
    // Full timeline interaction state (was missing: undo could not restore
    // locks, selection, snap, tool or zoom).
    timeline_locked: Vec<bool>,
    timeline_visible: Vec<bool>,
    timeline_target: Vec<bool>,
    timeline_selection: Vec<u64>,
    timeline_tool: TimelineTool,
    timeline_snap: bool,
    timeline_zoom: f32,
    track_mute: Vec<bool>,
    track_solo: Vec<bool>,
    track_gain: Vec<f32>,
    cmp_n: u32,
    duration: f32,
    trim_start: f32,
    trim_end: f32,
    speed: f32,
    overlays: Vec<OverlayClip>,
    music: Vec<MusicClip>,
    texts: Vec<TextOverlay>,
    keyframes: Vec<Keyframe>,
    ofx_active: Option<OfxFx>,
    generator_kind: bananav_suite::GeneratorKind,
    generator_params: bananav_suite::GeneratorParams,
    property_keyframes: PropertyKeyframes,
    project_name: String,
    source_w: u32,
    source_h: u32,
    fps: f32,
    sample_rate: u32,
}

impl UndoSnapshot {
    fn capture(app: &GrainApp) -> Self {
        let v = &app.video;
        UndoSnapshot {
            seq: v.seq.clone(),
            extra_tracks: v.extra_tracks.clone(),
            extra_track_mute: v.extra_track_mute.clone(),
            extra_track_solo: v.extra_track_solo.clone(),
            track_visible: v.track_visible.clone(),
            extra_audio_mute: v.extra_audio_mute.clone(),
            extra_audio_solo: v.extra_audio_solo.clone(),
            markers: v.markers.clone(),
            sel: v.sel.clone(),
            extra_sel: v.extra_sel,
            timeline_locked: app.timeline_ui.locked.clone(),
            timeline_visible: app.timeline_ui.visible.clone(),
            timeline_target: app.timeline_ui.target.clone(),
            timeline_selection: app.timeline_ui.selection.clone(),
            timeline_tool: app.timeline_ui.tool,
            timeline_snap: app.timeline_ui.snap,
            timeline_zoom: app.timeline_ui.zoom,
            track_mute: v.track_mute.to_vec(),
            track_solo: v.track_solo.to_vec(),
            track_gain: v.track_gain.clone(),
            cmp_n: v.cmp_n,
            duration: v.duration,
            trim_start: v.trim_start,
            trim_end: v.trim_end,
            speed: v.speed,
            overlays: v.overlays.clone(),
            music: v.music.clone(),
            texts: v.texts.clone(),
            keyframes: v.keyframes.clone(),
            ofx_active: v.ofx_active.clone(),
            generator_kind: v.generator_kind,
            generator_params: v.generator_params.clone(),
            property_keyframes: v.property_keyframes.clone(),
            project_name: app.project_name.clone(),
            source_w: v.source_w,
            source_h: v.source_h,
            fps: v.fps,
            sample_rate: app.audio.sample_rate,
        }
    }

    fn restore(self, app: &mut GrainApp) {
        let v = &mut app.video;
        v.seq = self.seq;
        v.extra_tracks = self.extra_tracks;
        v.extra_track_mute = self.extra_track_mute;
        v.extra_track_solo = self.extra_track_solo;
        v.track_visible = self.track_visible;
        v.extra_audio_mute = self.extra_audio_mute;
        v.extra_audio_solo = self.extra_audio_solo;
        v.markers = self.markers;
        v.sel = self.sel;
        v.extra_sel = self.extra_sel;
        for (i, &m) in self.track_mute.iter().enumerate().take(v.track_mute.len()) { v.track_mute[i] = m; }
        for (i, &s) in self.track_solo.iter().enumerate().take(v.track_solo.len()) { v.track_solo[i] = s; }
        for (i, &g) in self.track_gain.iter().enumerate().take(v.track_gain.len()) { v.track_gain[i] = g; }
        v.cmp_n = self.cmp_n;
        v.duration = self.duration;
        v.trim_start = self.trim_start;
        v.trim_end = self.trim_end;
        v.speed = self.speed;
        app.timeline_ui.locked = self.timeline_locked;
        app.timeline_ui.visible = self.timeline_visible;
        app.timeline_ui.target = self.timeline_target;
        app.timeline_ui.selection = self.timeline_selection;
        app.timeline_ui.tool = self.timeline_tool;
        app.timeline_ui.snap = self.timeline_snap;
        app.timeline_ui.zoom = self.timeline_zoom.max(timeline::MIN_ZOOM);
        let lane_count = 5 + v.extra_tracks.len() + v.extra_audio_mute.len();
        app.timeline_ui.shrink_tracks(lane_count);
        app.timeline_ui.ensure_tracks(lane_count);
        v.overlays = self.overlays;
        v.music = self.music;
        v.texts = self.texts;
        v.keyframes = self.keyframes;
        v.ofx_active = self.ofx_active;
        v.generator_kind = self.generator_kind;
        v.generator_params = self.generator_params;
        v.property_keyframes = self.property_keyframes;
        app.project_name = self.project_name;
        v.source_w = self.source_w;
        v.source_h = self.source_h;
        v.fps = self.fps;
        app.audio.sample_rate = self.sample_rate;
        app.plugins.set_sample_rate(self.sample_rate);
        v.video_stream = None;
        v.overlay_stream = None;
        v.last_frame_key.clear();
        v.dirty = true;
        app.project_dirty = true;
        app.reload_playback_buffer();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ExportPhase { Rendering, Audio, Encoding, Done, Error, Cancelled }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ExportFormat { VideoMp4, VideoMov, AnimatedGif, AnimatedWebp, PngSequence }

struct ExportJob {
    out_path: std::path::PathBuf,
    tmp_dir: std::path::PathBuf,
    format: ExportFormat,
    fps: f32,
    duration: f32,
    frame_count: usize,
    current_frame: usize,
    phase: ExportPhase,
    paused: bool,
    cancel_requested: bool,
    status: String,
    audio_wav: std::path::PathBuf,
    audio_out: bool,
    audio_notes: Vec<String>,
    even_w: u32,
    even_h: u32,
    orig_fw: usize,
    orig_fh: usize,
    old_playhead: f32,
    old_dirty: bool,
    old_kf: [f32; 20],
    orig_audio_samples: Vec<f32>,
    orig_audio_channels: u32,
    orig_audio_sample_rate: u32,
    orig_audio_duration: f32,
    orig_audio_playhead: f32,
    orig_mix_key: String,
    ffmpeg_rx: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
}

/// Vegas-style project properties for the *current* project (not New Project).
#[derive(Clone, Default)]
struct ProjectPropsDraft {
    name: String,
    width: u32,
    height: u32,
    fps: f32,
    sample_rate: u32,
}

/// Full `.grain` project saved/loaded with serde. Non-destructive timeline.
#[derive(serde::Serialize, serde::Deserialize)]
struct ProjectFile {
    version: u32,
    project_name: String,
    source_w: u32,
    source_h: u32,
    fps: f32,
    sample_rate: u32,
    seq: Vec<VideoClip>,
    extra_tracks: Vec<Vec<VideoClip>>,
    extra_track_mute: Vec<bool>,
    extra_track_solo: Vec<bool>,
    track_visible: Vec<bool>,
    extra_audio_mute: Vec<bool>,
    extra_audio_solo: Vec<bool>,
    markers: Vec<Marker>,
    // Timeline interaction + source settings required for a true roundtrip.
    timeline_locked: Vec<bool>,
    timeline_visible: Vec<bool>,
    timeline_target: Vec<bool>,
    timeline_selection: Vec<u64>,
    timeline_tool: TimelineTool,
    timeline_snap: bool,
    timeline_zoom: f32,
    track_mute: Vec<bool>,
    track_solo: Vec<bool>,
    #[serde(default)]
    track_gain: Vec<f32>,
    sel: Vec<usize>,
    extra_sel: Option<u64>,
    cmp_n: u32,
    duration: f32,
    trim_start: f32,
    trim_end: f32,
    speed: f32,
    playhead: f32,
    overlays: Vec<OverlayClip>,
    music: Vec<MusicClip>,
    texts: Vec<TextOverlay>,
    keyframes: Vec<Keyframe>,
    ofx_active: Option<OfxFx>,
    #[serde(default)]
    generator_kind: bananav_suite::GeneratorKind,
    #[serde(default)]
    generator_params: bananav_suite::GeneratorParams,
    #[serde(default)]
    property_keyframes: PropertyKeyframes,
    // Audio source
    audio_filename: String,
    audio_sample_rate: u32,
    audio_channels: u32,
    audio_duration: f32,
    audio_samples: Vec<f32>,
    audio_is_demo: bool,
    media_path: Option<std::path::PathBuf>,
    #[serde(default)]
    keymap: Keymap,
    /// UI DPI scale (0 = follow system pixels-per-point).
    #[serde(default)]
    ui_scale: f32,
    /// Project-bin folders: media path -> folder name.
    #[serde(default)]
    bin_folders: HashMap<std::path::PathBuf, String>,
}

struct GrainApp {
    phase: AppPhase,
    phase_t: f32,
    logo_tex: Option<TextureHandle>,
    /// Color icons rasterized from NotoColorEmoji-SVG.otf SVG glyph tables.
    icon_textures: HashMap<String, TextureHandle>,
    splash_bg_tex: Option<TextureHandle>,
    /// `edit.jpg` reference screenshot (DaVinci-mixed UI). Not claimed visually inspected.
    edit_tex: Option<TextureHandle>,
    edit_reference_open: bool,
    marlett_loaded: bool,
    /// True when a real Noto/Emoji OTF was registered as the NotoEmoji family.
    emoji_otf_loaded: bool,
    dock: DockTab,
    /// Vegas/BananaV-style full NLE UI (menu bar, FX browser, monitor, master
    /// track, transport). Toggle back to the compact Kdenlike workspace if
    /// preferred. Real controls only — no static screenshot mock.
    /// Selected category in the full-UI plug-in browser.
    fx_browser_cat: usize,
    fx_browser_sel: Option<String>,
    fx_preset_idx: usize,
    audio: AudioState,
    video: VideoState,
    /// Real-time CPAL playback engine (silent clock stub when CPAL is disabled).
    audio_engine: realtime_av::RealtimeAudioEngine,
    /// Decoded A2 music clips, keyed by source path (avoids repeat ffmpeg work).
    audio_clip_cache: HashMap<std::path::PathBuf, std::sync::Arc<(Vec<f32>, Vec<f32>, u32)>>,
    /// Signature of the A2 mix; rebuilding only when it changes keeps playback stable.
    last_audio_mix_key: String,
    preview_drop_rect: Option<Rect>,
    preview_fullscreen: bool,
    ofx_plugins: Vec<ofx_host::OfxPluginInfo>,
    ofx_sel: Option<usize>,
    ofx_scanned: bool,
    /// OpenFX scan loading progress (0.0..=1.0 while a scan is running).
    ofx_scan_pct: f32,
    import_path: String,
    drag_drop_enabled: bool,
    append_timeline_mode: bool,
    media_bin: Vec<(String, std::path::PathBuf, f32)>,
    /// Project-bin folders (Kdenlive parity): path -> folder name. Items
    /// without an assigned folder fall into extension categories.
    bin_folders: HashMap<std::path::PathBuf, String>,
    bin_folder_filter: String,
    bin_sel: Option<usize>,
    dragging_bin_idx: Option<usize>,
    dragging_fx_label: Option<String>,
    /// Unified VST2 / VST3 / AudioUnit plugin host and mix chain.
    plugins: PluginChain,
    plugin_filter: String,
    plugin_slot_sel: usize,
    window_maximized: bool,
    window_dragging: bool,
    window_drag_start: egui::Pos2,
    window_drag_delta: egui::Pos2,
    fps_smoothed: f32,
    last_ui_ms: f32,
    /// Editing workspaces: named panel arrangements recallable from the top bar.
    layouts: Vec<WorkspaceLayout>,
    active_layout: usize,
    layout_window_open: bool,
    /// Live panel sizes from the last rendered frame. Panels are user-resizable;
    /// these are only committed to a WorkspaceLayout on explicit "Save Layout".
    panel_left_width: f32,
    panel_right_width: f32,
    panel_timeline_height: f32,
    panel_transport_height: f32,
    panel_menu_height: f32,
    /// Width of the FX list inside the left dock; presets take the rest.
    fx_list_width: f32,
    panel_sizes_initialized: bool,
    /// Generator-clip insertion settings for the Media Generator dock tab.
    gen_clip_dur: f32,
    gen_clip_track: usize,
    /// Vegas/BananaV "Quantize to Frames": when on, user-driven time changes
    /// (playhead seeks / moves) snap to the project frame grid.
    quantize_to_frames: bool,
    /// Premiere/Filmora-style timeline interaction state (tools, snap, drag).
    timeline_ui: TimelineUi,
    /// Last hovered drop lane/time for media-bin drops onto the timeline.
    tl_drop_target: Option<(usize, f32)>,
    /// Selected effect shown in a modal popup.
    selected_fx: Option<String>,
    /// ffprobe media-info cache (probed once per path; failures cached too
    /// so an open popup never respawns ffprobe every frame).
    media_info_cache: std::collections::HashMap<std::path::PathBuf, Option<media_engine::MediaInfo>>,
    /// Floating effect control popup (Vegas-style). (label, optional target clip)
    effect_popup: Option<(String, Option<ItemRef>)>,
    /// Right-click clip properties popup.
    clip_props_popup: Option<ItemRef>,
    /// Before/after split preview toggle (realtime compare).
    preview_before_after: bool,
    adjust_preset_tex: Option<TextureHandle>,
    /// Downscaled `adjustPreset.webp` RGBA used for cheap, cached FX thumbnails.
    adjust_preset_thumb: Option<(u32, u32, Vec<u8>)>,
    /// Calibration card (tools/calibration_card.py) as alternate preview source.
    calibration_tex: Option<TextureHandle>,
    calibration_thumb: Option<(u32, u32, Vec<u8>)>,
    fx_preview_card: bool,
    /// UI DPI scale: 0 = follow system, else pixels-per-point multiplier.
    ui_scale: f32,
    /// System pixels-per-point captured on the first frame (before any
    /// override), so video-size scaling never compounds on itself.
    system_ppp: f32,
    /// Fonts/textures load once; without this, a missing optional asset
    /// (e.g. edit.jpg) made ensure_assets rebuild all fonts every frame.
    assets_ready: bool,
    /// Last graded FX thumbnail texture + its cache key (`name|preset`).
    fx_preview_tex: Option<TextureHandle>,
    fx_preview_key: String,
    /// BananaV-style before/after divider: `None` = animated sweep, `Some` = dragged position.
    fx_preview_split: Option<f32>,
    fx_preview_name: String,
    loading_spinner_t: f32,
    project_name: String,
    project_path: Option<std::path::PathBuf>,
    project_dirty: bool,
    close_project_open: bool,
    new_project_open: bool,
    new_project_draft: NewProjectDraft,
    pending_close_window: bool,
    /// Vegas-style Ctrl+G "Go to time" popup.
    go_to_time_open: bool,
    go_to_time_input: String,
    /// Async Video FX scan with cancel/pause.
    video_fx_loading: bool,
    video_fx_paused: bool,
    video_fx_cancel_requested: bool,
    video_fx_status: String,
    video_fx_rx: Option<std::sync::mpsc::Receiver<ofx_host::OfxScanUpdate>>,
    /// Undo/redo history of editable project + timeline state.
    keymap: Keymap,
    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
    undo_in_progress: bool,
    /// Current-project properties popup.
    project_properties_open: bool,
    project_props_draft: ProjectPropsDraft,
    export_job: Option<ExportJob>,
    proxy_rx: Option<std::sync::mpsc::Receiver<(std::path::PathBuf, std::path::PathBuf)>>,
    /// In-flight HTTPS import (curl/wget on a thread; polled in update).
    url_fetch_rx: Option<std::sync::mpsc::Receiver<Result<std::path::PathBuf, String>>>,
    proxy_status: String,
    proxy_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    proxy_total: usize,
    proxy_done: usize,
}

impl Default for VideoState {
    fn default() -> Self {
        VideoState {
            loaded: false,
            filename: String::new(),
            duration: 1.0,
            trim_start: 0.0, trim_end: 1.0,
            playhead: 0.0, is_playing: false, loop_playback: false,
            source_w: 1920, source_h: 1080, fps: 30.0,
            fw: 960, fh: 540,
            src_pix: Vec::new(), out_tex: None, overlay_tex: HashMap::new(), overlay_frame_key: HashMap::new(), overlay_stream: None,
            dirty: true, last_frame_key: String::new(),
            vb: 100.0, vc: 100.0, vs: 100.0, vh: 0.0, vbl: 0.0, vv: 0.0,
            look: LookType::None, speed: 1.0,
            vwh: 0.0, vwv: 0.0, vtilt: 0.0, vyaw: 0.0, vcube: 0.0, vrgb: 0.0,
            mirror: MirrorType::None,
            vpx: 0.0, vgr: 0.0, vsc: 0.0, vgl: 0.0, vpo: 0.0,
            vkl: 0.0, vsk: 0.0, vtl: 0.0,
            vtr_type: TransType::None, vtr_banana: None, vtr_dur: 0.8,
            vcv_ch: CurveCh::Rgb, curves: [CurvePts::default(); 4],
            vtx_text: String::new(), vtx_size: 8.0, vtx_x: 50.0, vtx_y: 85.0, vtx_a: 0.0, vtx_b: 0.0,
            vtx_col: Color32::WHITE,
            texts: Vec::new(),
            venc_codec: CodecType::H264, venc_br: 8.0,
            export_pcm_audio: false,
            wheel_sh: [0.0, 0.0], wheel_mid: [0.0, 0.0], wheel_hi: [0.0, 0.0],
            vhsl_b: 0, vhsl_h: 0.0, vhsl_s: 0.0, vhsl_l: 0.0,
            vmk_type: MaskType::None, vmk_x: 50.0, vmk_y: 50.0, vmk_s: 60.0, vmk_f: 20.0, vmk_i: false,
            keyframes: Vec::new(),
            seq: Vec::new(), extra_tracks: vec![Vec::new()], extra_track_mute: vec![false],
            extra_track_solo: vec![false], track_visible: vec![true; 6],
            extra_audio_mute: Vec::new(), extra_audio_solo: Vec::new(),
            markers: Vec::new(), sel: Vec::new(), extra_sel: None, cmp_n: 0,
            overlays: Vec::new(),
            music: Vec::new(),
            vov_t: 2.0, vov_x: 75.0, vov_y: 75.0, vov_s: 30.0, vov_o: 100.0,
            vmu_t: 0.0, vmu_v: 60.0,
            tl_zoom: 60.0,
            grp_open: [true, true, false, false, false, false],
            track_mute: [false; 5],
            track_solo: [false; 5],
            track_gain: vec![1.0; 5],
            processing: false, progress: 0.0, done: false, status: String::new(),
            media_path: None, video_stream: None, ofx_active: None, last_source_ofx: None, last_source_ofx_chain: Vec::new(), ofx_workers: HashMap::new(), ofx_worker_failed: HashMap::new(), last_source_uid: None, last_rgba: Vec::new(), last_render_instant: None, last_render_ms: 0.0,
            generator_cache: HashMap::new(), glsl_cache: HashMap::new(), last_static_frame_key: String::new(),
            is_demo: false, seek_request: None, timeline_drop_rect: None,
            drag_marker: None,
            aces_enabled: false,
            aces_view: bananav_suite::AcesViewTransform::SrgbRec709,
            lgg_lift: [0.0, 0.0, 0.0],
            lgg_gamma: [1.0, 1.0, 1.0],
            lgg_gain: [1.0, 1.0, 1.0],
            lgg_offset: [0.0, 0.0, 0.0],
            generator_kind: bananav_suite::GeneratorKind::None,
            generator_params: bananav_suite::GeneratorParams::default(),
            property_keyframes: PropertyKeyframes::default(),
            fx_chain_level: bananav_suite::FxChainLevel::Event,
            scope_kind: bananav_suite::VideoScopeKind::Histogram,
            show_scopes: true,
            preview_transform_mode: false,
            fx_search: String::new(),
            fx_cat_filter: "All".into(),
            preview_quality: PreviewQuality::Low,
            preview_fps: PreviewFps::Low,
            use_proxies: false,
            proxy_paths: HashMap::new(),
            proxy_generate_requested: false,
            proxy_cancel_requested: false,
            proxy_running: false,
            proxy_status_msg: String::new(),
            proxy_done: 0,
            proxy_total: 0,
            lua_script: "return 1 + 1".into(),
            preview_zoom: 1.0,
            preview_before_after: false,
            preview_ba_split: 0.5,
            monitor_clip: false,
            monitor_clip_uid: None,
            monitor_src_t: 0.0,
            monitor_last_tl_t: -1.0,
            render_for_file: false,
            fx_hover_bypass: false,
            before_tex: None,
        }
    }
}

impl Default for AudioState {
    fn default() -> Self {
        let duration = 12.0_f32;
        let samples = make_demo_stereo_samples(duration, 44_100);
        AudioState {
            loaded: true, is_demo: true, filename: "demo_clip.wav".into(), duration, sample_rate: 44_100, channels: 2,
            samples, playhead: 0.0, is_playing: false,
            mute: false, solo: false, track_gain_db: 0.0, track_pan: 0.0,
            sel_start: 0.0, sel_end: duration,
            tempo_bpm: 128, time_sig_num: 4, time_sig_den: 4,
            snap_enabled: false, active_tool: 0,
            fx_tab: FxTab::Pitch,
            p_tech: PitchTech::Fft, p_amt: 0.0, fft_size: 2048, fm_amt: 0.0, fm_keep: false,
            t_tech: PitchTech::Fft, t_amt: 1.0,
            v_mode: VibMode::A, v_tech: PitchTech::Fft, v_rate: 5.0, v_depth: 0.5,
            s_amt: 1.0, s_start: 1.0, s_end: 1.0, s_sliding: false, b_bits: 8, b_sr: 4,
            vc_wave: VocWave::Saw, vc_freq: 110.0, vc_bands: 16,
            tr_wave: TremWave::Sine, tr_rate: 5.0, tr_depth: 0.8,
            mp_tech: PitchTech::Fft, mp_intervals: [false, false, false, false, true, false, false, true, false],
            mf_type: MoreFx::Echo, mf_delay: 250.0, mf_fb: 0.4, mf_drive: 4.0,
            sf_type: StudioFx::Wah, sf_rate: 1.0, sf_depth: 0.7, sf_decay: 2.0, sf_mix: 0.6, sf_fc: 1000.0, sf_gain: 0.0, sf_in: 1.0, sf_out: 1.0,
            processing: false, progress: 0.0, done: false, status: String::new(),
            fx_loading: false, fx_paused: false, fx_cancel_requested: false,
            fx_loading_status: String::new(), fx_rx: None, audio_fx_popup_open: false,
            audio_fx_rack_size: vec2(460.0, 560.0), audio_fx_popup_size: vec2(360.0, 420.0),
        }
    }
}

impl Default for GrainApp {
    fn default() -> Self {
        let mut app = GrainApp {
            phase: AppPhase::Splash, phase_t: 0.0, logo_tex: None,
            icon_textures: HashMap::new(), splash_bg_tex: None, edit_tex: None, edit_reference_open: false, marlett_loaded: false, emoji_otf_loaded: false,
            dock: DockTab::ProjectMedia,
            fx_browser_cat: 0, fx_browser_sel: None, fx_preset_idx: 0,
            audio: AudioState::default(), video: VideoState::default(),
            audio_engine: realtime_av::RealtimeAudioEngine::new(),
            audio_clip_cache: HashMap::new(), last_audio_mix_key: String::new(),
            preview_drop_rect: None,
            preview_fullscreen: false,
            ofx_plugins: Vec::new(), ofx_sel: None, ofx_scanned: false, ofx_scan_pct: 0.0,
            import_path: String::new(),
            drag_drop_enabled: true,
            append_timeline_mode: true,
            media_bin: Vec::new(),
            bin_folders: HashMap::new(),
            bin_folder_filter: "All".into(),
            bin_sel: None,
            dragging_bin_idx: None,
            dragging_fx_label: None,
            plugins: PluginChain::new(44_100),
            plugin_filter: String::new(),
            plugin_slot_sel: 0,
            window_maximized: false, window_dragging: false, window_drag_start: pos2(0.0, 0.0), window_drag_delta: pos2(0.0, 0.0), fps_smoothed: 0.0, last_ui_ms: 0.0,
            layouts: WorkspaceLayout::defaults(),
            active_layout: 7,
            layout_window_open: false,
            panel_left_width: 330.0, panel_right_width: 300.0, panel_timeline_height: 300.0,
            panel_transport_height: 40.0, panel_menu_height: 40.0,
            fx_list_width: 0.0,
            panel_sizes_initialized: false,
            gen_clip_dur: 4.0,
            gen_clip_track: 0,
            timeline_ui: TimelineUi::default(),
            quantize_to_frames: true,
            tl_drop_target: None,
            selected_fx: None,
            media_info_cache: std::collections::HashMap::new(),
            effect_popup: None,
            clip_props_popup: None,
            preview_before_after: false,
            adjust_preset_tex: None,
            adjust_preset_thumb: None,
            calibration_tex: None,
            calibration_thumb: None,
            fx_preview_card: false,
            ui_scale: 0.0,
            system_ppp: 0.0,
            assets_ready: false,
            fx_preview_tex: None,
            fx_preview_key: String::new(),
            fx_preview_split: None,
            fx_preview_name: String::new(),
            loading_spinner_t: 0.0,
            project_name: "Grain Demo Project".into(), project_path: None, project_dirty: false,
            close_project_open: false, new_project_open: false, new_project_draft: NewProjectDraft::default(),
            pending_close_window: false, go_to_time_open: false, go_to_time_input: String::new(),
            video_fx_loading: false, video_fx_paused: false, video_fx_cancel_requested: false,
            video_fx_status: String::new(), video_fx_rx: None,
            keymap: Keymap::default(),
            undo_stack: Vec::new(), redo_stack: Vec::new(), undo_in_progress: false,
            project_properties_open: false, project_props_draft: ProjectPropsDraft::default(),
            export_job: None,
            proxy_rx: None,
            url_fetch_rx: None,
            proxy_status: String::new(),
            proxy_cancel: None,
            proxy_total: 0,
            proxy_done: 0,
        };
        app.load_demo_project();
        app
    }
}

// ===========================================================================
// Asset helpers
// ===========================================================================
/// Grade parameters for the FX thumbnail preview on `adjustPreset.webp`.
/// Mirrors `apply_video_fx_preset` + `apply_bv_fx_variant` for the effects
/// that map to a per-pixel grade; other effects return `None`.
struct FxThumbGrade {
    vb: f32,
    vc: f32,
    vs: f32,
    vh: f32,
    look: u8, // 0 none, 1 grayscale, 2 sepia, 3 invert
    blur: bool,
    vignette: f32,
    grain: f32,
    scan: f32,
    pixelate: f32,
    posterize: f32,
    rgb_split: f32,
    mirror_left: bool,
    /// Wave/warp displacement amplitude (thumbnail pixels), animated by time.
    wave: f32,
    /// True when the effect animates (grain, wave, scanlines, glitch flicker).
    animated: bool,
    /// Zebra mode: 0 none, 1 Light Zebra contour bands (Zebrafy), 2 Exposure Zebra stripes.
    zebra: u8,
    /// Zebra stripes count (mode 1) / stripe size (mode 2).
    zebra_count: f32,
    /// Kaleidoscope segment count (0 = off), rotating with time.
    kaleido: f32,
    /// Psyko stripes strength (0..1), animated.
    psyche: f32,
    /// Psyko blobs strength (0..1), animated noise contours.
    blobs: f32,
    /// Lens warp mode: 1 fisheye/barrel, 2 pinch, 3 swirl, 4 magnify.
    warp_mode: u8,
    warp_amt: f32,
    emboss: bool,
    /// Strobe/flicker rate (Hz-ish, 0 = off).
    strobe: f32,
    /// Gradient map: 0 none, 1 duotone, 2 tritone.
    duotone: u8,
    /// Letterbox bar fraction (top+bottom), 0 = off.
    bars: f32,
    /// Generator pattern: 1 checker, 2 color bars, 3 rings, 4 diagonal stripes, 5 grid, 6 four-color, 7 solid matte.
    pattern: u8,
    /// Additive glow strength 0..~1.5 (bright-pass bloom; the frame itself stays sharp).
    glow: f32,
    /// Key mode: 0 none, 1 chroma (green/blue) key, 2 luma key. Keyed pixels go transparent/black.
    key_mode: u8,
    /// Shape mask: 0 none, 1 ellipse mask (outside is cut).
    shape_mask: u8,
    /// Halftone cell size in px (0 = off), per-channel screened dots.
    halftone: f32,
    /// Turbulent displacement amplitude in px (fBm noise flow, 0 = off).
    turbulence: f32,
    /// Lightning/laser bolt strength (0 = off); ~1 jagged bolt, ~0.15 near-straight beam.
    bolt: f32,
}

fn named_fx_grade(name: &str, preset_idx: usize) -> Option<FxThumbGrade> {
    let mut g = FxThumbGrade { vb: 100.0, vc: 100.0, vs: 100.0, vh: 0.0, look: 0, blur: false, vignette: 0.0, grain: 0.0, scan: 0.0, pixelate: 0.0, posterize: 0.0, rgb_split: 0.0, mirror_left: false, wave: 0.0, animated: false, zebra: 0, zebra_count: 6.0, kaleido: 0.0, psyche: 0.0, blobs: 0.0, warp_mode: 0, warp_amt: 0.0, emboss: false, strobe: 0.0, duotone: 0, bars: 0.0, pattern: 0, halftone: 0.0, turbulence: 0.0, bolt: 0.0, glow: 0.0, key_mode: 0, shape_mask: 0 };
    match name {
        "Brightness" => g.vb = 125.0,
        "Contrast" => g.vc = 130.0,
        "Saturation" => g.vs = 145.0,
        "Hue" => g.vh = 45.0,
        "HSL" => g.vs = 135.0,
        "Blur" | "Gaussian Blur" | "Rack Defocus & Bokeh" | "Tilt-Shift Miniature" | "Directional Motion Blur" | "Radial Spin & Zoom Blur" | "Anamorphic Streak Blur" => g.blur = true,
        "Vignette" | "Optical Vignette" => g.vignette = 0.55,
        "Cinema Letterbox (2.39:1)" => g.bars = 0.128,
        "Film grain" => g.grain = 0.35,
        "Add Noise & Film Grain" | "Film Damage & Scratches" => g.grain = 0.45,
        "Scanlines" => g.scan = 0.45,
        "TV Simulator (Trinitron CRT)" | "VHS Tape & Tracking" | "Holomatrix Sci-Fi HUD" => { g.scan = 0.6; g.rgb_split = 5.0; g.grain = 0.25; }
        "Pixelate" => g.pixelate = 10.0,
        "Pixelate & Mosaic" | " Ceramic Tile Mosaic" | "ASCII & Matrix Terminal" => g.pixelate = 12.0,
        "Halftone Print (CMYK)" | "Halftone" => g.halftone = 6.0,
        "Posterize" => g.posterize = 0.45,
        "Posterize & Bit-Depth" | "Threshold (1-Bit B/W)" | "RetroGrade (GameBoy / CGA)" | "Cartoon & Cel Shader" => { g.posterize = 0.65; g.vc = 130.0; }
        "RGB split" => g.rgb_split = 8.0,
        "RGB Split" | "Chromatic Aberration" => g.rgb_split = 10.0,
        "Mirror" => g.mirror_left = true,
        "Glitch" => { g.rgb_split = 6.0; g.grain = 0.25; }
        "Wave" | "Wave Warp (Dual A/B)" | "Ripple & Pond Puddle" | "Heatwave & Mirage" | "Dreamy Ripple Dissolve" => g.wave = 6.0,
        // Zebrafy = BananaV Light Zebra: luminance-contour bands (dark navy ↔ warm yellow).
        "Zebrafy" | "Light Zebra" | "LightZebra" => { g.zebra = 1; g.zebra_count = 6.0; }
        // Exposure Zebra: moving diagonal stripes over too-bright/dark/colorful areas.
        "Exposure Zebra" | "ExposureZebra" => { g.zebra = 2; g.zebra_count = 2.0; }
        "3D Cube & Page Turn" | "3D Cube Spin Transition" | "Cube Turn" | "Card Flip" | "CardFlip" | "CubeTurn" => g.warp_mode = 5,
        "S_WarpPerspective" | "Warp Perspective" | "Perspective Warp" => { g.warp_mode = 7; g.warp_amt = 0.6; }
        "3D Page Peel" => g.warp_mode = 6,
        // All spellings of the BananaV `Psychedelic` family variants — spaced
        // ("Psyko Stripes"), typo'd ("Psykedelic Stripes") and the compact
        // catalog alias ("PsykoStripes") — must land on the same real effect
        // arm so the user never gets a different/wrong look.
        "Psychedelic Stripes" | "Psyko Stripes" | "Psykedelic Stripes" | "PsykoStripes" | "PsychedelicStripes" => g.psyche = 1.0,
        "Psychedelic Blobs" | "Psyko Blobs" | "Psykedelic Blobs" | "PsykoBlobs" | "PsychedelicBlobs" => g.blobs = 1.0,
        "Kaleidoscope" => g.kaleido = 6.0,
        "Mirror & Symmetry" => g.mirror_left = true,
        "Fisheye & Barrel Lens" => { g.warp_mode = 1; g.warp_amt = 0.6; }
        "Pinch & Bulge" => { g.warp_mode = 2; g.warp_amt = 0.6; }
        "Swirl & Vortex" => { g.warp_mode = 3; g.warp_amt = 0.8; }
        "Polar Coordinates" => { g.warp_mode = 3; g.warp_amt = 0.5; }
        "Magnify & Loupe" => { g.warp_mode = 4; g.warp_amt = 0.6; }
        "Camera Shake (Handheld)" => g.wave = 3.0,
        "Emboss & Bas-Relief" => g.emboss = true,
        "Pencil Sketch & Charcoal" => { g.look = 1; g.posterize = 0.7; g.grain = 0.3; }
        "Strobe & Flash" => g.strobe = 6.0,
        "Flicker Control" => g.strobe = 2.0,
        "Duotone & Tritone" | "QuadTone Gradient Map" => g.duotone = 2,
        "Infrared False Color" => { g.vh = 140.0; g.vs = 160.0; }
        "Black Matte" => { g.vb = 0.0; g.vc = 200.0; }
        "White Matte" => { g.vb = 200.0; g.vc = 200.0; }
        "Solid Color Matte" => g.pattern = 7,
        "Checkerboard Generator" => g.pattern = 1,
        "SMPTE HD Color Bars" => g.pattern = 2,
        "Concentric Ring Target" => g.pattern = 3,
        "Animated Stripe Pattern" => g.pattern = 4,
        "Calibration Geometry Grid" => g.pattern = 5,
        "Four Color Gradient Generator" | "Color Gradient Generator" => g.pattern = 6,
        "Radial Gradient" => g.pattern = 3,
        "Animated Plasma" | "Perlin Noise Texture" => g.blobs = 0.8,
        "Film Halation" => g.glow = 0.7,
        "Optical Glow" => g.glow = 0.85,
        "Chromatic Glow" => { g.glow = 0.7; g.rgb_split = 2.0; }
        "Neon Edge Glow" => g.glow = 1.0,
        "Volumetric God Rays" => g.glow = 0.9,
        "Anamorphic Lens Flare" => g.glow = 1.0,
        "Starglow (4/6/8-Point)" => g.glow = 1.0,
        "Lens Flare" => g.glow = 0.9,
        "Glint & Sparkle" => g.glow = 0.8,
        "Light Leak & Film Burn" => { g.glow = 0.6; g.vh = 15.0; }
        "Spotlight & Barn Doors" => { g.vignette = 0.7; g.vb = 115.0; }
        "Rim Light" => { g.vb = 118.0; g.vc = 120.0; }
        "3D Track Motion / Perspective" => { g.warp_mode = 1; g.warp_amt = 0.3; }
        // Transitions: single-frame grade approximations only — the real
        // two-picture kernels (banana pack) render these on clips/transitions.
        "Cross Dissolve" => {}
        "Dissolve Glow / Flash" => g.glow = 0.9,
        "Push & Slide" => g.wave = 1.5,
        "Whip / Swish Pan" => { g.rgb_split = 7.0; g.wave = 3.0; g.blur = true; }
        "HyperPull / Cross Zoom" => { g.warp_mode = 4; g.warp_amt = 0.7; }
        "Linear & Clock Wipe" => { g.vc = 104.0; }
        "Burn & Luma Gradient Wipe" => { g.vb = 112.0; g.vh = 18.0; g.grain = 0.25; }
        "Film Roll & Shutter" => { g.wave = 5.0; g.grain = 0.2; }
        "Iris Diamond / Circle" => g.vignette = 0.85,
        "Dip to Black / White" => { g.vb = 60.0; g.vc = 80.0; }
        "CRT Scanlines" => { g.scan = 0.55; g.rgb_split = 4.0; g.grain = 0.15; }
        "Oil Paint & Kuwahara" => { g.pixelate = 6.0; g.blur = true; g.vs = 130.0; }
        "Pixel Sort" => { g.rgb_split = 6.0; g.wave = 2.0; }
        "Tile & Offset Wrap" => g.mirror_left = true,
        "Turbulent Displace" | "Bubble & Liquid Noise" => g.turbulence = 8.0,
        "Unsharp Mask" | "AI Micro-Contrast Sharpen" => g.vc = 135.0,
        "Smart Bilateral Denoise" | "Median Noise Filter" | "Chroma Blur" | "Compound Defocus" => g.blur = true,
        "Motion Trail / Echo" => { g.grain = 0.1; g.wave = 2.0; }
        "AI Atmospheric Dehaze" => { g.vc = 120.0; g.vs = 85.0; g.vb = 112.0; }
        "Shadow / Highlight Recovery" => { g.vb = 112.0; g.vc = 92.0; }
        "White Balance & Tint" => { g.vh = 15.0; g.vs = 115.0; }
        "Broadcast Colors (Legalizer)" => { g.posterize = 0.3; g.vs = 85.0; }
        "Vibrance & Skin Tone Protect" => g.vs = 125.0,
        "Channel Mixer & Swap" => { g.vh = 90.0; g.rgb_split = 5.0; }
        "Lab Color Adjust" => { g.vs = 120.0; g.vc = 110.0; }
        "Hue Cycle & Rainbow" => { g.psyche = 0.5; g.vs = 150.0; }
        "Color Match" => { g.vs = 120.0; g.vc = 115.0; }
        "ACES 1.3 Transform" => { g.vc = 105.0; g.vs = 110.0; }
        "Lift Gamma Gain Offset" => { g.vb = 108.0; g.vc = 106.0; g.vs = 104.0; }
        "3D LUT (.cube) Loader" => { g.vs = 120.0; g.vc = 112.0; }
        "Color Curves (Bezier)" => { g.vc = 118.0; g.vs = 110.0; }
        "Color Corrector (Secondary)" => { g.vh = 20.0; g.vs = 120.0; }
        "LUT Teal & Orange Blockbuster" => { g.vc = 118.0; }
        "Lightning & Plasma Bolt" | "Lightning" | "Lightning Storm" => g.bolt = 1.0,
        "Laser Beam" => g.bolt = 0.15,
        "Mask" | "Bezier / Shape Mask" | "Cookie Cutter" => g.shape_mask = 1,
        "Chroma Keyer (Green/Blue Screen)" => g.key_mode = 1,
        "Luma Keyer" => g.key_mode = 2,
        "Drop Shadow & Glow Border" => { g.glow = 0.35; g.vignette = 0.3; }
        // Need a matte clip / motion analysis / shader input Grain does not
        // fake here: identity grade (real transform kernel via alias where one exists).
        "Track Matte & Blend Mode" | "Alpha Channel Cleaner" | "Motion Tracker" | "Optical Flow Stabilizer" | "Custom GLSL Shader Transition" => {}
        "Credit Roll Generator" | "SMPTE Timecode Burn-In" | "Text / Title Generator" => {}
        "Grayscale" => g.look = 1,
        "Black and White Noir" => { g.look = 1; g.vc = 135.0; g.vignette = 0.45; }
        "Sepia" => g.look = 2,
        "Sepia & Cyanotype" => g.look = 2,
        "Invert" | "Invert & Solarize" => g.look = 3,
        "Bleach Bypass" => { g.vs = 45.0; g.vc = 145.0; g.grain = 0.22; }
        "Cross Process" => { g.vs = 135.0; g.vc = 130.0; }
        "Digital Glitch & Datamosh" | "Glitch Memories Transition" => { g.rgb_split = 9.0; g.grain = 0.3; }
        _ => return None,
    }
    // Same preset-variant adjustments as `apply_bv_fx_variant`.
    match preset_idx {
        1 => { g.vc = 112.0; g.vs = 112.0; }
        2 => { g.vb = 94.0; g.blur = true; g.vc = 118.0; }
        3 => { g.vb = 128.0; g.vc = 175.0; g.vs = 155.0; g.blur = true; }
        4 => { g.vh = 32.0; g.vs = 140.0; }
        5 => { g.vs = 0.0; g.vc = 116.0; }
        _ => {}
    }
    g.animated = g.grain > 0.0 || g.scan > 0.0 || g.wave > 0.0 || g.zebra > 0 || g.kaleido > 0.0 || g.psyche > 0.0 || g.blobs > 0.0 || g.warp_mode > 0 || g.strobe > 0.0 || g.pattern == 4 || g.glow > 0.0 || g.bolt > 0.0 || g.turbulence > 0.0;
    Some(g)
}

/// Keyword-based animated grade for effects without an explicit mapping
/// (catalog leftovers, generators, third-party OFX identifiers). Deterministic
/// per name so a given effect always previews the same way.
fn fallback_fx_grade(name: &str) -> FxThumbGrade {
    let mut g = FxThumbGrade { vb: 100.0, vc: 100.0, vs: 100.0, vh: 0.0, look: 0, blur: false, vignette: 0.0, grain: 0.0, scan: 0.0, pixelate: 0.0, posterize: 0.0, rgb_split: 0.0, mirror_left: false, wave: 0.0, animated: true, zebra: 0, zebra_count: 6.0, kaleido: 0.0, psyche: 0.0, blobs: 0.0, warp_mode: 0, warp_amt: 0.0, emboss: false, strobe: 0.0, duotone: 0, bars: 0.0, pattern: 0, halftone: 0.0, turbulence: 0.0, bolt: 0.0, glow: 0.0, key_mode: 0, shape_mask: 0 };
    let s = name.to_lowercase();
    let mut hash: u32 = 2166136261;
    for b in s.bytes() { hash ^= b as u32; hash = hash.wrapping_mul(16777619); }
    if s.contains("lightning") || s.contains("plasma bolt") {
        g.bolt = 1.0;
    } else if s.contains("laser") {
        g.bolt = 0.15;
    } else if s.contains("fisheye") || s.contains("barrel") {
        g.warp_mode = 1; g.warp_amt = 0.6;
    } else if s.contains("pinch") || s.contains("bulge") {
        g.warp_mode = 2; g.warp_amt = 0.6;
    } else if s.contains("swirl") || s.contains("vortex") || s.contains("polar") {
        g.warp_mode = 3; g.warp_amt = 0.7;
    } else if s.contains("magnif") || s.contains("loupe") {
        g.warp_mode = 4; g.warp_amt = 0.6;
    } else if (s.contains("psyko") || s.contains("psychedelic")) && s.contains("stripe") {
        g.psyche = 1.0;
    } else if (s.contains("psyko") || s.contains("psychedelic")) && s.contains("blob") {
        g.blobs = 0.9;
    } else if s.contains("stripe") {
        g.psyche = 0.7;
    } else if s.contains("blob") {
        g.blobs = 0.9;
    } else if s.contains("kaleido") {
        g.kaleido = 6.0;
    } else if s.contains("emboss") {
        g.emboss = true;
    } else if s.contains("sketch") || s.contains("charcoal") {
        g.look = 1; g.posterize = 0.7; g.grain = 0.3;
    } else if s.contains("strobe") {
        g.strobe = 6.0;
    } else if s.contains("flicker") {
        g.strobe = 2.0;
    } else if s.contains("duotone") || s.contains("tritone") || s.contains("quadtone") {
        g.duotone = 2;
    } else if s.contains("letterbox") {
        g.bars = 0.12; g.vignette = 0.3;
    } else if s.contains("halation") {
        g.glow = 0.7;
    } else if s.contains("checkerboard") {
        g.pattern = 1;
    } else if s.contains("timecode") {
        g.vb = 110.0; g.vc = 110.0; g.wave = 1.5;
    } else if s.contains("color bars") || s.contains("smpte") {
        g.pattern = 2;
    } else if s.contains("concentric") || s.contains("ring target") {
        g.pattern = 3;
    } else if s.contains("grid") {
        g.pattern = 5;
    } else if s.contains("gradient") {
        g.pattern = 6;
    } else if s.contains("blur") || s.contains("defocus") {
        g.blur = true;
    } else if s.contains("glow") || s.contains("flare") || s.contains("ray") || s.contains("light") {
        g.glow = 0.85;
    } else if s.contains("turbulen") {
        g.turbulence = 8.0;
    } else if s.contains("warp") || s.contains("wave") || s.contains("distort") || s.contains("ripple") || s.contains("shake") {
        g.wave = 5.0;
    } else if s.contains("vignette") {
        g.vignette = 0.5;
    } else if s.contains("sharpen") {
        g.vc = 125.0;
    } else if s.contains("halftone") {
        g.halftone = 6.0;
    } else if s.contains("pixel") || s.contains("mosaic") {
        g.pixelate = 10.0;
    } else if s.contains("threshold") {
        g.look = 1; g.posterize = 0.9;
    } else if s.contains("posterize") {
        g.posterize = 0.6;
    } else if s.contains("invert") || s.contains("solarize") {
        g.look = 3;
    } else if s.contains("sepia") || s.contains("cyanotype") {
        g.look = 2;
    } else if s.contains("grayscale") || s.contains("grey") || s.contains("noir") {
        g.look = 1;
    } else if s.contains("mirror") {
        g.mirror_left = true;
    } else if s.contains("glitch") || s.contains("datamosh") {
        g.rgb_split = 8.0; g.grain = 0.3;
    } else if s.contains("scanline") || s.contains("crt") || s.contains("vhs") {
        g.scan = 0.5; g.rgb_split = 4.0;
    } else if s.contains("zebra") && s.contains("exposure") {
        g.zebra = 2; g.zebra_count = 2.0;
    } else if s.contains("zebra") {
        g.zebra = 1; g.zebra_count = 6.0;
    } else if s.contains("mask") {
        g.shape_mask = 1;
    } else if s.contains("noise") || s.contains("grain") {
        g.grain = 0.4;
    } else if s.contains("color") || s.contains("colour") || s.contains("grade") || s.contains("lut") || s.contains("aces") || s.contains("hue") || s.contains("hsl") {
        g.vh = 20.0 + (hash % 50) as f32; g.vs = 130.0; g.vc = 115.0;
    } else if s.contains("text") || s.contains("title") {
        g.vb = 110.0; g.vc = 110.0;
    } else {
        // Deterministic per-effect variation so every preview animates and differs.
        g.vh = (hash % 60) as f32 - 20.0;
        g.vs = 115.0 + (hash % 35) as f32;
        g.vc = 108.0 + (hash % 22) as f32;
        g.wave = 1.0;
        g.grain = 0.12;
    }
    g
}

/// Total preview grade: explicit built-in mapping when available, otherwise
/// the animated keyword fallback — so **every** effect previews (animated).
fn fx_thumb_grade(name: &str, preset_idx: usize) -> FxThumbGrade {
    let mut g = named_fx_grade(name, preset_idx).unwrap_or_else(|| fallback_fx_grade(name));
    g.animated = true;
    g
}

/// Encode a named grade into OFX-style params stored on the clip effect, so
/// clip rendering applies the *same* effect the preset/preview shows.
fn grade_to_ofx_params(g: &FxThumbGrade) -> Vec<ofx_host::OfxParamProperty> {
    let p = |name: &str, label: &str, value: f32, min: f32, max: f32| ofx_host::OfxParamProperty { name: name.into(), label: label.into(), value, min, max, default_val: value };
    vec![
        p("fx_vb", "Brightness", g.vb, -200.0, 1000.0),
        p("fx_vc", "Contrast", g.vc, -200.0, 1000.0),
        p("fx_vs", "Saturation", g.vs, -200.0, 1000.0),
        p("fx_vh", "Hue", g.vh, -720.0, 720.0),
        p("fx_look", "Look (0 none · 1 gray · 2 sepia · 3 invert)", g.look as f32, 0.0, 3.0),
        p("fx_blur", "Blur", if g.blur { 1.0 } else { 0.0 }, 0.0, 1.0),
        p("fx_vignette", "Vignette", g.vignette, 0.0, 3.0),
        p("fx_grain", "Film grain", g.grain, 0.0, 3.0),
        p("fx_scan", "Scanlines", g.scan, 0.0, 3.0),
        p("fx_pixelate", "Pixelate", g.pixelate, 0.0, 128.0),
        p("fx_posterize", "Posterize", g.posterize, 0.0, 2.0),
        p("fx_rgb_split", "RGB split", g.rgb_split, 0.0, 128.0),
        p("fx_mirror", "Mirror left", if g.mirror_left { 1.0 } else { 0.0 }, 0.0, 1.0),
        p("fx_zebra", "Zebra (0 none · 1 Light Zebra · 2 Exposure)", g.zebra as f32, 0.0, 2.0),
        p("fx_zebra_count", "Zebra stripes/size", g.zebra_count, 0.5, 200.0),
        p("fx_wave", "Wave", g.wave, 0.0, 128.0),
        p("fx_kaleido", "Kaleidoscope segments", g.kaleido, 0.0, 64.0),
        p("fx_psyche", "Psychedelic Stripes", g.psyche, 0.0, 3.0),
        p("fx_blobs", "Psychedelic Blobs", g.blobs, 0.0, 3.0),
        p("fx_warp", "Lens warp (1 fisheye · 2 pinch · 3 swirl · 4 magnify · 5 cube · 6 peel)", g.warp_mode as f32, 0.0, 6.0),
        p("fx_warp_amt", "Lens warp amount", g.warp_amt, 0.0, 4.0),
        p("fx_emboss", "Emboss", if g.emboss { 1.0 } else { 0.0 }, 0.0, 1.0),
        p("fx_strobe", "Strobe rate", g.strobe, 0.0, 120.0),
        p("fx_duotone", "Gradient map (0 none · 1 duotone · 2 tritone)", g.duotone as f32, 0.0, 2.0),
        p("fx_bars", "Letterbox bars", g.bars, 0.0, 0.5),
        p("fx_pattern", "Pattern (1 checker · 2 bars · 3 rings · 4 stripes · 5 grid · 6 four-color · 7 solid matte)", g.pattern as f32, 0.0, 7.0),
        p("fx_halftone", "Halftone cell", g.halftone, 0.0, 128.0),
        p("fx_turbulence", "Turbulent displacement", g.turbulence, 0.0, 256.0),
        p("fx_bolt", "Lightning bolt", g.bolt, 0.0, 4.0),
        p("fx_glow", "Additive glow", g.glow, 0.0, 4.0),
        p("fx_key_mode", "Key (0 none · 1 chroma · 2 luma)", g.key_mode as f32, 0.0, 2.0),
        p("fx_shape_mask", "Shape mask (0 none · 1 ellipse)", g.shape_mask as f32, 0.0, 1.0),
        p("fx_animated", "Animated", if g.animated { 1.0 } else { 0.0 }, 0.0, 1.0),
    ]
}

/// Sliders for a named-grade effect's params. Returns `None` when the effect
/// carries no grade params (plain OFX: callers fall back to Primary/Secondary).
/// Breakable by design: values are NOT clamped to the declared range, and the
/// slider itself accepts typed/dragged values past it (`clamp_to_range(false)`)
/// — the grade render tolerates (and uses) overshoot, final pixels clamp 0..1.
fn ofx_grade_params_ui(ui: &mut Ui, fx: &mut OfxFx) -> Option<bool> {
    if grade_from_ofx_params(fx).is_none() { return None; }
    let mut changed = false;
    for p in fx.params.iter_mut() {
        // egui sliders panic on NaN values / inverted ranges (e.g. from a
        // damaged project file): skip bad params instead of crashing.
        if !p.value.is_finite() || !p.min.is_finite() || !p.max.is_finite() || p.min > p.max {
            continue;
        }
        let label = p.label.clone();
        let range = p.min..=p.max;
        changed |= ui.add(Slider::new(&mut p.value, range).clamp_to_range(false).text(label)).changed();
    }
    Some(changed)
}

/// Parameter sliders for any carried effect: named-grade params when present,
/// otherwise the effect's own stored params (BananaV pack / OFX defaults).
/// Returns `None` only when the effect carries no editable params.
fn ofx_any_params_ui(ui: &mut Ui, fx: &mut OfxFx) -> Option<bool> {
    if grade_from_ofx_params(fx).is_some() {
        return ofx_grade_params_ui(ui, fx);
    }
    if fx.params.is_empty() { return None; }
    let mut changed = false;
    for p in fx.params.iter_mut() {
        if !p.value.is_finite() || !p.min.is_finite() || !p.max.is_finite() || p.min > p.max {
            continue;
        }
        let label = p.label.clone();
        let range = p.min..=p.max;
        // Breakable slider: no clamp to the declared range (typed values and
        // existing overshoot values survive); renderers handle overshoot.
        changed |= ui.add(Slider::new(&mut p.value, range).clamp_to_range(false).text(label)).changed();
    }
    Some(changed)
}

/// Rebuild a named grade from params written by [`grade_to_ofx_params`].
fn grade_from_ofx_params(fx: &OfxFx) -> Option<FxThumbGrade> {
    let get = |k: &str| fx.params.iter().find(|p| p.name == k).map(|p| p.value);
    let vb = get("fx_vb")?;
    let look = get("fx_look").unwrap_or(0.0).round() as u8;
    Some(FxThumbGrade {
        vb,
        vc: get("fx_vc").unwrap_or(100.0),
        vs: get("fx_vs").unwrap_or(100.0),
        vh: get("fx_vh").unwrap_or(0.0),
        look,
        blur: get("fx_blur").unwrap_or(0.0) > 0.5,
        vignette: get("fx_vignette").unwrap_or(0.0),
        grain: get("fx_grain").unwrap_or(0.0),
        scan: get("fx_scan").unwrap_or(0.0),
        pixelate: get("fx_pixelate").unwrap_or(0.0),
        posterize: get("fx_posterize").unwrap_or(0.0),
        rgb_split: get("fx_rgb_split").unwrap_or(0.0),
        mirror_left: get("fx_mirror").unwrap_or(0.0) > 0.5,
        zebra: get("fx_zebra").unwrap_or(0.0).round() as u8,
        zebra_count: get("fx_zebra_count").unwrap_or(6.0),
        kaleido: get("fx_kaleido").unwrap_or(0.0),
        psyche: get("fx_psyche").unwrap_or(0.0),
        blobs: get("fx_blobs").unwrap_or(0.0),
        warp_mode: get("fx_warp").unwrap_or(0.0).round() as u8,
        warp_amt: get("fx_warp_amt").unwrap_or(0.0),
        emboss: get("fx_emboss").unwrap_or(0.0) > 0.5,
        strobe: get("fx_strobe").unwrap_or(0.0),
        duotone: get("fx_duotone").unwrap_or(0.0).round() as u8,
        bars: get("fx_bars").unwrap_or(0.0),
        pattern: get("fx_pattern").unwrap_or(0.0).round() as u8,
        halftone: get("fx_halftone").unwrap_or(0.0),
        turbulence: get("fx_turbulence").unwrap_or(0.0),
        bolt: get("fx_bolt").unwrap_or(0.0),
        wave: get("fx_wave").unwrap_or(0.0),
        glow: get("fx_glow").unwrap_or(0.0),
        key_mode: get("fx_key_mode").unwrap_or(0.0).round() as u8,
        shape_mask: get("fx_shape_mask").unwrap_or(0.0).round() as u8,
        animated: get("fx_animated").unwrap_or(0.0) > 0.5,
    })
}

/// Homography inverse mapping unit-square corners to `dst` quad (pixel coords).
/// Solves H (unit→dst, h33=1) by Gaussian elimination, returns H⁻¹ (row-major).
fn homography_inv_from_unit(dst: [[f32; 2]; 4]) -> Option<[f32; 9]> {
    let src = [[0.0f32, 0.0f32], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mut a = [[0.0f32; 9]; 8];
    for i in 0..4 {
        let (x, y) = (src[i][0], src[i][1]);
        let (x2, y2) = (dst[i][0], dst[i][1]);
        a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -x2 * x, -x2 * y, x2];
        a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -y2 * x, -y2 * y, y2];
    }
    for col in 0..8 {
        let mut piv = col;
        let mut best = a[col][col].abs();
        for r in col + 1..8 {
            if a[r][col].abs() > best { best = a[r][col].abs(); piv = r; }
        }
        if best < 1e-12 { return None; }
        if piv != col { a.swap(col, piv); }
        let d = a[col][col];
        for r in 0..8 {
            if r != col {
                let f = a[r][col] / d;
                if f != 0.0 {
                    for c in col..9 { let v = a[col][c] * f; a[r][c] -= v; }
                }
            }
        }
    }
    let mut h = [0.0f32; 9];
    for i in 0..8 { h[i] = a[i][8] / a[i][i]; }
    h[8] = 1.0;
    let (a11, a12, a13, a21, a22, a23, a31, a32, a33) = (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], h[8]);
    let det = a11 * (a22 * a33 - a23 * a32) - a12 * (a21 * a33 - a23 * a31) + a13 * (a21 * a32 - a22 * a31);
    if det.abs() < 1e-12 { return None; }
    let inv = 1.0 / det;
    Some([
        (a22 * a33 - a23 * a32) * inv, (a13 * a32 - a12 * a33) * inv, (a12 * a23 - a13 * a22) * inv,
        (a23 * a31 - a21 * a33) * inv, (a11 * a33 - a13 * a31) * inv, (a13 * a21 - a11 * a23) * inv,
        (a21 * a32 - a22 * a31) * inv, (a12 * a31 - a11 * a32) * inv, (a11 * a22 - a12 * a21) * inv,
    ])
}

/// Smooth value noise in [0,1] for blob/contour effects.
fn fx_value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let hash = |ix: i32, iy: i32| -> f32 {
        let mut n = (ix as u32).wrapping_mul(374761393) ^ (iy as u32).wrapping_mul(668265263) ^ seed.wrapping_mul(974634211);
        n = (n ^ (n >> 13)).wrapping_mul(1274126177);
        ((n >> 8) & 0xffffff) as f32 / 16777215.0
    };
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash(ix, iy);
    let b = hash(ix + 1, iy);
    let c = hash(ix, iy + 1);
    let d = hash(ix + 1, iy + 1);
    a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy
}

/// Normalized key for matching effect display names to BananaV pack entries.
fn banana_norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// BananaV pack definition (`crates/banana`) for a display/catalog name,
/// matched by pack name or id slug (cached index).
fn banana_find(name: &str) -> Option<&'static bv_banana::fx::Fx> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static INDEX: OnceLock<HashMap<String, &'static bv_banana::fx::Fx>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let mut m: HashMap<String, &'static bv_banana::fx::Fx> = HashMap::new();
        for f in bv_banana::all() {
            m.insert(banana_norm(f.name), f);
            m.insert(banana_norm(f.id), f);
        }
        for (alias, slug) in [
            ("zebrafy", "lightzebra"),
            ("turbulentdisplace", "turbulence"),
            ("swarpperspective", "cornerpin"),
            ("lightningplasmabolt", "lightning"),
            ("bubbleliquidnoise", "turbulence"),
            ("gaussianblur", "softblur"),
            ("directionalmotionblur", "directionalblur"),
            ("radialspinzoomblur", "zoomspinblur"),
            ("rackdefocusbokeh", "lensdefocus"),
            ("tiltshiftminiature", "tiltshift"),
            ("rgbsplit", "rgbshift"),
            ("chromablur", "channelblur"),
            ("opticalglow", "glow"),
            ("filmhalation", "halation"),
            ("wavewarpdualab", "waves"),
            ("heatwavemirage", "heathaze"),
            ("digitalglitchdatamosh", "digitalglitch"),
            ("camerashakehandheld", "camerashake"),
            ("halftoneprintcmyk", "halftone"),
            ("3dplane", "plane3d"),
            ("3dtrackmotionperspective", "cornerpin"),
            ("ripplepondpuddle", "waves"),
            ("dreamyrippledissolve", "waterripple"),
            ("dissolveglowflash", "glowdissolve"),
            ("dissolveglow", "glowdissolve"),
            ("pushslide", "slidepush"),
            ("whipswishpan", "whippan"),
            ("hyperpullcrosszoom", "zoomthrough"),
            ("crosszoom", "zoompunch"),
            ("linearclockwipe", "linewipe"),
            ("clockwipe", "clockwipe"),
            ("burnlumagradientwipe", "burnthrough"),
            ("filmrollshutter", "filmroll"),
            ("irisdiamondcircle", "polygonwipe"),
            ("diptoblackwhite", "diptocolor"),
            ("glitchmemoriestransition", "glitchdissolve"),
            ("3dcubepageturn", "cubeturn"),
            ("3dcubespintransition", "cubeturn"),
            ("blackandwhitenoir", "blackwhite"),
            ("duotonetritone", "quadtone"),
            ("quadtone gradientmap", "quadtone"),
            ("quadtonegradientmap", "quadtone"),
            ("invertsolarize", "solarize"),
            ("posterizebitdepth", "posterize"),
            ("threshold1bitbw", "threshold"),
            ("channelmixerswap", "channelmixer"),
            ("infraredfalsecolor", "falsecolor"),
            ("smartbilateraldenoise", "surfaceblur"),
            ("mediannoisefilter", "median"),
            ("unsharpmask", "sharpen"),
            ("aimicrocontrastsharpen", "clarity"),
            ("compounddefocus", "lensdefocus"),
            ("anamorphicstreakblur", "anamorphicstreaks"),
            ("motiontrailecho", "trails"),
            ("volumetricgodrays", "lightrays"),
            ("anamorphiclensflare", "lensflare"),
            ("starglow468point", "superglow"),
            ("chromaticglow", "glow"),
            ("neonedgeglow", "neonedges"),
            ("lightleakfilmburn", "filmburn"),
            ("spotlightbarndoors", "spotlight"),
            ("opticalvignette", "lensvignette"),
            ("glintsparkle", "glare"),
            ("rimlight", "relight"),
            ("dropshadowglowborder", "dropshadow"),
            ("fisheyebarrellens", "fisheye"),
            ("magnifyloupe", "magnifier"),
            ("polarcoordinates", "polar"),
            ("tileoffsetwrap", "transform"),
            ("pictureinpicturepancrop", "transform"),
            ("addnoisefilmgrain", "filmgrain"),
            ("filmdamagescratches", "oldfilm"),
            ("tvsimulatortrinitroncrt", "videotape"),
            ("vhstapetracking", "badreception"),
            ("pixelatemosaic", "mosaic"),
            ("ceramictilemosaic", "mosaic"),
            ("pencilsketchcharcoal", "pencilsketch"),
            ("embossbasrelief", "glassrelief"),
            ("psykostripes", "psychedelic"),
            ("psychedelicstripes", "psychedelic"),
            ("psykoblobs", "psychedelic"),
            ("psychedelicblobs", "psychedelic"),
            ("crossprocess", "printfilm"),
            ("cartooncelshader", "comicpaint"),
            ("oilpaintkuwahara", "oilpaint"),
            ("flickercontrol", "lampflicker"),
            ("perlinnoisetexture", "colorclouds"),
            ("calibrationgeometrygrid", "grid"),
            ("colorgradientgenerator", "lineargradient"),
            ("fourcolorgradientgenerator", "threecolorgradient"),
            ("crtscanlines", "scanlines"),
        ] {
            if let Some(f) = m.get(slug).copied() {
                m.insert(alias.to_string(), f);
            }
        }
        m
    });
    let stripped = name.trim_start_matches("fx · ").trim_start_matches("OFX · ");
    index.get(&banana_norm(stripped)).copied()
}

/// Whether an applied display name should take the real BananaV pack-effect
/// apply path. A real pack effect/alias always wins; otherwise fall back to the
/// built-in/approximate arms unless the name is a recognized media generator.
fn banana_effect_name(name: &str) -> bool {
    banana_find(name).is_some() || bananav_suite::GeneratorKind::from_label(name).is_none()
}

/// Default OFX-style params for a BananaV effect (its pack defaults + ranges).
fn banana_params_for(fxdef: &bv_banana::fx::Fx) -> Vec<ofx_host::OfxParamProperty> {
    use bv_banana::fx::Shape;
    let mut out = Vec::new();
    for p in &fxdef.params {
        if p.hidden || p.len() == 0 { continue; }
        let (min, max) = match &p.shape {
            Shape::Num { show, .. } => (show[0] as f32, show[1] as f32),
            Shape::Angle => (-180.0, 180.0),
            Shape::Int { lo, hi } => (*lo as f32, *hi as f32),
            Shape::Choice(c) => (0.0, (c.len() - 1) as f32),
            Shape::Toggle => (0.0, 1.0),
            Shape::Point | Shape::Color => (0.0, 1.0),
            _ => continue,
        };
        for i in 0..p.len() {
            let (nm, lb) = if p.len() == 1 {
                (p.name.to_string(), p.label.to_string())
            } else {
                (format!("{}[{}]", p.name, i), format!("{} {}", p.label, i + 1))
            };
            let v = p.default[i] as f32;
            out.push(ofx_host::OfxParamProperty { name: nm, label: lb, value: v, min, max, default_val: v });
        }
    }
    out
}

/// Bake a BananaV factory preset (0 = defaults, 1.. = presets[idx-1]) into
/// stored params, so preview, swatches, and clip rendering all agree.
fn banana_apply_preset(fxdef: &bv_banana::fx::Fx, params: &mut [ofx_host::OfxParamProperty], preset_idx: usize) {
    if preset_idx == 0 { return; }
    let full_id = format!("{}{}", bv_banana::ID_PREFIX, fxdef.id);
    let presets = bv_banana::presets(&full_id);
    let Some(p) = presets.get(preset_idx - 1) else { return; };
    for (name, val) in &p.values {
        if let bv_effects::PresetValue::Num(nums) = val {
            for (i, v) in nums.iter().enumerate() {
                let key = if nums.len() == 1 { name.to_string() } else { format!("{}[{}]", name, i) };
                if let Some(sp) = params.iter_mut().find(|x| x.name == key) {
                    sp.value = (*v as f32).clamp(sp.min, sp.max);
                }
            }
        }
    }
}

/// Factory preset that matches an applied-by-name effect's variant, so
/// applying "Psyko Stripes" (alias of the real `Psychedelic` pack effect) bakes
/// the Stripes preset instead of the factory default (Clouds). Returns `None`
/// when the effect has a single preset or no name hints at a variant.
fn banana_preset_for(fxdef: &bv_banana::fx::Fx, name: &str) -> Option<usize> {
    let presets = bv_banana::presets(&format!("{}{}", bv_banana::ID_PREFIX, fxdef.id));
    if presets.len() < 2 { return None; }
    let n = banana_norm(name);
    let mut best: Option<(usize, i64)> = None;
    for (i, p) in presets.iter().enumerate() {
        let mut score = 0i64;
        for (k, v) in &p.values {
            let key = banana_norm(k);
            let v0 = match v {
                bv_effects::PresetValue::Num(nums) => nums.first().copied().unwrap_or(0.0),
                _ => 0.0,
            };
            if n.contains("stripe") && key.contains("kind") && v0 > 0.5 { score += 8; }
            if n.contains("cloud") && key.contains("kind") && v0 < 0.5 { score += 8; }
            if n.contains("lava") && p.name == "Lava Lamp" { score += 8; }
            if n.contains("heat") && p.name == "Heat Dream" { score += 8; }
            if n.contains("rainbow") { score += 2; }
        }
        if score > 0 {
            let cand = i + 1;
            if best.map_or(true, |(_bi, bs)| score > bs) { best = Some((cand, score)); }
        }
    }
    best.map(|(i, _)| i)
}

/// Parameter values for a BananaV graph, from stored OFX-style params
/// (pack defaults for anything not stored).
fn banana_values(
    fxdef: &bv_banana::fx::Fx,
    params: &[ofx_host::OfxParamProperty],
) -> Vec<(String, bv_effects::accel::Value)> {
    let mut out = Vec::new();
    for p in &fxdef.params {
        if p.hidden || p.len() == 0 { continue; }
        let mut nums = Vec::with_capacity(p.len());
        for i in 0..p.len() {
            let key = if p.len() == 1 { p.name.to_string() } else { format!("{}[{}]", p.name, i) };
            let v = params.iter().find(|x| x.name == key).map(|x| x.value as f64).unwrap_or(p.default[i]);
            nums.push(v);
        }
        out.push((p.name.to_string(), bv_effects::accel::Value::Num(nums)));
    }
    out
}

/// Parallel row runner for BananaV CPU kernels (std threads, row chunks).
fn banana_rows(data: &mut [[f32; 4]], width: usize, f: &(dyn Fn(usize, &mut [[f32; 4]]) + Sync)) {
    let w = width.max(1);
    let rows = data.len() / w;
    if rows == 0 { return; }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
    if threads <= 1 || rows < 16 {
        bv_banana::cpu::in_turn(data, width, f);
        return;
    }
    let chunk_rows = (rows + threads - 1) / threads;
    std::thread::scope(|s| {
        for (ci, chunk) in data.chunks_mut(w * chunk_rows).enumerate() {
            let y0 = ci * chunk_rows;
            s.spawn(move || {
                for (i, row) in chunk.chunks_mut(w).enumerate() {
                    f(y0 + i, row);
                }
            });
        }
    });
}

fn banana_picture(src: &[[f32; 3]], w: usize, h: usize) -> bv_banana::cpu::Picture {
    bv_banana::cpu::Picture {
        w: w as u32,
        h: h as u32,
        data: src.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect(),
    }
}

/// Render one BananaV filter effect on CPU over straight RGB pixels.
/// `src` is premultiplied with alpha 1 by construction.
fn banana_render_effect(
    fxdef: &bv_banana::fx::Fx,
    params: &[ofx_host::OfxParamProperty],
    src: &[[f32; 3]],
    w: usize,
    h: usize,
    frames: f64,
    fps: f64,
    length: f64,
) -> Option<Vec<[f32; 3]>> {
    if w == 0 || h == 0 { return None; }
    let full_id = format!("{}{}", bv_banana::ID_PREFIX, fxdef.id);
    let vals = banana_values(fxdef, params);
    let pic = banana_picture(src, w, h);
    let canvas = bv_banana::Canvas { size: [w as u32, h as u32], full: [w as f64, h as f64] };
    let moment = bv_effects::accel::Moment { frames, rate: fps.max(1.0), ruler: 0.0, length: length.max(1.0) };
    let out = match fxdef.kind {
        bv_banana::fx::Kind::Generator => {
            // Generators (Lightning, Laser Beam, Plasma…) draw over the
            // picture (their lay); if the graph returned bolt-only on black,
            // screen-composite it over the source.
            let graph = bv_banana::generator_graph(&full_id, bv_effects::accel::Values(&vals), canvas, moment)?;
            let gen = bv_banana::cpu::run(&graph, &[&pic], &banana_rows);
            if gen.w as usize != w || gen.h as usize != h { return None; }
            // Composite over the source by lay: opaque generators (alpha≈1)
            // replace; translucent ones (bolts) screen over so thin strikes
            // stay bright (BananaV Lightning's lay is Screen).
            let mean_alpha = gen.data.iter().map(|g| g[3].clamp(0.0, 1.0)).sum::<f32>()
                / gen.data.len().max(1) as f32;
            let mut blended: Vec<[f32; 3]> = Vec::with_capacity(src.len());
            if mean_alpha > 0.95 {
                for (s, g) in src.iter().zip(gen.data.iter()) {
                    let a = g[3].clamp(0.0, 1.0);
                    blended.push([g[0] + s[0] * (1.0 - a), g[1] + s[1] * (1.0 - a), g[2] + s[2] * (1.0 - a)]);
                }
            } else {
                for (s, g) in src.iter().zip(gen.data.iter()) {
                    let a = g[3].clamp(0.0, 1.0);
                    let straight = |c: f32| if a > 0.001 { (c / a).clamp(0.0, 1.0) } else { 0.0 };
                    blended.push([
                        1.0 - (1.0 - s[0]) * (1.0 - straight(g[0])),
                        1.0 - (1.0 - s[1]) * (1.0 - straight(g[1])),
                        1.0 - (1.0 - s[2]) * (1.0 - straight(g[2])),
                    ]);
                }
            }
            return Some(blended);
        }
        bv_banana::fx::Kind::Transition => return None,
        bv_banana::fx::Kind::Filter => {
            let graph = bv_banana::effect_graph(&full_id, bv_effects::accel::Values(&vals), canvas, moment, 0)?;
            bv_banana::cpu::run(&graph, &[&pic], &banana_rows)
        }
    };
    if out.w as usize != w || out.h as usize != h { return None; }
    Some(out.data.iter().map(|c| [c[0], c[1], c[2]]).collect())
}

/// Render one BananaV transition (`progress` 0..1) between outgoing/incoming.
fn banana_render_transition(
    fxdef: &bv_banana::fx::Fx,
    outgoing: &[[f32; 3]],
    incoming: &[[f32; 3]],
    w: usize,
    h: usize,
    progress: f64,
    frames: f64,
    fps: f64,
    length: f64,
) -> Option<Vec<[f32; 3]>> {
    if w == 0 || h == 0 { return None; }
    let full_id = format!("{}{}", bv_banana::ID_PREFIX, fxdef.id);
    let vals = banana_values(fxdef, &[]);
    let pic_out = banana_picture(outgoing, w, h);
    let pic_in = banana_picture(incoming, w, h);
    let canvas = bv_banana::Canvas { size: [w as u32, h as u32], full: [w as f64, h as f64] };
    let moment = bv_effects::accel::Moment { frames, rate: fps.max(1.0), ruler: 0.0, length: length.max(1.0) };
    let graph = bv_banana::transition_graph(&full_id, bv_effects::accel::Values(&vals), canvas, moment, progress.clamp(0.0, 1.0))?;
    let out = bv_banana::cpu::run(&graph, &[&pic_out, &pic_in], &banana_rows);
    if out.w as usize != w || out.h as usize != h { return None; }
    Some(out.data.iter().map(|c| [c[0], c[1], c[2]]).collect())
}

/// Two-frame transition at a clip edge: BananaV transition kernels
/// (dissolves/wipes/motion pack) when mapped, manual two-frame blend otherwise.
/// `neighbor` is the outgoing frame at start edges, incoming at end edges.
#[allow(clippy::too_many_arguments)]
fn apply_two_frame_transition(
    px: &mut Vec<[f32; 3]>,
    w: usize,
    h: usize,
    kind: TransType,
    prog: f32,
    is_start: bool,
    neighbor: &[[f32; 3]],
    frames: f64,
    fps: f64,
    length: f64,
    banana_id: Option<&str>,
) {
    if neighbor.len() != px.len() || px.is_empty() { return; }
    let p = prog.clamp(0.0, 1.0);
    // Explicitly selected BananaV pack transition wins over the generic type.
    if let Some(id) = banana_id {
        if let Some(fxdef) = banana_find(id) {
            let (outgoing, incoming): (Vec<[f32; 3]>, Vec<[f32; 3]>) = if is_start {
                (neighbor.to_vec(), px.clone())
            } else {
                (px.clone(), neighbor.to_vec())
            };
            if let Some(res) = banana_render_transition(fxdef, &outgoing, &incoming, w, h, p as f64, frames, fps, length) {
                *px = res;
                return;
            }
        }
    }
    let short: Option<&str> = match kind {
        TransType::Dissolve => Some("CrossDissolve"),
        TransType::Fade => Some("DipToColor"),
        TransType::Wipe => Some("LineWipe"),
        TransType::Slide => Some("SlidePush"),
        TransType::Zoom => Some("ZoomPunch"),
        TransType::CubeTurn => Some("CubeTurn"),
        TransType::CardFlip => Some("CardFlip"),
        TransType::WhipPan => Some("WhipPan"),
        _ => None,
    };
    if let Some(short) = short {
        if let Some(fxdef) = banana_find(short) {
            let (outgoing, incoming): (Vec<[f32; 3]>, Vec<[f32; 3]>) = if is_start {
                (neighbor.to_vec(), px.clone())
            } else {
                (px.clone(), neighbor.to_vec())
            };
            if let Some(res) = banana_render_transition(fxdef, &outgoing, &incoming, w, h, p as f64, frames, fps, length) {
                *px = res;
                return;
            }
        }
    }
    // Manual two-frame fallbacks (geometry matches the BananaV packs' intent).
    let sample = |buf: &[[f32; 3]], sx: i32, y: usize| -> [f32; 3] {
        let x = sx.clamp(0, (w - 1) as i32) as usize;
        buf[y * w + x]
    };
    match kind {
        TransType::Fade => {
            let f = if is_start { p } else { 1.0 - p };
            for px_ in px.iter_mut() { for c in 0..3 { px_[c] *= f; } }
        }
        TransType::Wipe => {
            for y in 0..h {
                for x in 0..w {
                    let fx = x as f32 / w.max(1) as f32;
                    let e = ((p * 1.04 - fx) / 0.04).clamp(0.0, 1.0);
                    let i = y * w + x;
                    let (inc, out) = if is_start { (px[i], neighbor[i]) } else { (neighbor[i], px[i]) };
                    px[i] = [out[0] + (inc[0] - out[0]) * e, out[1] + (inc[1] - out[1]) * e, out[2] + (inc[2] - out[2]) * e];
                }
            }
        }
        TransType::Slide => {
            let orig = px.clone();
            let shift = ((1.0 - p) * w as f32) as i32;
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    px[i] = if is_start {
                        let sx = x as i32 - shift;
                        if sx >= 0 { orig[y * w + sx as usize] } else { neighbor[i] }
                    } else {
                        let sx = x as i32 + shift;
                        if sx < w as i32 { orig[y * w + sx as usize] } else { neighbor[i] }
                    };
                }
            }
        }
        TransType::Zoom => {
            let orig = px.clone();
            let cx = (w.saturating_sub(1)) as f32 / 2.0;
            let cy = (h.saturating_sub(1)) as f32 / 2.0;
            let scale = (0.25 + 0.75 * p).max(0.05);
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let (src_buf, other): (&[[f32; 3]], &[f32; 3]) = if is_start { (orig.as_slice(), &neighbor[i]) } else { (neighbor, &orig[i]) };
                    let sx = cx + (x as f32 - cx) / scale;
                    let xc = sx.round().clamp(0.0, (w - 1) as f32) as usize;
                    let sy = cy + (y as f32 - cy) / scale;
                    let yc = sy.round().clamp(0.0, (h - 1) as f32) as usize;
                    let z = src_buf[yc * w + xc];
                    let k = if is_start { p } else { 1.0 - p };
                    let o = *other;
                    px[i] = [o[0] + (z[0] - o[0]) * k, o[1] + (z[1] - o[1]) * k, o[2] + (z[2] - o[2]) * k];
                }
            }
        }
        _ => {
            // Dissolve and 3D kinds when no kernel matched: crossfade.
            for i in 0..px.len() {
                let (a, b) = if is_start { (neighbor[i], px[i]) } else { (px[i], neighbor[i]) };
                for c in 0..3 { px[i][c] = a[c] + (b[c] - a[c]) * p; }
            }
        }
    }
}

/// Apply a named grade to an interleaved RGBA float buffer (shared by the
/// thumbnail preview and per-clip effect rendering).
fn apply_grade_f32(px: &mut Vec<f32>, w: usize, h: usize, g: &FxThumbGrade, t: f32) {
    if w == 0 || h == 0 { return; }
    let px3 = |buf: &[f32], x: usize, y: usize| -> [f32; 3] {
        let i = (y * w + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2]]
    };
    if g.kaleido > 0.0 || g.warp_mode > 0 {
        let src_px = px.clone();
        let cx = (w.saturating_sub(1)) as f32 / 2.0;
        let cy = (h.saturating_sub(1)) as f32 / 2.0;
        let maxd = (cx * cx + cy * cy).sqrt().max(1.0);
        let sector = if g.kaleido > 0.0 { std::f32::consts::TAU / g.kaleido.max(1.0) } else { 0.0 };
        // Corner-pin perspective (S_WarpPerspective): dst trapezoid quad, animated subtly.
        let homography_inv: Option<[f32; 9]> = if g.warp_mode == 7 {
            let amt = (g.warp_amt.clamp(0.0, 2.5) * (0.92 + 0.08 * (t * 0.8).sin())).clamp(0.0, 2.5);
            let (wp, hp) = (w as f32, h as f32);
            let dst = [
                [0.0 + (0.16 * wp - 0.0) * amt, 0.0 + (0.04 * hp - 0.0) * amt],
                [wp + (0.84 * wp - wp) * amt, 0.0 + (0.04 * hp - 0.0) * amt],
                [wp + (0.97 * wp - wp) * amt, hp + (0.96 * hp - hp) * amt],
                [0.0 + (0.03 * wp - 0.0) * amt, hp + (0.96 * hp - hp) * amt],
            ];
            homography_inv_from_unit(dst)
        } else { None };
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let r = (dx * dx + dy * dy).sqrt();
                let rn = (r / maxd).clamp(0.0, 1.0);
                let mut ang = dy.atan2(dx);
                let mut rr = r;
                if g.kaleido > 0.0 {
                    let mut a = (ang + t * 0.25).rem_euclid(sector);
                    if a > sector * 0.5 { a = sector - a; }
                    ang = a;
                }
                if g.warp_mode == 7 {
                    let i = (y * w + x) * 4;
                    match &homography_inv {
                        Some(hi) => {
                            let (x3, y3, w3) = (
                                hi[0] * x as f32 + hi[1] * y as f32 + hi[2],
                                hi[3] * x as f32 + hi[4] * y as f32 + hi[5],
                                hi[6] * x as f32 + hi[7] * y as f32 + hi[8],
                            );
                            if w3.abs() < 1e-6 {
                                px[i] = 0.0; px[i + 1] = 0.0; px[i + 2] = 0.0;
                            } else {
                                let (u, v) = (x3 / w3, y3 / w3);
                                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                                    px[i] = 0.0; px[i + 1] = 0.0; px[i + 2] = 0.0;
                                } else {
                                    let sx = (u * (w - 1) as f32).round().clamp(0.0, (w - 1) as f32) as usize;
                                    let sy = (v * (h - 1) as f32).round().clamp(0.0, (h - 1) as f32) as usize;
                                    let c = px3(&src_px, sx, sy);
                                    px[i] = c[0]; px[i + 1] = c[1]; px[i + 2] = c[2];
                                }
                            }
                        }
                        None => { px[i] = 0.0; px[i + 1] = 0.0; px[i + 2] = 0.0; }
                    }
                    continue;
                }
                if g.warp_mode == 5 {
                    // Cube/plane yaw rotation by time (edge-on = black, shaded faces).
                    let ca = (t * 0.7).cos();
                    let i = (y * w + x) * 4;
                    if ca.abs() < 0.08 {
                        px[i] = 0.0; px[i + 1] = 0.0; px[i + 2] = 0.0;
                    } else {
                        let sx_f = cx + dx / ca;
                        if sx_f < 0.0 || sx_f > (w - 1) as f32 {
                            px[i] = 0.0; px[i + 1] = 0.0; px[i + 2] = 0.0;
                        } else {
                            let c = px3(&src_px, sx_f.round() as usize, y);
                            let shade = 0.55 + 0.45 * ca.abs();
                            px[i] = c[0] * shade; px[i + 1] = c[1] * shade; px[i + 2] = c[2] * shade;
                        }
                    }
                    continue;
                }
                if g.warp_mode == 6 {
                    // Page peel: fold progresses from the right edge over time.
                    let prog = (t * 0.25).rem_euclid(1.0);
                    let peel_x = w as f32 * (1.0 - prog);
                    let (sx_f, shade) = if (x as f32) <= peel_x { (x as f32, 1.0) } else { (2.0 * peel_x - x as f32, 0.72) };
                    let i = (y * w + x) * 4;
                    if sx_f < 0.0 || sx_f > (w - 1) as f32 {
                        px[i] = 0.0; px[i + 1] = 0.0; px[i + 2] = 0.0;
                    } else {
                        let c = px3(&src_px, sx_f.round() as usize, y);
                        px[i] = c[0] * shade; px[i + 1] = c[1] * shade; px[i + 2] = c[2] * shade;
                    }
                    continue;
                }
                match g.warp_mode {
                    1 => { rr = r * (1.0 - g.warp_amt * 0.35 * (1.0 - rn * rn)); }
                    2 => { rr = r * (1.0 + g.warp_amt * 0.4 * (1.0 - rn)); }
                    3 => { ang += g.warp_amt * 3.0 * (1.0 - rn) * (1.0 - rn) + t * 0.3; }
                    4 => { if rn < 0.5 { rr = r * (1.0 - g.warp_amt * 0.5); } }
                    _ => {}
                }
                let sx = (cx + ang.cos() * rr).round().clamp(0.0, (w - 1) as f32) as usize;
                let sy = (cy + ang.sin() * rr).round().clamp(0.0, (h - 1) as f32) as usize;
                let c = px3(&src_px, sx, sy);
                let i = (y * w + x) * 4;
                px[i] = c[0]; px[i + 1] = c[1]; px[i + 2] = c[2];
            }
        }
    }
    if g.turbulence > 0.0 {
        // Turbulent displacement: fBm value-noise flow field (BananaV
        // Turbulence kernel's CPU fallback), drifting continuously with time.
        let src_px = px.clone();
        let scale = 0.03f32;
        let drift_x = t * 0.15;
        let drift_y = t * 0.11;
        for y in 0..h {
            for x in 0..w {
                let nx = x as f32 * scale + drift_x;
                let ny = y as f32 * scale + drift_y;
                let n1 = fx_value_noise(nx, ny, 11) * 0.6
                    + fx_value_noise(nx * 2.1, ny * 2.1, 23) * 0.3
                    + fx_value_noise(nx * 4.3, ny * 4.3, 37) * 0.1;
                let n2 = fx_value_noise(nx + 37.0, ny + 91.0, 53) * 0.6
                    + fx_value_noise(nx * 2.1 + 37.0, ny * 2.1 + 91.0, 67) * 0.3
                    + fx_value_noise(nx * 4.3 + 37.0, ny * 4.3 + 91.0, 71) * 0.1;
                let dx = (((n1 - 0.5) * 2.0) * g.turbulence) as i32;
                let dy = (((n2 - 0.5) * 2.0) * g.turbulence) as i32;
                let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                let c = px3(&src_px, sx, sy);
                let i = (y * w + x) * 4;
                px[i] = c[0]; px[i + 1] = c[1]; px[i + 2] = c[2];
            }
        }
    }
    if g.wave > 0.0 {
        let src_px = px.clone();
        for y in 0..h {
            for x in 0..w {
                let dx = ((y as f32 * 0.12 + t * 3.0).sin() * g.wave) as i32;
                let dy = ((x as f32 * 0.08 + t * 2.0).cos() * g.wave * 0.5) as i32;
                let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                let c = px3(&src_px, sx, sy);
                let i = (y * w + x) * 4;
                px[i] = c[0]; px[i + 1] = c[1]; px[i + 2] = c[2];
            }
        }
    }
    if g.bolt > 0.0 {
        // Lightning bolt: seeded random-walk polyline (new strike every
        // ~1/6 s bucket) down the frame, bright core + wide glow, flicker.
        let bucket = (t * 6.0).floor() as u32;
        let mut seed = bucket.wrapping_mul(2654435761) ^ 0xB017_7015;
        let mut rnd = move || {
            seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
            (seed as f32) / (u32::MAX as f32)
        };
        let jag = g.bolt * 22.0;
        let mut xs: Vec<f32> = Vec::with_capacity(h);
        let mut bx = w as f32 * (0.3 + 0.4 * rnd());
        for y in 0..h {
            xs.push(bx);
            bx += (rnd() - 0.5) * jag * 0.7 + (t * 13.0 + y as f32 * 0.05).sin() * 0.6;
            bx = bx.clamp(2.0, (w - 3) as f32);
        }
        let flicker = 0.75 + 0.45 * rnd();
        for y in 0..h {
            for x in 0..w {
                let d = (x as f32 - xs[y]).abs();
                let core = (-(d * d) / (2.0 * 2.2 * 2.2)).exp();
                let glow = (-(d * d) / (2.0 * 10.0 * 10.0)).exp() * 0.35;
                let add = (core + glow) * flicker * g.bolt.min(2.0);
                let i = (y * w + x) * 4;
                px[i] = (px[i] + 0.75 * add).clamp(0.0, 1.0);
                px[i + 1] = (px[i + 1] + 0.85 * add).clamp(0.0, 1.0);
                px[i + 2] = (px[i + 2] + 1.2 * add).clamp(0.0, 1.0);
            }
        }
    }
    if g.emboss {
        let src_px = px.clone();
        for y in 0..h {
            for x in 0..w {
                let lum = |xx: usize, yy: usize| { let c = px3(&src_px, xx, yy); 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] };
                let xr = lum((x + 1).min(w - 1), y);
                let xl = lum(x.saturating_sub(1), y);
                let yd = lum(x, (y + 1).min(h - 1));
                let yu = lum(x, y.saturating_sub(1));
                let s = (0.5 + ((xr - xl) + (yd - yu)) * 0.9).clamp(0.0, 1.0);
                let i = (y * w + x) * 4;
                px[i] = (s * 1.05).clamp(0.0, 1.0);
                px[i + 1] = (s * 0.97).clamp(0.0, 1.0);
                px[i + 2] = (s * 0.88).clamp(0.0, 1.0);
            }
        }
    }
    if g.pixelate > 0.0 {
        let b = ((g.pixelate / 2.0) as usize).max(2);
        let src_px = px.clone();
        for by in (0..h).step_by(b) {
            for bx in (0..w).step_by(b) {
                let c = px3(&src_px, bx, by);
                for y in by..(by + b).min(h) {
                    for x in bx..(bx + b).min(w) {
                        let i = (y * w + x) * 4;
                        px[i] = c[0]; px[i + 1] = c[1]; px[i + 2] = c[2];
                    }
                }
            }
        }
    }
    if g.blur {
        let src_px = px.clone();
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0_f32; 3];
                let mut n = 0.0_f32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                        let c = px3(&src_px, xx, yy);
                        acc[0] += c[0]; acc[1] += c[1]; acc[2] += c[2]; n += 1.0;
                    }
                }
                let i = (y * w + x) * 4;
                px[i] = acc[0] / n; px[i + 1] = acc[1] / n; px[i + 2] = acc[2] / n;
            }
        }
    }
    if g.rgb_split > 0.0 {
        let shift = ((g.rgb_split / 2.0) as i32).max(1);
        let src_px = px.clone();
        for y in 0..h {
            for x in 0..w {
                let xr = (x as i32 + shift).clamp(0, w as i32 - 1) as usize;
                let xb = (x as i32 - shift).clamp(0, w as i32 - 1) as usize;
                let i = (y * w + x) * 4;
                px[i] = px3(&src_px, xr, y)[0];
                px[i + 2] = px3(&src_px, xb, y)[2];
            }
        }
    }
    if g.glow > 0.0 {
        // Additive glow: bright-pass (luma above ~0.55), blurred twice and
        // screen-added — highlights bloom while the frame itself stays sharp
        // (unlike the old whole-frame blur approximation).
        let mut bright: Vec<[f32; 3]> = Vec::with_capacity(w * h);
        for i in 0..w * h {
            let c = px3(px, i % w, i / w);
            let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            let ex = ((l - 0.55) / 0.45).clamp(0.0, 1.0);
            bright.push([c[0] * ex, c[1] * ex, c[2] * ex]);
        }
        let box_pass = |src: &[[f32; 3]], rad: usize| -> Vec<[f32; 3]> {
            let wi = w as i32;
            let hi = h as i32;
            let mut tmp = vec![[0.0_f32; 3]; src.len()];
            for y in 0..h {
                for x in 0..w {
                    let mut acc = [0.0_f32; 3];
                    let mut n = 0.0_f32;
                    for k in -(rad as i32)..=(rad as i32) {
                        let xx = (x as i32 + k).clamp(0, wi - 1) as usize;
                        let c = src[y * w + xx];
                        acc[0] += c[0]; acc[1] += c[1]; acc[2] += c[2]; n += 1.0;
                    }
                    tmp[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
                }
            }
            let mut out = vec![[0.0_f32; 3]; src.len()];
            for y in 0..h {
                for x in 0..w {
                    let mut acc = [0.0_f32; 3];
                    let mut n = 0.0_f32;
                    for k in -(rad as i32)..=(rad as i32) {
                        let yy = (y as i32 + k).clamp(0, hi - 1) as usize;
                        let c = tmp[yy * w + x];
                        acc[0] += c[0]; acc[1] += c[1]; acc[2] += c[2]; n += 1.0;
                    }
                    out[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
                }
            }
            out
        };
        let r1 = ((w / 48).max(2)).min(8);
        let blurred = box_pass(&box_pass(&bright, r1), r1 * 2);
        for i in 0..px.len() {
            for c in 0..3 {
                let add = (blurred[i][c] * g.glow).clamp(0.0, 1.0);
                let at = i * 4 + c;
                px[at] = 1.0 - (1.0 - px[at]) * (1.0 - add);
            }
        }
    }
    // Animated static grades breathe very subtly so every preview visibly moves.
    let bright = (g.vb / 100.0) * if g.animated && g.grain == 0.0 && g.wave == 0.0 { 1.0 + 0.03 * (t * 2.0).sin() } else { 1.0 };
    let contrast = g.vc / 100.0;
    let sat = g.vs / 100.0;
    let (cos_h, sin_h) = (g.vh.to_radians().cos(), g.vh.to_radians().sin());
    let cx = if w > 0 { (w - 1) as f32 / 2.0 } else { 0.0 };
    let cy = if h > 0 { (h - 1) as f32 / 2.0 } else { 0.0 };
    let max_d = ((cx * cx + cy * cy).sqrt()).max(1.0);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let mut r = (px[i] * bright - 0.5) * contrast + 0.5;
            let mut gg = (px[i + 1] * bright - 0.5) * contrast + 0.5;
            let mut b = (px[i + 2] * bright - 0.5) * contrast + 0.5;
            let luma = 0.299 * r + 0.587 * gg + 0.114 * b;
            r = luma + (r - luma) * sat;
            gg = luma + (gg - luma) * sat;
            b = luma + (b - luma) * sat;
            if g.vh != 0.0 {
                let (nr, ng, nb) = (
                    r * (0.299 + 0.701 * cos_h + 0.168 * sin_h) + gg * (0.587 - 0.587 * cos_h + 0.330 * sin_h) + b * (0.114 - 0.114 * cos_h - 0.498 * sin_h),
                    r * (0.299 - 0.299 * cos_h - 0.328 * sin_h) + gg * (0.587 + 0.413 * cos_h + 0.035 * sin_h) + b * (0.114 - 0.114 * cos_h + 0.292 * sin_h),
                    r * (0.299 - 0.300 * cos_h + 1.250 * sin_h) + gg * (0.587 - 0.588 * cos_h - 1.050 * sin_h) + b * (0.114 + 0.886 * cos_h - 0.203 * sin_h),
                );
                r = nr; gg = ng; b = nb;
            }
            match g.look {
                1 => { let l = 0.299 * r + 0.587 * gg + 0.114 * b; r = l; gg = l; b = l; }
                2 => { let (nr, ng, nb) = (0.393 * r + 0.769 * gg + 0.189 * b, 0.349 * r + 0.686 * gg + 0.168 * b, 0.272 * r + 0.534 * gg + 0.131 * b); r = nr; gg = ng; b = nb; }
                3 => { r = 1.0 - r; gg = 1.0 - gg; b = 1.0 - b; }
                _ => {}
            }
            // BananaV zebra kernels (generated.rs k_zebra / k_zebra_light + band1).
            if g.zebra == 1 {
                // Light Zebra: stripes follow luminance contours, animated phase.
                // band = smoothstep(0.5-w, 0.5+w, 0.5 + 0.5*cos((luma*count - phase)*2π)), w from hardness 0.6.
                let wdt = (0.5f32 - 0.6 * 0.5).max(0.01);
                let v = 0.5 + 0.5 * ((luma * g.zebra_count.max(0.5) - t * 0.3) * std::f32::consts::TAU).cos();
                let e = ((v - (0.5 - wdt)) / (2.0 * wdt)).clamp(0.0, 1.0);
                let band = e * e * (3.0 - 2.0 * e);
                r = 0.05 + (1.0 - 0.05) * band;
                gg = 0.03 + (0.85 - 0.03) * band;
                b = 0.12 + (0.30 - 0.12) * band;
            } else if g.zebra == 2 {
                // Exposure Zebra: moving diagonal bands over too-bright (red),
                // too-dark (blue) or too-colorful (green) areas.
                let size = g.zebra_count.max(0.5);
                let fr = (((x + y) as f32) / size - t * 1.5).rem_euclid(1.0);
                let band = (fr / (size * 0.5)).min(1.0);
                let dev = (r - luma).abs().max((gg - luma).abs()).max((b - luma).abs());
                let target: Option<[f32; 3]> = if luma > 0.95 {
                    Some([1.0, 0.15, 0.1])
                } else if luma < 0.02 {
                    Some([0.1, 0.35, 1.0])
                } else if dev > 0.45 {
                    Some([0.1, 1.0, 0.3])
                } else {
                    None
                };
                if let Some(tc) = target {
                    r += (tc[0] - r) * band;
                    gg += (tc[1] - gg) * band;
                    b += (tc[2] - b) * band;
                }
            }
            if g.psyche > 0.0 {
                let ph = (x + y) as f32 * 0.06 + luma * 12.566 + t * 2.0;
                let k = g.psyche.clamp(0.0, 3.0);
                r += ((0.5 + 0.5 * ph.cos()) - r) * k;
                gg += ((0.5 + 0.5 * (ph + 2.094).cos()) - gg) * k;
                b += ((0.5 + 0.5 * (ph + 4.189).cos()) - b) * k;
            }
            if g.blobs > 0.0 {
                let bucket = (t * 6.0) as u32;
                let n = fx_value_noise(x as f32 * 0.03, y as f32 * 0.03, bucket) * 0.65
                    + fx_value_noise(x as f32 * 0.09, y as f32 * 0.09, bucket.wrapping_add(77)) * 0.35;
                let band = 0.5 + 0.5 * (n * 25.0 + t * 1.5).sin();
                let k = g.blobs.clamp(0.0, 3.0);
                r += ((0.1 + 0.9 * band) - r) * k;
                gg += ((0.2 + 0.2 * band) - gg) * k;
                b += ((0.5 + 0.3 * band) - b) * k;
            }
            if g.duotone == 1 {
                let (sr, sg, sb) = (0.07f32, 0.12f32, 0.35f32);
                let (hr, hg, hb) = (1.0f32, 0.85f32, 0.6f32);
                r = sr + (hr - sr) * luma;
                gg = sg + (hg - sg) * luma;
                b = sb + (hb - sb) * luma;
            } else if g.duotone == 2 {
                let (sr, sg, sb) = (0.05f32, 0.1f32, 0.3f32);
                let (mr, mg, mb) = (0.85f32, 0.4f32, 0.7f32);
                let (hr, hg, hb) = (1.0f32, 0.9f32, 0.65f32);
                let (nr, ng, nb) = if luma < 0.5 {
                    let k = luma * 2.0;
                    (sr + (mr - sr) * k, sg + (mg - sg) * k, sb + (mb - sb) * k)
                } else {
                    let k = (luma - 0.5) * 2.0;
                    (mr + (hr - mr) * k, mg + (hg - mg) * k, mb + (hb - mb) * k)
                };
                r = nr; gg = ng; b = nb;
            }
            if g.halftone > 0.0 {
                // Halftone screen: per-channel dots (rotated screens) on paper.
                let cell = g.halftone.max(2.0);
                let chans = [r, gg, b];
                let mut out = [0.0f32; 3];
                for ci in 0..3 {
                    let ang = [0.2618f32, 1.309f32, 0.0][ci];
                    let (ca, sa) = (ang.cos(), ang.sin());
                    let rx = (x as f32 * ca + y as f32 * sa).rem_euclid(cell);
                    let ry = (-(x as f32) * sa + y as f32 * ca).rem_euclid(cell);
                    let dx = rx - cell * 0.5;
                    let dy = ry - cell * 0.5;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let rad = cell * 0.5 * (1.0 - chans[ci].clamp(0.0, 1.0)).sqrt();
                    let cov = ((rad - dist) / (cell * 0.25) + 0.5).clamp(0.0, 1.0);
                    out[ci] = 1.0 * (1.0 - cov) + (chans[ci] * 0.25) * cov;
                }
                r = out[0]; gg = out[1]; b = out[2];
            }
            if g.strobe > 0.0 {
                let f = if g.strobe < 4.0 {
                    let bk = (t * g.strobe) as u32;
                    0.8 + 0.4 * (((bk.wrapping_mul(2654435761)) >> 24) as f32 / 255.0)
                } else if (t * g.strobe).fract() < 0.5 { 1.5 } else { 0.45 };
                r *= f; gg *= f; b *= f;
            }
            if g.posterize > 0.0 {
                let levels = (2.0 + (1.0 - g.posterize) * 6.0).max(2.0);
                r = (r.clamp(0.0, 1.0) * levels).floor() / levels;
                gg = (gg.clamp(0.0, 1.0) * levels).floor() / levels;
                b = (b.clamp(0.0, 1.0) * levels).floor() / levels;
            }
            if g.vignette > 0.0 {
                let d = (((x as f32 - cx) * (x as f32 - cx) + (y as f32 - cy) * (y as f32 - cy)).sqrt() / max_d).clamp(0.0, 1.0);
                let f = 1.0 - g.vignette * d * d * 0.9;
                r *= f; gg *= f; b *= f;
            }
            if g.scan > 0.0 && y % 2 == 1 {
                let f = 1.0 - g.scan * 0.5;
                r *= f; gg *= f; b *= f;
            }
            if g.grain > 0.0 {
                let bucket = (t * 24.0) as u32;
                let hash = (((x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263)).wrapping_mul(1274126177) ^ bucket.wrapping_mul(2654435761)) >> 24;
                let n = (hash as f32 / 255.0 - 0.5) * g.grain * 0.3;
                r += n; gg += n; b += n;
            }
            if g.bars > 0.0 {
                let fy = y as f32 / (h.max(1) as f32);
                if fy < g.bars || fy > 1.0 - g.bars { r = 0.0; gg = 0.0; b = 0.0; }
            }
            match g.pattern {
                1 => { let v = if ((x / 32) + (y / 32)) % 2 == 0 { 1.0 } else { 0.0 }; r = v; gg = v; b = v; }
                2 => {
                    let cols: [[f32; 3]; 7] = [[0.75, 0.75, 0.75], [0.75, 0.75, 0.0], [0.0, 0.75, 0.75], [0.0, 0.75, 0.0], [0.75, 0.0, 0.75], [0.75, 0.0, 0.0], [0.0, 0.0, 0.75]];
                    let idx = ((x * 7) / w.max(1)).min(6);
                    r = cols[idx][0]; gg = cols[idx][1]; b = cols[idx][2];
                }
                3 => { let v = 0.5 + 0.5 * (((x as f32 - cx) * (x as f32 - cx) + (y as f32 - cy) * (y as f32 - cy)).sqrt() * 0.25 - t * 2.0).sin(); r = v; gg = v; b = v; }
                4 => { let c = (((x + y) as f32 + t * 24.0) / 24.0).floor() as i64 % 2 == 0; let v = if c { 1.0 } else { 0.15 }; r = v; gg = v; b = v; }
                5 => { if x % 32 == 0 || y % 32 == 0 { r = 1.0; gg = 1.0; b = 1.0; } else { r *= 0.25; gg *= 0.25; b *= 0.25; } }
                6 => {
                    let fx = x as f32 / (w.max(1) as f32);
                    let fy = y as f32 / (h.max(1) as f32);
                    let tl = [0.09f32, 0.13, 0.38];
                    let tr = [0.23f32, 0.77, 0.91];
                    let bl = [0.85f32, 0.36, 0.61];
                    let br = [0.93f32, 0.96, 1.0];
                    let top: [f32; 3] = [tl[0] + (tr[0] - tl[0]) * fx, tl[1] + (tr[1] - tl[1]) * fx, tl[2] + (tr[2] - tl[2]) * fx];
                    let bot: [f32; 3] = [bl[0] + (br[0] - bl[0]) * fx, bl[1] + (br[1] - bl[1]) * fx, bl[2] + (br[2] - bl[2]) * fx];
                    r = top[0] + (bot[0] - top[0]) * fy;
                    gg = top[1] + (bot[1] - top[1]) * fy;
                    b = top[2] + (bot[2] - top[2]) * fy;
                }
                7 => { r = 0.30; gg = 0.38; b = 0.55; }
                _ => {}
            }
            let mut alpha = px[i + 3];
            if g.key_mode == 1 {
                // Chroma key: dominant green or strong blue goes transparent.
                let green_excess = gg - r.max(b);
                let blue_excess = b - r.max(gg);
                if (green_excess > 0.10 && gg > 0.18) || (blue_excess > 0.18 && b > 0.25) {
                    r = 0.0; gg = 0.0; b = 0.0; alpha = 0.0;
                }
            } else if g.key_mode == 2 && luma < 0.07 {
                r = 0.0; gg = 0.0; b = 0.0; alpha = 0.0;
            }
            if g.shape_mask == 1 {
                let nx = (x as f32 - cx) / ((w as f32 * 0.5).max(1.0));
                let ny = (y as f32 - cy) / ((h as f32 * 0.5).max(1.0));
                let d = nx * nx + ny * ny;
                let feather = ((1.05 - d) / 0.18).clamp(0.0, 1.0);
                r *= feather; gg *= feather; b *= feather; alpha *= feather;
            }
            px[i] = r.clamp(0.0, 1.0);
            px[i + 1] = gg.clamp(0.0, 1.0);
            px[i + 2] = b.clamp(0.0, 1.0);
            px[i + 3] = alpha.clamp(0.0, 1.0);
        }
    }
    if g.mirror_left {
        for y in 0..h {
            for x in 0..w / 2 {
                let a = (y * w + x) * 4;
                let b = (y * w + (w - 1 - x)) * 4;
                for c in 0..3 { px.swap(a + c, b + c); }
            }
        }
    }
}

/// Thumbnail wrapper: u8 RGBA in/out around [`apply_grade_f32`].
fn apply_fx_thumb_grade(src: &[u8], w: u32, h: u32, g: &FxThumbGrade, t: f32) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut px: Vec<f32> = src.iter().take(w * h * 4).map(|&v| v as f32 / 255.0).collect();
    px.resize(w * h * 4, 0.0);
    apply_grade_f32(&mut px, w, h, g, t);
    px.iter().map(|&v| (v.clamp(0.0, 1.0) * 255.0) as u8).collect()
}

// ===========================================================================
// HTML/CSS/JS cards, HTTPS fetch (curl/wget + TLS)
// ===========================================================================

/// Run a command with a wall-clock timeout (kills on expiry).
pub(crate) fn command_output_timeout(cmd: &mut std::process::Command, timeout: std::time::Duration) -> Result<std::process::Output, String> {
    let mut job = cmd
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match job.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = job.kill();
                    return Err(format!("timed out after {}s", timeout.as_secs()));
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    job.wait_with_output().map_err(|e| e.to_string())
}

/// Fetch an http(s) URL to the import cache via curl (TLS), then wget.
/// Returns a clear error naming both when neither tool is available/working.
fn fetch_url_to_file(url: &str) -> Result<std::path::PathBuf, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("URL must start with https:// (TLS via curl/wget)".into());
    }
    let base = url.split(['?', '#']).next().unwrap_or(url);
    let file_part = base.rsplit('/').next().unwrap_or("download");
    let safe: String = file_part.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
    let filename = if safe.is_empty() || safe == "." || safe == ".." { "download.bin".to_string() } else { safe };
    let dir = std::env::temp_dir().join("grain_imports");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create import dir: {e}"))?;
    let dest = dir.join(&filename);
    let mut errs: Vec<String> = Vec::new();
    // curl first (ships with TLS on macOS/Linux images), then wget.
    let mut curl = std::process::Command::new("curl");
    curl.args(["-L", "--fail", "--max-time", "180", "-A", "Grain/0.1", "-o"])
        .arg(&dest).arg(url);
    match command_output_timeout(&mut curl, std::time::Duration::from_secs(190)) {
        Ok(o) if o.status.success() => {
            if dest.metadata().map(|m| m.len() > 0).unwrap_or(false) { return Ok(dest); }
            errs.push("curl: empty download".into());
        }
        Ok(o) => errs.push(format!("curl: {}", String::from_utf8_lossy(&o.stderr).trim().chars().take(240).collect::<String>())),
        Err(e) => errs.push(format!("curl: {e}")),
    }
    let mut wget = std::process::Command::new("wget");
    wget.arg("-O").arg(&dest).arg(url);
    match command_output_timeout(&mut wget, std::time::Duration::from_secs(190)) {
        Ok(o) if o.status.success() => {
            if dest.metadata().map(|m| m.len() > 0).unwrap_or(false) { return Ok(dest); }
            errs.push("wget: empty download".into());
        }
        Ok(o) => errs.push(format!("wget: {}", String::from_utf8_lossy(&o.stderr).trim().chars().take(240).collect::<String>())),
        Err(e) => errs.push(format!("wget: {e}")),
    }
    Err(format!("HTTPS fetch failed — needs curl or wget with TLS support in the image (tried curl, wget): {}", errs.join(" | ")))
}

#[derive(Clone, Debug)]
struct HtmlCardLine {
    text: String,
    color: [u8; 3],
    size_pct: f32,
}

#[derive(Clone, Default)]
struct CssDecls {
    color: Option<[u8; 3]>,
    bg: Option<[u8; 3]>,
    size: Option<f32>,
    align: Option<String>,
}

fn parse_css_color(s: &str) -> Option<[u8; 3]> {
    let t = s.trim().to_ascii_lowercase();
    let named: Option<[u8; 3]> = match t.as_str() {
        "white" => Some([255, 255, 255]),
        "black" => Some([0, 0, 0]),
        "red" => Some([255, 0, 0]),
        "green" => Some([0, 128, 0]),
        "lime" => Some([0, 255, 0]),
        "blue" => Some([0, 0, 255]),
        "yellow" => Some([255, 255, 0]),
        "cyan" | "aqua" => Some([0, 255, 255]),
        "magenta" | "fuchsia" => Some([255, 0, 255]),
        "orange" => Some([255, 165, 0]),
        "gray" | "grey" => Some([128, 128, 128]),
        "purple" => Some([128, 0, 128]),
        "pink" => Some([255, 192, 203]),
        "brown" => Some([165, 42, 42]),
        "teal" => Some([0, 128, 128]),
        "navy" => Some([0, 0, 128]),
        _ => None,
    };
    if named.is_some() { return named; }
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 3 {
            let v: Vec<u8> = hex.bytes().map(|b| (b as char).to_digit(16).unwrap_or(0) as u8).collect();
            if v.len() == 3 { return Some([v[0] * 17, v[1] * 17, v[2] * 17]); }
        } else if hex.len() == 6 {
            let n = u32::from_str_radix(hex, 16).ok()?;
            return Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
        }
        return None;
    }
    if let Some(inner) = t.strip_prefix("rgb(").and_then(|x| x.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() >= 3 {
            let v: Option<Vec<u8>> = parts[..3].iter().map(|p| p.trim().parse::<f32>().ok().map(|f| f.round().clamp(0.0, 255.0) as u8)).collect();
            if let Some(v) = v { return Some([v[0], v[1], v[2]]); }
        }
    }
    None
}

fn parse_css_decls(body: &str) -> CssDecls {
    let mut d = CssDecls::default();
    for decl in body.split(';') {
        let Some((k, v)) = decl.split_once(':') else { continue; };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "color" => { if let Some(c) = parse_css_color(val) { d.color = Some(c); } }
            "background-color" | "background" => {
                if d.bg.is_none() {
                    d.bg = parse_css_color(val).or_else(|| val.split_whitespace().find_map(parse_css_color));
                }
            }
            "font-size" => {
                let num: String = val.chars().skip_while(|c| !(c.is_ascii_digit() || *c == '.')).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                if let Ok(n) = num.parse::<f32>() {
                    let px = if val.contains("pt") { n * 1.333 } else if val.contains('%') { 16.0 * n / 100.0 } else if val.contains("em") || val.contains("rem") { n * 16.0 } else { n };
                    d.size = Some((px / 10.8).clamp(1.0, 25.0));
                }
            }
            "text-align" => d.align = Some(val.to_ascii_lowercase()),
            _ => {}
        }
    }
    d
}

fn parse_css_rules(css: &str) -> Vec<(String, CssDecls)> {
    let mut out = Vec::new();
    for chunk in css.split('}') {
        let Some((sel_part, body)) = chunk.split_once('{') else { continue; };
        let decls = parse_css_decls(body);
        for sel in sel_part.split(',') {
            let s = sel.trim().to_ascii_lowercase();
            if !s.is_empty() { out.push((s, decls.clone())); }
        }
    }
    out
}

fn decode_html_entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let mut consumed = false;
        if let Some(end) = tail.find(';') {
            let ent = &tail[1..end];
            let decoded: Option<String> = match ent {
                "amp" => Some("&".into()),
                "lt" => Some("<".into()),
                "gt" => Some(">".into()),
                "quot" => Some("\"".into()),
                "apos" | "#39" => Some("'".into()),
                "nbsp" => Some(" ".into()),
                _ => ent.strip_prefix('#').and_then(|n| n.parse::<u32>().ok()).and_then(char::from_u32).map(|c| c.to_string()),
            };
            if let Some(d) = decoded {
                out.push_str(&d);
                rest = &tail[end + 1..];
                consumed = true;
            }
        }
        if !consumed {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

fn html_attr(tag_lower: &str, tag_orig: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=");
    let pos = tag_lower.find(&needle)?;
    let after = &tag_orig[pos + needle.len()..];
    let after_t = after.trim_start();
    if let Some(q) = after_t.strip_prefix('"') {
        q.split('"').next().map(|s| s.to_string())
    } else if let Some(q) = after_t.strip_prefix('\'') {
        q.split('\'').next().map(|s| s.to_string())
    } else {
        after_t.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().map(|s| s.to_string())
    }
}

/// Extract `<tag>…</tag>` block contents; returns (contents, html-with-blocks-removed).
fn extract_html_blocks(html: &str, tag: &str) -> (Vec<String>, String) {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}");
    let mut blocks = Vec::new();
    let mut out = String::new();
    let mut rest = html;
    let mut rest_lower = lower.as_str();
    loop {
        let Some(start) = rest_lower.find(&open) else { break; };
        let Some(gt_rel) = rest_lower[start..].find('>') else { break; };
        let content_start = start + gt_rel + 1;
        let Some(end_rel) = rest_lower[content_start..].find(&close) else { break; };
        let content_end = content_start + end_rel;
        blocks.push(rest[content_start..content_end].to_string());
        out.push_str(&rest[..start]);
        out.push(' ');
        let after = &rest[content_end..];
        // Advance both views by the same byte count (ascii-lowercase preserves indices).
        let consumed = rest.len() - after.len();
        rest = after;
        rest_lower = &rest_lower[consumed..];
    }
    out.push_str(rest);
    (blocks, out)
}

fn flush_html_line(
    lines: &mut Vec<HtmlCardLine>,
    buf: &mut String,
    stack: &[(String, String, String, String)],
    rules: &[(String, CssDecls)],
    in_title: &mut Option<String>,
) {
    let text = decode_html_entities(buf).trim().to_string();
    buf.clear();
    if text.is_empty() { return; }
    if stack.iter().any(|(t, ..)| t == "title") {
        *in_title = Some(text);
        return;
    }
    // Style resolution: heading defaults, then matching rules outer→inner, then inline.
    let mut color: [u8; 3] = [255, 255, 255];
    let mut size: f32 = 3.2;
    for (tag, _, _, _) in stack.iter() {
        size = match tag.as_str() {
            "h1" => 7.0, "h2" => 5.5, "h3" => 4.5, "h4" => 3.5, "h5" | "h6" => 3.2, _ => size,
        };
    }
    for (tag, class, id, style) in stack.iter() {
        for (sel, decls) in rules.iter() {
            let matches = sel == tag
                || class.split_whitespace().any(|c| sel == &format!(".{c}"))
                || sel == &format!("#{id}");
            if matches {
                if let Some(c) = decls.color { color = c; }
                if let Some(s) = decls.size { size = s; }
            }
        }
        let inline = parse_css_decls(style);
        if let Some(c) = inline.color { color = c; }
        if let Some(s) = inline.size { size = s; }
    }
    lines.push(HtmlCardLine { text, color, size_pct: size.clamp(1.0, 25.0) });
}

/// Parse an HTML document into card lines, background color, and script bodies.
fn parse_html_card(html: &str) -> (Vec<HtmlCardLine>, [u8; 3], Vec<String>) {
    let (style_blocks, no_style) = extract_html_blocks(html, "style");
    let (mut scripts, no_script) = extract_html_blocks(&no_style, "script");
    // Drop external scripts (src=…): nothing to run locally.
    scripts.retain(|s| !s.trim().is_empty());
    let rules = parse_css_rules(&style_blocks.join("\n"));
    let mut bg: [u8; 3] = [18, 18, 26];
    if let Some((_, d)) = rules.iter().find(|(s, _)| s == "body") {
        if let Some(b) = d.bg { bg = b; }
    }
    const BLOCKS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6", "p", "div", "li", "tr", "section", "article", "header", "footer", "main", "nav", "blockquote", "pre", "ul", "ol", "title", "table"];
    const VOID: &[&str] = &["img", "hr", "input", "meta", "link", "br"];
    let lower = no_script.to_ascii_lowercase();
    let mut lines: Vec<HtmlCardLine> = Vec::new();
    let mut buf = String::new();
    let mut stack: Vec<(String, String, String, String)> = Vec::new();
    let mut title_text: Option<String> = None;
    let mut i = 0usize;
    while i < no_script.len() {
        let Some(lt_rel) = lower[i..].find('<') else {
            buf.push_str(&no_script[i..]);
            break;
        };
        let lt = i + lt_rel;
        buf.push_str(&no_script[i..lt]);
        let Some(gt_rel) = lower[lt..].find('>') else { break; };
        let gt = lt + gt_rel;
        let tag_raw = &no_script[lt + 1..gt];
        let tag_lower = lower[lt + 1..gt].to_string();
        i = gt + 1;
        let closing = tag_lower.starts_with('/');
        let name: String = tag_lower.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if name.is_empty() || name.starts_with('!') { continue; }
        let is_block = BLOCKS.contains(&name.as_str());
        if closing {
            if is_block {
                flush_html_line(&mut lines, &mut buf, &stack, &rules, &mut title_text);
            }
            while let Some(pos) = stack.iter().rposition(|(t, ..)| t == &name) {
                stack.truncate(pos);
                break;
            }
        } else if name == "br" {
            flush_html_line(&mut lines, &mut buf, &stack, &rules, &mut title_text);
        } else {
            if is_block {
                flush_html_line(&mut lines, &mut buf, &stack, &rules, &mut title_text);
            }
            if !VOID.contains(&name.as_str()) {
                let class = html_attr(&tag_lower, tag_raw, "class").unwrap_or_default().to_ascii_lowercase();
                let id = html_attr(&tag_lower, tag_raw, "id").unwrap_or_default().to_ascii_lowercase();
                let style = html_attr(&tag_lower, tag_raw, "style").unwrap_or_default();
                stack.push((name, class, id, style));
            }
        }
    }
    flush_html_line(&mut lines, &mut buf, &stack, &rules, &mut title_text);
    if lines.is_empty() {
        if let Some(t) = title_text.clone().filter(|t| !t.is_empty()) {
            lines.push(HtmlCardLine { text: t, color: [255, 255, 255], size_pct: 5.0 });
        }
    }
    (lines, bg, scripts)
}

/// Run page scripts in Node with a minimal DOM stub; returns resulting texts
/// (mutated textContent/innerText values + console output), newest last.
fn run_js_texts(scripts: &[String]) -> Result<Vec<String>, String> {
    if scripts.is_empty() { return Ok(Vec::new()); }
    let mut code = String::from(
        "const __els=new Map(); const __logs=[];\n\
         function __mk(sel){return {_sel:sel,textContent:'',innerText:'',innerHTML:'',style:{},children:[],appendChild(c){this.children.push(c);__els.set(sel+' > '+(c&&c._sel||'child'),c);return c;},setAttribute(){},getAttribute(){return null;},addEventListener(){},remove(){}};}\n\
         function __get(s){if(!__els.has(s))__els.set(s,__mk(s));return __els.get(s);}\n\
         const document={getElementById:id=>__get('#'+id),querySelector:s=>__get(s),querySelectorAll:s=>[__get(s)],createElement:t=>__mk('<'+t+'>'),body:__mk('body'),documentElement:__mk('html'),title:'',addEventListener(){}};\n\
         const window=globalThis; window.document=document; window.addEventListener=()=>{}; window.alert=m=>__logs.push(String(m));\n\
         const __out=(...a)=>process.stdout.write(a.join(' ')+'\\n');\n\
         const console={log:(...a)=>__logs.push(a.join(' ')),error:(...a)=>__logs.push(a.join(' ')),warn:(...a)=>__logs.push(a.join(' '))};\n",
    );
    for s in scripts {
        code.push_str(s);
        code.push_str("\n;\n");
    }
    code.push_str("for(const e of [...__els.values()]){const t=String(e.textContent||'')+String(e.innerText||''); if(t.trim()) __out('##TEXT## '+JSON.stringify(t));} for(const l of [...__logs]){ __out('##TEXT## '+JSON.stringify(String(l))); }\n");
    let dir = std::env::temp_dir().join("grain_imports");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create import dir: {e}"))?;
    let tmp = dir.join(format!("grain_page_{}.js", std::process::id()));
    std::fs::write(&tmp, &code).map_err(|e| format!("write JS harness: {e}"))?;
    let mut cmd = std::process::Command::new("node");
    cmd.arg(&tmp);
    let out = command_output_timeout(&mut cmd, std::time::Duration::from_secs(5))
        .map_err(|e| format!("JavaScript not run (is Node.js installed?): {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    if !out.status.success() {
        let err: String = String::from_utf8_lossy(&out.stderr).chars().take(400).collect();
        return Err(format!("JavaScript error: {err}"));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut result = Vec::new();
    for line in text.lines() {
        if let Some(json) = line.strip_prefix("##TEXT## ") {
            if let Ok(s) = serde_json::from_str::<String>(json.trim()) {
                if !s.trim().is_empty() { result.push(s); }
            }
        }
    }
    Ok(result)
}

/// Render card lines to a PNG (1280×720) via the shared bitmap-font title pass.
fn render_html_card(lines: &[HtmlCardLine], bg: [u8; 3], out_path: &std::path::Path) -> Result<(), String> {
    let (w, h) = (1280u32, 720u32);
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([bg[0], bg[1], bg[2], 255]));
    let mut specs: Vec<bananav_suite::TextOverlaySpec<'_>> = Vec::new();
    let mut y = 4.0f32;
    for line in lines {
        if y > 95.0 { break; }
        if !line.text.is_empty() {
            specs.push(bananav_suite::TextOverlaySpec {
                text: &line.text,
                size_pct: line.size_pct.clamp(1.0, 25.0),
                x_pct: 50.0,
                y_pct: y,
                color: line.color,
            });
        }
        y += line.size_pct * 1.35 + 1.0;
    }
    bananav_suite::draw_text_overlays(img.as_mut(), w as usize, h as usize, &specs);
    img.save(out_path).map_err(|e| format!("save HTML card: {e}"))
}

fn html_card_out_path(path: &std::path::Path) -> std::path::PathBuf {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("card");
    let dir = std::env::temp_dir().join("grain_imports");
    dir.join(format!("{stem}_card.png"))
}

/// Load an .html/.htm file as a rendered card PNG path (CSS subset + Node JS).
fn load_html_card_file(path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let html = std::fs::read_to_string(path).map_err(|e| format!("read HTML: {e}"))?;
    let (mut lines, bg, scripts) = parse_html_card(&html);
    if !scripts.is_empty() {
        match run_js_texts(&scripts) {
            Ok(extra) => {
                for t in extra {
                    if !t.trim().is_empty() {
                        lines.push(HtmlCardLine { text: t.chars().take(300).collect(), color: [255, 255, 255], size_pct: 3.5 });
                    }
                }
            }
            Err(e) => lines.push(HtmlCardLine { text: format!("[JS not run: {e}]"), color: [255, 176, 0], size_pct: 2.5 }),
        }
    }
    if lines.is_empty() {
        lines.push(HtmlCardLine { text: path.file_name().and_then(|n| n.to_str()).unwrap_or("HTML").to_string(), color: [255, 255, 255], size_pct: 4.0 });
    }
    let out = html_card_out_path(path);
    std::fs::create_dir_all(out.parent().unwrap_or(&out)).ok();
    render_html_card(&lines, bg, &out)?;
    Ok(out)
}

/// Load a .js file: run it in Node (DOM stub), render its output texts as a card.
fn load_js_card_file(path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let code = std::fs::read_to_string(path).map_err(|e| format!("read JS: {e}"))?;
    let texts = run_js_texts(&[code])?;
    let mut lines: Vec<HtmlCardLine> = texts.iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| HtmlCardLine { text: t.chars().take(300).collect(), color: [255, 255, 255], size_pct: 3.5 })
        .collect();
    if lines.is_empty() {
        lines.push(HtmlCardLine { text: path.file_name().and_then(|n| n.to_str()).unwrap_or("JS").to_string(), color: [255, 176, 0], size_pct: 3.0 });
    }
    let out = html_card_out_path(path);
    std::fs::create_dir_all(out.parent().unwrap_or(&out)).ok();
    render_html_card(&lines, [18, 18, 26], &out)?;
    Ok(out)
}

/// Load a .css file: render a stylesheet preview card (rules + body colors).
fn load_css_card_file(path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let css = std::fs::read_to_string(path).map_err(|e| format!("read CSS: {e}"))?;
    let rules = parse_css_rules(&css);
    let mut bg: [u8; 3] = [18, 18, 26];
    if let Some((_, d)) = rules.iter().find(|(s, _)| s == "body") {
        if let Some(b) = d.bg { bg = b; }
    }
    let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("style.css").to_string();
    let mut lines = vec![HtmlCardLine { text: fname, color: [247, 201, 72], size_pct: 5.0 }];
    for (sel, d) in rules.iter().take(18) {
        let mut line = sel.clone();
        if let Some(c) = d.color { line.push_str(&format!(" color #{:02x}{:02x}{:02x}", c[0], c[1], c[2])); }
        if let Some(s) = d.size { line.push_str(&format!(" size {:.1}%", s)); }
        if let Some(a) = &d.align { line.push_str(&format!(" align {a}")); }
        lines.push(HtmlCardLine { text: line, color: [230, 230, 230], size_pct: 3.0 });
    }
    let out = html_card_out_path(path);
    std::fs::create_dir_all(out.parent().unwrap_or(&out)).ok();
    render_html_card(&lines, bg, &out)?;
    Ok(out)
}

// ===========================================================================
// GLSL fragment shader support (CPU subset interpreter)
// Supports: float/int/bool/vec2-4, declarations, if/for/while, swizzles,
// constructors, common math builtins, texture2D/texture sampling of the
// source picture, uniforms time/iTime, resolution/iResolution, iMouse,
// iFrame, plus user float uniforms (from effect params), helper functions,
// and ShaderToy-style mainImage. No system GLSL compiler is assumed.
// ===========================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
enum GlslType { Void, Float, Int, Bool, Vec2, Vec3, Vec4, Sampler, Mat2, Mat3, Mat4 }

#[derive(Clone, Debug)]
enum GlslExpr {
    Num(f32),
    Var(String),
    Swizzle(Box<GlslExpr>, String),
    Index(Box<GlslExpr>, Box<GlslExpr>),
    Call(String, Vec<GlslExpr>),
    Unary(String, Box<GlslExpr>),
    Binary(String, Box<GlslExpr>, Box<GlslExpr>),
    Ternary(Box<GlslExpr>, Box<GlslExpr>, Box<GlslExpr>),
    Assign(Box<GlslExpr>, Box<GlslExpr>, Option<String>),
}

#[derive(Clone, Debug)]
enum GlslStmt {
    Decl(GlslType, String, Option<GlslExpr>),
    Expr(GlslExpr),
    If(GlslExpr, Vec<GlslStmt>, Vec<GlslStmt>),
    For(Option<Box<GlslStmt>>, Option<GlslExpr>, Option<GlslExpr>, Vec<GlslStmt>),
    While(GlslExpr, Vec<GlslStmt>),
    Block(Vec<GlslStmt>),
    Return(Option<GlslExpr>),
}

#[derive(Clone, Debug)]
struct GlslFnDef {
    params: Vec<(GlslType, String)>,
    ret: GlslType,
    body: Vec<GlslStmt>,
}

struct GlslProgram {
    uniforms: Vec<(String, GlslType)>,
    fns: std::collections::HashMap<String, GlslFnDef>,
    main: Vec<GlslStmt>,
    shadertoy: bool,
}

#[derive(Clone, Debug)]
enum Tok { Num(f32), Ident(String), Sym(String) }

fn glsl_lex(src: &str) -> Result<Vec<Tok>, String> {
    let mut toks = Vec::new();
    let b = src.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i] as char;
        if c.is_whitespace() { i += 1; continue; }
        if c == '/' && i + 1 < b.len() && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' { i += 1; }
            continue;
        }
        if c == '/' && i + 1 < b.len() && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') { i += 1; }
            i = (i + 2).min(b.len());
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let s = i;
            while i < b.len() && ((b[i] as char).is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            toks.push(Tok::Ident(src[s..i].to_string()));
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < b.len() && (b[i + 1] as char).is_ascii_digit()) {
            let s = i;
            while i < b.len() && ((b[i] as char).is_ascii_digit() || b[i] == b'.' || b[i] == b'e' || b[i] == b'E' || b[i] == b'-' && (b[i - 1] == b'e' || b[i - 1] == b'E')) { i += 1; }
            let text = src[s..i].trim_end_matches(['f', 'F', 'l', 'L']);
            toks.push(Tok::Num(text.parse::<f32>().map_err(|_| format!("bad number {text}"))?));
            continue;
        }
        let two = if i + 1 < b.len() { src[i..i + 2].to_string() } else { String::new() };
        if ["++", "--", "+=", "-=", "*=", "/=", "==", "!=", "<=", ">=", "&&", "||"].contains(&two.as_str()) {
            toks.push(Tok::Sym(two));
            i += 2;
            continue;
        }
        toks.push(Tok::Sym(c.to_string()));
        i += 1;
    }
    Ok(toks)
}

fn glsl_type_of(name: &str) -> Option<GlslType> {
    Some(match name {
        "void" => GlslType::Void,
        "float" => GlslType::Float,
        "int" => GlslType::Int,
        "bool" => GlslType::Bool,
        "vec2" => GlslType::Vec2,
        "vec3" => GlslType::Vec3,
        "vec4" => GlslType::Vec4,
        "sampler2D" | "sampler" => GlslType::Sampler,
        "mat2" => GlslType::Mat2,
        "mat3" => GlslType::Mat3,
        "mat4" => GlslType::Mat4,
        "ivec2" | "uvec2" | "bvec2" => GlslType::Vec2,
        "ivec3" | "uvec3" | "bvec3" => GlslType::Vec3,
        "ivec4" | "uvec4" | "bvec4" => GlslType::Vec4,
        "uint" => GlslType::Int,
        _ => return None,
    })
}

struct GlslParser { toks: Vec<Tok>, pos: usize }

impl GlslParser {
    fn peek(&self) -> Option<&Tok> { self.toks.get(self.pos) }
    fn next(&mut self) -> Option<Tok> { let t = self.toks.get(self.pos).cloned(); if t.is_some() { self.pos += 1; } t }
    fn eof(&self) -> bool { self.pos >= self.toks.len() }
    fn peek_sym(&self, s: &str) -> bool { matches!(self.peek(), Some(Tok::Sym(x)) if x == s) }
    fn peek_ident(&self, s: &str) -> bool { matches!(self.peek(), Some(Tok::Ident(x)) if x == s) }
    fn accept_sym(&mut self, s: &str) -> bool { if self.peek_sym(s) { self.pos += 1; true } else { false } }
    fn accept_ident(&mut self, s: &str) -> bool { if self.peek_ident(s) { self.pos += 1; true } else { false } }
    fn expect_sym(&mut self, s: &str) -> Result<(), String> {
        if self.accept_sym(s) { Ok(()) } else { Err(format!("expected '{s}'")) }
    }
    fn next_ident(&mut self) -> Option<String> {
        match self.next() { Some(Tok::Ident(s)) => Some(s), _ => None }
    }
    fn skip_to_semi(&mut self) {
        let mut depth = 0i32;
        while let Some(t) = self.next() {
            match t {
                Tok::Sym(ref s) if s == "(" || s == "[" || s == "{" => depth += 1,
                Tok::Sym(ref s) if s == ")" || s == "]" || s == "}" => { if depth == 0 { self.pos -= 1; return; } depth -= 1; }
                Tok::Sym(ref s) if s == ";" && depth == 0 => return,
                _ => {}
            }
        }
    }
    fn skip_balanced(&mut self) {
        // current token is an opener already consumed by caller expectations: consume until matching close
        let mut depth = 1i32;
        while depth > 0 {
            match self.next() {
                Some(Tok::Sym(ref s)) if s == "(" || s == "[" || s == "{" => depth += 1,
                Some(Tok::Sym(ref s)) if s == ")" || s == "]" || s == "}" => depth -= 1,
                Some(_) => {}
                None => break,
            }
        }
    }
    fn parse_block(&mut self) -> Result<Vec<GlslStmt>, String> {
        self.expect_sym("{")?;
        let mut out = Vec::new();
        while !self.peek_sym("}") {
            if self.eof() { return Err("unterminated block".into()); }
            out.push(self.parse_stmt()?);
        }
        self.expect_sym("}")?;
        Ok(out)
    }
    fn is_decl_start(&self) -> bool {
        if let Some(Tok::Ident(s)) = self.peek() {
            if glsl_type_of(s).is_none() { return false; }
            // type must be followed by an identifier (variable name), not '(' (constructor call)
            matches!(self.toks.get(self.pos + 1), Some(Tok::Ident(_)))
        } else { false }
    }
    fn parse_decl(&mut self) -> Result<GlslStmt, String> {
        let tyname = self.next_ident().unwrap_or_default();
        let ty = glsl_type_of(&tyname).unwrap_or(GlslType::Float);
        let name = self.next_ident().ok_or("expected variable name")?;
        if self.accept_sym("[") { self.skip_balanced(); }
        let init = if self.accept_sym("=") { Some(self.parse_assign()?) } else { None };
        // extra declarators: skip to ';'
        if self.peek_sym(",") { self.skip_to_semi(); return Ok(GlslStmt::Decl(ty, name, init)); }
        self.expect_sym(";")?;
        Ok(GlslStmt::Decl(ty, name, init))
    }
    fn parse_stmt(&mut self) -> Result<GlslStmt, String> {
        if self.accept_sym("{") {
            self.pos -= 1;
            return Ok(GlslStmt::Block(self.parse_block()?));
        }
        if self.accept_ident("if") {
            self.expect_sym("(")?;
            let cond = self.parse_assign()?;
            self.expect_sym(")")?;
            let then = self.parse_stmt_or_block()?;
            let els = if self.accept_ident("else") { self.parse_stmt_or_block()? } else { Vec::new() };
            return Ok(GlslStmt::If(cond, then, els));
        }
        if self.accept_ident("for") {
            self.expect_sym("(")?;
            let init = if self.accept_sym(";") { None } else if self.is_decl_start() { Some(Box::new(self.parse_decl()?)) } else {
                let e = self.parse_assign()?;
                self.expect_sym(";")?;
                Some(Box::new(GlslStmt::Expr(e)))
            };
            let cond = if self.peek_sym(";") { None } else { Some(self.parse_assign()?) };
            self.expect_sym(";")?;
            let incr = if self.peek_sym(")") { None } else { Some(self.parse_assign()?) };
            self.expect_sym(")")?;
            let body = self.parse_stmt_or_block()?;
            return Ok(GlslStmt::For(init, cond, incr, body));
        }
        if self.accept_ident("while") {
            self.expect_sym("(")?;
            let cond = self.parse_assign()?;
            self.expect_sym(")")?;
            let body = self.parse_stmt_or_block()?;
            return Ok(GlslStmt::While(cond, body));
        }
        if self.accept_ident("return") {
            let v = if self.accept_sym(";") { None } else { let e = self.parse_assign()?; self.expect_sym(";")?; Some(e) };
            return Ok(GlslStmt::Return(v));
        }
        if self.accept_sym(";") { return Ok(GlslStmt::Block(Vec::new())); }
        if self.is_decl_start() { return self.parse_decl(); }
        let e = self.parse_assign()?;
        self.expect_sym(";")?;
        Ok(GlslStmt::Expr(e))
    }
    fn parse_stmt_or_block(&mut self) -> Result<Vec<GlslStmt>, String> {
        if self.peek_sym("{") { self.parse_block() } else { Ok(vec![self.parse_stmt()?]) }
    }
    fn parse_assign(&mut self) -> Result<GlslExpr, String> {
        let target = self.parse_ternary()?;
        for op in ["+=", "-=", "*=", "/="] {
            if self.accept_sym(op) {
                let v = self.parse_assign()?;
                return Ok(GlslExpr::Assign(Box::new(target), Box::new(v), Some(op[..1].to_string())));
            }
        }
        if self.accept_sym("=") {
            let v = self.parse_assign()?;
            return Ok(GlslExpr::Assign(Box::new(target), Box::new(v), None));
        }
        Ok(target)
    }
    fn parse_ternary(&mut self) -> Result<GlslExpr, String> {
        let cond = self.parse_binary(0)?;
        if self.accept_sym("?") {
            let a = self.parse_assign()?;
            self.expect_sym(":")?;
            let b = self.parse_ternary()?;
            return Ok(GlslExpr::Ternary(Box::new(cond), Box::new(a), Box::new(b)));
        }
        Ok(cond)
    }
    fn parse_binary(&mut self, level: usize) -> Result<GlslExpr, String> {
        const LEVELS: &[&[&str]] = &[
            &["||"],
            &["&&"],
            &["==", "!="],
            &["<", ">", "<=", ">="],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        if level >= LEVELS.len() { return self.parse_unary(); }
        let mut lhs = self.parse_binary(level + 1)?;
        loop {
            let op = match self.peek() {
                Some(Tok::Sym(s)) if LEVELS[level].contains(&s.as_str()) => s.clone(),
                _ => break,
            };
            self.next();
            let rhs = self.parse_binary(level + 1)?;
            lhs = GlslExpr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_unary(&mut self) -> Result<GlslExpr, String> {
        for op in ["-", "!", "++", "--"] {
            if self.accept_sym(op) {
                let e = self.parse_unary()?;
                return Ok(GlslExpr::Unary(op.to_string(), Box::new(e)));
            }
        }
        self.parse_postfix()
    }
    fn parse_postfix(&mut self) -> Result<GlslExpr, String> {
        let mut e = self.parse_primary()?;
        loop {
            if self.accept_sym(".") {
                let sw = self.next_ident().ok_or("expected swizzle after '.'")?;
                e = GlslExpr::Swizzle(Box::new(e), sw);
                continue;
            }
            if self.accept_sym("[") {
                let idx = self.parse_assign()?;
                self.expect_sym("]")?;
                e = GlslExpr::Index(Box::new(e), Box::new(idx));
                continue;
            }
            if self.accept_sym("++") { e = GlslExpr::Unary("post++".into(), Box::new(e)); continue; }
            if self.accept_sym("--") { e = GlslExpr::Unary("post--".into(), Box::new(e)); continue; }
            break;
        }
        Ok(e)
    }
    fn parse_primary(&mut self) -> Result<GlslExpr, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(GlslExpr::Num(n)),
            Some(Tok::Ident(name)) => {
                if name == "true" { return Ok(GlslExpr::Call("bool".into(), vec![GlslExpr::Num(1.0)])); }
                if name == "false" { return Ok(GlslExpr::Call("bool".into(), vec![GlslExpr::Num(0.0)])); }
                if self.accept_sym("(") {
                    let mut args = Vec::new();
                    if !self.accept_sym(")") {
                        loop {
                            args.push(self.parse_assign()?);
                            if self.accept_sym(",") { continue; }
                            self.expect_sym(")")?;
                            break;
                        }
                    }
                    Ok(GlslExpr::Call(name, args))
                } else {
                    Ok(GlslExpr::Var(name))
                }
            }
            Some(Tok::Sym(ref s)) if s == "(" => {
                let e = self.parse_assign()?;
                self.expect_sym(")")?;
                Ok(e)
            }
            other => Err(format!("unexpected token {other:?}")),
        }
    }
}

fn parse_glsl(src: &str) -> Result<GlslProgram, String> {
    // Strip preprocessor lines (#version, #define, … are unsupported).
    let cleaned: String = src.lines().filter(|l| !l.trim_start().starts_with('#')).collect::<Vec<_>>().join("\n");
    let toks = glsl_lex(&cleaned)?;
    let mut p = GlslParser { toks, pos: 0 };
    let mut prog = GlslProgram { uniforms: Vec::new(), fns: std::collections::HashMap::new(), main: Vec::new(), shadertoy: false };
    while !p.eof() {
        if p.accept_ident("precision") { p.skip_to_semi(); continue; }
        let mut is_uniform = false;
        loop {
            if p.accept_ident("uniform") { is_uniform = true; continue; }
            if p.peek_ident("in") || p.peek_ident("out") || p.peek_ident("inout") || p.peek_ident("const") || p.peek_ident("highp") || p.peek_ident("mediump") || p.peek_ident("lowp") || p.peek_ident("attribute") || p.peek_ident("varying") {
                p.next();
                continue;
            }
            if p.peek_ident("layout") {
                p.next();
                if p.accept_sym("(") { p.skip_balanced(); }
                continue;
            }
            break;
        }
        let Some(ty) = (match p.peek() { Some(Tok::Ident(s)) => glsl_type_of(s), _ => None }) else {
            p.next();
            continue;
        };
        p.next();
        let Some(name) = p.next_ident() else { p.skip_to_semi(); continue; };
        if p.accept_sym("(") {
            let mut params: Vec<(GlslType, String)> = Vec::new();
            if !p.accept_sym(")") {
                loop {
                    while p.peek_ident("in") || p.peek_ident("out") || p.peek_ident("inout") || p.peek_ident("const") { p.next(); }
                    let pty = match p.peek() { Some(Tok::Ident(s)) => glsl_type_of(s).unwrap_or(GlslType::Float), _ => GlslType::Float };
                    if matches!(p.peek(), Some(Tok::Ident(s)) if glsl_type_of(s).is_some()) { p.next(); }
                    let pname = p.next_ident().unwrap_or_else(|| format!("_a{}", params.len()));
                    if p.accept_sym("[") { p.skip_balanced(); }
                    params.push((pty, pname));
                    if p.accept_sym(",") { continue; }
                    p.expect_sym(")")?;
                    break;
                }
            }
            if p.accept_sym(";") { continue; }
            let body = p.parse_block()?;
            if name == "main" {
                prog.main = body;
            } else if name == "mainImage" {
                prog.main = body;
                prog.shadertoy = true;
            } else {
                prog.fns.insert(name, GlslFnDef { params, ret: ty, body });
            }
        } else {
            if is_uniform && ty != GlslType::Sampler {
                prog.uniforms.push((name.clone(), ty));
            }
            if p.peek_sym("[") { p.next(); p.skip_balanced(); }
            p.skip_to_semi();
        }
    }
    if prog.main.is_empty() { return Err("no main() or mainImage() found".into()); }
    Ok(prog)
}

#[derive(Clone, Debug)]
enum GlslValue { F(f32), I(i32), B(bool), V2([f32; 2]), V3([f32; 3]), V4([f32; 4]), M([f32; 16], usize) }

impl GlslValue {
    fn zero(ty: GlslType) -> Self {
        match ty {
            GlslType::Int => GlslValue::I(0),
            GlslType::Bool => GlslValue::B(false),
            GlslType::Vec2 => GlslValue::V2([0.0; 2]),
            GlslType::Vec3 => GlslValue::V3([0.0; 3]),
            GlslType::Vec4 => GlslValue::V4([0.0; 4]),
            GlslType::Mat2 => GlslValue::M([0.0; 16], 2),
            GlslType::Mat3 => GlslValue::M([0.0; 16], 3),
            GlslType::Mat4 => GlslValue::M([0.0; 16], 4),
            _ => GlslValue::F(0.0),
        }
    }
    fn comps(&self) -> Vec<f32> {
        match self {
            GlslValue::F(v) => vec![*v],
            GlslValue::I(v) => vec![*v as f32],
            GlslValue::B(v) => vec![if *v { 1.0 } else { 0.0 }],
            GlslValue::V2(v) => v.to_vec(),
            GlslValue::V3(v) => v.to_vec(),
            GlslValue::V4(v) => v.to_vec(),
            GlslValue::M(m, d) => m[..d * d].to_vec(),
        }
    }
    fn from_comps(n: usize, mut c: Vec<f32>) -> Self {
        c.resize(n, 0.0);
        match n {
            1 => GlslValue::F(c[0]),
            2 => GlslValue::V2([c[0], c[1]]),
            3 => GlslValue::V3([c[0], c[1], c[2]]),
            _ => GlslValue::V4([c[0], c[1], c[2], c[3]]),
        }
    }
    fn len(&self) -> usize {
        match self { GlslValue::V2(_) => 2, GlslValue::V3(_) => 3, GlslValue::V4(_) => 4, GlslValue::M(_, d) => d * d, _ => 1 }
    }
    fn from_mat(dim: usize, mut c: Vec<f32>) -> Self {
        if c.len() == 1 {
            let v = c[0];
            c = vec![0.0; dim * dim];
            for i in 0..dim { c[i * dim + i] = v; }
            let mut m = [0.0f32; 16];
            m[..c.len()].copy_from_slice(&c);
            return GlslValue::M(m, dim);
        }
        c.resize(dim * dim, 0.0);
        let mut m = [0.0f32; 16];
        m[..c.len()].copy_from_slice(&c);
        GlslValue::M(m, dim)
    }
    fn truthy(&self) -> bool {
        match self {
            GlslValue::B(b) => *b,
            GlslValue::I(i) => *i != 0,
            _ => self.comps().first().copied().unwrap_or(0.0) != 0.0,
        }
    }
    fn as_f32(&self) -> f32 { self.comps().first().copied().unwrap_or(0.0) }
    fn as_i32(&self) -> i32 { self.as_f32() as i32 }
    fn convert(&self, ty: GlslType) -> Self {
        match ty {
            GlslType::Float => GlslValue::F(self.as_f32()),
            GlslType::Int => GlslValue::I(self.as_i32()),
            GlslType::Bool => GlslValue::B(self.truthy()),
            GlslType::Vec2 => GlslValue::from_comps(2, self.comps()),
            GlslType::Vec3 => GlslValue::from_comps(3, self.comps()),
            GlslType::Vec4 => GlslValue::from_comps(4, self.comps()),
            GlslType::Mat2 => GlslValue::from_mat(2, self.comps()),
            GlslType::Mat3 => GlslValue::from_mat(3, self.comps()),
            GlslType::Mat4 => GlslValue::from_mat(4, self.comps()),
            _ => self.clone(),
        }
    }
}

struct GlslCtx<'a> {
    src: &'a [[f32; 3]],
    w: usize,
    h: usize,
    prog: &'a GlslProgram,
    steps: std::cell::Cell<usize>,
}

fn glsl_step(ctx: &GlslCtx) -> Result<(), String> {
    let n = ctx.steps.get().saturating_sub(1);
    ctx.steps.set(n);
    if n == 0 { Err("shader step budget exceeded".into()) } else { Ok(()) }
}

fn glsl_map1(a: &GlslValue, f: impl Fn(f32) -> f32) -> GlslValue {
    let n = a.len();
    GlslValue::from_comps(n, a.comps().iter().map(|v| f(*v)).collect())
}
fn glsl_map2(a: &GlslValue, b: &GlslValue, f: impl Fn(f32, f32) -> f32) -> GlslValue {
    let n = a.len().max(b.len());
    let (ca, cb) = (a.comps(), b.comps());
    GlslValue::from_comps(n, (0..n).map(|i| f(ca[i % ca.len()], cb[i % cb.len()])).collect())
}
fn glsl_map3(a: &GlslValue, b: &GlslValue, c: &GlslValue, f: impl Fn(f32, f32, f32) -> f32) -> GlslValue {
    let n = a.len().max(b.len()).max(c.len());
    let (ca, cb, cc) = (a.comps(), b.comps(), c.comps());
    GlslValue::from_comps(n, (0..n).map(|i| f(ca[i % ca.len()], cb[i % cb.len()], cc[i % cc.len()])).collect())
}

fn glsl_sample(ctx: &GlslCtx, uv: [f32; 2]) -> [f32; 4] {
    if ctx.w == 0 || ctx.h == 0 { return [0.0, 0.0, 0.0, 1.0]; }
    let px = (uv[0] * ctx.w as f32 - 0.5).clamp(0.0, (ctx.w - 1) as f32);
    let py = ((1.0 - uv[1]) * ctx.h as f32 - 0.5).clamp(0.0, (ctx.h - 1) as f32);
    let x0 = px.floor() as usize;
    let y0 = py.floor() as usize;
    let x1 = (x0 + 1).min(ctx.w - 1);
    let y1 = (y0 + 1).min(ctx.h - 1);
    let (fx, fy) = (px - x0 as f32, py - y0 as f32);
    let at = |x: usize, y: usize| ctx.src[y * ctx.w + x];
    let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    [
        (a[0] + (b[0] - a[0]) * fx) * (1.0 - fy) + (c[0] + (d[0] - c[0]) * fx) * fy,
        (a[1] + (b[1] - a[1]) * fx) * (1.0 - fy) + (c[1] + (d[1] - c[1]) * fx) * fy,
        (a[2] + (b[2] - a[2]) * fx) * (1.0 - fy) + (c[2] + (d[2] - c[2]) * fx) * fy,
        1.0,
    ]
}

fn glsl_assign(env: &mut std::collections::HashMap<String, GlslValue>, target: &GlslExpr, value: GlslValue, op: &Option<String>, ctx: &GlslCtx) -> Result<GlslValue, String> {
    match target {
        GlslExpr::Var(name) => {
            let new = match op {
                None => value,
                Some(o) => {
                    let cur = env.get(name).cloned().unwrap_or(GlslValue::F(0.0));
                    glsl_binary(&o[..1], &cur, &value)?
                }
            };
            env.insert(name.clone(), new.clone());
            Ok(new)
        }
        GlslExpr::Swizzle(base, sw) => {
            if let GlslExpr::Var(name) = &**base {
                let cur = env.get(name).cloned().ok_or("unbound swizzle base")?;
                let mut comps = cur.comps();
                let vals = value.comps();
                for (i, ch) in sw.chars().enumerate() {
                    let idx = match ch { 'x' | 'r' | 's' => 0, 'y' | 'g' | 't' => 1, 'z' | 'b' | 'p' => 2, 'w' | 'a' | 'q' => 3, _ => continue };
                    if idx < comps.len() { comps[idx] = vals.get(i % vals.len().max(1)).copied().unwrap_or(0.0); }
                }
                let new = GlslValue::from_comps(cur.len(), comps);
                env.insert(name.clone(), new.clone());
                Ok(new)
            } else { Err("unsupported swizzle assignment target".into()) }
        }
        GlslExpr::Index(base, idx_e) => {
            if let GlslExpr::Var(name) = &**base {
                let idx = glsl_eval(idx_e, env, ctx, 0)?.as_i32() as usize;
                let cur = env.get(name).cloned().ok_or("unbound index base")?;
                let mut comps = cur.comps();
                if idx >= comps.len() { return Err("index out of range".into()); }
                comps[idx] = value.as_f32();
                let new = GlslValue::from_comps(cur.len(), comps);
                env.insert(name.clone(), new.clone());
                Ok(new)
            } else { Err("unsupported index assignment target".into()) }
        }
        _ => Err("invalid assignment target".into()),
    }
}

fn glsl_mat_mul(a: &GlslValue, b: &GlslValue) -> Option<GlslValue> {
    match (a, b) {
        (GlslValue::M(m, d), GlslValue::M(n, d2)) if d == d2 => {
            let d = *d;
            let mut out = [0.0f32; 16];
            for col in 0..d {
                for row in 0..d {
                    out[col * d + row] = (0..d).map(|k| m[k * d + row] * n[col * d + k]).sum();
                }
            }
            Some(GlslValue::M(out, d))
        }
        (GlslValue::M(m, d), v) if v.len() == *d => {
            let vc = v.comps();
            let mut out = [0.0f32; 4];
            for row in 0..*d {
                out[row] = (0..*d).map(|k| m[k * d + row] * vc[k]).sum();
            }
            Some(GlslValue::from_comps(*d, out[..*d].to_vec()))
        }
        (v, GlslValue::M(m, d)) if v.len() == *d => {
            let vc = v.comps();
            let mut out = [0.0f32; 4];
            for col in 0..*d {
                out[col] = (0..*d).map(|k| vc[k] * m[col * d + k]).sum();
            }
            Some(GlslValue::from_comps(*d, out[..*d].to_vec()))
        }
        (GlslValue::M(m, d), GlslValue::F(s)) => {
            let mut out = *m;
            for e in out[..d * d].iter_mut() { *e *= s; }
            Some(GlslValue::M(out, *d))
        }
        (GlslValue::F(s), GlslValue::M(m, d)) => {
            let mut out = *m;
            for e in out[..d * d].iter_mut() { *e *= s; }
            Some(GlslValue::M(out, *d))
        }
        _ => None,
    }
}

fn glsl_binary(op: &str, a: &GlslValue, b: &GlslValue) -> Result<GlslValue, String> {
    if op == "*" {
        if let Some(r) = glsl_mat_mul(a, b) { return Ok(r); }
    }
    match op {
        "&&" => return Ok(GlslValue::B(a.truthy() && b.truthy())),
        "||" => return Ok(GlslValue::B(a.truthy() || b.truthy())),
        "==" | "!=" | "<" | ">" | "<=" | ">=" => {
            if a.len() == 1 && b.len() == 1 {
                let (x, y) = (a.as_f32(), b.as_f32());
                let r = match op { "==" => x == y, "!=" => x != y, "<" => x < y, ">" => x > y, "<=" => x <= y, _ => x >= y };
                return Ok(GlslValue::B(r));
            }
            let n = a.len().max(b.len());
            let (ca, cb) = (a.comps(), b.comps());
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let (x, y) = (ca[i % ca.len()], cb[i % cb.len()]);
                out.push(if match op { "==" => x == y, "!=" => x != y, "<" => x < y, ">" => x > y, "<=" => x <= y, _ => x >= y } { 1.0 } else { 0.0 });
            }
            return Ok(GlslValue::from_comps(n, out));
        }
        _ => {}
    }
    if let (GlslValue::I(x), GlslValue::I(y)) = (a, b) {
        let r = match op {
            "+" => x + y, "-" => x - y, "*" => x * y,
            "/" => { if *y == 0 { return Err("division by zero".into()); } x / y }
            "%" => { if *y == 0 { return Err("modulo by zero".into()); } x % y }
            _ => return Err(format!("unsupported op {op}")),
        };
        return Ok(GlslValue::I(r));
    }
    Ok(glsl_map2(a, b, |x, y| match op {
        "+" => x + y, "-" => x - y, "*" => x * y,
        "/" => x / y,
        "%" => x - (x / y).floor() * y,
        _ => 0.0,
    }))
}

fn glsl_call(name: &str, arg_exprs: &[GlslExpr], env: &mut std::collections::HashMap<String, GlslValue>, ctx: &GlslCtx, depth: usize) -> Result<GlslValue, String> {
    if depth > 32 { return Err("shader call depth exceeded".into()); }
    // Texture sampling (first arg is a sampler: not evaluated).
    if matches!(name, "texture2D" | "texture" | "textureLod" | "textureProj") {
        let uv = arg_exprs.get(1).ok_or("texture needs uv")?;
        let uvv = glsl_eval(uv, env, ctx, depth)?;
        let c = uvv.comps();
        let uv2 = [c.first().copied().unwrap_or(0.0), c.get(1).copied().unwrap_or(0.0)];
        let s = glsl_sample(ctx, uv2);
        return Ok(GlslValue::V4(s));
    }
    if matches!(name, "texelFetch") {
        let coord = glsl_eval(arg_exprs.get(1).ok_or("texelFetch needs coord")?, env, ctx, depth)?;
        let cc = coord.comps();
        let x = (cc.first().copied().unwrap_or(0.0) as i32).clamp(0, ctx.w as i32 - 1) as usize;
        let yy = (cc.get(1).copied().unwrap_or(0.0) as i32).clamp(0, ctx.h as i32 - 1) as usize;
        let y = ctx.h - 1 - yy.min(ctx.h - 1);
        let p = ctx.src[y * ctx.w + x];
        return Ok(GlslValue::V4([p[0], p[1], p[2], 1.0]));
    }
    let mut args: Vec<GlslValue> = Vec::with_capacity(arg_exprs.len());
    for a in arg_exprs { args.push(glsl_eval(a, env, ctx, depth)?); }
    let arg = |i: usize| args.get(i).cloned().unwrap_or(GlslValue::F(0.0));
    if name == "textureSize" {
        return Ok(GlslValue::V2([ctx.w as f32, ctx.h as f32]));
    }
    // Constructors & conversions.
    match name {
        "mat2" | "mat3" | "mat4" => {
            let d = match name { "mat2" => 2, "mat3" => 3, _ => 4 };
            let mut comps: Vec<f32> = Vec::new();
            for a in &args { comps.extend(a.comps()); }
            return Ok(GlslValue::from_mat(d, comps));
        }
        "vec2" | "vec3" | "vec4" => {
            let n = match name { "vec2" => 2, "vec3" => 3, _ => 4 };
            let mut comps: Vec<f32> = Vec::new();
            for a in &args { comps.extend(a.comps()); }
            return Ok(GlslValue::from_comps(n, comps));
        }
        "float" => return Ok(GlslValue::F(arg(0).as_f32())),
        "int" => return Ok(GlslValue::I(arg(0).as_i32())),
        "bool" => return Ok(GlslValue::B(arg(0).truthy())),
        _ => {}
    }
    // User functions.
    if let Some(def) = ctx.prog.fns.get(name) {
        let mut local = env.clone();
        for ((_, pname), aval) in def.params.iter().zip(args.iter()) {
            local.insert(pname.clone(), aval.clone());
        }
        let ret = glsl_exec_block(&def.body, &mut local, ctx, depth + 1)?;
        return Ok(ret.unwrap_or_else(|| GlslValue::zero(def.ret)));
    }
    // Builtins.
    let a0 = arg(0);
    let a1 = arg(1);
    let a2 = arg(2);
    Ok(match name {
        "sin" => glsl_map1(&a0, f32::sin),
        "cos" => glsl_map1(&a0, f32::cos),
        "tan" => glsl_map1(&a0, f32::tan),
        "asin" => glsl_map1(&a0, f32::asin),
        "acos" => glsl_map1(&a0, f32::acos),
        "atan" => if args.len() >= 2 { glsl_map2(&a0, &a1, f32::atan2) } else { glsl_map1(&a0, f32::atan) },
        "sinh" => glsl_map1(&a0, f32::sinh),
        "cosh" => glsl_map1(&a0, f32::cosh),
        "tanh" => glsl_map1(&a0, f32::tanh),
        "exp" => glsl_map1(&a0, f32::exp),
        "exp2" => glsl_map1(&a0, f32::exp2),
        "log" => glsl_map1(&a0, f32::ln),
        "log2" => glsl_map1(&a0, f32::log2),
        "sqrt" => glsl_map1(&a0, f32::sqrt),
        "inversesqrt" => glsl_map1(&a0, |v| 1.0 / v.sqrt()),
        "abs" => glsl_map1(&a0, f32::abs),
        "sign" => glsl_map1(&a0, |v| v.signum()),
        "floor" => glsl_map1(&a0, f32::floor),
        "ceil" => glsl_map1(&a0, f32::ceil),
        "round" => glsl_map1(&a0, f32::round),
        "trunc" => glsl_map1(&a0, f32::trunc),
        "fract" => glsl_map1(&a0, |v| v - v.floor()),
        "radians" => glsl_map1(&a0, f32::to_radians),
        "degrees" => glsl_map1(&a0, f32::to_degrees),
        "pow" => glsl_map2(&a0, &a1, f32::powf),
        "mod" => glsl_map2(&a0, &a1, |x, y| x - (x / y).floor() * y),
        "min" => glsl_map2(&a0, &a1, f32::min),
        "max" => glsl_map2(&a0, &a1, f32::max),
        "length" => GlslValue::F(a0.comps().iter().map(|v| v * v).sum::<f32>().sqrt()),
        "distance" => {
            let (ca, cb) = (a0.comps(), a1.comps());
            let n = ca.len().max(cb.len());
            GlslValue::F((0..n).map(|i| { let d = ca[i % ca.len()] - cb[i % cb.len()]; d * d }).sum::<f32>().sqrt())
        }
        "dot" => {
            let (ca, cb) = (a0.comps(), a1.comps());
            GlslValue::F(ca.iter().zip(cb.iter()).map(|(x, y)| x * y).sum())
        }
        "cross" => {
            let (x, y) = (a0.comps(), a1.comps());
            let g = |v: &Vec<f32>, i: usize| v.get(i).copied().unwrap_or(0.0);
            GlslValue::V3([g(&x, 1) * g(&y, 2) - g(&x, 2) * g(&y, 1), g(&x, 2) * g(&y, 0) - g(&x, 0) * g(&y, 2), g(&x, 0) * g(&y, 1) - g(&x, 1) * g(&y, 0)])
        }
        "normalize" => {
            let l = a0.comps().iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-12);
            glsl_map1(&a0, |v| v / l)
        }
        "reflect" => {
            let ca = a0.comps();
            let cn = a1.comps();
            let dot: f32 = ca.iter().zip(cn.iter()).map(|(x, y)| x * y).sum();
            let n = a0.len();
            GlslValue::from_comps(n, ca.iter().enumerate().map(|(i, v)| v - 2.0 * dot * cn[i % cn.len()]).collect())
        }
        "clamp" => glsl_map3(&a0, &a1, &a2, |x, lo, hi| x.clamp(lo.min(hi), hi.max(lo))),
        "mix" => glsl_map3(&a0, &a1, &a2, |x, y, t| x + (y - x) * t),
        "step" => glsl_map2(&a0, &a1, |edge, x| if x < edge { 0.0 } else { 1.0 }),
        "smoothstep" => glsl_map3(&a0, &a1, &a2, |e0, e1, x| {
            let t = ((x - e0) / (e1 - e0).max(1e-9)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }),
        _ => return Err(format!("unsupported GLSL function {name}")),
    })
}

fn glsl_eval(e: &GlslExpr, env: &mut std::collections::HashMap<String, GlslValue>, ctx: &GlslCtx, depth: usize) -> Result<GlslValue, String> {
    glsl_step(ctx)?;
    match e {
        GlslExpr::Num(n) => Ok(GlslValue::F(*n)),
        GlslExpr::Var(name) => env.get(name).cloned().ok_or_else(|| format!("unbound variable {name}")),
        GlslExpr::Swizzle(base, sw) => {
            let b = glsl_eval(base, env, ctx, depth)?;
            let comps = b.comps();
            let picked: Vec<f32> = sw.chars().map(|ch| {
                let idx = match ch { 'x' | 'r' | 's' => 0, 'y' | 'g' | 't' => 1, 'z' | 'b' | 'p' => 2, 'w' | 'a' | 'q' => 3, _ => 0 };
                comps.get(idx).copied().unwrap_or(0.0)
            }).collect();
            Ok(GlslValue::from_comps(picked.len().max(1), picked))
        }
        GlslExpr::Index(base, idx) => {
            let b = glsl_eval(base, env, ctx, depth)?;
            let i = glsl_eval(idx, env, ctx, depth)?.as_i32() as usize;
            if let GlslValue::M(m, d) = &b {
                // Matrix indexing yields a column vector.
                if i >= *d { return Err("matrix index out of range".into()); }
                return Ok(GlslValue::from_comps(*d, m[i * d..i * d + d].to_vec()));
            }
            let comps = b.comps();
            Ok(GlslValue::F(comps.get(i).copied().unwrap_or(0.0)))
        }
        GlslExpr::Call(name, args) => glsl_call(name, args, env, ctx, depth),
        GlslExpr::Unary(op, inner) => {
            match op.as_str() {
                "post++" | "post--" => {
                    let old = glsl_eval(inner, env, ctx, depth)?;
                    let bop = if op == "post++" { "+" } else { "-" };
                    let new_v = glsl_binary(bop, &old, &GlslValue::F(1.0))?;
                    glsl_assign(env, inner, new_v, &None, ctx)?;
                    Ok(old)
                }
                "++" | "--" => {
                    let old = glsl_eval(inner, env, ctx, depth)?;
                    let bop = if op == "++" { "+" } else { "-" };
                    let new_v = glsl_binary(bop, &old, &GlslValue::F(1.0))?;
                    glsl_assign(env, inner, new_v.clone(), &None, ctx)?;
                    Ok(new_v)
                }
                "!" => {
                    let v = glsl_eval(inner, env, ctx, depth)?;
                    Ok(match v { GlslValue::B(b) => GlslValue::B(!b), other => glsl_map1(&other, |x| if x != 0.0 { 0.0 } else { 1.0 }) })
                }
                _ => {
                    let v = glsl_eval(inner, env, ctx, depth)?;
                    Ok(match v {
                        GlslValue::I(i) => GlslValue::I(-i),
                        other => glsl_map1(&other, |x| -x),
                    })
                }
            }
        }
        GlslExpr::Binary(op, a, b) => {
            let va = glsl_eval(a, env, ctx, depth)?;
            let vb = glsl_eval(b, env, ctx, depth)?;
            glsl_binary(op, &va, &vb)
        }
        GlslExpr::Ternary(c, a, b) => {
            let cv = glsl_eval(c, env, ctx, depth)?;
            if cv.truthy() { glsl_eval(a, env, ctx, depth) } else { glsl_eval(b, env, ctx, depth) }
        }
        GlslExpr::Assign(target, value, op) => {
            let v = glsl_eval(value, env, ctx, depth)?;
            glsl_assign(env, target, v, op, ctx)
        }
    }
}

fn glsl_exec_block(stmts: &[GlslStmt], env: &mut std::collections::HashMap<String, GlslValue>, ctx: &GlslCtx, depth: usize) -> Result<Option<GlslValue>, String> {
    for s in stmts {
        glsl_step(ctx)?;
        match s {
            GlslStmt::Decl(ty, name, init) => {
                let v = match init {
                    Some(e) => glsl_eval(e, env, ctx, depth)?.convert(*ty),
                    None => GlslValue::zero(*ty),
                };
                env.insert(name.clone(), v);
            }
            GlslStmt::Expr(e) => { glsl_eval(e, env, ctx, depth)?; }
            GlslStmt::Block(inner) => {
                if let Some(r) = glsl_exec_block(inner, env, ctx, depth)? { return Ok(Some(r)); }
            }
            GlslStmt::If(cond, then_b, else_b) => {
                let c = glsl_eval(cond, env, ctx, depth)?;
                let branch = if c.truthy() { then_b } else { else_b };
                if let Some(r) = glsl_exec_block(branch, env, ctx, depth)? { return Ok(Some(r)); }
            }
            GlslStmt::For(init, cond, incr, body) => {
                if let Some(i) = init { glsl_exec_block(&[ (**i).clone() ], env, ctx, depth)?; }
                let mut guard = 0usize;
                loop {
                    guard += 1;
                    if guard > 100_000 { return Err("loop iteration budget exceeded".into()); }
                    let go = match cond {
                        None => true,
                        Some(c) => glsl_eval(c, env, ctx, depth)?.truthy(),
                    };
                    if !go { break; }
                    if let Some(r) = glsl_exec_block(body, env, ctx, depth)? { return Ok(Some(r)); }
                    if let Some(inc) = incr { glsl_eval(inc, env, ctx, depth)?; }
                }
            }
            GlslStmt::While(cond, body) => {
                let mut guard = 0usize;
                loop {
                    guard += 1;
                    if guard > 100_000 { return Err("loop iteration budget exceeded".into()); }
                    if !glsl_eval(cond, env, ctx, depth)?.truthy() { break; }
                    if let Some(r) = glsl_exec_block(body, env, ctx, depth)? { return Ok(Some(r)); }
                }
            }
            GlslStmt::Return(v) => {
                let val = match v { Some(e) => Some(glsl_eval(e, env, ctx, depth)?), None => None };
                return Ok(val);
            }
        }
    }
    Ok(None)
}

/// Evaluate a parsed GLSL fragment shader over `src` (straight RGB, rows top-down).
fn eval_glsl_render(
    prog: &GlslProgram,
    src: &[[f32; 3]],
    w: usize,
    h: usize,
    time: f32,
    fps: f64,
    uniform_vals: &[(String, f32)],
) -> Option<Vec<[f32; 3]>> {
    if w == 0 || h == 0 || src.len() != w * h { return None; }
    let mut base: std::collections::HashMap<String, GlslValue> = std::collections::HashMap::new();
    for (name, ty) in &prog.uniforms {
        base.insert(name.clone(), GlslValue::zero(*ty));
    }
    base.insert("time".into(), GlslValue::F(time));
    base.insert("iTime".into(), GlslValue::F(time));
    base.insert("resolution".into(), GlslValue::V2([w as f32, h as f32]));
    base.insert("iResolution".into(), GlslValue::V3([w as f32, h as f32, 1.0]));
    base.insert("iMouse".into(), GlslValue::V4([w as f32 / 2.0, h as f32 / 2.0, 0.0, 0.0]));
    let frame_i = (time as f64 * fps.max(1.0)) as i32;
    base.insert("iFrame".into(), GlslValue::I(frame_i));
    base.insert("frame".into(), GlslValue::I(frame_i));
    for (n, v) in uniform_vals {
        base.insert(n.clone(), GlslValue::F(*v));
    }
    let ctx = GlslCtx { src, w, h, prog, steps: std::cell::Cell::new(300_000_000) };
    let mut out: Vec<[f32; 3]> = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let mut env = base.clone();
            env.insert("gl_FragCoord".into(), GlslValue::V4([x as f32 + 0.5, (h - 1 - y) as f32 + 0.5, 0.0, 1.0]));
            env.insert("gl_FragColor".into(), GlslValue::V4([0.0, 0.0, 0.0, 1.0]));
            if prog.shadertoy {
                env.insert("fragColor".into(), GlslValue::V4([0.0, 0.0, 0.0, 1.0]));
                env.insert("fragCoord".into(), GlslValue::V2([x as f32 + 0.5, (h - 1 - y) as f32 + 0.5]));
            }
            ctx.steps.set(300_000_000);
            if glsl_exec_block(&prog.main, &mut env, &ctx, 0).is_err() { return None; }
            let key = if prog.shadertoy { "fragColor" } else { "gl_FragColor" };
            let c = env.get(key)?.comps();
            out.push([c.first().copied().unwrap_or(0.0), c.get(1).copied().unwrap_or(0.0), c.get(2).copied().unwrap_or(0.0)]);
        }
    }
    Some(out)
}

/// Effect browser categories (shared by the FX browser and Video FX tab).
/// "All" includes Core 25 + the full catalog + Third Party plug-ins.
const FX_CATEGORIES: &[&str] = &[
    "All", "Core 25", "Color & ACES", "Blur & Sharpen", "Light & Glow",
    "Warp & 3D", "Stylize & Retro", "Key & Mask", "Transitions (GLSL)",
    "Generators", "Third Party",
];

/// Whether a catalog entry belongs to category `cat` ("All" matches everything;
/// "Core 25"/"Third Party" are handled by their own entry groups in callers).
fn fx_cat_matches(cat: &str, def_category: &str) -> bool {
    cat == "All" || def_category == cat
}

fn load_embedded_png(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    Some(ctx.load_texture(name, image, egui::TextureOptions::default()))
}

/// Rasterize an SVG icon to RGBA pixels at `px`×`px` (fit, centered,
/// un-premultiplied). Pure CPU (usvg + resvg + tiny-skia); None on failure.
fn rasterize_svg_pixels(svg: &[u8], px: u32) -> Option<(u32, u32, Vec<u8>)> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = (px as f32 / size.width()).min(px as f32 / size.height());
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let mut transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    transform.tx = (px as f32 - size.width() * scale) * 0.5;
    transform.ty = (px as f32 - size.height() * scale) * 0.5;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut data = pixmap.data().to_vec();
    // tiny-skia stores premultiplied alpha; egui wants unmultiplied.
    for p in data.chunks_exact_mut(4) {
        let a = p[3];
        if a > 0 && a < 255 {
            let inv = 255.0 / a as f32;
            p[0] = (p[0] as f32 * inv).min(255.0) as u8;
            p[1] = (p[1] as f32 * inv).min(255.0) as u8;
            p[2] = (p[2] as f32 * inv).min(255.0) as u8;
        }
    }
    Some((px, px, data))
}

/// Rasterize an SVG icon into an egui texture (rendered once at 96px and
/// downscaled by the painter, so it stays crisp at any UI/video scale).
fn rasterize_svg_icon(ctx: &egui::Context, name: &str, svg: &[u8], px: u32) -> Option<TextureHandle> {
    let (w, h, data) = rasterize_svg_pixels(svg, px)?;
    let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
    Some(ctx.load_texture(format!("icon_svg_{name}"), image, egui::TextureOptions::default()))
}

/// Explicit resize grip for the floating Audio FX windows. Their sizes are
/// locked in state (egui window min == max) so content can never auto-grow them;
/// dragging this grip is the only way the user changes the size.
fn audio_fx_resize_grip(ui: &mut Ui, size: &mut egui::Vec2, max: egui::Vec2) {
    let (rect, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::drag());
    let _ = resp.clone().on_hover_text("Drag to resize Audio FX window");
    let p = ui.painter().clone();
    let col = if resp.hovered() || resp.dragged() { ACCENT } else { SUB };
    p.line_segment([pos2(rect.right() - 2.0, rect.bottom() - 9.0), pos2(rect.right() - 2.0, rect.bottom() - 2.0)], Stroke::new(1.5, col));
    p.line_segment([pos2(rect.right() - 9.0, rect.bottom() - 2.0), pos2(rect.right() - 2.0, rect.bottom() - 2.0)], Stroke::new(1.5, col));
    if resp.dragged() {
        let d = resp.drag_delta();
        size.x = (size.x + d.x).clamp(300.0, max.x);
        size.y = (size.y + d.y).clamp(240.0, max.y);
        ui.ctx().request_repaint();
    }
}

impl GrainApp {
    fn ensure_assets(&mut self, ctx: &egui::Context) {
        if self.assets_ready {
            return;
        }
        self.marlett_loaded = false;
        let mut fonts = egui::FontDefinitions::default();

        // --- Fix all fonts -------------------------------------------------
        // Product Sans: use the bundled `product-sans/` folder (Regular /
        // Bold / Italic / Bold Italic). Loaded via `include_bytes!` so it
        // works in packaged builds, plus filesystem fallbacks. Registered as
        // the default proportional family and named `Product Sans` variants.
        // `marlett.ttf` (note: NOT `marlett.tff`) is a separate `Marlett`
        // family for Windows caption glyphs. No fake font; honest fallbacks.
        let ps_regular = include_bytes!("../product-sans/Product Sans Regular.ttf").to_vec();
        let ps_bold = include_bytes!("../product-sans/Product Sans Bold.ttf").to_vec();
        let ps_italic = include_bytes!("../product-sans/Product Sans Italic.ttf").to_vec();
        let ps_bold_italic = include_bytes!("../product-sans/Product Sans Bold Italic.ttf").to_vec();

        fonts.font_data.insert("ProductSans".to_owned(), egui::FontData::from_owned(ps_regular));
        fonts.font_data.insert("ProductSans-Bold".to_owned(), egui::FontData::from_owned(ps_bold));
        fonts.font_data.insert("ProductSans-Italic".to_owned(), egui::FontData::from_owned(ps_italic));
        fonts.font_data.insert("ProductSans-BoldItalic".to_owned(), egui::FontData::from_owned(ps_bold_italic));

        // Named Product Sans families.
        fonts.families.entry(egui::FontFamily::Name("Product Sans".into())).or_default().push("ProductSans".to_owned());
        fonts.families.entry(egui::FontFamily::Name("Product Sans Bold".into())).or_default().push("ProductSans-Bold".to_owned());
        fonts.families.entry(egui::FontFamily::Name("Product Sans Italic".into())).or_default().push("ProductSans-Italic".to_owned());
        fonts.families.entry(egui::FontFamily::Name("Product Sans Bold Italic".into())).or_default().push("ProductSans-BoldItalic".to_owned());

        // Make Product Sans Regular the default UI font everywhere; keep egui
        // defaults as fallback for glyphs Product Sans lacks. `monospace` is
        // also routed through Product Sans (no leftover Ubuntu/Hack default)
        // while retaining fallback. `strong` can use `Product Sans Bold`.
        let prop = fonts.families.entry(egui::FontFamily::Proportional).or_default();
        prop.insert(0, "ProductSans".to_owned());
        prop.push("ProductSans-Bold".to_owned());
        let mono = fonts.families.entry(egui::FontFamily::Monospace).or_default();
        mono.insert(0, "ProductSans".to_owned());
        mono.push("ProductSans-Bold".to_owned());

        // Marlett for caption buttons. `marlett.ttf`, not `marlett.tff`.
        // bundled root, assets, Windows, system; honest vector fallback in draw_marlett.
        let mut marlett_candidates: Vec<std::path::PathBuf> = vec![
            std::path::PathBuf::from("marlett.ttf"),
            std::path::PathBuf::from("marlett.tff"),
            std::path::PathBuf::from("assets/marlett.ttf"),
            std::path::PathBuf::from("assets/marlett.tff"),
            std::path::PathBuf::from("C:\\Windows\\Fonts\\marlett.ttf"),
            std::path::PathBuf::from("/usr/share/fonts/marlett.ttf"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/marlett.ttf"),
            std::path::PathBuf::from("/Library/Fonts/marlett.ttf"),
        ];
        // Also try `product-sans`-style relative roots.
        marlett_candidates.push(std::path::PathBuf::from("./marlett.ttf"));
        for path in marlett_candidates {
            if let Ok(bytes) = std::fs::read(&path) {
                fonts.font_data.insert("Marlett".to_owned(), egui::FontData::from_owned(bytes));
                fonts.families.entry(egui::FontFamily::Name("Marlett".into())).or_default().push("Marlett".to_owned());
                self.marlett_loaded = true;
                break;
            }
        }
        // Bundled fallback via include_bytes if filesystem paths missed.
        if !self.marlett_loaded {
            let bytes = include_bytes!("../marlett.ttf").to_vec();
            fonts.font_data.insert("Marlett".to_owned(), egui::FontData::from_owned(bytes));
            fonts.families.entry(egui::FontFamily::Name("Marlett".into())).or_default().push("Marlett".to_owned());
            self.marlett_loaded = true;
        }

        // Real color SVG icons (assets/icons/*.svg, extracted from
        // NotoColorEmoji-SVG.otf glyphs): rasterized at load via resvg so
        // they stay crisp at any UI/video scale. PNG twins are fallback.
        if self.icon_textures.is_empty() {
            const ICON_SVGS: &[(&str, &[u8])] = &[
                ("new", include_bytes!("../assets/icons/new.svg")),
                ("open", include_bytes!("../assets/icons/open.svg")),
                ("save", include_bytes!("../assets/icons/save.svg")),
                ("props", include_bytes!("../assets/icons/props.svg")),
                ("split", include_bytes!("../assets/icons/split.svg")),
                ("duplicate", include_bytes!("../assets/icons/duplicate.svg")),
                ("delete", include_bytes!("../assets/icons/delete.svg")),
                ("snap", include_bytes!("../assets/icons/snap.svg")),
                ("marker", include_bytes!("../assets/icons/marker.svg")),
                ("beat", include_bytes!("../assets/icons/beat.svg")),
                ("wave", include_bytes!("../assets/icons/wave.svg")),
                ("zoom_in", include_bytes!("../assets/icons/zoom_in.svg")),
                ("zoom_out", include_bytes!("../assets/icons/zoom_out.svg")),
                ("fit", include_bytes!("../assets/icons/fit.svg")),
                ("loop", include_bytes!("../assets/icons/loop.svg")),
                ("play", include_bytes!("../assets/icons/play.svg")),
                ("pause", include_bytes!("../assets/icons/pause.svg")),
                ("stop", include_bytes!("../assets/icons/stop.svg")),
                ("prev", include_bytes!("../assets/icons/prev.svg")),
                ("next", include_bytes!("../assets/icons/next.svg")),
                ("rec", include_bytes!("../assets/icons/rec.svg")),
                ("fx", include_bytes!("../assets/icons/fx.svg")),
                ("list", include_bytes!("../assets/icons/list.svg")),
                ("scope", include_bytes!("../assets/icons/scope.svg")),
                ("clear", include_bytes!("../assets/icons/clear.svg")),
                ("undo", include_bytes!("../assets/icons/undo.svg")),
                ("redo", include_bytes!("../assets/icons/redo.svg")),
                ("win_min", include_bytes!("../assets/icons/win_min.svg")),
                ("win_max", include_bytes!("../assets/icons/win_max.svg")),
                ("win_restore", include_bytes!("../assets/icons/win_restore.svg")),
                ("win_close", include_bytes!("../assets/icons/win_close.svg")),
            ];
            const ICON_PNGS: &[(&str, &[u8])] = &[
                ("new", include_bytes!("../assets/icons/new.png")),
                ("open", include_bytes!("../assets/icons/open.png")),
                ("save", include_bytes!("../assets/icons/save.png")),
                ("props", include_bytes!("../assets/icons/props.png")),
                ("split", include_bytes!("../assets/icons/split.png")),
                ("duplicate", include_bytes!("../assets/icons/duplicate.png")),
                ("delete", include_bytes!("../assets/icons/delete.png")),
                ("snap", include_bytes!("../assets/icons/snap.png")),
                ("marker", include_bytes!("../assets/icons/marker.png")),
                ("beat", include_bytes!("../assets/icons/beat.png")),
                ("wave", include_bytes!("../assets/icons/wave.png")),
                ("zoom_in", include_bytes!("../assets/icons/zoom_in.png")),
                ("zoom_out", include_bytes!("../assets/icons/zoom_out.png")),
                ("fit", include_bytes!("../assets/icons/fit.png")),
                ("loop", include_bytes!("../assets/icons/loop.png")),
                ("play", include_bytes!("../assets/icons/play.png")),
                ("pause", include_bytes!("../assets/icons/pause.png")),
                ("stop", include_bytes!("../assets/icons/stop.png")),
                ("prev", include_bytes!("../assets/icons/prev.png")),
                ("next", include_bytes!("../assets/icons/next.png")),
                ("rec", include_bytes!("../assets/icons/rec.png")),
                ("fx", include_bytes!("../assets/icons/fx.png")),
                ("list", include_bytes!("../assets/icons/list.png")),
                ("scope", include_bytes!("../assets/icons/scope.png")),
                ("clear", include_bytes!("../assets/icons/clear.png")),
                ("undo", include_bytes!("../assets/icons/undo.png")),
                ("redo", include_bytes!("../assets/icons/redo.png")),
                ("win_min", include_bytes!("../assets/icons/win_min.png")),
                ("win_max", include_bytes!("../assets/icons/win_max.png")),
                ("win_restore", include_bytes!("../assets/icons/win_restore.png")),
                ("win_close", include_bytes!("../assets/icons/win_close.png")),
            ];
            for (name, svg) in ICON_SVGS {
                if let Some(tex) = rasterize_svg_icon(ctx, name, svg, 96) {
                    self.icon_textures.insert((*name).to_string(), tex);
                }
            }
            for (name, bytes) in ICON_PNGS {
                if !self.icon_textures.contains_key(*name) {
                    if let Some(tex) = load_embedded_png(ctx, name, bytes) {
                        self.icon_textures.insert((*name).to_string(), tex);
                    }
                }
            }
        }

        // Before/after compare icon + FX preview source (adjustPreset.webp).
        if self.adjust_preset_tex.is_none() {
            let bytes: &[u8] = include_bytes!("../adjustPreset.webp");
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let (w,h) = rgba.dimensions();
                let cimg = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                self.adjust_preset_tex = Some(ctx.load_texture("adjust_preset", cimg, egui::TextureOptions::default()));
                // Small cached thumbnail so per-effect previews stay cheap (no full-frame grading).
                let thumb = img.resize(320, 320, image::imageops::FilterType::Triangle).to_rgba8();
                let (tw, th) = thumb.dimensions();
                self.adjust_preset_thumb = Some((tw, th, thumb.into_raw()));
            }
        }
        // Calibration card preview source (generated by tools/calibration_card.py).
        if self.calibration_tex.is_none() {
            let bytes: &[u8] = include_bytes!("../assets/calibration_card.png");
            if let Ok(img) = image::load_from_memory(bytes) {
                let thumb = img.resize(320, 320, image::imageops::FilterType::Triangle).to_rgba8();
                let (tw, th) = thumb.dimensions();
                let cimg = ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], thumb.as_raw());
                self.calibration_tex = Some(ctx.load_texture("calibration_card", cimg, egui::TextureOptions::default()));
                self.calibration_thumb = Some((tw, th, thumb.into_raw()));
            }
        }

        // Optional real OTF emoji font support. The color icons themselves
        // come from pre-rasterized SVG glyphs above; this registers the OTF
        // outlines so emoji codepoints in labels also render correctly.
        let mut emoji_candidates: Vec<std::path::PathBuf> = vec![
            std::path::PathBuf::from("NotoColorEmoji-SVG.otf"),
            std::path::PathBuf::from("assets/NotoColorEmoji-SVG.otf"),
            std::path::PathBuf::from("EmojiOneColor.otf"),
            std::path::PathBuf::from("assets/EmojiOneColor.otf"),
        ];
        // Also search upward from the executable (target/debug/ -> repo
        // root) so Finder launches (cwd = /) still find the Google font.
        if let Ok(exe) = std::env::current_exe() {
            let mut dir = exe.parent().map(|p| p.to_path_buf());
            for _ in 0..5 {
                if let Some(d) = dir.clone() {
                    emoji_candidates.push(d.join("NotoColorEmoji-SVG.otf"));
                    emoji_candidates.push(d.join("EmojiOneColor.otf"));
                    dir = d.parent().map(|p| p.to_path_buf());
                } else {
                    break;
                }
            }
        }
        emoji_candidates.push(std::path::PathBuf::from("/System/Library/Fonts/Apple Color Emoji.ttc"));
        for path in emoji_candidates {
            if let Ok(bytes) = std::fs::read(&path) {
                if !bytes.is_empty() {
                    fonts.font_data.insert("NotoEmoji".to_owned(), egui::FontData::from_owned(bytes));
                    fonts.families.entry(egui::FontFamily::Name("NotoEmoji".into())).or_default().push("NotoEmoji".to_owned());
                    self.emoji_otf_loaded = true;
                    break;
                }
            }
        }

        // Google emoji font as a last-resort fallback for icon glyphs
        // (undo/redo, scissors, gear, eye, folder...) in regular labels:
        // appended AFTER the defaults so monochrome system glyphs win where
        // present, and the color emoji outlines only fill the gaps.
        if self.emoji_otf_loaded {
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                let chain = fonts.families.entry(fam).or_default();
                if !chain.iter().any(|f| f == "NotoEmoji") {
                    chain.push("NotoEmoji".to_owned());
                }
            }
        }

        ctx.set_fonts(fonts);
        if self.logo_tex.is_none() {
            self.logo_tex = load_embedded_png(ctx, "grain_logo", include_bytes!("../assets/grain_logo.png"));
        }
        if self.splash_bg_tex.is_none() {
            self.splash_bg_tex = load_embedded_png(ctx, "splash_bg", include_bytes!("../assets/splash_bg.png"));
        }
        // Use `edit.jpg` too (1440x810 JPEG reference screenshot). `image::load_from_memory`
        // decodes JPEG; honest no-op if missing. Not claimed visually inspected.
        if self.edit_tex.is_none() {
            self.edit_tex = load_embedded_png(ctx, "edit_reference", include_bytes!("../edit.jpg"));
        }
        self.assets_ready = true;
    }

    // -----------------------------------------------------------------------
    // Project + transport helpers. These are the single source of truth used
    // by the top bar, keyboard shortcuts, timeline and Audio FX transport.
    // -----------------------------------------------------------------------

    /// Load a fully playable demo project: every real Vegas/BananaV media
    /// generator on V1, a V2 occlusion clip, resolution-scaled titles, and the
    /// bundled Kevin MacLeod — Overcast stereo audio. No fake file paths —
    /// generators produce real frames and the MP3 is decoded to real PCM.
    fn load_demo_project(&mut self) {
        use bananav_suite::GeneratorKind as G;
        self.set_transport_playing(false);
        self.video = VideoState::default();
        self.video.loaded = true;
        self.video.is_demo = true;
        self.video.filename = "Grain Demo Project".into();
        self.video.duration = 12.0;
        self.video.source_w = 1920;
        self.video.source_h = 1080;
        self.video.fps = 30.0;
        let (pw, ph) = preview_dims(1920, 1080, self.video.preview_quality);
        self.video.fw = pw;
        self.video.fh = ph;
        // Remade demo: every real Vegas/BananaV media generator gets a V1 clip,
        // a short V2 clip demonstrates occlusion, and titles are baked into the
        // frame buffer so preview and export agree at any resolution.
        let gens = G::GENERATORS;
        let params_for = |g: G| {
            use bananav_suite::GeneratorParams as P;
            let mut p = P::default();
            match g {
                G::TextTitle => {
                    p.title = "GRAIN".into();
                    p.title_size = 13.0;
                }
                G::SolidColor => p.colors[0] = [47, 128, 237],
                G::Checkerboard => { p.colors[0] = [18, 20, 26]; p.colors[1] = [226, 232, 242]; }
                G::PerlinNoiseTexture => { p.colors[0] = [24, 34, 96]; p.colors[1] = [216, 90, 156]; }
                G::FourColorGradient => {}
                _ => {}
            }
            p
        };
        let seg_dur = 2.0_f32;
        self.video.duration = seg_dur * gens.len() as f32;
        self.video.seq = gens.iter().map(|&gen| {
            let mut c = VideoClip::new(format!("Demo · {}", gen.label()), seg_dur, None);
            c.gen = Some(gen);
            c.gen_params = params_for(gen);
            c
        }).collect();
        // Short V2 clip: higher video track visibly occludes V1 for two seconds.
        if self.video.extra_tracks.is_empty() { self.video.extra_tracks.push(Vec::new()); }
        let mut overlay = VideoClip::new("Demo · V2 Calibration".into(), seg_dur, None);
        overlay.gen = Some(G::TestGrid);
        overlay.gen_params = params_for(G::TestGrid);
        overlay.track = 1;
        overlay.start = seg_dur * 2.0;
        self.video.extra_tracks[0].push(overlay);
        self.video.sel = vec![0];
        self.video.texts.push(TextOverlay {
            uid: fresh_clip_uid(),
            t: "GRAIN DEMO".into(), size: 6.0, x: 50.0, y: 12.0,
            a: 0.0, b: 1e9, col: Color32::WHITE, track: 0,
        });
        self.video.texts.push(TextOverlay {
            uid: fresh_clip_uid(),
            t: "V2 OVERLAY".into(), size: 8.0, x: 50.0, y: 82.0,
            a: seg_dur * 2.0, b: seg_dur * 3.0, col: Color32::WHITE, track: 1,
        });
        let overcast = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets").join("Kevin MacLeod - Overcast.mp3");
        let (mut sr, mut audio_len, mut inter) = (44_100_u32, self.video.duration, Vec::new());
        if let Ok((l, r, rate)) = media_engine::decode_audio_stereo(&overcast) {
            sr = rate.max(1);
            let demo_frames = (self.video.duration * sr as f32).round() as usize;
            let n = l.len().min(r.len()).min(demo_frames);
            inter = Vec::with_capacity(n * 2);
            for i in 0..n { inter.push(l[i]); inter.push(r[i]); }
            audio_len = (n as f32 / sr as f32).max(0.1);
        }
        if inter.is_empty() {
            inter = make_demo_stereo_samples(self.video.duration, sr);
            audio_len = self.video.duration;
        }
        let music_dur = audio_len.min(self.video.duration).max(0.1);
        let music_path = if overcast.exists() { Some(overcast.clone()) } else { None };
        self.video.music.push(MusicClip {
            uid: fresh_clip_uid(),
            track: 0, nm: "Kevin MacLeod — Overcast".into(), dur: music_dur, start: 0.0, vol: 80.0,
            speed: 1.0,
            path: music_path,
        });
        self.audio.is_demo = true;
        self.audio.loaded = true;
        self.audio.filename = "Kevin MacLeod - Overcast.mp3".into();
        self.audio.sample_rate = sr;
        self.audio.channels = 2;
        self.audio.duration = audio_len;
        self.plugins.set_sample_rate(sr);
        self.audio.samples = inter;
        self.audio.playhead = 0.0;
        self.audio.sel_start = 0.0;
        self.audio.sel_end = audio_len;
        self.audio.is_playing = false;
        self.audio.status = format!("Demo loaded · {} generators + Kevin MacLeod — Overcast.", gens.len());
        self.video.status = format!("Demo ready · {} V1 generator clips + V2 overlay · Kevin MacLeod — Overcast.", gens.len());
        self.video.dirty = true;
        self.last_audio_mix_key.clear();
        self.reload_playback_buffer();
    }

    /// Replace the generated demo with real media on the first import.
    fn play_audio_python_realtime(&mut self) {
        if self.audio.samples.is_empty() {
            self.video.status = "No audio loaded for realtime playback.".into();
            return;
        }
        let sr = self.audio.sample_rate.max(1);
        let ch = self.audio.channels.max(1) as usize;
        let _n = self.audio.samples.len() / ch;
        let spec = hound::WavSpec { channels: ch as u16, sample_rate: sr, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let tmp = std::env::temp_dir().join("grain_realtime_audio.wav");
        let mut ok = false;
        if let Ok(mut w) = hound::WavWriter::create(&tmp, spec) {
            for s in &self.audio.samples { let _ = w.write_sample(*s); }
            ok = w.finalize().is_ok();
        }
        if !ok {
            self.video.status = "Failed to write temp WAV for Python realtime playback.".into();
            return;
        }
        let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts/realtime_audio.py");
        let cmd = std::process::Command::new("python3")
            .arg(&script)
            .arg(&tmp)
            .spawn();
        match cmd {
            Ok(_) => self.video.status = format!("Realtime audio playback started via Python/librosa/numpy/sounddevice → {}", tmp.display()),
            Err(e) => self.video.status = format!("Python realtime playback failed to start: {e}"),
        }
    }

    fn clear_demo_if_needed(&mut self) {
        let was_demo = self.video.is_demo || self.audio.is_demo;
        if self.video.is_demo {
            self.set_transport_playing(false);
            self.video.seq.clear();
            for t in &mut self.video.extra_tracks { t.clear(); }
            self.video.extra_track_mute.truncate(1);
            self.video.extra_track_solo.truncate(1);
            self.video.track_visible.truncate(6);
            self.video.extra_audio_mute.clear();
            self.video.extra_audio_solo.clear();
            self.video.markers.clear();
            self.video.extra_sel = None;
            self.timeline_ui.clear_selection();
            self.video.overlays.clear();
            self.video.texts.clear();
            self.video.music.clear();
            self.video.sel.clear();
            self.video.media_path = None;
            self.video.video_stream = None;
            self.video.playhead = 0.0;
            self.video.duration = 1.0;
            self.video.is_demo = false;
            self.video.dirty = true;
            self.video.status.clear();
        }
        if self.audio.is_demo {
            self.audio.is_demo = false;
            self.audio.samples.clear();
            self.audio.duration = 0.0;
            self.audio.filename.clear();
            self.audio.loaded = false;
            self.audio.playhead = 0.0;
            self.audio_engine.pause();
        }
        if was_demo { self.last_audio_mix_key.clear(); }
    }

    /// Push the current Audio FX buffer into the real-time engine.
    fn reload_playback_buffer(&mut self) {
        let ch = self.audio.channels.max(1) as usize;
        let n = self.audio.samples.len() / ch;
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for i in 0..n {
            left.push(self.audio.samples[i * ch]);
            right.push(if ch > 1 { self.audio.samples[i * ch + 1] } else { self.audio.samples[i * ch] });
        }
        self.audio_engine.load_stereo_buffer(left, right, self.audio.sample_rate);
        self.audio_engine.seek_seconds(self.audio.playhead as f64);
        self.sync_audio_controls();
    }

    fn sync_audio_controls(&self) {
        let gain = db_to_gain(self.audio.track_gain_db);
        self.audio_engine.set_gain(gain);
        self.audio_engine.set_pan(self.audio.track_pan);
        let muted = self.audio.mute || !self.video.track_active(2);
        self.audio_engine.set_muted(muted);
        self.audio_engine.set_rate(self.video.speed.clamp(CLIP_SPEED_MIN, CLIP_SPEED_MAX));
    }

    fn audio_mix_key(&self) -> String {
        let clips = self.video.music.iter().map(|m| format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            m.nm,
            m.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            (m.start * 1000.0).round() as i64,
            (m.dur * 1000.0).round() as i64,
            (m.vol * 10.0).round() as i64,
            (m.speed * 1000.0).round() as i64,
            m.track, self.video.audio_track_active(m.track),
        )).collect::<Vec<_>>().join(";");
        let gains = self.video.track_gain.iter().map(|g| ((g * 1000.0).round() as i64).to_string()).collect::<Vec<_>>().join(",");
        format!("{}|{}|{}|{}", self.audio.sample_rate, self.audio.is_demo, clips, gains)
    }

    /// Linear-resample a stereo pair to the project sample rate.
    fn resample_stereo(l: &[f32], r: &[f32], from: u32, to: u32) -> (Vec<f32>, Vec<f32>) {
        if from == 0 || l.is_empty() || from == to {
            return (l.to_vec(), r.to_vec());
        }
        let ratio = to as f64 / from as f64;
        let out_n = (l.len() as f64 * ratio).ceil() as usize;
        let mut ol = Vec::with_capacity(out_n);
        let mut or_ = Vec::with_capacity(out_n);
        let l_len = l.len();
        let r_len = r.len();
        for i in 0..out_n {
            let pos = i as f64 / ratio;
            let i0_raw = pos.floor() as usize;
            // Clamp index: at boundary `pos.floor()` can equal len; never index len.
            let i0 = i0_raw.min(l_len.saturating_sub(1));
            let i1 = (i0 + 1).min(l_len.saturating_sub(1));
            let f = ((pos - i0_raw as f64) as f32).clamp(0.0, 1.0);
            let l0 = l.get(i0).copied().unwrap_or(0.0);
            let l1 = l.get(i1).copied().unwrap_or(0.0);
            ol.push(l0 * (1.0 - f) + l1 * f);
            let r0 = r.get(i0.min(r_len.saturating_sub(1))).copied().unwrap_or(0.0);
            let r1 = r.get(i1.min(r_len.saturating_sub(1))).copied().unwrap_or(r0);
            or_.push(r0 * (1.0 - f) + r1 * f);
        }
        (ol, or_)
    }

    /// Mix every A2 music clip into one timeline-aligned PCM buffer and feed it
    /// to the real-time engine. Unknown/generated clips use the demo score.
    fn maybe_rebuild_timeline_audio(&mut self) {
        let key = self.audio_mix_key();
        if key == self.last_audio_mix_key { return; }
        self.last_audio_mix_key = key;
        // No timeline audio clips: preserve the raw A1 source instead of
        // replacing it with generated silence.
        if self.video.music.is_empty() { return; }

        let sr = self.audio.sample_rate.max(1);
        // Timeline audio must follow the video timeline, not the raw imported A1
        // buffer. Including `audio.duration` here allocated tens/hundreds of MB
        // per rebuild and caused memory lag.
        let total = self.video.total()
            .max(self.video.music.iter().map(|m| m.start + m.len()).fold(0.0_f32, f32::max))
            .max(1.0);
        let frames = (total * sr as f32).ceil() as usize;
        let mut left = vec![0.0_f32; frames];
        let mut right = vec![0.0_f32; frames];

        for m in self.video.music.iter() {
            if !self.video.audio_track_active(m.track) { continue; }
            let (src_l, src_r) = if let Some(path) = m.path.as_ref() {
                let decoded = if let Some(cached) = self.audio_clip_cache.get(path) {
                    cached
                } else {
                    match media_engine::decode_audio_stereo(path) {
                        Ok(d) => {
                            self.audio_clip_cache.insert(path.clone(), std::sync::Arc::new(d));
                            self.audio_clip_cache.get(path).expect("just inserted").as_ref()
                        }
                        Err(e) => {
                            self.video.status = format!("A2 clip decode failed ({}): {}", m.nm, e);
                            continue;
                        }
                    }
                };
                Self::resample_stereo(&decoded.0, &decoded.1, decoded.2, sr)
            } else if self.audio.is_demo {
                let mono = make_demo_samples(m.dur.max(0.1), sr);
                (mono.clone(), mono)
            } else {
                let ch = self.audio.channels.max(1) as usize;
                let n = self.audio.samples.len() / ch;
                let mut sl = Vec::with_capacity(n);
                let mut sr_ = Vec::with_capacity(n);
                for i in 0..n {
                    sl.push(self.audio.samples[i * ch]);
                    sr_.push(if ch > 1 { self.audio.samples[i * ch + 1] } else { self.audio.samples[i * ch] });
                }
                (sl, sr_)
            };
            if src_l.is_empty() { continue; }
            let track_gain = self.video.track_gain.get(m.track).copied().unwrap_or(1.0).clamp(0.0, 2.0);
            let gain = (m.vol / 100.0).clamp(0.0, 2.0) * track_gain;
            let start = (m.start.max(0.0) * sr as f32).round() as usize;
            let want = (m.len().max(0.0) * sr as f32).round() as usize;
            let n = want.min(frames.saturating_sub(start));
            let speed = m.speed.max(0.01);
            for i in 0..n {
                let si = ((i as f32 * speed) as usize).min(src_l.len() - 1);
                left[start + i] += src_l[si] * gain;
                right[start + i] += src_r.get(si).copied().unwrap_or(src_l[si]) * gain;
            }
        }

        let mut inter = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            inter.push(left[i]);
            inter.push(right[i]);
        }
        self.audio.samples = inter;
        self.audio.channels = 2;
        self.audio.sample_rate = sr;
        self.audio.duration = frames as f32 / sr as f32;
        self.audio.sel_end = self.audio.duration;
        if self.audio.duration > 0.0 && self.audio.playhead > self.audio.duration {
            self.audio.playhead = self.audio.duration;
        }
        self.reload_playback_buffer();
    }

    fn seek_transport(&mut self, t: f32) {
        // "Quantize to Frames" (Vegas/BananaV option): user-driven seeks move
        // to the project frame grid while the toggle is on; off keeps exact time.
        let fps = self.video.fps.max(1.0);
        let qt = if self.quantize_to_frames { ((t * fps).round()) / fps } else { t };
        let vt = qt.clamp(0.0, self.video.total());
        let at = qt.clamp(0.0, self.audio.duration.max(vt));
        self.video.playhead = vt;
        self.audio.playhead = at;
        self.video.dirty = true;
        self.audio_engine.seek_seconds(at as f64);
    }

    fn set_transport_playing(&mut self, play: bool) {
        if play {
            let at_end = self.video.playhead >= self.video.total() - 0.01
                || (self.audio.duration > 0.0 && self.audio.playhead >= self.audio.duration - 0.01);
            if at_end { self.seek_transport(0.0); }
            self.video.is_playing = true;
            let has_audio = !self.audio.samples.is_empty() && self.audio.duration > 0.0;
            self.audio.is_playing = has_audio;
            if has_audio {
                self.sync_audio_controls();
                self.audio_engine.play_from_seconds(self.audio.playhead as f64);
            } else {
                self.audio_engine.pause();
            }
        } else {
            self.video.is_playing = false;
            self.audio.is_playing = false;
            self.audio_engine.pause();
        }
    }

    fn toggle_transport(&mut self) {
        let playing = self.video.is_playing || self.audio.is_playing;
        self.set_transport_playing(!playing);
    }

    /// Recall a saved editing workspace (panel sizes, dock tab, visibility).
    fn apply_layout(&mut self, idx: usize) {
        if idx >= self.layouts.len() { return; }
        let l = self.layouts[idx].clone();
        self.active_layout = idx;
        self.dock = l.dock;
        // Keep the full-UI skin in sync when a full-UI preset is recalled.
        self.video.tl_zoom = self.video.tl_zoom.max(timeline::MIN_ZOOM);
        self.video.status = format!("Workspace: {}", l.name);
    }

    /// Mirror a preview/timeline seek into the audio engine and both clocks.
    fn apply_pending_video_seek(&mut self) {
        if let Some(t) = self.video.seek_request.take() {
            self.seek_transport(t);
        }
    }

    /// Type-aware addition from the media bin / internal drag-and-drop.
    fn add_bin_item_to_timeline(&mut self, name: &str, path: &std::path::Path, dur: f32) {
        let lane = self.gen_clip_track.min(self.video.video_track_count() - 1);
        self.add_bin_item_to_timeline_at(name, path, dur, lane, self.video.playhead);
    }

    fn render_splash_or_loading(&self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(Color32::TRANSPARENT).stroke(Stroke::NONE).inner_margin(egui::Margin::ZERO).outer_margin(egui::Margin::ZERO))
            .show(ctx, |ui| {
                let p = ui.painter();
                if let Some(bg) = &self.splash_bg_tex { p.image(bg.id(), screen, uv, Color32::WHITE); } else { p.rect_filled(screen, 0.0, BG); }
                p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 110));
                let cx = screen.center().x; let cy = screen.center().y;
                match self.phase {
                    AppPhase::Splash => {
                        let fade = (self.phase_t / 0.6).min(1.0);
                        let alpha = (255.0 * fade) as u8;
                        if let Some(logo) = &self.logo_tex {
                            let lr = Rect::from_center_size(pos2(cx, cy - 30.0), vec2(150.0, 150.0));
                            p.image(logo.id(), lr, uv, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
                        }
                        p.text(pos2(cx, cy + 72.0), egui::Align2::CENTER_CENTER, "Grain", FontId::proportional(48.0), Color32::from_rgba_unmultiplied(236, 236, 236, alpha));
                        p.text(pos2(cx, cy + 112.0), egui::Align2::CENTER_CENTER, "AUDIO · VIDEO LAB", FontId::proportional(12.0), Color32::from_rgba_unmultiplied(150, 165, 185, alpha));
                        p.text(pos2(cx, screen.bottom() - 28.0), egui::Align2::CENTER_CENTER, "Loading…", FontId::proportional(11.0), Color32::from_rgba_unmultiplied(120, 120, 120, alpha));
                    }
                    AppPhase::Loading => {
                        p.text(pos2(cx, cy - 34.0), egui::Align2::CENTER_CENTER, "Grain", FontId::proportional(30.0), INK);
                        let prog = (self.phase_t / 1.8).min(1.0);
                        let bar_w = 280.0;
                        let bar = Rect::from_min_size(pos2(cx - bar_w / 2.0, cy + 6.0), vec2(bar_w, 6.0));
                        p.rect_filled(bar, 3.0, Color32::from_rgb(38, 38, 38));
                        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar_w * prog, 6.0)), 3.0, ACCENT);
                        p.text(pos2(cx, cy + 28.0), egui::Align2::CENTER_CENTER, format!("Loading project… {:.0}%", prog * 100.0), FontId::proportional(11.0), SUB);
                    }
                    AppPhase::Ready => {}
                }
            });
    }

    fn draw_marlett(&self, p: &egui::Painter, rect: Rect, glyph: MarlettGlyph, color: Color32) {
        if self.marlett_loaded {
            let ch = match glyph { MarlettGlyph::Minimize => '0', MarlettGlyph::Maximize => '1', MarlettGlyph::Restore => '2', MarlettGlyph::Close => 'r' };
            p.text(rect.center(), egui::Align2::CENTER_CENTER, ch.to_string(), FontId::new(14.0, egui::FontFamily::Name("Marlett".into())), color);
        } else {
            let s = Stroke::new(1.2_f32, color);
            let inset = (rect.width().min(rect.height()) * 0.18).max(2.5);
            let inner = rect.shrink(inset);
            match glyph {
                MarlettGlyph::Minimize => { let y = rect.top() + rect.height() * 0.34; p.line_segment([pos2(rect.left() + inset, y), pos2(rect.right() - inset, y)], s); }
                MarlettGlyph::Maximize => { p.rect_stroke(inner, 0.0, s); }
                MarlettGlyph::Restore => {
                    let a = Rect::from_min_size(rect.min + vec2(inset, inset), vec2(rect.width() - inset * 2.0, rect.height() - inset * 2.0));
                    let b = Rect::from_min_size(a.min + vec2(inset * 0.55, inset * 0.55), vec2(a.width() * 0.55, a.height() * 0.55));
                    p.rect_stroke(b, 0.0, s);
                    p.line_segment([a.left_top(), a.right_top()], s);
                    p.line_segment([a.left_top(), a.left_bottom()], s);
                }
                MarlettGlyph::Close => { let a = rect.shrink(inset); p.line_segment([a.left_top(), a.right_bottom()], s); p.line_segment([a.right_top(), a.left_bottom()], s); }
            }
        }
    }

    /// Draw the SVG window-control icon (win_min / win_max / win_restore /
    /// win_close) into a window-control button rect; falls back to the Marlett
    /// glyph when the SVG texture is unavailable.
    fn draw_bv_window_icon(&self, p: &egui::Painter, r: Rect, name: &str) -> bool {
        if let Some(tex) = self.icon_textures.get(name) {
            let s = r.height().min(r.width()).min(18.0);
            let size = vec2(s, s);
            let img = Rect::from_center_size(r.center(), size);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(tex.id(), img, uv, Color32::WHITE);
            return true;
        }
        false
    }

    fn save_current_project(&mut self) -> bool {
        let path = self.project_path.clone()
            .unwrap_or_else(|| media_engine::default_export_path("grain_project.grain"));
        self.save_project_to(&path)
    }

    /// Save project. `.grain` = full serde `ProjectFile`; `.otio` = OTIO interchange.
    fn save_project_to(&mut self, path: &std::path::Path) -> bool {
        if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("grain").to_lowercase();
        if ext != "otio" {
            // `.grain` full project roundtrip.
            let proj = ProjectFile {
                version: 1,
                project_name: self.project_name.clone(),
                source_w: self.video.source_w, source_h: self.video.source_h,
                fps: self.video.fps, sample_rate: self.audio.sample_rate,
                seq: self.video.seq.clone(), extra_tracks: self.video.extra_tracks.clone(),
                extra_track_mute: self.video.extra_track_mute.clone(), extra_track_solo: self.video.extra_track_solo.clone(),
                track_visible: self.video.track_visible.clone(), extra_audio_mute: self.video.extra_audio_mute.clone(),
                extra_audio_solo: self.video.extra_audio_solo.clone(), markers: self.video.markers.clone(),
                timeline_locked: self.timeline_ui.locked.clone(), timeline_visible: self.timeline_ui.visible.clone(),
                timeline_target: self.timeline_ui.target.clone(), timeline_selection: self.timeline_ui.selection.clone(),
                timeline_tool: self.timeline_ui.tool, timeline_snap: self.timeline_ui.snap,
                timeline_zoom: self.timeline_ui.zoom, track_mute: self.video.track_mute.to_vec(),
                track_solo: self.video.track_solo.to_vec(),
                track_gain: self.video.track_gain.clone(), sel: self.video.sel.clone(),
                extra_sel: self.video.extra_sel, cmp_n: self.video.cmp_n, duration: self.video.duration,
                trim_start: self.video.trim_start, trim_end: self.video.trim_end, speed: self.video.speed,
                playhead: self.video.playhead,
                overlays: self.video.overlays.clone(), music: self.video.music.clone(), texts: self.video.texts.clone(),
                keyframes: self.video.keyframes.clone(), ofx_active: self.video.ofx_active.clone(),
                generator_kind: self.video.generator_kind,
                generator_params: self.video.generator_params.clone(),
                property_keyframes: self.video.property_keyframes.clone(),
                audio_filename: self.audio.filename.clone(), audio_sample_rate: self.audio.sample_rate,
                audio_channels: self.audio.channels, audio_duration: self.audio.duration,
                audio_samples: self.audio.samples.clone(), audio_is_demo: self.audio.is_demo,
                media_path: self.video.media_path.clone(),
                keymap: self.keymap.clone(),
                ui_scale: self.ui_scale,
                bin_folders: self.bin_folders.clone(),
            };
            match serde_json::to_string_pretty(&proj).map_err(|e| e.to_string())
                .and_then(|j| std::fs::write(path, j).map_err(|e| e.to_string())) {
                Ok(()) => {
                    self.project_path = Some(path.to_path_buf()); self.project_dirty = false;
                    self.video.status = format!("Saved project → {}", path.display()); true
                }
                Err(e) => { self.video.status = format!("Save project failed: {e}"); false }
            }
        } else {
            // `.otio` OTIO interchange.
            let name = self.project_name.clone(); let fps = self.video.fps;
            let mut acc = 0.0_f32; let mut clips: Vec<(String, f32, f32, f32)> = Vec::new();
            for c in &self.video.seq { let l = c.len(); clips.push((c.name.clone(), acc, l, c.speed)); acc += l; }
            for track in &self.video.extra_tracks { for c in track { clips.push((c.name.clone(), c.start, c.len(), c.speed)); } }
            match bananav_suite::export_project_interchange(path, &name, fps, &clips) {
                // OTIO is a one-way interchange export, not a project
                // roundtrip. Never mark it as the current save file.
                Ok(msg) => { self.video.status = format!("{msg} (interchange only; use .grain to reload)"); true }
                Err(e) => { self.video.status = format!("Save project failed: {e}"); false }
            }
        }
    }

    /// Load `.grain` project (serde `ProjectFile`). Non-destructive timeline restored.
    fn load_project(&mut self, path: &std::path::Path) -> bool {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext == "otio" {
            self.video.status = "OTIO import is not implemented; use a full .grain project for roundtrip.".into();
            return false;
        }
        let data = match std::fs::read_to_string(path) {
            Ok(d) => d,
            Err(e) => { self.video.status = format!("Load failed: {e}"); return false; }
        };
        let proj: ProjectFile = match serde_json::from_str(&data) {
            Ok(p) => p,
            Err(e) => { self.video.status = format!("Load parse failed: {e}"); return false; }
        };
        // A load is a new document: history from the previous project must not
        // be undoable into the newly loaded one.
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.keymap = proj.keymap.clone();

        let v = &mut self.video;
        v.seq = proj.seq;
        v.extra_tracks = proj.extra_tracks;
        for c in &mut v.seq { c.normalize_ofx(); }
        for t in &mut v.extra_tracks { for c in t { c.normalize_ofx(); } }
        v.extra_track_mute = proj.extra_track_mute;
        v.extra_track_solo = proj.extra_track_solo;
        v.track_visible = proj.track_visible;
        v.extra_audio_mute = proj.extra_audio_mute;
        v.extra_audio_solo = proj.extra_audio_solo;
        v.markers = proj.markers;
        v.markers.sort_by(|a, b| a.t.total_cmp(&b.t));
        for (i, &m) in proj.track_mute.iter().enumerate().take(v.track_mute.len()) { v.track_mute[i] = m; }
        for (i, &s) in proj.track_solo.iter().enumerate().take(v.track_solo.len()) { v.track_solo[i] = s; }
        for (i, &g) in proj.track_gain.iter().enumerate().take(v.track_gain.len()) { v.track_gain[i] = g; }
        v.sel = proj.sel;
        v.extra_sel = proj.extra_sel;
        v.cmp_n = proj.cmp_n;
        v.duration = proj.duration.max(0.1);
        v.trim_start = proj.trim_start.clamp(0.0, 0.99);
        v.trim_end = proj.trim_end.clamp(v.trim_start + 0.01, 1.0);
        v.speed = proj.speed.max(0.01);
        v.playhead = proj.playhead.max(0.0);
        v.source_w = proj.source_w;
        v.source_h = proj.source_h;
        v.fps = proj.fps.max(1.0);
        v.media_path = proj.media_path;
        v.overlays = proj.overlays;
        v.music = proj.music;
        v.texts = proj.texts;
        v.keyframes = proj.keyframes;
        v.ofx_active = proj.ofx_active;
        v.generator_kind = proj.generator_kind;
        v.generator_params = proj.generator_params;
        v.property_keyframes = proj.property_keyframes;
        v.tl_zoom = proj.timeline_zoom.max(timeline::MIN_ZOOM);

        // Sanitize loaded state. A malformed or older `.grain` file may have
        // parallel track arrays of different lengths; timeline_snapshot indexes
        // them together, so normalise before any frame is rendered.
        if v.extra_tracks.is_empty() { v.extra_tracks.push(Vec::new()); }
        let nv = v.video_track_count();
        v.extra_track_mute.resize(v.extra_tracks.len(), false);
        v.extra_track_solo.resize(v.extra_tracks.len(), false);
        v.extra_audio_solo.resize(v.extra_audio_mute.len(), false);
        v.track_visible.resize(5 + v.extra_tracks.len(), true);
        for (lane, track) in v.extra_tracks.iter_mut().enumerate() {
            for c in track.iter_mut() { c.track = lane + 1; }
        }
        for c in &mut v.seq { c.track = 0; }
        v.sel.retain(|&i| i < v.seq.len());
        v.markers.retain(|m| m.t.is_finite() && m.t >= 0.0);
        // Sanitize numeric fields from possibly-damaged project files:
        // non-finite values must never reach sliders/timeline math.
        fn sanitize_fx(f: &mut OfxFx) {
            if !f.mix.is_finite() { f.mix = 100.0; }
            if !f.intensity.is_finite() { f.intensity = 1.0; }
            if !f.p_a.is_finite() { f.p_a = 0.5; }
            if !f.p_b.is_finite() { f.p_b = 25.0; }
            for p in f.params.iter_mut() {
                if !p.min.is_finite() { p.min = -1000.0; }
                if !p.max.is_finite() || p.max < p.min { p.max = p.min + 1.0; }
                if !p.default_val.is_finite() { p.default_val = p.min; }
                if !p.value.is_finite() { p.value = p.default_val; }
                // Deliberately NOT clamped to p.min..=p.max: breakable sliders
                // let users overshoot declared ranges, and that state must
                // round-trip through .grain files instead of being silently
                // re-clamped on load. NaN/inf are sanitized above.
            }
        }
        fn sanitize_clip(c: &mut VideoClip) {
            if !c.dur.is_finite() || c.dur <= 0.0 { c.dur = 1.0; }
            if !c.speed.is_finite() || c.speed <= 0.0 { c.speed = 1.0; }
            if !c.start.is_finite() { c.start = 0.0; }
            c.a = if c.a.is_finite() { c.a.clamp(0.0, 1.0) } else { 0.0 };
            c.b = if c.b.is_finite() { c.b.clamp(0.0, 1.0) } else { 1.0 };
            if c.b <= c.a { c.a = 0.0; c.b = 1.0; }
            if !c.gen_params.center_x.is_finite() { c.gen_params.center_x = 0.0; }
            if !c.gen_params.center_y.is_finite() { c.gen_params.center_y = 0.0; }
            if !c.gen_params.title_size.is_finite() || c.gen_params.title_size <= 0.0 { c.gen_params.title_size = 12.0; }
            if let Some(f) = &mut c.ofx { sanitize_fx(f); }
            for f in c.ofx_chain.iter_mut() { sanitize_fx(f); }
            if let Some(comp) = &mut c.compound {
                for ch in comp.iter_mut() { sanitize_clip(ch); }
            }
        }
        for c in v.seq.iter_mut() { sanitize_clip(c); }
        for tr in v.extra_tracks.iter_mut() { for c in tr.iter_mut() { sanitize_clip(c); } }
        if let Some(f) = &mut v.ofx_active { sanitize_fx(f); }
        if !v.generator_params.center_x.is_finite() { v.generator_params.center_x = 0.0; }
        if !v.generator_params.center_y.is_finite() { v.generator_params.center_y = 0.0; }
        if !v.generator_params.title_size.is_finite() || v.generator_params.title_size <= 0.0 { v.generator_params.title_size = 12.0; }
        for m in v.music.iter_mut() {
            if !m.start.is_finite() { m.start = 0.0; }
            if !m.dur.is_finite() || m.dur <= 0.0 { m.dur = 1.0; }
            if !m.speed.is_finite() || m.speed <= 0.0 { m.speed = 1.0; }
            if !m.vol.is_finite() { m.vol = 80.0; }
        }
        for t in v.texts.iter_mut() {
            if !t.size.is_finite() || t.size <= 0.0 { t.size = 12.0; }
            if !t.x.is_finite() { t.x = 50.0; }
            if !t.y.is_finite() { t.y = 50.0; }
            if !t.a.is_finite() || t.a < 0.0 { t.a = 0.0; }
            if !t.b.is_finite() { t.b = 1e9; }
        }
        let max_video_track = nv.saturating_sub(1);
        for t in &mut v.texts { t.track = t.track.min(max_video_track); }
        let max_audio_track = v.extra_audio_mute.len();
        for m in &mut v.music { m.track = m.track.min(max_audio_track); }

        v.dirty = true;
        v.video_stream = None;
        v.overlay_stream = None;
        v.last_frame_key.clear();

        self.project_name = proj.project_name;
        self.ui_scale = proj.ui_scale;
        self.bin_folders = proj.bin_folders;
        self.audio.sample_rate = proj.audio_sample_rate;
        self.audio.channels = proj.audio_channels;
        self.audio.duration = proj.audio_duration;
        self.audio.samples = proj.audio_samples;
        self.audio.filename = proj.audio_filename;
        self.audio.is_demo = proj.audio_is_demo;
        self.audio.loaded = !self.audio.samples.is_empty();
        self.audio.playhead = v.playhead.min(self.audio.duration);
        self.audio.sel_start = 0.0;
        self.audio.sel_end = self.audio.duration;
        self.plugins.set_sample_rate(proj.sample_rate);

        self.timeline_ui = TimelineUi::default();
        self.timeline_ui.locked = proj.timeline_locked;
        self.timeline_ui.visible = proj.timeline_visible;
        self.timeline_ui.target = proj.timeline_target;
        self.timeline_ui.selection = proj.timeline_selection;
        self.timeline_ui.tool = proj.timeline_tool;
        self.timeline_ui.snap = proj.timeline_snap;
        self.timeline_ui.zoom = v.tl_zoom;
        let lane_count = 5 + v.extra_tracks.len() + v.extra_audio_mute.len();
        self.timeline_ui.shrink_tracks(lane_count);
        self.timeline_ui.ensure_tracks(lane_count);

        self.project_path = Some(path.to_path_buf());
        self.project_dirty = false;
        self.reload_playback_buffer();
        self.maybe_rebuild_timeline_audio();
        self.video.status = format!("Loaded project → {}", path.display());
        true
    }

    fn close_project(&mut self, ctx: &egui::Context) {
        let close_window = self.pending_close_window;
        self.close_project_open = false;
        self.pending_close_window = false;
        if close_window {
            // Closing the window itself (title-bar X or File → Close
            // Window): quit after the save prompt, don't spawn a new
            // project first.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.create_new_project(ctx);
    }

    fn create_new_project(&mut self, ctx: &egui::Context) {
        let name = self.new_project_draft.name.clone();
        let width = self.new_project_draft.width.max(16) & !1;
        let height = self.new_project_draft.height.max(16) & !1;
        let fps = self.new_project_draft.fps.clamp(1.0, 240.0);
        let sample_rate = self.new_project_draft.sample_rate.max(8000);
        let save_path = self.new_project_draft.save_path.trim().to_string();

        self.video = VideoState::default();
        self.audio = AudioState::default();
        self.timeline_ui = TimelineUi::default();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.layouts = WorkspaceLayout::defaults();
        self.active_layout = 0;
        self.video.loaded = true;
        self.video.is_demo = false;
        self.video.filename = name.clone();
        self.video.fw = width as usize; self.video.fh = height as usize;
        self.video.source_w = width; self.video.source_h = height;
        self.video.fps = fps; self.video.duration = 1.0; self.video.playhead = 0.0;
        self.video.dirty = true;
        self.audio.sample_rate = sample_rate;
        self.audio.channels = 2; self.audio.duration = 0.0; self.audio.samples.clear(); self.audio.loaded = false; self.audio.is_demo = false;
        self.audio.playhead = 0.0; self.audio.sel_start = 0.0; self.audio.sel_end = 0.0;
        self.plugins.set_sample_rate(sample_rate);
        self.project_name = name;
        self.project_path = if save_path.is_empty() { None } else { Some(std::path::PathBuf::from(save_path)) };
        self.project_dirty = false;
        self.video.status = format!("New project · {}×{} · {:.3} fps · {} Hz", width, height, fps, sample_rate);
        self.reload_playback_buffer();
        self.new_project_open = false;
        let _ = ctx;
    }

    // ---------------- Undo / Redo ----------------
    const UNDO_LIMIT: usize = 200;

    /// Snapshot current editable state before a mutation. No-op while
    /// restoring. Clears redo. Caps history.
    fn push_undo(&mut self) {
        if self.undo_in_progress { return; }
        self.undo_stack.push(UndoSnapshot::capture(self));
        if self.undo_stack.len() > Self::UNDO_LIMIT { self.undo_stack.remove(0); }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) {
        if let Some(snap) = self.undo_stack.pop() {
            let current = UndoSnapshot::capture(self);
            self.redo_stack.push(current);
            self.undo_in_progress = true;
            snap.restore(self);
            self.undo_in_progress = false;
            self.video.status = "Undo".into();
        }
    }

    pub fn redo(&mut self) {
        if let Some(snap) = self.redo_stack.pop() {
            let current = UndoSnapshot::capture(self);
            self.undo_stack.push(current);
            self.undo_in_progress = true;
            snap.restore(self);
            self.undo_in_progress = false;
            self.video.status = "Redo".into();
        }
    }

    fn can_undo(&self) -> bool { !self.undo_stack.is_empty() }
    fn can_redo(&self) -> bool { !self.redo_stack.is_empty() }

    /// Floating window for the last applied preset (top-level; never inside a scroll area).
    fn render_selected_fx_window(&mut self, ctx: &egui::Context) {
        let Some(name) = self.selected_fx.clone() else { return; };
        let mut open = true;
        egui::Window::new(format!("Effect — {}", name))
            .id(egui::Id::new("grain_selected_fx"))
            .collapsible(false)
            .resizable(true)
            .open(&mut open)
            .default_width(320.0)
            .min_width(240.0)
            .min_height(140.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("Applied to timeline · {:?} event", self.video.fx_chain_level)).color(SUB).size(10.0));
                ui.separator();
                ui.label(RichText::new("Tune in Properties. Reorderable event FX and per-clip assignment are preserved.").color(INK).size(10.5));
                ui.horizontal(|ui| {
                    if ui.button("Apply again").clicked() { self.apply_video_fx_preset(&name); }
                    if ui.button("Close").clicked() { self.selected_fx = None; }
                });
            });
        if !open { self.selected_fx = None; }
    }

    fn render_effect_popup(&mut self, ctx: &egui::Context) {
        let Some((name, target)) = self.effect_popup.clone() else { return; };
        let mut open = true;
        egui::Window::new(format!("Effect Controls — {}", name)).id(egui::Id::new("grain_effect_controls"))
            .collapsible(false).resizable(true).scroll([false, true]).default_width(360.0).min_width(280.0).min_height(200.0).open(&mut open)
            .show(ctx, |ui| {
                // Window-native scroll (builder .scroll): shrinking the
                // resizable window scrolls the slider stack instead of the
                // window auto-resizing/clipping.
                ui.label(RichText::new("Vegas-style effect window (live preview)").color(SUB).size(11.0));
                ui.separator();
                if let Some(r) = target {
                    let mut popup_changed = false;
                    let mut popup_remove = false;
                    let mut clip_found = false;
                    if let Some(c) = self.video_clip_mut(r) {
                        clip_found = true;
                        let fx = c.ofx_chain.last_mut();
                        if let Some(fx) = fx {
                            ui.label(RichText::new(format!("Target clip: {} — {}", c.name, fx.ident)).color(INK));
                            popup_changed |= ui.checkbox(&mut fx.enabled, "Enabled").changed();
                            popup_changed |= ui.add(egui::Slider::new(&mut fx.mix, 0.0..=100.0).clamp_to_range(false).text("Mix %")).changed();
                            popup_changed |= ui.add(egui::Slider::new(&mut fx.intensity, 0.0..=4.0).clamp_to_range(false).text("Intensity")).changed();
                            match ofx_any_params_ui(ui, fx) {
                                Some(changed) => popup_changed |= changed,
                                None => {
                                    popup_changed |= ui.add(egui::Slider::new(&mut fx.p_a, 0.0..=1.0).clamp_to_range(false).text("Param A")).changed();
                                    popup_changed |= ui.add(egui::Slider::new(&mut fx.p_b, 0.0..=200.0).clamp_to_range(false).text("Param B")).changed();
                                }
                            }
                            if ui.button("Remove this effect").clicked() {
                                popup_remove = true;
                            }
                        } else {
                            ui.label("No effect on clip.");
                        }
                    }
                    if !clip_found {
                        ui.label("Clip not found.");
                    }
                    if popup_remove {
                        if let Some(c) = self.video_clip_mut(r) { c.ofx_chain.pop(); }
                        popup_changed = true;
                    }
                    if popup_changed {
                        self.video.dirty = true;
                        self.project_dirty = true;
                    }
                } else {
                    ui.label(RichText::new("Global FX applied to preview grade.").color(INK));
                    ui.label(RichText::new(format!("Active: {}", name)).color(SUB));
                    let staged_grade = self.video.ofx_active.as_ref()
                        .map(|fx| fx.ident == name && grade_from_ofx_params(fx).is_some())
                        .unwrap_or(false);
                    if staged_grade {
                        let mut ch = false;
                        if let Some(fx) = &mut self.video.ofx_active {
                            ch |= ui.checkbox(&mut fx.enabled, "Enabled").changed();
                            ch |= ui.add(egui::Slider::new(&mut fx.mix, 0.0..=100.0).clamp_to_range(false).text("Mix %")).changed();
                            ch |= ui.add(egui::Slider::new(&mut fx.intensity, 0.0..=4.0).clamp_to_range(false).text("Intensity")).changed();
                            if let Some(gch) = ofx_any_params_ui(ui, fx) { ch |= gch; }
                        }
                        if ch { self.video.dirty = true; self.project_dirty = true; }
                    } else {
                        // Global grade fields (the preset path writes these).
                        let mut ch = false;
                        ch |= ui.add(egui::Slider::new(&mut self.video.vb, -200.0..=1000.0).clamp_to_range(false).text("Brightness")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vc, -200.0..=1000.0).clamp_to_range(false).text("Contrast")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vs, -200.0..=1000.0).clamp_to_range(false).text("Saturation")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vh, -720.0..=720.0).clamp_to_range(false).text("Hue")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vbl, 0.0..=100.0).clamp_to_range(false).text("Blur")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vv, 0.0..=3.0).clamp_to_range(false).text("Vignette")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vgr, 0.0..=3.0).clamp_to_range(false).text("Film grain")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vsc, 0.0..=3.0).clamp_to_range(false).text("Scanlines")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vpx, 0.0..=128.0).clamp_to_range(false).text("Pixelate")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vpo, 0.0..=2.0).clamp_to_range(false).text("Posterize")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vrgb, 0.0..=128.0).clamp_to_range(false).text("RGB split")).changed();
                        ch |= ui.add(egui::Slider::new(&mut self.video.vwh, 0.0..=128.0).clamp_to_range(false).text("Wave")).changed();
                        ui.horizontal(|ui| {
                            ui.label("Look");
                            for (label, val) in [("None", LookType::None), ("Gray", LookType::Grayscale), ("Sepia", LookType::Sepia), ("Invert", LookType::Invert)] {
                                if ui.selectable_label(self.video.look == val, label).clicked() { self.video.look = val; ch = true; }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Mirror");
                            for (label, val) in [("None", MirrorType::None), ("Left", MirrorType::Left), ("Right", MirrorType::Right), ("Top", MirrorType::Top), ("Bottom", MirrorType::Bottom)] {
                                if ui.selectable_label(self.video.mirror == val, label).clicked() { self.video.mirror = val; ch = true; }
                            }
                        });
                        if ch { self.video.dirty = true; self.project_dirty = true; }
                    }
                    if ui.button("Open Video FX dock").clicked() { self.dock = DockTab::VideoFx; }
                }
            });
        if !open { self.effect_popup = None; }
    }

    /// Cached ffprobe media info for `path` (probes once; failures cached).
    fn media_info_for(&mut self, path: &std::path::Path) -> Option<media_engine::MediaInfo> {
        if let Some(cached) = self.media_info_cache.get(path) {
            return cached.clone();
        }
        let info = media_engine::probe_media_info(path).ok();
        self.media_info_cache.insert(path.to_path_buf(), info.clone());
        info
    }

    fn render_clip_props_popup(&mut self, ctx: &egui::Context) {
        let Some(r) = self.clip_props_popup else { return; };
        let clip_path = self.video_clip(r).and_then(|c| c.path.clone());
        let clip_info = match &clip_path {
            Some(p) => self.media_info_for(p),
            None => None,
        };
        let mut want_ffplay = false;
        let mut open = true;
        egui::Window::new("Clip Properties").id(egui::Id::new("grain_clip_properties"))
            .collapsible(false).resizable(true).scroll([false, true]).default_width(340.0).min_width(260.0).min_height(180.0).open(&mut open)
            .show(ctx, |ui| {
                if let Some(c) = self.video_clip_mut(r) {
                    ui.label(RichText::new(c.name.clone()).color(INK).strong());
                    ui.separator();
                    ui.horizontal(|ui| { ui.label("Start"); ui.add(egui::DragValue::new(&mut c.start).speed(0.01).suffix(" s")); });
                    ui.horizontal(|ui| { ui.label("Speed"); ui.add(egui::DragValue::new(&mut c.speed).speed(0.01).clamp_range(CLIP_SPEED_MIN..=CLIP_SPEED_MAX)); });
                    ui.horizontal(|ui| { ui.label("Track"); ui.add(egui::DragValue::new(&mut c.track).speed(0.05)); });
                    ui.horizontal(|ui| { ui.label("Duration (src)"); ui.add(egui::DragValue::new(&mut c.dur).speed(0.01).clamp_range(0.1..=36000.0)); });
                    ui.checkbox(&mut c.reversed, "Reversed");
                    ui.separator();
                    ui.label(RichText::new(format!("Effects: {}", c.effective_ofx_chain().len())).color(SUB));
                    // ffprobe media info (cached) + ffplay reference playback.
                    ui.separator();
                    ui.label(RichText::new("Media (ffprobe)").color(SUB).size(10.0));
                    match &clip_info {
                        Some(info) => {
                            let vc = info.video_codec.clone().unwrap_or_else(|| "—".to_string());
                            ui.label(RichText::new(format!(
                                "Video: {} · {}×{} · {:.2} fps · {:.2}s",
                                vc, info.width, info.height, info.fps, info.duration)).size(11.0));
                            if let Some(ac) = &info.audio_codec {
                                let sr = info.sample_rate.map(|s| s.to_string()).unwrap_or_else(|| "?".to_string());
                                let ch = info.channels.map(|n| n.to_string()).unwrap_or_else(|| "?".to_string());
                                ui.label(RichText::new(format!("Audio: {} · {} Hz · {} ch", ac, sr, ch)).color(SUB).size(11.0));
                            }
                            if let Some(fmt) = &info.format_name {
                                ui.label(RichText::new(format!("Container: {}", fmt)).color(SUB).size(11.0));
                            }
                        }
                        None => {
                            if clip_path.is_some() {
                                let hint = if media_engine::find_tool("ffprobe").is_none() {
                                    "ffprobe not found — install FFmpeg (brew install ffmpeg)"
                                } else {
                                    "ffprobe could not read this file"
                                };
                                ui.label(RichText::new(hint).color(SUB).size(11.0));
                            } else {
                                ui.label(RichText::new("Generator clip — no source file").color(SUB).size(11.0));
                            }
                        }
                    }
                    if clip_path.is_some() && ui.button("Play in ffplay").clicked() {
                        want_ffplay = true;
                    }
                    if ui.button("Open full Inspector").clicked() { self.dock = DockTab::Properties; self.clip_props_popup = None; }
                    self.video.dirty = true;
                    self.project_dirty = true;
                } else {
                    ui.label("Selected clip not found.");
                }
            });
        if want_ffplay {
            if let Some(p) = &clip_path {
                self.video.status = match media_engine::play_with_ffplay(p) {
                    Ok(msg) => msg,
                    Err(e) => e,
                };
            }
        }
        if !open { self.clip_props_popup = None; }
    }

    fn render_project_popups(&mut self, ctx: &egui::Context) {
        // `edit.jpg` reference screenshot (not claimed pixel-matched).
        if self.edit_reference_open {
            let mut open = true;
            egui::Window::new("Edit Reference (edit.jpg)").id(egui::Id::new("grain_edit_reference")).collapsible(false).resizable(true).min_width(240.0).min_height(160.0)
                .anchor(egui::Align2::RIGHT_TOP, vec2(-78.0, 54.0)).open(&mut open).show(ctx, |ui| {
                    if let Some(tex) = &self.edit_tex {
                        ui.label(RichText::new("Reference only; UI mixed honestly, not pixel-claimed.").color(SUB).size(11.0));
                        let size = tex.size_vec2();
                        // Fit the (resizable) window: scale to available space.
                        let scale = (ui.available_width().max(80.0) / size.x.max(1.0))
                            .min(ui.available_height().max(60.0) / size.y.max(1.0));
                        ui.image((tex.id(), egui::vec2(size.x * scale, size.y * scale)));
                    } else {
                        ui.label("edit.jpg not loaded");
                    }
                });
            if !open { self.edit_reference_open = false; }
        }
        if self.close_project_open {
            let mut open = true;
            let win_title = if self.pending_close_window { "Close Window" } else { "Close Project" };
            egui::Window::new(win_title).id(egui::Id::new("grain_close_project")).collapsible(false).resizable(true).min_width(260.0).anchor(egui::Align2::CENTER_CENTER, [0.0,0.0]).open(&mut open).show(ctx, |ui| {
                ui.label(RichText::new(if self.pending_close_window {
                    format!("Close window and “{}”?", self.project_name)
                } else {
                    format!("Close “{}”?", self.project_name)
                }).color(INK).size(12.0));
                ui.label(RichText::new("Save changes, discard them, or cancel.").color(SUB).size(10.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        if self.save_current_project() { self.close_project(ctx); }
                    }
                    if ui.button("Don't Save").clicked() { self.close_project(ctx); }
                    if ui.button("Cancel").clicked() { self.close_project_open = false; self.pending_close_window = false; }
                });
            });
            if !open { self.close_project_open = false; self.pending_close_window = false; }
        }

        if self.new_project_open {
            let mut open = true;
            egui::Window::new("New Project").id(egui::Id::new("grain_new_project")).collapsible(false).resizable(true).anchor(egui::Align2::CENTER_CENTER, [0.0,0.0]).default_width(360.0).min_width(300.0).open(&mut open).show(ctx, |ui| {
                ui.label(RichText::new("Project properties").color(ACCENT).size(11.0));
                let d = &mut self.new_project_draft;
                ui.horizontal(|ui| { ui.label("Name"); ui.text_edit_singleline(&mut d.name); });
                ui.horizontal(|ui| { ui.label("Width"); ui.add(egui::DragValue::new(&mut d.width).speed(1).clamp_range(16..=7680)); });
                ui.horizontal(|ui| { ui.label("Height"); ui.add(egui::DragValue::new(&mut d.height).speed(1).clamp_range(16..=4320)); });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Resolution");
                    for (label, w, h) in resolution_presets() {
                        if ui.small_button(label).clicked() { d.width = w; d.height = h; }
                    }
                });
                ui.horizontal(|ui| { ui.label("Frame rate"); ui.add(egui::DragValue::new(&mut d.fps).speed(0.01).clamp_range(1.0..=240.0)); });
                ui.horizontal(|ui| { ui.label("Audio rate"); ui.add(egui::DragValue::new(&mut d.sample_rate).speed(1).clamp_range(8000..=192000)); });
                ui.horizontal(|ui| { ui.label("Save to"); ui.text_edit_singleline(&mut d.save_path); });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Create").clicked() { self.create_new_project(ctx); }
                    if ui.button("Cancel").clicked() { self.new_project_open = false; }
                });
            });
            if !open { self.new_project_open = false; }
        }

        self.render_project_properties(ctx);
    }

    /// Vegas-style "Project Properties" for the current project.
    fn render_project_properties(&mut self, ctx: &egui::Context) {
        if !self.project_properties_open { return; }
        let mut open = true;
        egui::Window::new("Project Properties").id(egui::Id::new("grain_project_properties")).collapsible(false).resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_width(400.0).min_width(320.0).min_height(240.0)
            .open(&mut open).show(ctx, |ui| {
                ui.label(RichText::new("Project properties").color(ACCENT).size(11.0));
                let d = &mut self.project_props_draft;
                ui.horizontal(|ui| { ui.label("Name"); ui.text_edit_singleline(&mut d.name); });
                ui.horizontal(|ui| { ui.label("Width"); ui.add(egui::DragValue::new(&mut d.width).speed(1).clamp_range(16..=7680)); });
                ui.horizontal(|ui| { ui.label("Height"); ui.add(egui::DragValue::new(&mut d.height).speed(1).clamp_range(16..=4320)); });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Resolution");
                    for (label, w, h) in resolution_presets() {
                        if ui.small_button(label).clicked() { d.width = w; d.height = h; }
                    }
                });
                ui.horizontal(|ui| { ui.label("Frame rate"); ui.add(egui::DragValue::new(&mut d.fps).speed(0.01).clamp_range(1.0..=240.0)); });
                ui.horizontal(|ui| { ui.label("Audio rate"); ui.add(egui::DragValue::new(&mut d.sample_rate).speed(1).clamp_range(8000..=192000)); });
                ui.label(RichText::new(format!("Project file: {}", self.project_path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(unsaved)".into()))).color(SUB).size(11.0));
                ui.label(RichText::new(format!("{} tracks · {} clip(s) · dirty: {}", 1 + self.video.extra_tracks.len(), self.video.seq.len() + self.video.extra_tracks.iter().map(|t| t.len()).sum::<usize>(), self.project_dirty)).color(SUB).size(11.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        let name = self.project_props_draft.name.clone();
                        let width = self.project_props_draft.width.max(16) & !1;
                        let height = self.project_props_draft.height.max(16) & !1;
                        let fps = self.project_props_draft.fps.clamp(1.0, 240.0);
                        let sample_rate = self.project_props_draft.sample_rate.max(8000);
                        self.push_undo();
                        self.project_name = name;
                        self.video.source_w = width; self.video.source_h = height;
                        self.video.fps = fps;
                        self.audio.sample_rate = sample_rate;
                        self.plugins.set_sample_rate(sample_rate);
                        self.video.dirty = true;
                        self.project_dirty = true;
                        self.reload_playback_buffer();
                        self.project_properties_open = false;
                    }
                    if ui.button("Cancel").clicked() { self.project_properties_open = false; }
                });
            });
        if !open { self.project_properties_open = false; }
    }

    fn render_go_to_time_popup(&mut self, ctx: &egui::Context) {
        if !self.go_to_time_open { return; }
        let mut open = true;
        egui::Window::new("Go to Time").id(egui::Id::new("grain_go_to_time"))
            .collapsible(false).resizable(true).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open).default_width(300.0).min_width(240.0).show(ctx, |ui| {
                ui.label(RichText::new("Jump playhead to exact timecode").color(SUB).size(10.0));
                let response = ui.add(egui::TextEdit::singleline(&mut self.go_to_time_input)
                    .hint_text(format!("{} or seconds", fmt_tc_frames(self.video.playhead))).desired_width(ui.available_width()));
                ui.label(RichText::new(format!("fps {:.3} · total {}", self.video.fps, fmt_tc_frames(self.video.total()))).color(SUB).size(11.0));
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Go").clicked() || enter {
                    if let Some(t) = parse_timecode(&self.go_to_time_input, self.video.fps) {
                        self.seek_transport(t.min(self.timeline_end()));
                        self.go_to_time_open = false;
                    }
                }
                if ui.button("Cancel").clicked() { self.go_to_time_open = false; }
            });
        if !open { self.go_to_time_open = false; }
    }

    /// DaVinci-Resolve-style per-clip inspector. Separate from global `VideoState`
    /// `Properties`. Edits the selected `VideoClip`/`OverlayClip`/`MusicClip`/
    /// `TextOverlay` (undoable); global color/effects below still apply.
    fn render_keymap_ui(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Keymap").size(11.0)).show(ui, |ui| {
            ui.label(RichText::new("Single keys or Delete/Backspace/Space/Enter/Esc/Arrow/Home/End/Plus/Minus. Cmd/Ctrl added by shortcut logic.").color(SUB).size(10.0));
            let edit = |ui: &mut Ui, label: &str, val: &mut String| {
                ui.horizontal(|ui| { ui.label(label); ui.add(egui::TextEdit::singleline(val).desired_width(90.0)); });
            };
            edit(ui, "Undo", &mut self.keymap.undo);
            edit(ui, "Redo", &mut self.keymap.redo);
            edit(ui, "Marker", &mut self.keymap.marker);
            edit(ui, "Snap", &mut self.keymap.snap);
            edit(ui, "Split", &mut self.keymap.split);
            edit(ui, "Duplicate", &mut self.keymap.duplicate);
            edit(ui, "Delete", &mut self.keymap.delete);
            edit(ui, "Select all", &mut self.keymap.select_all);
            if ui.button("Reset keymap").clicked() { self.keymap = Keymap::default(); }
        });
    }

    fn render_clip_properties(&mut self, ui: &mut Ui) {
        let sel_uid = self.timeline_ui.selection.first().copied();
        let (_, _, refs) = self.timeline_snapshot();
        let r = sel_uid.and_then(|u| refs.get(&u).copied());
        let gen_kind = r.and_then(|r| self.video_clip(r)).and_then(|c| c.gen);
        let title = gen_kind
            .map(|g| format!("Generator - {}", g.label()))
            .unwrap_or_else(|| "Clip Properties".into());
        ui.add_space(4.0);
        egui::CollapsingHeader::new(RichText::new(title).color(INK).size(12.0))
            .default_open(true)
            .show(ui, |ui| {
                let Some(r) = r else {
                    ui.label(RichText::new("No clip selected").color(SUB).size(10.0));
                    return;
                };
                // DaVinci-style sections.
                match r {
                    ItemRef::V1(_) | ItemRef::Video { .. } => {
                        let (name, start, dur, a, b, speed, track, src, gen, gen_kind, gen_params, compound, reversed) = {
                            let c = match r {
                                ItemRef::V1(i) => self.video.seq.get(i),
                                ItemRef::Video { track, index } => self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)),
                                _ => None,
                            };
                            match c {
                                Some(c) => (c.name.clone(), c.start, c.dur, c.a, c.b, c.speed, c.track,
                                    c.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(generator)".into()),
                                    c.gen.map(|g| g.label().to_string()).unwrap_or_else(|| "None".into()),
                                    c.gen, c.gen_params.clone(), c.compound.is_some(), c.reversed),
                                None => return,
                            }
                        };
                        let kind = if matches!(r, ItemRef::V1(_)) { "V1" } else { "V2+" };
                        ui.label(RichText::new(format!("Video · {} · track {}", kind, track)).color(ACCENT).size(10.0));

                        // --- Clip ---
                        ui.label(RichText::new("Clip").color(SUB).size(10.0));
                        let mut name_v = name;
                        if ui.text_edit_singleline(&mut name_v).changed() {
                            self.push_undo();
                            if let Some(c) = self.video_clip_mut(r) { c.name = name_v; }
                            self.video.dirty = true; self.project_dirty = true;
                        }
                        ui.horizontal(|ui| { ui.label("Source"); ui.label(RichText::new(src).color(SUB).size(11.0)); });
                        if ui.add(egui::Button::new(RichText::new("Replace Media…").size(10.5)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE))).clicked() {
                            if let Some(p) = media_engine::pick_file_dialog("Replace clip media") {
                                self.push_undo();
                                if let Some(c) = self.video_clip_mut(r) {
                                    c.path = Some(p.clone());
                                    c.gen = None;
                                    c.name = p.file_name().and_then(|n| n.to_str()).unwrap_or(&c.name).to_string();
                                }
                                self.video.video_stream = None;
                                self.video.dirty = true;
                                self.project_dirty = true;
                                self.video.status = "Clip media replaced.".into();
                            }
                        }
                        ui.label(RichText::new(format!("Generator: {} · Compound: {}", gen, compound)).color(SUB).size(11.0));

                        // Screenshot-style generator inspector: Video / File /
                        // Generator Settings rows above the editable generator.
                        if let Some(g) = gen_kind {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Video").color(SUB).size(11.0));
                                ui.label(RichText::new("|").color(LINE).size(11.0));
                                ui.label(RichText::new("File").color(SUB).size(11.0));
                                ui.label(RichText::new("|").color(LINE).size(11.0));
                                ui.label(RichText::new("Generator Settings").color(ACCENT).size(11.0));
                            });
                            ui.label(RichText::new(format!("Generator - {}", g.label())).color(INK).size(12.0));
                            let clip_uid = self.video_clip(r).map(|c| c.uid);
                            let playhead = self.video.playhead;
                            let key_prefix = format!("gen:{}", clip_uid.unwrap_or(0));
                            let mut gp = gen_params;
                            if generator_params_ui(ui, g, &mut gp, &key_prefix, playhead, &mut self.video.property_keyframes) {
                                self.push_undo();
                                if let Some(c) = self.video_clip_mut(r) { c.gen_params = gp; }
                                self.video.dirty = true;
                                self.project_dirty = true;
                                self.video.last_frame_key.clear();
                            }
                            ui.separator();
                        }

                        // --- Video ---
                        ui.label(RichText::new("Video").color(SUB).size(10.0));
                        let mut start_v = start;
                        // The editable "Duration" is the visible timeline length,
                        // not the raw source duration. They differ when a clip is
                        // trimmed or speed-adjusted.
                        let mut len_v = (b - a).max(0.0) * dur / speed.max(0.01);
                        let mut speed_v = speed;
                        let mut track_v = track as i32;
                        let mut a_v = a;
                        let mut b_v = b;
                        let mut reversed_v = reversed;
                        let min_clip = timeline::MIN_CLIP;
                        let changed_start = ui.add(egui::DragValue::new(&mut start_v).speed(0.01).clamp_range(0.0..=1e6).prefix("Start ")).changed();
                        let changed_len = ui.add(egui::DragValue::new(&mut len_v).speed(0.05).clamp_range(min_clip..=1e6).prefix("Duration ").suffix("s").fixed_decimals(2)).changed();
                        let changed_speed = ui.add(egui::DragValue::new(&mut speed_v).speed(0.01).clamp_range(CLIP_SPEED_MIN..=CLIP_SPEED_MAX).prefix("Speed ")).changed();
                        let changed_track = ui.add(egui::DragValue::new(&mut track_v).speed(1).clamp_range(0..=255).prefix("Track ")).changed();
                        let changed_in = ui.add(egui::DragValue::new(&mut a_v).speed(0.001).clamp_range(0.0..=1.0).prefix("In ")).changed();
                        let changed_out = ui.add(egui::DragValue::new(&mut b_v).speed(0.001).clamp_range(0.0..=1.0).prefix("Out ")).changed();
                        let changed_rev = ui.checkbox(&mut reversed_v, "Reverse clip").changed();
                        ui.label(RichText::new(format!("Source {:.3}s · Length {:.3}s · In {:.1}% · Out {:.1}%", dur, len_v, a * 100.0, b * 100.0)).color(SUB).size(11.0));

                        if changed_start || changed_len || changed_speed || changed_track || changed_in || changed_out || changed_rev {
                            self.push_undo();
                            if let Some(c) = self.video_clip_mut(r) {
                                c.start = start_v.max(0.0);
                                c.speed = speed_v.clamp(CLIP_SPEED_MIN, CLIP_SPEED_MAX);
                                c.a = a_v.clamp(0.0, 1.0);
                                c.b = b_v.clamp(c.a + 0.001, 1.0);
                                c.reversed = reversed_v;
                                if changed_len {
                                    c.set_timeline_len(len_v, min_clip);
                                }
                                let new_track = track_v.max(0) as usize;
                                c.track = new_track;
                            }
                            self.video.dirty = true; self.project_dirty = true;
                            self.video.video_stream = None;
                            self.sync_duration_to_clips();
                            self.reload_playback_buffer();
                        }

                        // --- Color / Effects note ---
                        ui.label(RichText::new("Color/Effects").color(SUB).size(10.0));
                        ui.label(RichText::new("Global grade is edited in Color. Per-clip OFX is applied to this event; staged OFX is a global master.").color(SUB).size(11.0));
                        let mut chain = self.video_clip(r).map(|c| c.effective_ofx_chain()).unwrap_or_default();
                        ui.label(RichText::new(format!("Clip effect stack ({})", chain.len())).color(ACCENT).size(11.0));
                        let mut chain_changed = false;
                        let mut remove_idx: Option<usize> = None;
                        let mut move_up: Option<usize> = None;
                        let mut move_down: Option<usize> = None;
                        for i in 0..chain.len() {
                            let ident = chain[i].ident.clone();
                            let kind = chain[i].kind;
                            let enabled_i = chain[i].enabled;
                            let hdr = if enabled_i {
                                format!("#{} {} ({:?})", i + 1, ident, kind)
                            } else {
                                format!("#{} {} ({:?}) — bypassed", i + 1, ident, kind)
                            };
                            egui::CollapsingHeader::new(RichText::new(hdr).color(if enabled_i { INK } else { SUB }).size(11.0))
                                .default_open(i == 0)
                                .show(ui, |ui| {
                                    let fx = &mut chain[i];
                                    chain_changed |= ui.checkbox(&mut fx.enabled, "Enabled").changed();
                                    chain_changed |= ui.horizontal(|ui| { ui.label("Mix"); ui.add(Slider::new(&mut fx.mix, 0.0..=100.0).clamp_to_range(false)).changed() }).inner;
                                    chain_changed |= ui.horizontal(|ui| { ui.label("Intensity"); ui.add(Slider::new(&mut fx.intensity, 0.0..=5.0).clamp_to_range(false)).changed() }).inner;
                                    match ofx_any_params_ui(ui, fx) {
                                        Some(changed) => chain_changed |= changed,
                                        None => {
                                            chain_changed |= ui.horizontal(|ui| { ui.label("Primary"); ui.add(Slider::new(&mut fx.p_a, -10.0..=10.0).clamp_to_range(false)).changed() }).inner;
                                            chain_changed |= ui.horizontal(|ui| { ui.label("Secondary"); ui.add(Slider::new(&mut fx.p_b, -100.0..=100.0).clamp_to_range(false)).changed() }).inner;
                                        }
                                    }
                                    // Real plug-in parameters beyond the first
                                    // component: choices, booleans, text and
                                    // extra dimensions, plus ◆ keyframes.
                                    if fx.binary_path.is_some() {
                                        let real_ps: Vec<ofx_host::OfxRealParam> = self.ofx_plugins.iter()
                                            .find(|p| p.identifier == fx.ident)
                                            .map(|p| p.real_params.clone()).unwrap_or_default();
                                        let clip_uid = self.video_clip(r).and_then(|c| Some(c.uid));
                                        for rp in &real_ps {
                                            if rp.secret { continue; }
                                            let label = if rp.label.is_empty() { rp.name.as_str() } else { rp.label.as_str() };
                                            match rp.ty.as_str() {
                                                "Choice" if !rp.options.is_empty() => {
                                                    let cur = fx.num_values.get(&rp.name).and_then(|v| v.first().copied()).unwrap_or(0.0) as i64;
                                                    let cur = cur.clamp(0, rp.options.len() as i64 - 1) as usize;
                                                    let mut sel = cur;
                                                    egui::ComboBox::from_id_source(format!("ofx_choice_{}_{}", fx.ident, rp.name))
                                                        .selected_text(rp.options.get(sel).cloned().unwrap_or_default())
                                                        .show_ui(ui, |ui| {
                                                            for (oi, o) in rp.options.iter().enumerate() {
                                                                ui.selectable_value(&mut sel, oi, o);
                                                            }
                                                        });
                                                    if sel != cur {
                                                        fx.num_values.insert(rp.name.clone(), vec![sel as f64]);
                                                        chain_changed = true;
                                                    }
                                                    ui.label(RichText::new(label).color(SUB).size(9.0));
                                                }
                                                "StrChoice" if !rp.options.is_empty() => {
                                                    let cur_txt = fx.text_values.get(&rp.name).cloned().unwrap_or_else(|| rp.default_text.clone());
                                                    let mut sel = rp.options.iter().position(|o| o == &cur_txt).unwrap_or(0);
                                                    egui::ComboBox::from_id_source(format!("ofx_strchoice_{}_{}", fx.ident, rp.name))
                                                        .selected_text(rp.options.get(sel).cloned().unwrap_or_default())
                                                        .show_ui(ui, |ui| {
                                                            for (oi, o) in rp.options.iter().enumerate() {
                                                                ui.selectable_value(&mut sel, oi, o);
                                                            }
                                                        });
                                                    let chosen = rp.options.get(sel).cloned().unwrap_or_default();
                                                    if chosen != cur_txt {
                                                        fx.text_values.insert(rp.name.clone(), chosen);
                                                        chain_changed = true;
                                                    }
                                                    ui.label(RichText::new(label).color(SUB).size(9.0));
                                                }
                                                "Boolean" => {
                                                    let cur = fx.num_values.get(&rp.name).and_then(|v| v.first().copied()).unwrap_or(0.0) != 0.0;
                                                    let mut on = cur;
                                                    if ui.checkbox(&mut on, label).changed() {
                                                        fx.num_values.insert(rp.name.clone(), vec![if on { 1.0 } else { 0.0 }]);
                                                        chain_changed = true;
                                                    }
                                                }
                                                "String" | "Custom" => {
                                                    let mut txt = fx.text_values.get(&rp.name).cloned().unwrap_or_else(|| rp.default_text.clone());
                                                    ui.horizontal(|ui| {
                                                        ui.label(RichText::new(label).color(SUB).size(10.0));
                                                        if ui.add(egui::TextEdit::singleline(&mut txt).desired_width(150.0)).changed() {
                                                            fx.text_values.insert(rp.name.clone(), txt.clone());
                                                            chain_changed = true;
                                                        }
                                                    });
                                                }
                                                _ => {
                                                    // Extra dimensions (components 1..) as sliders.
                                                    if rp.dimension > 1 {
                                                        let vals = fx.num_values.entry(rp.name.clone()).or_insert_with(|| rp.default_num.clone());
                                                        while vals.len() < rp.dimension {
                                                            vals.push(rp.default_num.get(vals.len()).copied().unwrap_or(0.0));
                                                        }
                                                        for d in 1..rp.dimension.min(vals.len()) {
                                                            let dlabel = rp.dimension_labels.get(d).filter(|s| !s.is_empty()).map(|s| s.as_str()).unwrap_or("");
                                                            let lo = rp.display_min.get(d).or_else(|| rp.min.get(d)).copied().filter(|v| v.is_finite()).unwrap_or(-100.0) as f32;
                                                            let hi = rp.display_max.get(d).or_else(|| rp.max.get(d)).copied().filter(|v| v.is_finite() && *v - lo as f64 <= 1e6).unwrap_or(100.0) as f32;
                                                            let mut v = vals[d] as f32;
                                                            if ui.horizontal(|ui| {
                                                                ui.label(RichText::new(format!("{label}[{d}] {dlabel}")).color(SUB).size(10.0));
                                                                ui.add(Slider::new(&mut v, lo..=hi.max(lo + 0.001)))
                                                            }).response.changed() {
                                                                vals[d] = v as f64;
                                                                chain_changed = true;
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            // ◆ keyframe toggle for numeric params.
                                            if ofx_host::ofx_real_param_is_numeric(&rp.ty) && rp.dimension >= 1 {
                                                let key = ofx_pk_key(clip_uid, &fx.ident, &rp.name);
                                                let t = self.video.playhead;
                                                let has = self.video.property_keyframes.has_number(&key, t);
                                                let cur_v = fx.num_values.get(&rp.name).and_then(|v| v.first().copied()).unwrap_or(0.0) as f32;
                                                if ui.small_button(if has { "◆" } else { "◇" })
                                                    .on_hover_text(format!("Keyframe {label} at playhead ({} keys)", self.video.property_keyframes.numbers.get(&key).map(|tr| tr.len()).unwrap_or(0)))
                                                    .clicked() {
                                                    if has {
                                                        self.video.property_keyframes.remove_number(&key, t);
                                                    } else {
                                                        self.video.property_keyframes.set_number(&key, t, cur_v);
                                                    }
                                                    self.video.dirty = true;
                                                    self.project_dirty = true;
                                                }
                                            }
                                        }
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Remove").clicked() { remove_idx = Some(i); }
                                        if i > 0 && ui.small_button("Up").clicked() { move_up = Some(i); }
                                        if i + 1 < chain.len() && ui.small_button("Down").clicked() { move_down = Some(i); }
                                        if ui.small_button("Stage").clicked() { self.video.ofx_active = Some(chain[i].clone()); self.video.dirty = true; self.project_dirty = true; }
                                    });
                                });
                        }
                        if let Some(i) = remove_idx { if i < chain.len() { chain.remove(i); chain_changed = true; } }
                        if let Some(i) = move_up { if i > 0 && i < chain.len() { chain.swap(i - 1, i); chain_changed = true; } }
                        if let Some(i) = move_down { if i + 1 < chain.len() { chain.swap(i, i + 1); chain_changed = true; } }
                        ui.horizontal(|ui| {
                            if ui.small_button("Add staged OFX").clicked() {
                                if let Some(fx) = self.video.ofx_active.clone() {
                                    chain.push(fx);
                                    chain_changed = true;
                                }
                            }
                            if ui.small_button("Clear chain").clicked() {
                                chain.clear();
                                chain_changed = true;
                            }
                        });
                        if chain_changed {
                            if let Some(c) = self.video_clip_mut(r) { c.ofx = None; c.ofx_chain = chain.clone(); }
                            self.video.dirty = true; self.project_dirty = true;
                        }
                        // Bulk: copy this clip's whole effect chain to every selected clip.
                        if self.timeline_ui.selection.len() > 1 {
                            if ui.small_button(format!("Apply chain to {} selected clips", self.timeline_ui.selection.len())).clicked() {
                                let chain_src = self.video_clip(r).map(|c| c.effective_ofx_chain()).unwrap_or_default();
                                let sel = self.timeline_ui.selection.clone();
                                let mut n = 0usize;
                                for uid in &sel {
                                    if let Some(c) = self.video_clip_mut_by_uid(*uid) {
                                        c.ofx = None;
                                        c.ofx_chain = chain_src.clone();
                                        n += 1;
                                    }
                                }
                                if n > 0 {
                                    self.video.dirty = true;
                                    self.project_dirty = true;
                                    self.video.status = format!("Applied effect chain to {n} selected clips");
                                }
                            }
                        }
                        ui.add_space(4.0);
                        if let Some(fx) = &mut self.video.ofx_active {
                            ui.label(RichText::new(format!("Staged OFX: {} ({:?})", fx.ident, fx.kind)).color(SUB).size(11.0));
                            let mut staged_changed = false;
                            staged_changed |= ui.checkbox(&mut fx.enabled, "Enabled").changed();
                            staged_changed |= ui.horizontal(|ui| { ui.label("Mix"); ui.add(Slider::new(&mut fx.mix, 0.0..=100.0).clamp_to_range(false)).changed() }).inner;
                            staged_changed |= ui.horizontal(|ui| { ui.label("Intensity"); ui.add(Slider::new(&mut fx.intensity, 0.0..=5.0).clamp_to_range(false)).changed() }).inner;
                            match ofx_any_params_ui(ui, fx) {
                                Some(changed) => staged_changed |= changed,
                                None => {
                                    staged_changed |= ui.horizontal(|ui| { ui.label("Primary"); ui.add(Slider::new(&mut fx.p_a, -10.0..=10.0).clamp_to_range(false)).changed() }).inner;
                                    staged_changed |= ui.horizontal(|ui| { ui.label("Secondary"); ui.add(Slider::new(&mut fx.p_b, -100.0..=100.0).clamp_to_range(false)).changed() }).inner;
                                }
                            }
                            if staged_changed { self.video.dirty = true; self.project_dirty = true; }
                            if ui.small_button("Bypass staged OFX").clicked() { self.video.ofx_active = None; self.video.dirty = true; self.project_dirty = true; }
                        } else {
                            ui.label(RichText::new("No staged global OFX.").color(SUB).size(11.0));
                        }

                        // --- Plug-ins for selected clip/event ----------------------
                        ui.label(RichText::new("Plug-ins on selected clip/event").color(SUB).size(10.0));
                        let active = self.plugins.active_count();
                        ui.label(RichText::new(format!("{} active · VST2/VST3/AU · real chain", active)).color(SUB).size(11.0));
                        // OpenFX staged on this event/clip.
                        if let Some(ofx) = &self.video.ofx_active {
                            ui.label(RichText::new(format!("OFX · {:?} · mix {:.0}% · intensity {:.2} · params {}", ofx.kind, ofx.mix, ofx.intensity, ofx.params.len())).color(ACCENT).size(11.0));
                        } else {
                            ui.label(RichText::new("No OFX effect staged on selected clip/event").color(SUB).size(11.0));
                        }
                        // Plugin chain slots (selected slot receives plug-ins in Plug-ins tab).
                        let mut any = false;
                        for (slot_idx, slot) in self.plugins.slots.iter().enumerate() {
                            if let Some(desc) = &slot.descriptor {
                                any = true;
                                let on = if slot.enabled { "on" } else { "off" };
                                ui.label(RichText::new(format!("#{} {} · {:?} · {} · {} · params {}",
                                    slot_idx + 1, desc.name, desc.format, slot.status(), on, slot.params.len())).color(INK).size(11.0));
                                if let Some(err) = &slot.last_error { ui.label(RichText::new(format!("error: {err}")).color(ACCENT2).size(11.0)); }
                            }
                        }
                        if !any { ui.label(RichText::new("No VST/VST3/AU plug-ins in chain").color(SUB).size(11.0)); }
                        ui.label(RichText::new("Check/scan in Dock → Plug-ins; selected slot receives plug-ins. Per-clip assignment not fully separate.").color(SUB).size(11.0));
                    }
                    ItemRef::Overlay(i) => {
                        let (nm, start, dur, x, y, sc, o) = match self.video.overlays.get(i) {
                            Some(o) => (o.nm.clone(), o.start, o.dur, o.x, o.y, o.s, o.o), None => return,
                        };
                        ui.label(RichText::new("Overlay (PiP)").color(ACCENT).size(10.0));
                        let mut nm_v = nm; let mut start_v = start; let mut dur_v = dur; let mut x_v = x; let mut y_v = y; let mut s_v = sc; let mut o_v = o;
                        let cn = ui.text_edit_singleline(&mut nm_v).changed();
                        let cs = ui.add(egui::DragValue::new(&mut start_v).speed(0.01).clamp_range(0.0..=1e6).prefix("Start ")).changed();
                        let cd = ui.add(egui::DragValue::new(&mut dur_v).speed(0.01).clamp_range(timeline::MIN_CLIP..=1e6).prefix("Duration ")).changed();
                        let cx = ui.add(egui::DragValue::new(&mut x_v).speed(0.1).prefix("X ")).changed();
                        let cy = ui.add(egui::DragValue::new(&mut y_v).speed(0.1).prefix("Y ")).changed();
                        let csc = ui.add(egui::DragValue::new(&mut s_v).speed(0.1).prefix("Size ")).changed();
                        let co = ui.add(egui::DragValue::new(&mut o_v).speed(0.1).clamp_range(0.0..=100.0).prefix("Opacity ")).changed();
                        if cn || cs || cd || cx || cy || csc || co {
                            self.push_undo();
                            if let Some(o) = self.video.overlays.get_mut(i) { o.nm = nm_v; o.start = start_v.max(0.0); o.dur = dur_v.max(timeline::MIN_CLIP); o.x = x_v; o.y = y_v; o.s = s_v; o.o = o_v; }
                            self.video.dirty = true; self.project_dirty = true;
                            self.sync_duration_to_clips();
                        }
                    }
                    ItemRef::Music(i) => {
                        let (nm, start, dur, vol, track, speed) = match self.video.music.get(i) {
                            Some(m) => (m.nm.clone(), m.start, m.dur, m.vol, m.track, m.speed), None => return,
                        };
                        ui.label(RichText::new("Audio").color(ACCENT).size(10.0));
                        let mut nm_v = nm; let mut start_v = start; let mut dur_v = dur; let mut vol_v = vol; let mut track_v = track as i32; let mut speed_v = speed;
                        let cn = ui.text_edit_singleline(&mut nm_v).changed();
                        let cs = ui.add(egui::DragValue::new(&mut start_v).speed(0.01).clamp_range(0.0..=1e6).prefix("Start ")).changed();
                        let cd = ui.add(egui::DragValue::new(&mut dur_v).speed(0.01).clamp_range(timeline::MIN_CLIP..=1e6).prefix("Duration ")).changed();
                        let cv = ui.add(egui::DragValue::new(&mut vol_v).speed(0.1).clamp_range(0.0..=200.0).prefix("Vol ")).changed();
                        let csp = ui.add(egui::DragValue::new(&mut speed_v).speed(0.01).clamp_range(MUSIC_SPEED_MIN..=MUSIC_SPEED_MAX).prefix("Speed ")).changed();
                        let ct = ui.add(egui::DragValue::new(&mut track_v).speed(1).clamp_range(0..=255).prefix("Track ")).changed();
                        ui.label(RichText::new(format!("Timeline length {:.3}s", dur_v / speed_v.max(0.01))).color(SUB).size(11.0));
                        if cn || cs || cd || cv || csp || ct {
                            self.push_undo();
                            if let Some(m) = self.video.music.get_mut(i) { m.nm = nm_v; m.start = start_v.max(0.0); m.dur = dur_v.max(timeline::MIN_CLIP); m.vol = vol_v; m.speed = speed_v.clamp(MUSIC_SPEED_MIN, MUSIC_SPEED_MAX); m.track = track_v.max(0) as usize; }
                            self.video.dirty = true; self.project_dirty = true;
                            self.sync_duration_to_clips();
                            self.reload_playback_buffer();
                        }
                    }
                    ItemRef::Text(i) => {
                        let (t, size, x, y, a, b, col) = match self.video.texts.get(i) {
                            Some(t) => (t.t.clone(), t.size, t.x, t.y, t.a, t.b, t.col), None => return,
                        };
                        ui.label(RichText::new("Text").color(ACCENT).size(10.0));
                        let mut t_v = t; let mut size_v = size; let mut x_v = x; let mut y_v = y; let mut a_v = a; let mut b_v = if b > 1e8 { 1e9 } else { b }; let mut col_v = col;
                        let text_uid = self.video.texts.get(i).map(|t| t.uid).unwrap_or(0);
                        let playhead = self.video.playhead;
                        let ct = ui.text_edit_singleline(&mut t_v).changed();
                        let cs = ui.add(egui::DragValue::new(&mut size_v).speed(0.1).clamp_range(1.0..=100.0).prefix("Size ")).changed();
                        let cx = ui.add(egui::DragValue::new(&mut x_v).speed(0.1).prefix("X ")).changed();
                        let cy = ui.add(egui::DragValue::new(&mut y_v).speed(0.1).prefix("Y ")).changed();
                        let ca = ui.add(egui::DragValue::new(&mut a_v).speed(0.01).clamp_range(0.0..=1e6).prefix("Start ")).changed();
                        let cb = ui.add(egui::DragValue::new(&mut b_v).speed(0.01).clamp_range(0.0..=1e9).prefix("End ")).changed();
                        let cc = ui.color_edit_button_srgba(&mut col_v).changed();
                        // Per-property keyframes.
                        let key = |p: &str| format!("text:{}:{}", text_uid, p);
                        let mut changed_any = ct || cs || cx || cy || ca || cb || cc;
                        let diamond = |keys: &mut PropertyKeyframes, prop: &str, value: f32, is_num: bool| {
                            let k = key(prop);
                            if is_num {
                                if keys.has_number(&k, playhead) { keys.remove_number(&k, playhead); } else { keys.set_number(&k, playhead, value); }
                            } else {
                                if keys.has_string(&k, playhead) { keys.remove_string(&k, playhead); } else { keys.set_string(&k, playhead, t_v.clone()); }
                            }
                        };
                        ui.horizontal(|ui| {
                            if ui.small_button("◆ text").clicked() { diamond(&mut self.video.property_keyframes, "t", 0.0, false); changed_any = true; }
                            if ui.small_button("◆ size").clicked() { diamond(&mut self.video.property_keyframes, "size", size_v, true); changed_any = true; }
                            if ui.small_button("◆ x").clicked() { diamond(&mut self.video.property_keyframes, "x", x_v, true); changed_any = true; }
                            if ui.small_button("◆ y").clicked() { diamond(&mut self.video.property_keyframes, "y", y_v, true); changed_any = true; }
                            if ui.small_button("◆ start").clicked() { diamond(&mut self.video.property_keyframes, "a", a_v, true); changed_any = true; }
                            if ui.small_button("◆ end").clicked() { diamond(&mut self.video.property_keyframes, "b", b_v, true); changed_any = true; }
                            if ui.small_button("◆ color").clicked() {
                                for (idx, val) in [(0, col_v.r() as f32), (1, col_v.g() as f32), (2, col_v.b() as f32)] {
                                    let k = key(&format!("col_{}", idx));
                                    if self.video.property_keyframes.has_number(&k, playhead) { self.video.property_keyframes.remove_number(&k, playhead); }
                                    else { self.video.property_keyframes.set_number(&k, playhead, val); }
                                }
                                changed_any = true;
                            }
                        });
                        if changed_any { self.push_undo();
                            if let Some(t) = self.video.texts.get_mut(i) { t.t = t_v; t.size = size_v; t.x = x_v; t.y = y_v; t.a = a_v.max(0.0); t.b = b_v; t.col = col_v; }
                            self.video.dirty = true; self.project_dirty = true;
                            self.sync_duration_to_clips();
                            self.video.last_frame_key.clear();
                        }
                    }
                }
                ui.separator();
            });
        ui.add_space(4.0);
    }

    /// Uid of the timeline-selected clip, else the clip under the playhead.
    fn video_clip_at_playhead_uid(&self) -> Option<u64> {
        if let Some(uid) = self.timeline_ui.selection.first().copied() {
            return Some(uid);
        }
        self.video.resolve_source_at(self.video.playhead).uid
    }

    fn video_clip(&self, r: ItemRef) -> Option<&VideoClip> {
        match r {
            ItemRef::V1(i) => self.video.seq.get(i),
            ItemRef::Video { track, index } => self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)),
            _ => None,
        }
    }

    fn clip_ref_at_timeline_lane_time(&self, lane: usize, t: f32) -> Option<ItemRef> {
        // Lane numbering matches `timeline_snapshot`: video tracks 0..nv-1,
        // Overlay = nv, A1 master = nv+1, audio clip lanes = nv+2 + m.track.
        let nv = self.video.video_track_count();
        if lane == 0 {
            // V1 clips are laid out sequentially end-to-end (their `start`
            // fields are NOT timeline positions) — see `timeline_snapshot`.
            let mut acc = 0.0_f32;
            for (i, c) in self.video.seq.iter().enumerate() {
                let len = c.len().max(timeline::MIN_CLIP);
                if t >= acc && t < acc + len { return Some(ItemRef::V1(i)); }
                acc += c.len();
            }
            return None;
        }
        if lane < nv {
            let ti = lane - 1;
            if let Some(track) = self.video.extra_tracks.get(ti) {
                for (i, c) in track.iter().enumerate() {
                    let start = c.start.max(0.0);
                    if t >= start && t < start + c.len().max(timeline::MIN_CLIP) {
                        return Some(ItemRef::Video { track: lane, index: i });
                    }
                }
            }
            return None;
        }
        if lane == nv {
            for (i, o) in self.video.overlays.iter().enumerate() {
                if t >= o.start && t < o.start + o.dur { return Some(ItemRef::Overlay(i)); }
            }
            return None;
        }
        if lane == nv + 1 { return None; } // A1 master lane has no clip
        let want_track = lane - (nv + 2);
        for (i, m) in self.video.music.iter().enumerate() {
            if m.track != want_track { continue; }
            let start = m.start.max(0.0);
            if t >= start && t < start + m.len().max(timeline::MIN_CLIP) {
                return Some(ItemRef::Music(i));
            }
        }
        None
    }

    fn video_clip_mut(&mut self, r: ItemRef) -> Option<&mut VideoClip> {
        match r {
            ItemRef::V1(i) => self.video.seq.get_mut(i),
            ItemRef::Video { track, index } => self.video.extra_tracks.get_mut(track.wrapping_sub(1)).and_then(|t| t.get_mut(index)),
            _ => None,
        }
    }

    fn video_clip_mut_by_uid(&mut self, uid: u64) -> Option<&mut VideoClip> {
        if let Some(c) = self.video.seq.iter_mut().find(|c| c.uid == uid) { return Some(c); }
        self.video.extra_tracks.iter_mut().flatten().find(|c| c.uid == uid)
    }

    // =====================================================================
    // Vegas / BananaV full UI. Every control here drives existing editor state;
    // this is a real layout, not a painted screenshot.
    // =====================================================================
    fn icon_for_id(id: &str) -> Option<&'static str> {
        match id {
            "bv_undo" => Some("undo"), "bv_redo" => Some("redo"),
            "bv_new" => Some("new"), "bv_open" => Some("open"), "bv_save" => Some("save"),
            "bv_props" => Some("props"), "bv_split" => Some("split"), "bv_dup" => Some("duplicate"),
            "bv_del" => Some("delete"), "bv_snap" | "bv_t_snap" => Some("snap"),
            "bv_marker" | "bv_t_mark" => Some("marker"), "bv_beat" => Some("beat"),
            "bv_wave" => Some("wave"), "bv_zoom_in" => Some("zoom_in"), "bv_zoom_out" => Some("zoom_out"),
            "bv_fit" => Some("fit"), "bv_mon_loop" => Some("loop"), "bv_mon_play" | "bv_t_play" => Some("play"),
            "bv_mon_stop" | "bv_t_pause" => Some("stop"), "bv_mon_prev" | "bv_t_start" | "bv_t_prev" => Some("prev"),
            "bv_mon_next" | "bv_t_end" | "bv_t_next" => Some("next"), "bv_mon_save" => Some("save"),
            "bv_t_rec" => Some("rec"), "bv_mon_fx" | "bv_master_fx" => Some("fx"),
            "bv_mon_list" => Some("list"), "bv_mon_scope" => Some("scope"),
            "bv_marker_next" => Some("clear"),
            "bv_win_min" => Some("win_min"),
            "bv_win_max" => Some("win_max"),
            "bv_win_restore" => Some("win_restore"),
            "bv_win_close" => Some("win_close"),
            _ => None,
        }
    }

    fn bv_icon_button(&self, ui: &mut Ui, id: &str, glyph: &str, active: bool) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
        let p = ui.painter().clone();
        if resp.hovered() { p.rect_filled(r, 3.0, LINE); }
        p.rect_stroke(r, 3.0, Stroke::new(1.0_f32, if active { ACCENT } else { LINE }));
        let dyn_name = if id == "bv_mon_play" || id == "bv_t_play" {
            if glyph == "||" { Some("pause") } else { Some("play") }
        } else {
            Self::icon_for_id(id)
        };
        if let Some(name) = dyn_name {
            if let Some(tex) = self.icon_textures.get(name) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let img = Rect::from_center_size(r.center(), vec2(16.0, 16.0));
                p.image(tex.id(), img, uv, Color32::WHITE);
                return resp.clicked();
            }
        }
        p.text(r.center(), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(11.0), if active { ACCENT } else { INK });
        resp.clicked()
    }

    fn bv_button(ui: &mut Ui, accent: Color32, _id: &str, glyph: &str, active: bool) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
        let p = ui.painter().clone();
        if resp.hovered() { p.rect_filled(r, 3.0, LINE); }
        p.rect_stroke(r, 3.0, Stroke::new(1.0_f32, if active { accent } else { LINE }));
        p.text(r.center(), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(12.0), if active { accent } else { INK });
        resp.clicked()
    }

    fn render_bv_window_controls(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(self.window_maximized));
        self.window_maximized = maximized;
        let max_glyph = if maximized { MarlettGlyph::Restore } else { MarlettGlyph::Maximize };

        // Windows 10 style: flat buttons, min/max gray hover, close red hover.
        let btn_w = 47.0_f32;
        let btn_h = rect.height().max(24.0);
        let mut xc = rect.right();
        for (glyph, id) in [
            (MarlettGlyph::Close, "bv_win_close"),
            (max_glyph, "bv_win_max"),
            (MarlettGlyph::Minimize, "bv_win_min"),
        ] {
            let r = Rect::from_min_max(pos2(xc - btn_w, rect.top()), pos2(xc, rect.top() + btn_h));
            let resp = ui.interact(r, Id::new(id), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                let bg = if id == "bv_win_close" {
                    Color32::from_rgb(232, 17, 35) // Win10 close red
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 20) // subtle hover
                };
                p.rect_filled(r, 0.0, bg);
            }
            // Marlett glyphs always white (Windows 10 caption style);
            // hover shows only in the button background. SVG icon wins when
            // the texture is loaded, Marlett glyph is the honest fallback.
            let icon_col = Color32::WHITE;
            let glyph_name = match glyph { MarlettGlyph::Minimize => "win_min", MarlettGlyph::Maximize => "win_max", MarlettGlyph::Restore => "win_restore", MarlettGlyph::Close => "win_close" };
            if !self.draw_bv_window_icon(&p, r, glyph_name) {
                self.draw_marlett(&p, r, glyph, icon_col);
            }
            if resp.clicked() {
                match id {
                    "bv_win_close" => { self.pending_close_window = true; self.close_project_open = true; }
                    "bv_win_min" => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    "bv_win_max" => {
                        self.window_maximized = !maximized;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    }
                    _ => {}
                }
            }
            xc -= btn_w;
        }
    }

    fn render_bv_menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("kdenlive_menu")
            .exact_height(self.panel_menu_height.max(24.0))
            .frame(egui::Frame::default().fill(PANEL).stroke(Stroke::new(1.0_f32, LINE)))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let p = ui.painter().clone();
                // BananaV title bar (title_bar.rs): program icon, menus beside
                // it, window title in the middle, window buttons at the right.
                egui::menu::bar(ui, |ui| {
                    if let Some(tex) = &self.logo_tex {
                        let (irec, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        ui.painter().image(tex.id(), irec, uv, Color32::WHITE);
                        ui.add_space(4.0);
                    }
                    ui.menu_button("File", |ui| {
                        if ui.button("New Project").clicked() {
                            self.new_project_draft.name = format!("{} Copy", self.project_name);
                            self.new_project_draft.width = self.video.source_w.max(16);
                            self.new_project_draft.height = self.video.source_h.max(16);
                            self.new_project_draft.fps = self.video.fps;
                            self.new_project_draft.sample_rate = self.audio.sample_rate;
                            self.new_project_open = true; ui.close_menu();
                        }
                        if ui.button("Open Project…").clicked() {
                            if let Some(p) = media_engine::pick_file_dialog("Load Grain project (.grain)") { self.load_project(&p); }
                            ui.close_menu();
                        }
                        if ui.button("Save Project").clicked() { self.save_current_project(); ui.close_menu(); }
                        if ui.button("Project Properties…").clicked() { self.open_project_properties(); ui.close_menu(); }
                        if ui.button("Export Panel").clicked() { self.dock = DockTab::Export; ui.close_menu(); }
                        if ui.button("Close Project").clicked() { self.pending_close_window = false; self.close_project_open = true; ui.close_menu(); }
                        if ui.button("Close Window").clicked() { self.pending_close_window = true; self.close_project_open = true; ui.close_menu(); }
                    });
                    ui.menu_button("Edit", |ui| {
                        if ui.button("Undo  (Cmd/Ctrl+Z)").clicked() { self.undo(); ui.close_menu(); }
                        if ui.button("Redo  (Cmd/Ctrl+Y)").clicked() { self.redo(); ui.close_menu(); }
                        if ui.button("Split at Playhead").clicked() { self.split_at_playhead(); ui.close_menu(); }
                        if ui.button("Duplicate Selected").clicked() { self.duplicate_selected(); ui.close_menu(); }
                        if ui.button("Delete Selected").clicked() { self.delete_selected(true); ui.close_menu(); }
                        if ui.button("Select All").clicked() {
                            let (_, _, refs) = self.timeline_snapshot();
                            self.timeline_ui.set_selection(refs.keys().copied().collect());
                            ui.close_menu();
                        }
                        if ui.button("Group").clicked() { self.group_selected(); ui.close_menu(); }
                        if ui.button("Ungroup").clicked() { self.ungroup_selected(); ui.close_menu(); }
                        if ui.button("Go To Time…  (Cmd/Ctrl+G)").clicked() {
                            self.go_to_time_input = fmt_tc_frames(self.video.playhead);
                            self.go_to_time_open = true; ui.close_menu();
                        }
                    });
                    ui.menu_button("View", |ui| {
                        if ui.button(if self.preview_fullscreen { "Exit Fullscreen Preview" } else { "Fullscreen Preview" }).clicked() {
                            self.preview_fullscreen = !self.preview_fullscreen; ui.close_menu();
                        }
                        if ui.button(if self.timeline_ui.snap { "Disable Snapping" } else { "Enable Snapping" }).clicked() {
                            self.timeline_ui.snap = !self.timeline_ui.snap; ui.close_menu();
                        }
                        if ui.button(if self.timeline_ui.show_waveforms { "Hide Waveforms" } else { "Show Waveforms" }).clicked() {
                            self.timeline_ui.show_waveforms = !self.timeline_ui.show_waveforms; ui.close_menu();
                        }
                        ui.separator();
                        ui.label(RichText::new("◉ CapCut layout (default workspace)").color(ACCENT).size(10.5));
                    });
                    ui.menu_button("Monitor", |ui| {
                        if ui.button(if self.preview_fullscreen { "Exit Fullscreen Preview" } else { "Fullscreen Preview" }).clicked() {
                            self.preview_fullscreen = !self.preview_fullscreen; ui.close_menu();
                        }
                        if ui.button(if self.video.preview_before_after { "Hide Before/After Compare" } else { "Show Before/After Compare" }).clicked() {
                            self.video.preview_before_after = !self.video.preview_before_after; ui.close_menu();
                        }
                        if ui.button("Fit Preview Zoom").clicked() { self.video.preview_zoom = 1.0; ui.close_menu(); }
                        ui.separator();
                        ui.label(RichText::new("Preview quality / fps: monitor toolbar").color(SUB).size(10.5));
                    });
                    ui.menu_button("Timeline", |ui| {
                        if ui.button(if self.timeline_ui.snap { "Disable Snapping" } else { "Enable Snapping" }).clicked() { self.timeline_ui.snap = !self.timeline_ui.snap; ui.close_menu(); }
                        if ui.button(if self.timeline_ui.show_waveforms { "Hide Waveforms" } else { "Show Waveforms" }).clicked() { self.timeline_ui.show_waveforms = !self.timeline_ui.show_waveforms; ui.close_menu(); }
                        if ui.button("Zoom Fit").clicked() {
                            let end = self.timeline_end().max(self.video.total()).max(1.0);
                            self.timeline_ui.zoom = (ui.available_width().max(200.0) / end).clamp(timeline::MIN_ZOOM, timeline::MAX_ZOOM);
                            self.video.tl_zoom = self.timeline_ui.zoom;
                            ui.close_menu();
                        }
                        if ui.button("Add Video Track").clicked() { self.video.add_video_track(); ui.close_menu(); }
                        if ui.button("Add Audio Track").clicked() { self.video.add_audio_track(); ui.close_menu(); }
                        if ui.button("Split at Playhead").clicked() { self.split_at_playhead(); ui.close_menu(); }
                        if ui.button("Generate Beat Markers").clicked() { self.generate_beat_markers(); ui.close_menu(); }
                    });
                    ui.menu_button("Insert", |ui| {
                        if ui.button("Video Track").clicked() { self.video.add_video_track(); ui.close_menu(); }
                        if ui.button("Audio Track").clicked() { self.video.add_audio_track(); ui.close_menu(); }
                        if ui.button("Media File…").clicked() {
                            if let Some(p) = media_engine::pick_file_dialog("Import media") { self.load_media(&p); }
                            ui.close_menu();
                        }
                        if ui.button("Media Generator").clicked() { self.dock = DockTab::MediaGenerator; ui.close_menu(); }
                        if ui.button("Text Title").clicked() {
                            self.video.texts.push(TextOverlay {
                                uid: fresh_clip_uid(), t: "Title".into(), size: 12.0, x: 50.0, y: 50.0,
                                a: self.video.playhead, b: 1e9, col: Color32::WHITE, track: 0,
                            });
                            self.video.status = "Added title at playhead.".into();
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Tools", |ui| {
                        if ui.button("Generate Beat Markers").clicked() { self.generate_beat_markers(); ui.close_menu(); }
                        if ui.button("Detect Audio Beats").clicked() { self.detect_audio_beat_markers(); ui.close_menu(); }
                        if ui.button("Clear Markers").clicked() { self.video.markers.clear(); ui.close_menu(); }
                        if ui.button("Generate Proxies").clicked() { self.video.proxy_generate_requested = true; ui.close_menu(); }
                        if ui.button("Reset Video FX").clicked() { self.reset_video_fx(); ui.close_menu(); }
                        if ui.button("Goose DSP self-check").clicked() {
                            let mut buf = [1.0f32, -1.0, 0.5, 0.0];
                            goose::apply_gain(&mut buf, 0.5);
                            let ok = (buf[0] - 0.5).abs() < 1e-6 && (buf[1] + 0.5).abs() < 1e-6 && (buf[2] - 0.25).abs() < 1e-6;
                            self.video.status = format!(
                                "Goose kernels {} · gain test → {:?} · real dylib {}",
                                if ok { "OK" } else { "MISMATCH" }, buf,
                                if goose::GOOSE_ENABLED { "linked" } else { "off (feature disabled)" }
                            );
                            ui.close_menu();
                        }
                        if ui.button("Realtime Audio Playback (Python/librosa/numpy)").clicked() {
                            self.play_audio_python_realtime();
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Options", |ui| {
                        let mut loop_on = self.video.loop_playback;
                        if ui.checkbox(&mut loop_on, "Loop playback").clicked() { self.video.loop_playback = loop_on; }
                        ui.label(RichText::new("UI size (10% – 250%)").color(SUB).size(10.0));
                        let mut scale = self.effective_ui_scale();
                        let pct = (scale * 100.0).round() as i32;
                        if ui.add(Slider::new(&mut scale, 0.10..=2.50).text(format!("{pct}%")).clamp_to_range(true)).changed() {
                            self.ui_scale = scale;
                            self.video.status = format!("UI size: {:.0}%", scale * 100.0);
                        }
                        if ui.selectable_label(self.ui_scale <= 0.0, "Follow system DPI").clicked() {
                            self.ui_scale = 0.0;
                            self.video.status = "UI size: follow system DPI".into();
                        }
                        for (label, v) in [("100%", 1.0f32), ("125%", 1.25), ("150%", 1.5), ("200%", 2.0)] {
                            if ui.selectable_label((self.ui_scale - v).abs() < 0.01, label).clicked() {
                                self.ui_scale = v;
                                self.video.status = format!("UI DPI scale: {label}");
                            }
                        }
                        if ui.button("Project Properties…").clicked() { self.open_project_properties(); ui.close_menu(); }
                        if ui.button("Preview quality…").clicked() { self.dock = DockTab::ProjectMedia; ui.close_menu(); }
                        if ui.button("Keymap / Properties").clicked() { self.dock = DockTab::ProjectMedia; ui.close_menu(); }
                    });
                    ui.menu_button("Window", |ui| {
                        if ui.button("Resize 1280 × 720").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1280.0, 720.0)));
                            ui.close_menu();
                        }
                        if ui.button("Resize 1600 × 900").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1600.0, 900.0)));
                            ui.close_menu();
                        }
                        if ui.button("Resize 1920 × 1080").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1920.0, 1080.0)));
                            ui.close_menu();
                        }
                        if ui.button("Maximize / Restore").clicked() {
                            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                            ui.close_menu();
                        }
                        if ui.button("Minimize").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                            ui.close_menu();
                        }
                        ui.label(RichText::new("Drag window edges to resize freely.").color(SUB).size(10.0));
                    });
                    ui.menu_button("Help", |ui| {
                        ui.add(egui::Label::new(RichText::new(&self.video.status).color(SUB).size(10.5)).wrap());
                    });
                    ui.separator();
                    // CapCut top bar stays minimal: menus + undo/redo only.
                    // File actions live in the File menu; editing tools live
                    // in the timeline toolbar; status readouts moved there too.
                    if self.bv_icon_button(ui, "bv_undo", "↩", false) && self.can_undo() { self.undo(); }
                    if self.bv_icon_button(ui, "bv_redo", "↪", false) && self.can_redo() { self.redo(); }
                });
                let buttons_right = ui.min_rect().right();
                let controls_left = rect.right() - 3.0 * 47.0;
                // CapCut-style centered project name in the top bar.
                let title = if self.project_name.is_empty() { "Untitled".to_string() } else { self.project_name.clone() };
                let title_x = (buttons_right + controls_left) * 0.5;
                if title_x > buttons_right + 40.0 {
                    p.text(pos2(title_x, rect.center().y), egui::Align2::CENTER_CENTER, title, FontId::proportional(12.0), SUB);
                }
                // CapCut-style prominent Export button before the window controls.
                let exp_rect = Rect::from_min_max(
                    pos2(controls_left - 96.0, rect.center().y - 11.0),
                    pos2(controls_left - 8.0, rect.center().y + 11.0),
                );
                let exp_resp = ui.interact(exp_rect, Id::new("bv_export_top"), Sense::click());
                p.rect_filled(exp_rect, 11.0, Color32::WHITE);
                if exp_resp.hovered() { p.rect_stroke(exp_rect, 11.0, Stroke::new(1.0_f32, ACCENT)); }
                p.text(exp_rect.center(), egui::Align2::CENTER_CENTER, "Export", FontId::proportional(12.0), Color32::BLACK);
                if exp_resp.clicked() { self.dock = DockTab::Export; }
                // Resize handle at the bottom edge of the top bar.
                let r = ui.min_rect();
                let handle = Rect::from_min_size(pos2(r.left(), r.bottom() - 5.0), vec2(r.width(), 6.0));
                let resp = ui.interact(handle, Id::new("bv_menu_resize"), Sense::click_and_drag());
                if resp.hovered() { ui.painter().rect_filled(handle, 0.0, ACCENT); }
                if resp.dragged() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        self.panel_menu_height = (p.y - r.top()).clamp(24.0, 52.0);
                    }
                }
                self.render_bv_window_controls(ui, ctx);
            });
    }

    fn reset_video_fx(&mut self) {
        let v = &mut self.video;
        v.vb = 100.0; v.vc = 100.0; v.vs = 100.0; v.vh = 0.0; v.vbl = 0.0; v.vv = 0.0;
        v.vwh = 0.0; v.vwv = 0.0; v.vtilt = 0.0; v.vyaw = 0.0; v.vcube = 0.0; v.vrgb = 0.0;
        v.vpx = 0.0; v.vgr = 0.0; v.vsc = 0.0; v.vgl = 0.0; v.vpo = 0.0;
        v.vkl = 0.0; v.vsk = 0.0; v.vtl = 0.0;
        v.look = LookType::None; v.mirror = MirrorType::None;
        v.curves = [CurvePts::default(); 4];
        v.wheel_sh = [0.0; 2]; v.wheel_mid = [0.0; 2]; v.wheel_hi = [0.0; 2];
        v.vhsl_b = 0; v.vhsl_h = 0.0; v.vhsl_s = 0.0; v.vhsl_l = 0.0;
        v.vtr_type = TransType::None; v.vtr_banana = None; v.vtr_dur = 0.8;
        v.vmk_type = MaskType::None; v.vmk_x = 50.0; v.vmk_y = 50.0; v.vmk_s = 60.0; v.vmk_f = 20.0; v.vmk_i = false;
        v.ofx_active = None; v.keyframes.clear();
        v.dirty = true;
        v.status = "Reset all Video FX & OpenFX to neutral.".into();
    }

    /// Cached, cheap thumbnail preview of an FX applied to `adjustPreset.webp`
    /// (BananaV-style). Only recomputed when the effect/preset key changes;
    /// unmapped effects (generators, OFX, warp/3D, curves…) return `None` and
    /// the UI falls back to the ungraded image.
    /// Chosen FX preview source (adjustPreset.webp or calibration card), cloned small thumb.
    fn fx_preview_src(&self) -> Option<(usize, usize, Vec<u8>)> {
        let t = if self.fx_preview_card {
            self.calibration_thumb.as_ref()
        } else {
            self.adjust_preset_thumb.as_ref()
        }?;
        Some((t.0 as usize, t.1 as usize, t.2.clone()))
    }

    fn fx_preview_texture(&mut self, ctx: &egui::Context, name: &str) -> Option<egui::TextureId> {
        let bare = name.trim_start_matches("fx · ").trim_start_matches("OFX · ");
        let t = ctx.input(|i| i.time) as f32;
        // BananaV pack effects render with their real kernels (preview = clip).
        // Transitions preview by running the real two-picture kernel (source
        // against itself) at animated progress.
        if let Some(fxdef) = banana_find(bare) {
            if fxdef.kind == bv_banana::fx::Kind::Transition {
                let bucket = (t * 12.0) as i64;
                let key = format!("banana-trans:{}:{}:{}:{bucket}", fxdef.id, self.fx_preset_idx, self.fx_preview_card);
                if key == self.fx_preview_key {
                    return self.fx_preview_tex.as_ref().map(|t| t.id());
                }
                if let Some((w, h, src_rgba)) = self.fx_preview_src() {
                    let src: Vec<[f32; 3]> = src_rgba.chunks_exact(4).map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]).collect();
                    let progress = (t * 0.25).fract() as f64;
                    if let Some(out) = banana_render_transition(fxdef, &src, &src, w, h, progress, t as f64 * 30.0, 30.0, 300.0) {
                        let px: Vec<u8> = out.iter().flat_map(|c| [
                            (c[0].clamp(0.0, 1.0) * 255.0) as u8,
                            (c[1].clamp(0.0, 1.0) * 255.0) as u8,
                            (c[2].clamp(0.0, 1.0) * 255.0) as u8,
                            255u8,
                        ]).collect();
                        let cimg = ColorImage::from_rgba_unmultiplied([w, h], &px);
                        if let Some(tex) = &mut self.fx_preview_tex {
                            tex.set(cimg, egui::TextureOptions::default());
                        } else {
                            self.fx_preview_tex = Some(ctx.load_texture("fx_preview", cimg, egui::TextureOptions::default()));
                        }
                        self.fx_preview_key = key;
                        return self.fx_preview_tex.as_ref().map(|t| t.id());
                    }
                }
            } else {
                let preset_idx = self.effective_fx_preset(bare, fxdef);
                let bucket = if fxdef.moves { (t * 12.0) as i64 } else { 0 };
                let key = format!("banana:{}:{}:{}:{bucket}", fxdef.id, preset_idx, self.fx_preview_card);
                if key == self.fx_preview_key {
                    return self.fx_preview_tex.as_ref().map(|t| t.id());
                }
                if let Some((w, h, src_rgba)) = self.fx_preview_src() {
                    let src: Vec<[f32; 3]> = src_rgba.chunks_exact(4).map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]).collect();
                    let mut params = banana_params_for(fxdef);
                    banana_apply_preset(fxdef, &mut params, preset_idx);
                    if let Some(out) = banana_render_effect(fxdef, &params, &src, w, h, t as f64 * 30.0, 30.0, 300.0) {
                        let px: Vec<u8> = out.iter().flat_map(|c| [
                            (c[0].clamp(0.0, 1.0) * 255.0) as u8,
                            (c[1].clamp(0.0, 1.0) * 255.0) as u8,
                            (c[2].clamp(0.0, 1.0) * 255.0) as u8,
                            255u8,
                        ]).collect();
                        let cimg = ColorImage::from_rgba_unmultiplied([w, h], &px);
                        if let Some(tex) = &mut self.fx_preview_tex {
                            tex.set(cimg, egui::TextureOptions::default());
                        } else {
                            self.fx_preview_tex = Some(ctx.load_texture("fx_preview", cimg, egui::TextureOptions::default()));
                        }
                        self.fx_preview_key = key;
                        return self.fx_preview_tex.as_ref().map(|t| t.id());
                    }
                }
                // fall through to the grade approximation on any kernel failure
            }
        }
        let grade = fx_thumb_grade(bare, self.fx_preset_idx);
        // Animated effects (grain/wave/scan/glitch) re-grade at 24 Hz buckets;
        // static effects keep a stable cache key (no per-frame work).
        let bucket = if grade.animated { (t * 24.0) as i64 } else { 0 };
        let key = format!("{bare}|{}|{}|{bucket}", self.fx_preset_idx, self.fx_preview_card);
        if key == self.fx_preview_key {
            return self.fx_preview_tex.as_ref().map(|t| t.id());
        }
        let (w, h, src) = self.fx_preview_src()?;
        let px = apply_fx_thumb_grade(&src, w as u32, h as u32, &grade, t);
        let cimg = ColorImage::from_rgba_unmultiplied([w, h], &px);
        if let Some(tex) = &mut self.fx_preview_tex {
            tex.set(cimg, egui::TextureOptions::default());
        } else {
            self.fx_preview_tex = Some(ctx.load_texture("fx_preview", cimg, egui::TextureOptions::default()));
        }
        self.fx_preview_key = key;
        self.fx_preview_tex.as_ref().map(|t| t.id())
    }

    fn apply_bv_fx_variant(&mut self, name: &str, idx: usize) {
        self.apply_video_fx_preset(name);
        let labels = ["Default", "Medium", "Grainy", "Extreme", "Color", "Screen"];
        let v = &mut self.video;
        match idx {
            1 => { v.vc = 112.0; v.vs = 112.0; }
            2 => { v.vb = 94.0; v.vbl = 3.0; v.vc = 118.0; }
            3 => { v.vb = 128.0; v.vc = 175.0; v.vs = 155.0; v.vbl = 7.0; }
            4 => { v.vh = 32.0; v.vs = 140.0; }
            5 => { v.vs = 0.0; v.vc = 116.0; }
            _ => {}
        }
        v.dirty = true;
        v.status = format!("Applied {} · preset {}", name, labels.get(idx).copied().unwrap_or("Default"));
        self.selected_fx = Some(name.to_string());
    }

    fn render_bv_fx_browser(&mut self, ui: &mut Ui) {
        // (categories defined by FX_CATEGORIES / fx_cat_matches below)
        ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.video.fx_search).hint_text("All Plug-ins").desired_width(ui.available_width() - 22.0));
            if ui.small_button("✕").clicked() { self.video.fx_search.clear(); }
        });
        let cats = FX_CATEGORIES;
        ui.horizontal_wrapped(|ui| {
            for (i, c) in cats.iter().enumerate() {
                let active = self.fx_browser_cat == i;
                if ui.add(egui::Button::new(RichText::new(*c).color(if active { CLIP_TXT } else { SUB }).size(10.5))
                    .fill(if active { ACCENT } else { TBBG })
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .rounding(Rounding::same(3.0))).clicked() {
                    self.fx_browser_cat = i;
                }
            }
        });
        ui.separator();
        let q = self.video.fx_search.trim().to_lowercase();
        let cat_name = cats.get(self.fx_browser_cat).copied().unwrap_or("All");
        let mut entries: Vec<(String, String, String)> = Vec::new();
        if cat_name == "All" || cat_name == "Core 25" {
            for e in ["Brightness", "Contrast", "Saturation", "Hue", "Blur", "Vignette", "Film grain", "Scanlines", "Pixelate", "Posterize", "RGB split", "Mirror", "Glitch", "Kaleidoscope", "Grayscale", "Sepia", "Invert", "Mask", "Wave"] {
                if q.is_empty() || e.to_lowercase().contains(&q) {
                    entries.push((format!("fx · {e}"), "Core 25".into(), format!("Real {e} grading/effect control in Properties.")));
                }
            }
        }
        if cat_name != "Core 25" && cat_name != "Third Party" {
            for def in bananav_suite::BANANAV_120_VIDEO_CATALOG {
                if fx_cat_matches(cat_name, def.category)
                    && (q.is_empty() || def.name.to_lowercase().contains(&q) || def.description.to_lowercase().contains(&q)) {
                    entries.push((format!("fx · {}", def.name), def.category.into(), def.description.into()));
                }
            }
        }
        if cat_name == "All" || cat_name == "Third Party" {
            for p in &self.ofx_plugins {
                let detail = ofx_host::third_party_ofx_detail(p);
                if q.is_empty() || p.identifier.to_lowercase().contains(&q) || detail.to_lowercase().contains(&q) {
                    entries.push((format!("OFX · {}", p.identifier), "Third Party".into(), detail));
                }
            }
        }
        let desc = entries.iter().find(|e| self.fx_browser_sel.as_ref().map(|s| s == &e.0).unwrap_or(false))
            .map(|e| e.2.clone()).unwrap_or_else(|| self.video.status.clone());
        let sel = self.fx_browser_sel.clone();
        let desc_h = 54.0_f32;
        let split_top = ui.cursor().top();
        let split_h = (ui.available_height() - desc_h - 6.0).max(80.0);
        let mut dragged_fx: Option<String> = None;
        let mut hovered_fx: Option<String> = None;
        ui.horizontal(|ui| {
            let avail = ui.available_width().max(160.0);
            let list_w = if self.fx_list_width <= 0.0 {
                (avail * 0.36).max(140.0)
            } else {
                self.fx_list_width.clamp(140.0, avail - 100.0)
            };
            ui.allocate_ui_with_layout(vec2(list_w, split_h), Layout::top_down(Align::LEFT), |ui| {
                // No scroll-bar hijack while an FX drag is in flight.
                egui::ScrollArea::vertical().auto_shrink([false, false])
                    .enable_scrolling(self.dragging_fx_label.is_none() && self.dragging_bin_idx.is_none())
                    .show(ui, |ui| {
                    for (name, category, description) in &entries {
                        let is_sel = sel.as_ref().map(|s| s == name).unwrap_or(false);
                        let bare = name.trim_start_matches("fx · ").trim_start_matches("OFX · ").to_string();
                        let r = ui.add(egui::Button::new(RichText::new(name).color(if is_sel { Color32::BLACK } else { INK }).size(10.5))
                            .fill(if is_sel { ACCENT } else { Color32::TRANSPARENT })
                            .stroke(Stroke::new(1.0_f32, LINE))
                            .rounding(Rounding::same(2.0))
                            .min_size(vec2(ui.available_width().max(120.0), 24.0))
                            .sense(if self.drag_drop_enabled { Sense::click_and_drag() } else { Sense::click() }));
                        if r.hovered() { hovered_fx = Some(bare.clone()); }
                        if self.drag_drop_enabled && r.drag_started() { dragged_fx = Some(bare.clone()); }
                        if r.clicked() { self.fx_browser_sel = Some(name.clone()); }
                        if r.double_clicked() {
                            self.apply_video_fx_preset(&bare);
                            self.selected_fx = Some(bare.clone());
                            self.video.status = format!("Applied {bare} ({category}).");
                        }
                        r.on_hover_text(description);
                    }
                });
            });
            // Vertical splitter between the FX list and preset gallery.
            let hx = ui.cursor().left();
            let handle = Rect::from_min_size(pos2(hx - 2.0, split_top), vec2(4.0, split_h));
            let hr = ui.interact(handle, Id::new("bv_fx_list_resize"), Sense::click_and_drag());
            if hr.hovered() { ui.painter().rect_filled(handle, 0.0, ACCENT); }
            if hr.dragged() {
                if let Some(p) = hr.interact_pointer_pos() {
                    let panel_left = ui.max_rect().left();
                    self.fx_list_width = (p.x - panel_left).clamp(140.0, ui.max_rect().width() - 100.0);
                }
            }
            ui.allocate_ui_with_layout(vec2(ui.available_width(), split_h), Layout::top_down(Align::LEFT), |ui| {
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Effect Preview").color(ACCENT).size(10.5));
                    let src_label = if self.fx_preview_card { "Src: Card" } else { "Src: Preset" };
                    let src_tip = if self.fx_preview_card {
                        "Toggle FX preview source: calibration card (tools/calibration_card.py)"
                    } else {
                        "Toggle FX preview source: adjustPreset.webp"
                    };
                    if ui.small_button(src_label).on_hover_text(src_tip).clicked() {
                        self.fx_preview_card = !self.fx_preview_card;
                        self.fx_preview_key.clear();
                        self.fx_preview_split = None;
                    }
                });
                // BananaV-style animated preview: selected/hovered effect graded
                // onto adjustPreset.webp, with an animated (draggable) before/after line.
                let preview_name = hovered_fx.clone().or_else(|| sel.clone().map(|n| n.trim_start_matches("fx · ").trim_start_matches("OFX · ").to_string()));
                if preview_name.as_deref().map(|n| n != self.fx_preview_name).unwrap_or(false) {
                    self.fx_preview_name = preview_name.clone().unwrap_or_default();
                    self.fx_preview_split = None;
                }
                let preview_id = preview_name.as_deref().and_then(|n| self.fx_preview_texture(ui.ctx(), n));
                if let Some(id) = preview_id {
                    // Never wider than the pane: a 120px floor overflowed and
                    // clipped at the panel edge on narrow panels.
                    let w = ui.available_width().max(40.0);
                    let size = if self.fx_preview_card { self.calibration_thumb.as_ref() } else { self.adjust_preset_thumb.as_ref() }.map(|(tw, th, _)| vec2(*tw as f32, *th as f32)).unwrap_or(vec2(320.0, 180.0));
                    let h = (w * size.y / size.x.max(1.0)).clamp(70.0, 180.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
                    if resp.dragged() {
                        if let Some(ppos) = resp.interact_pointer_pos() {
                            self.fx_preview_split = Some(((ppos.x - rect.left()) / rect.width().max(1.0)).clamp(0.05, 0.95));
                        }
                    }
                    let t = ui.input(|i| i.time) as f32;
                    let split = self.fx_preview_split.unwrap_or_else(|| 0.5 + 0.35 * (t * 0.9).sin()).clamp(0.05, 0.95);
                    let p = ui.painter().clone();
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    p.rect_filled(rect, 8.0, Color32::from_rgb(8, 8, 10));
                    p.with_clip_rect(rect).image(id, rect, uv, Color32::WHITE);
                    let orig_id = if self.fx_preview_card {
                        self.calibration_tex.as_ref().map(|t| t.id())
                    } else {
                        self.adjust_preset_tex.as_ref().map(|t| t.id())
                    };
                    if let Some(orig_id) = orig_id {
                        let midx = rect.left() + rect.width() * split;
                        let left_rect = Rect::from_min_max(rect.left_top(), pos2(midx, rect.bottom()));
                        p.with_clip_rect(left_rect).image(orig_id, rect, uv, Color32::WHITE);
                        p.line_segment([pos2(midx, rect.top()), pos2(midx, rect.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
                        p.text(pos2(rect.left() + 6.0, rect.bottom() - 6.0), egui::Align2::LEFT_BOTTOM, "Before", FontId::proportional(10.0), Color32::WHITE);
                        p.text(pos2(rect.right() - 6.0, rect.bottom() - 6.0), egui::Align2::RIGHT_BOTTOM, "After", FontId::proportional(10.0), Color32::WHITE);
                    }
                    p.rect_stroke(rect, 2.0, Stroke::new(1.0_f32, LINE));
                    // Animated preview: repaint at 24 Hz (cheap cached thumb only).
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(1.0 / 24.0));
                    let preset_labels = ["Default", "Medium", "Grainy", "Extreme", "Color", "Screen"];
                    ui.add(egui::Label::new(RichText::new(format!("Live animated preview: {} · {} preset — drag line for before/after", preview_name.as_deref().unwrap_or(""), preset_labels.get(self.fx_preset_idx).copied().unwrap_or("Default"))).color(SUB).size(9.5)).wrap());
                } else if let Some(tex) = if self.fx_preview_card { self.calibration_tex.as_ref() } else { self.adjust_preset_tex.as_ref() } {
                    let w = ui.available_width().max(40.0);
                    let size = tex.size_vec2();
                    let h = (w * size.y / size.x.max(1.0)).clamp(70.0, 180.0);
                    ui.image((tex.id(), vec2(w, h)));
                    let src_name = if self.fx_preview_card { "calibration card" } else { "adjustPreset.webp" };
                    ui.add(egui::Label::new(RichText::new(format!("Preview image: {src_name} (select a mapped effect for graded thumb)")).color(SUB).size(9.5)).wrap());
                } else {
                    ui.label(RichText::new("adjustPreset.webp not loaded").color(SUB).size(9.5));
                }
                ui.add_space(4.0);
                ui.label(RichText::new("Presets").color(ACCENT).size(10.5));
                let swatches = [
                    ("Default", Color32::from_rgb(0x4a, 0x50, 0x58)),
                    ("Medium", Color32::from_rgb(0x7a, 0x66, 0x50)),
                    ("Grainy", Color32::from_rgb(0x8a, 0x8a, 0x8a)),
                    ("Extreme", Color32::from_rgb(0xb0, 0x40, 0x40)),
                    ("Color", Color32::from_rgb(0x40, 0x90, 0xb0)),
                    ("Screen", Color32::from_rgb(0x30, 0x60, 0x50)),
                ];
                for (i, (label, col)) in swatches.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(60.0), 46.0), Sense::click());
                    let p = ui.painter().clone();
                    p.rect_filled(r, 2.0, *col);
                    p.rect_stroke(r, 2.0, Stroke::new(1.0_f32, if self.fx_preset_idx == i { AMBER } else { LINE }));
                    for k in 0..6 {
                        let x = r.left() + (k as f32 + 0.5) * r.width() / 6.0;
                        p.rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(r.width() / 14.0, r.height() - 6.0)), 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30));
                    }
                    p.text(pos2(r.center().x, r.bottom() - 7.0), egui::Align2::CENTER_CENTER, *label, FontId::proportional(9.5), CLIP_TXT);
                    if resp.clicked() {
                        self.fx_preset_idx = i;
                        if let Some(nm) = self.fx_browser_sel.clone() {
                            let bare = nm.trim_start_matches("fx · ").trim_start_matches("OFX · ");
                            self.apply_bv_fx_variant(bare, i);
                        }
                    }
                    resp.on_hover_text(format!("Apply {label} parameters to selected effect"));
                }
            });
            });
        });
        ui.separator();
        ui.allocate_ui(vec2(ui.available_width(), desc_h - 6.0), |ui| {
            ui.label(RichText::new("Description:").color(ACCENT).size(10.0));
            ui.add(egui::Label::new(RichText::new(desc).color(SUB).size(10.5)).wrap());
        });

        if let Some(fx_name) = dragged_fx {
            self.dragging_fx_label = Some(fx_name);
        }

        // Panel resize handle lives in render_full_ui's bv_dock panel
        // (visible on every tab, not just Video FX).
    }

    fn render_bv_monitor_transport(&mut self, ui: &mut Ui) {
        // CapCut-style transport: timecode left, transport cluster centered
        // with a prominent pill play button, loop toggle at the right edge.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            ui.label(RichText::new(fmt_tc_frames(self.video.playhead)).monospace().color(INK).size(14.0));
            ui.label(RichText::new(format!("· {} clips · {} markers", self.video.seq.len() + self.video.extra_tracks.iter().map(|t| t.len()).sum::<usize>(), self.video.markers.len())).color(SUB).size(10.0));
            // Center the transport cluster in the remaining width.
            let cluster_w = 232.0_f32;
            let center_pad = ((ui.available_width() - cluster_w - 34.0) / 2.0).max(0.0);
            ui.add_space(center_pad);
            if self.bv_icon_button(ui, "bv_mon_prev", "|<", false) { self.seek_transport(0.0); }
            if self.bv_icon_button(ui, "bv_mon_pf", "<<", false) { self.seek_transport(self.video.playhead - 1.0 / self.video.fps.max(1.0)); }
            // Play/pause pill: SVG icon texture (play/pause tiles), text fallback.
            let play_icon = if self.video.is_playing { "pause" } else { "play" };
            if let Some(tex) = self.icon_textures.get(play_icon) {
                let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 22.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 11.0, ACCENT);
                if resp.hovered() { p.rect_stroke(rect, 11.0, Stroke::new(1.0_f32, Color32::WHITE)); }
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                p.image(tex.id(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), uv, Color32::WHITE);
                if resp.clicked() { self.toggle_transport(); }
            } else {
                let play_label = if self.video.is_playing { "||" } else { ">" };
                if ui.add(egui::Button::new(RichText::new(play_label).color(Color32::WHITE).size(13.0))
                    .fill(ACCENT).rounding(Rounding::same(11.0)).min_size(vec2(48.0, 22.0))).clicked() {
                    self.toggle_transport();
                }
            }
            if self.bv_icon_button(ui, "bv_mon_stop", "■", false) { self.set_transport_playing(false); }
            if self.bv_icon_button(ui, "bv_mon_next", ">|", false) { self.seek_transport(self.timeline_end()); }
            if self.bv_icon_button(ui, "bv_mon_nf", ">>", false) { self.seek_transport(self.video.playhead + 1.0 / self.video.fps.max(1.0)); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.bv_icon_button(ui, "bv_mon_loop", "↻", self.video.loop_playback) { self.video.loop_playback = !self.video.loop_playback; }
            });
        });
    }

    fn render_bv_monitor(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let top_h = 22.0_f32;
        let trans_h = 26.0_f32;
        let info_h = 18.0_f32;
        // No center dock strip (the left panel is the only dock): the
        // player fills whatever center height remains after the fixed bars.
        let fixed = top_h + trans_h + info_h + 10.0;
        let preview_h = (ui.available_height() - fixed).max(140.0);
        ui.allocate_ui(vec2(ui.available_width(), top_h), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                if self.bv_icon_button(ui, "bv_mon_fx", "fx", false) { self.dock = DockTab::VideoFx; }
                if self.bv_icon_button(ui, "bv_mon_list", "☰", false) { self.dock = DockTab::ProjectMedia; }
                if self.bv_icon_button(ui, "bv_mon_scope", "◉", false) { self.video.show_scopes = !self.video.show_scopes; }
                // Kdenlive-style monitor tabs: Project (program) / Clip (source).
                if ui.selectable_label(!self.video.monitor_clip, "Project").on_hover_text("Project monitor: the timeline program").clicked() {
                    self.video.monitor_clip = false;
                    self.video.dirty = true;
                }
                if ui.selectable_label(self.video.monitor_clip, "Clip").on_hover_text("Clip monitor: source of the selected clip (or the clip at the playhead)").clicked() {
                    if self.video.monitor_clip_uid.is_none() {
                        if let Some(uid) = self.video_clip_at_playhead_uid() {
                            self.video.monitor_clip_uid = Some(uid);
                        }
                    }
                    if let Some((_, start, _, clip)) = self.video.monitor_clip_info() {
                        self.video.monitor_src_t = VideoState::clip_source_time_at(&clip, start, self.video.playhead);
                    }
                    self.video.monitor_clip = true;
                    self.video.monitor_last_tl_t = -1.0;
                    self.video.dirty = true;
                }
                ComboBox::from_id_source("bv_quality")
                    .selected_text(format!("{:?} (Full)", self.video.preview_quality))
                    .show_ui(ui, |ui| {
                        for (q, label) in [
                            (PreviewQuality::Low, "Low"), (PreviewQuality::Medium, "Medium"), (PreviewQuality::Source, "Best (Full)"),
                        ] {
                            ui.selectable_value(&mut self.video.preview_quality, q, label);
                        }
                    });
                let mut zoom_pct = (self.video.preview_zoom * 100.0).round() as i32;
                if ui.add(egui::DragValue::new(&mut zoom_pct).speed(1.0).suffix("%").clamp_range(5..=1000)).changed() {
                    self.video.preview_zoom = zoom_pct as f32 / 100.0;
                }
                if self.bv_icon_button(ui, "bv_mon_save", "SV", false) {
                    self.video.recompute_frame(ctx);
                    let out = media_engine::default_export_path("grain_monitor_frame.png");
                    let out_str = out.to_string_lossy().to_string();
                    match self.video.export_png(&out_str) {
                        Ok(_) => self.video.status = format!("Exported monitor frame → {out_str}"),
                        Err(e) => self.video.status = format!("Monitor frame export error: {e}"),
                    }
                }
                // Before/after compare toggle (uses adjustPreset.webp icon).
                let before_after = self.video.preview_before_after;
                let btn = if let Some(tex) = &self.adjust_preset_tex {
                    ui.add(egui::ImageButton::new((tex.id(), vec2(18.0, 18.0))).frame(before_after))
                } else {
                    ui.selectable_label(before_after, "B/A")
                };
                if btn.on_hover_text("Before/After split preview").clicked() {
                    self.video.preview_before_after = !self.video.preview_before_after;
                    self.video.dirty = true;
                }
                if self.video_fx_loading || self.export_job.as_ref().map(|j| matches!(j.phase, ExportPhase::Rendering|ExportPhase::Audio|ExportPhase::Encoding)).unwrap_or(false) {
                    self.loading_spinner_t += ui.input(|i| i.stable_dt).min(0.1);
                    let t = self.loading_spinner_t;
                    let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    let p = ui.painter();
                    let c = r.center();
                    let rad = 6.0;
                    for i in 0..8 {
                        let a = t * 6.0 + i as f32 * std::f32::consts::TAU / 8.0;
                        let alpha = ((i as f32 + 1.0) / 8.0 * 255.0) as u8;
                        let dot = pos2(c.x + a.cos() * rad, c.y + a.sin() * rad);
                        p.circle_filled(dot, 1.6, Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), alpha));
                    }
                    ui.label(RichText::new("Loading…").color(SUB).size(10.0));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Fullscreen").clicked() { self.preview_fullscreen = true; }
                });
            });
        });
        ui.allocate_ui(vec2(ui.available_width(), preview_h), |ui| {
            let pr = self.video.render_preview(ui, ctx);
            self.preview_drop_rect = Some(pr);
            self.apply_pending_video_seek();
        });

        ui.allocate_ui(vec2(ui.available_width(), trans_h), |ui| self.render_bv_monitor_transport(ui));
        ui.allocate_ui(vec2(ui.available_width(), info_h), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}×{}; {}p", self.video.source_w, self.video.source_h, self.video.fps)).color(SUB).size(10.0));
                if self.video.monitor_clip {
                    if let Some((nm, _, sdur, clip)) = self.video.monitor_clip_info() {
                        ui.label(RichText::new(format!("Clip: {nm}")).color(ACCENT).size(10.0));
                        let mut st = self.video.monitor_src_t;
                        if ui.add(egui::Slider::new(&mut st, 0.0..=sdur.max(0.01)).text("src").show_value(false)).changed() {
                            self.video.monitor_src_t = st;
                            self.video.dirty = true;
                        }
                        ui.label(RichText::new(format!("{:.2}s / {:.2}s", self.video.monitor_src_t, sdur)).color(SUB).size(10.0));
                        if ui.small_button("Load source to monitor").clicked() {
                            self.video.monitor_clip_uid = Some(clip.uid);
                            self.video.monitor_src_t = clip.a * clip.dur;
                            self.video.monitor_clip = true;
                            self.video.dirty = true;
                        }
                    } else {
                        ui.label(RichText::new("Clip monitor: select a clip first").color(SUB).size(10.0));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(fmt_tc_frames(self.video.playhead)).monospace().color(AMBER).size(12.0));
                });
            });
        });
    }

    fn render_bv_master_dock(&mut self, ui: &mut Ui) {
        // CapCut-style right panel: Properties inspector on top, Master
        // meter below, scrolling when the window is short.
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        self.video.render_inspector(ui);
        ui.separator();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
            ui.label(RichText::new("Master").color(INK).size(12.0).strong());
            if self.bv_icon_button(ui, "bv_master_fx", "fx", false) { self.dock = DockTab::VideoFx; }
            let mut m = self.video.track_mute[2];
            if self.bv_icon_button(ui, "bv_master_m", "M", m) { m = !m; self.video.track_mute[2] = m; self.project_dirty = true; }
            let mut s = self.video.track_solo[2];
            if self.bv_icon_button(ui, "bv_master_s", "S", s) { s = !s; self.video.track_solo[2] = s; self.project_dirty = true; }
        });
        ui.separator();
        // Real peak meter from the decoded A2 buffer around the audio playhead.
        let peak = if !self.audio.samples.is_empty() && (self.audio.is_playing || self.video.is_playing) {
            let sr = self.audio.sample_rate.max(1) as f32;
            let ch = self.audio.channels.max(1) as usize;
            let idx = ((self.audio.playhead / self.audio.duration.max(0.01)) * self.audio.samples.len() as f32) as usize;
            let span = (sr * 0.05) as usize * ch;
            let s0 = idx.saturating_sub(span).min(self.audio.samples.len());
            let s1 = (idx + span).min(self.audio.samples.len());
            self.audio.samples[s0..s1].iter().fold(0.0_f32, |a, &v| a.max(v.abs())).min(1.0)
        } else { 0.0 };
        let (mr, _) = ui.allocate_exact_size(vec2(ui.available_width().max(120.0), 190.0), Sense::hover());
        let mp = ui.painter().clone();
        mp.rect_filled(mr, 2.0, TLBG);
        mp.rect_stroke(mr, 2.0, Stroke::new(1.0_f32, LINE));
        for (lbl, frac) in [("0", 0.02), ("-6", 0.18), ("-12", 0.34), ("-18", 0.50), ("-24", 0.66), ("-36", 0.86), ("-54", 0.98)] {
            let y = mr.top() + mr.height() * frac;
            mp.line_segment([pos2(mr.left() + 2.0, y), pos2(mr.right() - 2.0, y)], Stroke::new(1.0_f32, LINE));
            mp.text(pos2(mr.right() - 3.0, y), egui::Align2::RIGHT_CENTER, lbl, FontId::monospace(8.0), SUB);
        }
        if peak > 0.001 {
            let h = mr.height() * peak;
            let top = mr.bottom() - h;
            let col = if peak > 0.9 { Color32::from_rgb(0xd9, 0x38, 0x38) } else if peak > 0.7 { Color32::from_rgb(0xe6, 0xb8, 0x00) } else { Color32::from_rgb(0x3b, 0xb5, 0x4a) };
            mp.rect_filled(Rect::from_min_size(pos2(mr.left() + 2.0, top), vec2(mr.width() - 4.0, h)), 1.0, col);
        }
        });
        let r = ui.min_rect();
        let handle = Rect::from_min_size(pos2(r.left() - 2.0, r.top()), vec2(6.0, r.height()));
        let resp = ui.interact(handle, Id::new("bv_right_resize"), Sense::click_and_drag());
        if resp.hovered() { ui.painter().rect_filled(handle, 0.0, ACCENT); }
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                let max_w = ui.input(|i| i.screen_rect().width()) * 0.4;
                self.panel_right_width = (r.right() - p.x).clamp(200.0, max_w);
            }
        }
    }

    fn render_bv_transport_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("kdenlive_transport")
            .exact_height(self.panel_transport_height.max(32.0))
            .frame(egui::Frame::default().fill(PANEL2).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(egui::Margin::symmetric(6.0, 4.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                    let total = self.timeline_end();
                    if self.bv_icon_button(ui, "bv_t_rec", "REC", false) { self.video.status = "Recording is not enabled in this build.".into(); }
                    if self.bv_icon_button(ui, "bv_t_start", "|<", false) { self.seek_transport(0.0); }
                    if self.bv_icon_button(ui, "bv_t_prev", "<<", false) { self.seek_transport(self.video.playhead - 1.0 / self.video.fps.max(1.0)); }
                    if self.bv_icon_button(ui, "bv_t_play", ">", self.video.is_playing) { self.toggle_transport(); }
                    if self.bv_icon_button(ui, "bv_t_pause", "||", false) { self.set_transport_playing(false); }
                    if self.bv_icon_button(ui, "bv_t_next", ">>", false) { self.seek_transport(self.video.playhead + 1.0 / self.video.fps.max(1.0)); }
                    if self.bv_icon_button(ui, "bv_t_end", ">|", false) { self.seek_transport(total); }
                    ui.separator();
                    if self.bv_icon_button(ui, "bv_t_snap", "S", self.timeline_ui.snap) { self.timeline_ui.snap = !self.timeline_ui.snap; }
                    for (tool, glyph) in [
                        (TimelineTool::Select, "V"), (TimelineTool::Razor, "C"), (TimelineTool::Slip, "Y"),
                        (TimelineTool::Slide, "U"), (TimelineTool::Zoom, "Z"), (TimelineTool::Hand, "H"),
                    ] {
                        if self.bv_icon_button(ui, &format!("bv_t_tool_{:?}", tool), glyph, self.timeline_ui.tool == tool) {
                            self.timeline_ui.tool = tool;
                        }
                    }
                    ui.separator();
                    if self.bv_icon_button(ui, "bv_t_mark", "M", false) { let t = self.video.playhead; self.video.add_marker(t); self.project_dirty = true; }
                    if self.bv_icon_button(ui, "bv_t_marker_next", ">>M", false) {
                        if let Some(t) = self.video.markers.iter().map(|m| m.t).find(|t| *t > self.video.playhead + 0.001) { self.seek_transport(t); }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(fmt_tc_frames(total)).monospace().color(SUB).size(11.0));
                        ui.label(RichText::new("/").color(SUB).size(11.0));
                        ui.label(RichText::new(fmt_tc_frames(self.video.playhead)).monospace().color(INK).size(12.0));
                    });
                });
                // Resize handle at the top edge of the transport bar.
                let r = ui.min_rect();
                let handle = Rect::from_min_size(pos2(r.left(), r.top()), vec2(r.width(), 5.0));
                let resp = ui.interact(handle, Id::new("bv_transport_resize"), Sense::click_and_drag());
                if resp.hovered() { ui.painter().rect_filled(handle, 0.0, ACCENT); }
                if resp.dragged() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        self.panel_transport_height = (r.bottom() - p.y).clamp(28.0, 80.0);
                    }
                }
            });
    }

    fn open_project_properties(&mut self) {
        self.project_props_draft = ProjectPropsDraft {
            name: self.project_name.clone(),
            width: self.video.source_w.max(16),
            height: self.video.source_h.max(16),
            fps: self.video.fps,
            sample_rate: self.audio.sample_rate,
        };
        self.project_properties_open = true;
    }

    /// UI size multiplier relative to system DPI (0.10 ..= 2.50; 0.0 = follow
    /// system). Independent of video/project resolution — changing the project
    /// resolution must never resize the UI.
    fn effective_ui_scale(&self) -> f32 {
        if self.ui_scale > 0.0 { self.ui_scale } else { 1.0 }
    }

    fn render_full_ui(&mut self, ctx: &egui::Context) {

        self.render_bv_menu_bar(ctx);
        // CapCut: a single transport lives under the player (monitor
        // transport); there is no separate bottom transport strip.
        self.render_project_popups(ctx);
        self.render_go_to_time_popup(ctx);
        self.render_effect_popup(ctx);
        self.render_clip_props_popup(ctx);
        self.render_selected_fx_window(ctx);
        // Audio FX floating popup at top level (never inside the rack window).
        self.audio.render_audio_fx_popup(ctx, &mut self.plugins);

        if self.preview_fullscreen {
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin::same(8.0)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| { if ui.button("Exit Fullscreen Preview").clicked() { self.preview_fullscreen = false; } });
                    self.preview_drop_rect = Some(self.video.render_preview(ui, ctx));
                });
            self.apply_pending_video_seek();
            return;
        }

        let li = self.active_layout.min(self.layouts.len().saturating_sub(1));
        let layout = self.layouts[li].clone();
        // User-resizable panels. Sizes are committed to the preset only when
        // Save Layout is clicked, never automatically every frame.
        let mut tl_imported: Option<std::path::PathBuf> = None;
        if layout.timeline_open {
            let resp = egui::TopBottomPanel::bottom("bv_timeline")
                .resizable(false)
                .exact_height(self.panel_timeline_height.max(100.0))
                .frame(egui::Frame::default().fill(PANEL).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(egui::Margin::same(0.0)))
                .show(ctx, |ui| { tl_imported = self.render_timeline(ui); });
            let _ = resp;
        }
        if let Some(p) = tl_imported { self.load_media(&p); }

        // CapCut-style left icon rail: switches the left panel's dock tab.
        if layout.left_open {
            egui::SidePanel::left("capcut_rail")
                .resizable(false)
                .exact_width(76.0)
                .frame(egui::Frame::default().fill(PANEL).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(egui::Margin::same(6.0)))
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(4.0);
                        for (label, glyph, tab) in [
                            ("Media", "▦", DockTab::ProjectMedia),
                            ("Effects", "fx", DockTab::VideoFx),
                            ("Transitions", "⇄", DockTab::Transitions),
                            ("Audio", "♫", DockTab::AudioFx),
                            ("Text", "T", DockTab::Titles),
                            ("Generators", "✦", DockTab::MediaGenerator),
                            ("Color", "◉", DockTab::ColorGrading),
                            ("Export", "⬆", DockTab::Export),
                            ("Mixer", "Mix", DockTab::Mixer),
                            ("Props", "⚙", DockTab::Properties),
                        ] {
                            let (r, resp) = ui.allocate_exact_size(vec2(64.0, 54.0), Sense::click());
                            let active = self.dock == tab;
                            let p = ui.painter();
                            if active {
                                p.rect_filled(r, 10.0, ACCENT);
                            } else if resp.hovered() {
                                p.rect_filled(r, 10.0, PANEL2);
                            }
                            p.text(pos2(r.center().x, r.top() + 17.0), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(19.0), if active { Color32::WHITE } else { INK });
                            p.text(pos2(r.center().x, r.bottom() - 8.0), egui::Align2::CENTER_CENTER, label, FontId::proportional(9.5), if active { Color32::WHITE } else { SUB });
                            if resp.clicked() { self.dock = tab; }
                            resp.on_hover_text(label);
                        }
                    });
                });
        }

        if layout.left_open {
            let resp = egui::SidePanel::left("bv_dock")
                .resizable(false)
                .exact_width(self.panel_left_width.max(120.0))
                .frame(egui::Frame::default().fill(PANEL).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(egui::Margin::same(4.0)))
                .show(ctx, |ui| {
                    // Left panel follows the rail/tab selection (self.dock):
                    // clicking Generators/Media/etc. actually goes there.
                    // Video FX keeps its own internal scrolls; other tabs
                    // scroll as a whole.
                    match self.dock {
                        DockTab::VideoFx => self.render_bv_fx_browser(ui),
                        DockTab::ProjectMedia => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_media_tab(ui)); }
                        DockTab::MediaGenerator => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_generator_tab(ui)); }
                        DockTab::Transitions => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_transitions_tab(ui)); }
                        DockTab::ColorGrading => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_color_grading_tab(ui)); }
                        DockTab::AudioFx => {
                            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                                ui.label(RichText::new("Audio FX rack").color(INK).size(12.0).strong());
                                ui.label(RichText::new("The rack runs as a floating, resizable window (opened automatically). Drag its edges to resize; tune plug-ins there.").color(SUB).size(10.5));
                            });
                        }
                        DockTab::Titles => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_titles_tab(ui)); }
                        DockTab::Ofx => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_ofx_tab(ui)); }
                        DockTab::Plugins => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_plugins_tab(ui)); }
                        DockTab::Export => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_export_tab(ui, ctx)); }
                        DockTab::Mixer => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.render_mixer_tab(ui)); }
                        DockTab::Properties => {
                            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                                self.render_clip_properties(ui);
                                self.video.render_inspector(ui);
                                self.render_keymap_ui(ui);
                            });
                        }
                    }
                    // Panel resize handle (all tabs): always-visible grip on
                    // the panel's right edge; drag to resize the left panel.
                    let r = ui.min_rect();
                    let handle = Rect::from_min_size(pos2(r.right() - 5.0, r.top()), vec2(10.0, r.height()));
                    let resp = ui.interact(handle, Id::new("bv_left_resize"), Sense::click_and_drag())
                        .on_hover_text("Drag to resize panel");
                    let grip = if resp.hovered() || resp.dragged() { ACCENT } else { LINE };
                    ui.painter().rect_filled(Rect::from_min_size(pos2(handle.center().x - 1.0, r.top()), vec2(2.0, r.height())), 0.0, grip);
                    if resp.hovered() || resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if resp.dragged() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            let win_w = ui.input(|i| i.screen_rect().width()).max(640.0);
                            self.panel_left_width = (p.x - r.left()).clamp(120.0, win_w * 0.7);
                        }
                    }
                    // Left-edge handle (rail side): dragging the panel's left
                    // edge resizes it too (width = right edge − pointer x).
                    let handle_l = Rect::from_min_size(pos2(r.left() - 5.0, r.top()), vec2(10.0, r.height()));
                    let resp_l = ui.interact(handle_l, Id::new("bv_left_resize_l"), Sense::click_and_drag())
                        .on_hover_text("Drag to resize panel");
                    let grip_l = if resp_l.hovered() || resp_l.dragged() { ACCENT } else { LINE };
                    ui.painter().rect_filled(Rect::from_min_size(pos2(handle_l.center().x - 1.0, r.top()), vec2(2.0, r.height())), 0.0, grip_l);
                    if resp_l.hovered() || resp_l.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if resp_l.dragged() {
                        if let Some(p) = resp_l.interact_pointer_pos() {
                            let win_w = ui.input(|i| i.screen_rect().width()).max(640.0);
                            self.panel_left_width = (r.right() - p.x).clamp(120.0, win_w * 0.7);
                        }
                    }
                });
            let _ = resp;
            if self.dock == DockTab::AudioFx { self.render_audio_tab_window(ctx); }
        }

        if layout.right_open {
            let resp = egui::SidePanel::right("bv_master")
                .resizable(false)
                .exact_width(self.panel_right_width.max(80.0))
                .frame(egui::Frame::default().fill(PANEL).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(egui::Margin::same(8.0)))
                .show(ctx, |ui| self.render_bv_master_dock(ui));
            let _ = resp;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin::same(6.0)))
            .show(ctx, |ui| self.render_bv_monitor(ui, ctx));
    }
}

// ===========================================================================
// eframe::App
// ===========================================================================
impl eframe::App for GrainApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let update_start = std::time::Instant::now();
        self.ensure_assets(ctx);
        // UI size is controlled by the user's slider (10%..250% of system DPI)
        // and is completely independent of the video/project resolution.
        // `system_ppp` is captured once before we ever override it, so the
        // multiplier never compounds frame over frame.
        if self.system_ppp <= 0.0 {
            self.system_ppp = ctx.pixels_per_point();
        }
        let target_ppp = self.system_ppp * self.effective_ui_scale();
        if (ctx.pixels_per_point() - target_ppp).abs() > 0.01 {
            ctx.set_pixels_per_point(target_ppp);
        }
        // BananaV Dark visuals (theme.rs apply_kind, adapted to egui 0.29):
        // banana-dim selection/active, widget greys, strong hover text.
        let mut v = egui::Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0_f32, LINE);
        v.extreme_bg_color = PANEL_DARK;
        v.faint_bg_color = BG;
        v.code_bg_color = PANEL_DARK;
        v.error_fg_color = Color32::from_rgb(0xff, 0x7a, 0x6e);
        v.selection.bg_fill = ACCENT2;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, INK);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.noninteractive.bg_fill = PANEL;
        v.widgets.noninteractive.weak_bg_fill = PANEL;
        v.widgets.inactive.weak_bg_fill = TBBG;
        v.widgets.inactive.bg_fill = TBBG;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xb4, 0xb4, 0xb4));
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x46, 0x46, 0x46);
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x46, 0x46, 0x46);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT2);
        v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        v.widgets.active.bg_fill = ACCENT2;
        v.widgets.active.weak_bg_fill = ACCENT2;
        v.widgets.active.fg_stroke = Stroke::new(2.0_f32, Color32::WHITE);
        v.widgets.open.weak_bg_fill = Color32::from_rgb(0x2d, 0x2d, 0x2d);
        v.widgets.open.bg_fill = PANEL;
        v.widgets.open.fg_stroke = Stroke::new(1.0_f32, INK);
        v.slider_trailing_fill = true;
        v.window_rounding = Rounding::same(8.0);
        v.menu_rounding = Rounding::same(8.0);
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.scroll.floating = false;
            s.spacing.scroll.bar_width = 10.0;
            s.spacing.scroll.bar_inner_margin = 2.0;
            s.spacing.scroll.bar_outer_margin = 0.0;
            s.spacing.scroll.handle_min_length = 18.0;
            s.spacing.slider_width = 140.0;
            s.spacing.item_spacing = vec2(6.0, 4.0);
            s.visuals.widgets.noninteractive.rounding = Rounding::same(6.0);
            s.visuals.widgets.inactive.rounding = Rounding::same(6.0);
            s.visuals.widgets.hovered.rounding = Rounding::same(6.0);
            s.visuals.widgets.active.rounding = Rounding::same(6.0);
            // Fix font sizes: readable defaults; explicit small sizes clamped below.
            s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(11.0));
            s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
            s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
            s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
            s.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.0));
        });

        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        if dt > 0.0001 {
            let instant_fps = 1.0 / dt;
            self.fps_smoothed = if self.fps_smoothed <= 0.0 { instant_fps } else { self.fps_smoothed * 0.92 + instant_fps * 0.08 };
        }
        self.phase_t += dt;
        match self.phase {
            AppPhase::Splash => { if self.phase_t >= 2.6 { self.phase = AppPhase::Loading; self.phase_t = 0.0; } }
            AppPhase::Loading => { if self.phase_t >= 1.8 { self.phase = AppPhase::Ready; self.phase_t = 0.0; } }
            AppPhase::Ready => {}
        }
        if self.phase != AppPhase::Ready {
            self.render_splash_or_loading(ctx);
            ctx.request_repaint();
            return;
        }
        self.apply_pending_video_seek();
        self.maybe_rebuild_timeline_audio();
        self.tick_export_job(ctx);
        if self.export_job.as_ref().map(|j| matches!(j.phase, ExportPhase::Rendering|ExportPhase::Audio|ExportPhase::Encoding)).unwrap_or(false) {
            ctx.request_repaint();
        }
        if self.video.proxy_generate_requested {
            self.video.proxy_generate_requested = false;
            self.start_proxy_generation();
        }
        if self.video.proxy_cancel_requested {
            self.video.proxy_cancel_requested = false;
            if let Some(c) = &self.proxy_cancel { c.store(true, std::sync::atomic::Ordering::Relaxed); }
            self.proxy_status = "Proxy generation cancelling…".into();
            self.video.status = self.proxy_status.clone();
        }
        if let Some(rx) = &self.proxy_rx {
            let mut done = false;
            loop {
                match rx.try_recv() {
                    Ok((src, dst)) => {
                        self.video.proxy_paths.insert(src, dst);
                        self.proxy_done += 1;
                        self.proxy_status = format!("Generating proxies… {}/{}", self.proxy_done, self.proxy_total);
                        self.video.status = self.proxy_status.clone();
                        self.video.dirty = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { done = true; break; }
                }
            }
            if done {
                let cancelled = self.proxy_cancel.as_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(false);
                self.proxy_rx = None;
                self.proxy_cancel = None;
                self.video.proxy_running = false;
                self.proxy_status = if cancelled {
                    format!("Proxy generation cancelled. {}/{}", self.proxy_done, self.proxy_total)
                } else {
                    format!("Proxy generation finished. {}/{}", self.proxy_done, self.proxy_total)
                };
                self.video.status = self.proxy_status.clone();
                self.video.proxy_status_msg = self.proxy_status.clone();
            } else {
                self.video.proxy_running = true;
                self.video.proxy_status_msg = self.proxy_status.clone();
            }
            ctx.request_repaint();
        }
        // HTTPS import completion (fetch ran on a thread via curl/wget + TLS).
        if let Some(rx) = self.url_fetch_rx.take() {
            match rx.try_recv() {
                Ok(Ok(p)) => {
                    self.video.status = format!("Fetched → {}", p.display());
                    self.load_media(&p.clone());
                }
                Ok(Err(e)) => {
                    self.video.status = e;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.url_fetch_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(120));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        self.video.proxy_done = self.proxy_done;
        self.video.proxy_total = self.proxy_total;
        self.video.proxy_running = self.proxy_rx.is_some();

        if !ctx.wants_keyboard_input() {
            let (space, home, end, left, right, alt) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::End),
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.modifiers.alt,
                )
            });
            let frame = 1.0 / self.video.fps.max(1.0);
            if space { self.toggle_transport(); }
            if home { self.seek_transport(0.0); }
            if end { self.seek_transport(self.timeline_end().max(self.audio.duration)); }
            if alt && (left || right) && !self.timeline_ui.selection.is_empty() {
                self.nudge_selected(if left { -frame } else { frame });
            } else {
                if left { self.seek_transport(self.video.playhead - frame); }
                if right { self.seek_transport(self.video.playhead + frame); }
            }

            // Premiere-style single-key tools + edit shortcuts.
            // Cmd/Ctrl-modified keys are reserved (e.g. Cmd+Z undo, Cmd+Y redo,
            // Cmd+V paste-style, Cmd+A select-all) and must not switch tools.
            let mut new_tool = None;
            for key in [egui::Key::V, egui::Key::C, egui::Key::U, egui::Key::Y, egui::Key::Z, egui::Key::H] {
                if ctx.input(|i| i.key_pressed(key) && !i.modifiers.command) { new_tool = TimelineTool::from_key(key); }
            }
            if let Some(t) = new_tool { self.timeline_ui.tool = t; }

            // Undo / Redo: Cmd/Ctrl+Z undo; Cmd/Ctrl+Y redo; Cmd/Ctrl+Shift+Z redo.
            let undo_k = key_from_name(&self.keymap.undo).unwrap_or(egui::Key::Z);
            let redo_k = key_from_name(&self.keymap.redo).unwrap_or(egui::Key::Y);
            let (undo_key, redo_key) = ctx.input(|i| {
                let cmd = i.modifiers.command;
                let z = i.key_pressed(undo_k);
                let y = i.key_pressed(redo_k);
                (cmd && z && !i.modifiers.shift, cmd && (y || (z && i.modifiers.shift)))
            });
            if undo_key { self.undo(); }
            if redo_key { self.redo(); }
            let marker_k = key_from_name(&self.keymap.marker).unwrap_or(egui::Key::M);
            let snap_k = key_from_name(&self.keymap.snap).unwrap_or(egui::Key::S);
            let split_k = key_from_name(&self.keymap.split).unwrap_or(egui::Key::B);
            let dup_k = key_from_name(&self.keymap.duplicate).unwrap_or(egui::Key::D);
            let del_k = key_from_name(&self.keymap.delete).unwrap_or(egui::Key::Delete);
            let sel_all_k = key_from_name(&self.keymap.select_all).unwrap_or(egui::Key::A);
            let keys = ctx.input(|i| {
                let cmd = i.modifiers.command;
                let del = i.key_pressed(del_k) || i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace);
                (
                    i.key_pressed(snap_k),
                    i.key_pressed(marker_k),
                    del && !i.modifiers.shift,
                    del && i.modifiers.shift,
                    i.key_pressed(dup_k) && cmd,
                    i.key_pressed(sel_all_k) && cmd,
                    i.key_pressed(split_k) && cmd,
                )
            });
            if keys.0 { self.timeline_ui.snap = !self.timeline_ui.snap; }
            if keys.1 { let t = self.video.playhead; self.video.add_marker(t); }
            if keys.2 { self.delete_selected(true); }
            if keys.3 { self.delete_selected(false); }
            if keys.4 { self.duplicate_selected(); }
            if keys.6 { self.split_at_playhead(); }
            if keys.5 {
                let (_, _, refs) = self.timeline_snapshot();
                self.timeline_ui.set_selection(refs.keys().copied().collect());
            }

            // Vegas-style keyboard navigation + grouping.
            let (go_to_time, group, ungroup) = ctx.input(|i| {
                let cmd = i.modifiers.command;
                let g = i.key_pressed(egui::Key::G);
                (g && cmd && !i.modifiers.shift && !i.modifiers.alt,
                 g && cmd && i.modifiers.shift && !i.modifiers.alt,
                 g && cmd && i.modifiers.shift && i.modifiers.alt)
            });
            if go_to_time {
                self.go_to_time_input = fmt_tc_frames(self.video.playhead);
                self.go_to_time_open = true;
            }
            if group { self.group_selected(); }
            if ungroup { self.ungroup_selected(); }

            let (zoom_in, zoom_out) = ctx.input(|i| (
                i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                i.key_pressed(egui::Key::Minus),
            ));
            if zoom_in { self.timeline_ui.zoom = (self.timeline_ui.zoom * 1.2).clamp(timeline::MIN_ZOOM, timeline::MAX_ZOOM); self.video.tl_zoom = self.timeline_ui.zoom; }
            if zoom_out { self.timeline_ui.zoom = (self.timeline_ui.zoom / 1.2).clamp(timeline::MIN_ZOOM, timeline::MAX_ZOOM); self.video.tl_zoom = self.timeline_ui.zoom; }
        }
        self.sync_audio_controls();
        // Borderless window move: drag top bar area; double-click toggles maximize (BananaV title bar).
        let screen_rect = ctx.screen_rect();
        let title_bar_h = self.panel_menu_height.max(24.0);
        let title_bar_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(screen_rect.width(), title_bar_h));
        let (hover_pos, pressed, _down, dbl_clicked) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.button_down(egui::PointerButton::Primary), i.pointer.button_double_clicked(egui::PointerButton::Primary)));
        // Never fight a floating window's own drag: if the top layer at the
        // pointer is a floating window (Middle), leave the press to it.
        let over_floating = hover_pos
            .and_then(|pos| ctx.layer_id_at(pos))
            .map(|l| l.order == egui::Order::Middle)
            .unwrap_or(false);
        if dbl_clicked {
            if let Some(pos) = hover_pos {
                if title_bar_rect.contains(pos) && pos.x < screen_rect.right() - 141.0 {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(self.window_maximized));
                    self.window_maximized = !maximized;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
            }
        }
        if pressed && !over_floating {
            if let Some(pos) = hover_pos {
                if title_bar_rect.contains(pos) {
                    // Don't start drag when clicking window controls or left menu/toolbar area.
                    let controls_w = 141.0;
                    let menus_w = 520.0; // menus + toolbar occupy left side
                    if pos.x > menus_w && pos.x < screen_rect.right() - controls_w {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                }
            }
        }
        // Borderless resize edges (simple): use BeginResize on edges/corners.
        if pressed && !over_floating {
            if let Some(pos) = hover_pos {
                let m = 6.0;
                let left = pos.x <= screen_rect.left() + m;
                let right = pos.x >= screen_rect.right() - m;
                let top = pos.y <= screen_rect.top() + m;
                let bottom = pos.y >= screen_rect.bottom() - m;
                let dir = match (left, right, top, bottom) {
                    (true, _, true, _) => Some(egui::viewport::ResizeDirection::NorthWest),
                    (_, true, true, _) => Some(egui::viewport::ResizeDirection::NorthEast),
                    (true, _, _, true) => Some(egui::viewport::ResizeDirection::SouthWest),
                    (_, true, _, true) => Some(egui::viewport::ResizeDirection::SouthEast),
                    (true, _, _, _) => Some(egui::viewport::ResizeDirection::West),
                    (_, true, _, _) => Some(egui::viewport::ResizeDirection::East),
                    (_, _, true, _) => Some(egui::viewport::ResizeDirection::North),
                    (_, _, _, true) => Some(egui::viewport::ResizeDirection::South),
                    _ => None,
                };
                if let Some(dir) = dir {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                }
            }
        }
        let transport_was_playing = self.video.is_playing || self.audio.is_playing;
        self.audio_engine.advance(dt);
        self.audio.tick(dt, &self.audio_engine);
        self.video.tick(dt, ctx);
        if self.audio.is_playing && !self.audio.samples.is_empty() {
            // Hardware audio clock is the master clock for A/V sync.
            self.video.playhead = self.audio.playhead.min(self.video.total());
            if self.video.playhead >= self.video.total() - 0.001 {
                if self.video.loop_playback { self.seek_transport(self.video.trim_start.max(0.0)); self.set_transport_playing(true); }
                else { self.set_transport_playing(false); }
            }
        }
        // The CPAL callback stops itself at the end of the PCM buffer. Mirror
        // that into the video transport so a short score never leaves preview
        // running silently to the end of a longer timeline.
        if transport_was_playing
            && !self.audio.samples.is_empty()
            && self.audio.duration > 0.0
            && !self.audio_engine.is_playing()
            && self.audio.playhead >= self.audio.duration - 0.02
        {
            self.set_transport_playing(false);
        }
        if self.video.is_playing || self.audio.is_playing {
            if self.video.preview_fps == PreviewFps::Unlimited {
                // Unlimited FPS: repaint every frame (eframe runs with vsync off).
                ctx.request_repaint();
            } else {
                // UI/transport repaint target: 240 Hz. Pixel work is throttled
                // separately in `recompute_frame` to the selected preview rate,
                // so the interface stays responsive without dropping source frames.
                ctx.request_repaint_after(std::time::Duration::from_secs_f32(1.0 / 240.0));
            }
        }

        // Drag-and-drop media & OpenFX import: hover overlay + drop handler
        if self.drag_drop_enabled {
            let hovered = ctx.input(|i| i.raw.hovered_files.clone());
            if !hovered.is_empty() {
                let screen = ctx.screen_rect();
                let fg = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    Id::new("grain_drop_overlay"),
                ));
                fg.rect_filled(
                    screen.shrink(10.0),
                    8.0,
                    Color32::from_rgba_unmultiplied(16, 22, 30, 215),
                );
                fg.rect_stroke(
                    screen.shrink(10.0),
                    8.0,
                    Stroke::new(2.5_f32, ACCENT),
                );
                fg.text(
                    screen.center(),
                    egui::Align2::CENTER_CENTER,
                    "⬇ Drop Video (.mp4/.mov/.mkv), Audio (.wav/.mp3/.flac), Image (.png/.jpg), or OpenFX (.ofx.bundle)",
                    FontId::proportional(17.0),
                    ACCENT,
                );
            }
            let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
            for p in dropped { self.load_media(&p); }
        }

        if !self.panel_sizes_initialized {
            // CapCut proportions from the actual window: icon rail + content
            // panel left, properties right, timeline ~30% of window height.
            // Panels are user-resizable via drag handles; sizes commit only on
            // Save Layout, never every frame.
            let sr = ctx.input(|i| i.screen_rect());
            let inner_w = sr.width().max(640.0);
            let inner_h = sr.height().max(480.0);
            self.panel_left_width = (inner_w * 0.20).clamp(260.0, 360.0);
            self.panel_right_width = (inner_w * 0.19).clamp(260.0, 340.0);
            self.panel_timeline_height = (inner_h * 0.30).clamp(220.0, 340.0);
            // Preview must fit the CENTER area (window minus top bar,
            // transport bar and timeline), not the whole window. Otherwise
            // the dock strip overflows and clips on smaller windows.
            // Player fills the whole center (no center dock strip); its
            // height is computed from available space every frame.
            self.fx_list_width = self.panel_left_width * 0.36;
            self.panel_sizes_initialized = true;
        }
        self.render_full_ui(ctx);

        // Workspace layout editor: presets + toggles + save current arrangement.
        if self.layout_window_open {
            let li = self.active_layout.min(self.layouts.len().saturating_sub(1));
            egui::Window::new("Workspace Layouts").id(egui::Id::new("grain_workspace_layouts"))
                .collapsible(false)
                .resizable(true)
                .min_width(260.0).min_height(200.0)
                .anchor(egui::Align2::RIGHT_TOP, vec2(-78.0, 54.0))
                .show(ctx, |ui| {
                    ui.label(RichText::new("Editing layouts").color(INK).size(12.0));
                    ui.label(RichText::new("Drag panel edges to resize. Click Save Current Layout to persist the new sizes.").color(SUB).size(11.0));
                    ui.separator();
                    let names: Vec<String> = self.layouts.iter().map(|l| l.name.clone()).collect();
                    for (i, name) in names.iter().enumerate() {
                        let active = i == li;
                        if ui.add(egui::Button::new(RichText::new(format!("{}  {}", if active { "●" } else { "○" }, name)).color(if active { CLIP_TXT } else { INK }).size(10.5))
                            .fill(if active { ACCENT } else { Color32::TRANSPARENT })
                            .stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))
                            .min_size(vec2(ui.available_width().max(120.0) - 8.0, 22.0))).clicked() {
                            self.apply_layout(i);
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        let l = &mut self.layouts[li];
                        ui.checkbox(&mut l.left_open, "Project dock");
                        ui.checkbox(&mut l.right_open, "Inspector");
                    });
                    ui.horizontal(|ui| {
                        let l = &mut self.layouts[li];
                        ui.checkbox(&mut l.timeline_open, "Timeline");
                        if ui.small_button("Close").clicked() { self.layout_window_open = false; }
                    });
                    ui.separator();
                    if ui.add(egui::Button::new(RichText::new("💾 Save Current Layout").color(Color32::WHITE).size(10.5)).fill(ACCENT2).rounding(Rounding::same(4.0))).clicked() {
                        let l = &mut self.layouts[li];
                        l.dock = self.dock;
                        // Commit the sizes the user actually has right now.
                        l.left_width = self.panel_left_width.max(120.0);
                        l.right_width = self.panel_right_width.max(80.0);
                        l.timeline_height = self.panel_timeline_height.max(100.0);
                        l.name = if l.name.starts_with("Custom") { l.name.clone() } else { format!("Custom {}", li + 1) };
                        self.video.status = format!("Saved workspace {} (panels {:.0}/{:.0}/{:.0})", l.name, l.left_width, l.right_width, l.timeline_height);
                    }
                });
        }

        // Handle internal Drag & Drop of Media Bin clips or Video FX / OpenFX onto Preview or Timeline
        if self.drag_drop_enabled {
            if let Some(bi) = self.dragging_bin_idx {
                if let Some((bname, _, bdur)) = self.media_bin.get(bi) {
                    if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                        let fg = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("bin_drag_tooltip")));
                        let r = Rect::from_min_size(pos + vec2(12.0, 12.0), vec2(210.0, 22.0));
                        fg.rect_filled(r, 4.0, ACCENT);
                        fg.text(r.center(), egui::Align2::CENTER_CENTER, format!("+ Drop Clip to Timeline: {} ({:.1}s)", bname, bdur), FontId::proportional(10.5), Color32::BLACK);
                    }
                }
            }
            if let Some(fx_lbl) = &self.dragging_fx_label {
                if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                    let fg = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("fx_drag_tooltip")));
                    let r = Rect::from_min_size(pos + vec2(12.0, 12.0), vec2(180.0, 22.0));
                    fg.rect_filled(r, 4.0, ACCENT2);
                    fg.text(r.center(), egui::Align2::CENTER_CENTER, format!("+ Drop FX: {}", fx_lbl), FontId::proportional(10.5), Color32::WHITE);
                }
            }
            if ctx.input(|i| i.pointer.any_released()) {
                let release_pos = ctx.input(|i| i.pointer.hover_pos());
                let over_preview = release_pos.map(|p| self.preview_drop_rect.map(|r| r.contains(p)).unwrap_or(false)).unwrap_or(false);
                let over_timeline = release_pos.map(|p| self.video.timeline_drop_rect.map(|r| r.contains(p)).unwrap_or(false)).unwrap_or(false);
                let over_drop_zone = over_preview || over_timeline;
                if let Some(bi) = self.dragging_bin_idx.take() {
                    if let Some((bname, bpath, bdur)) = self.media_bin.get(bi).cloned() {
                        if over_drop_zone {
                            if over_timeline {
                                if let Some((lane, t)) = self.tl_drop_target {
                                    self.add_bin_item_to_timeline_at(&bname, &bpath, bdur, lane, t);
                                } else {
                                    self.add_bin_item_to_timeline(&bname, &bpath, bdur);
                                }
                            } else {
                                self.add_bin_item_to_timeline(&bname, &bpath, bdur);
                            }
                            self.video.status = format!("Dropped {} onto timeline", bname);
                        } else {
                            self.video.status = "Drop cancelled — release over Preview or Timeline.".into();
                        }
                    }
                }
                if let Some(fx_lbl) = self.dragging_fx_label.take() {
                    if over_drop_zone {
                        let preset_idx = self.fx_preset_idx;
                        // If dropped over timeline, apply to the clip under the
                        // pointer — or to every selected clip (bulk) when the
                        // drop target is part of a multi-selection.
                        let mut applied_to_clip = None;
                        let mut applied_count = 0usize;
                        if over_timeline {
                            if let Some((lane, t)) = self.tl_drop_target {
                                if let Some(r) = self.clip_ref_at_timeline_lane_time(lane, t) {
                                    // Build the effect once (BananaV kernel params,
                                    // named grade, or third-party OFX defaults).
                                    let params = match banana_find(&fx_lbl) {
                                        Some(fxdef) => {
                                            let mut ps = banana_params_for(fxdef);
                                            banana_apply_preset(fxdef, &mut ps, preset_idx);
                                            ps
                                        }
                                        None => match named_fx_grade(&fx_lbl, preset_idx) {
                                            Some(g) => grade_to_ofx_params(&g),
                                            None => ofx_host::default_ofx_plugin_params(&fx_lbl),
                                        },
                                    };
                                    let fx_template = match ofx_plugin_by_label(&self.ofx_plugins, &fx_lbl) {
                                        Some(info) => ofx_fx_from_plugin(info),
                                        None => OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false, ident: fx_lbl.clone(), kind: OfxFx::classify(&fx_lbl), mix: 100.0, intensity: 1.0, p_a: 0.5, p_b: 25.0, params },
                                    };
                                    let target_uid = self.video_clip(r).map(|c| c.uid);
                                    let mut refs: Vec<ItemRef> = vec![r];
                                    if target_uid.map(|u| self.timeline_ui.selection.len() > 1 && self.timeline_ui.selection.contains(&u)).unwrap_or(false) {
                                        refs.clear();
                                        for (i, c) in self.video.seq.iter().enumerate() {
                                            if self.timeline_ui.selection.contains(&c.uid) { refs.push(ItemRef::V1(i)); }
                                        }
                                        for (ti, tr) in self.video.extra_tracks.iter().enumerate() {
                                            for (i, c) in tr.iter().enumerate() {
                                                if self.timeline_ui.selection.contains(&c.uid) { refs.push(ItemRef::Video { track: ti + 1, index: i }); }
                                            }
                                        }
                                        if refs.is_empty() { refs.push(r); }
                                    }
                                    for rr in &refs {
                                        if let Some(c) = self.video_clip_mut(*rr) {
                                            c.ofx_chain.push(fx_template.clone());
                                            applied_count += 1;
                                        }
                                    }
                                    if applied_count > 0 { applied_to_clip = Some(r); }
                                }
                            }
                        }
                        if let Some(r) = applied_to_clip {
                            self.video.dirty = true;
                            self.project_dirty = true;
                            self.effect_popup = Some((fx_lbl.clone(), Some(r)));
                            self.video.status = if applied_count > 1 {
                                format!("Applied FX to {} selected clips: {}", applied_count, fx_lbl)
                            } else {
                                format!("Applied FX to clip: {}", fx_lbl)
                            };
                        } else {
                            self.apply_video_fx_preset(&fx_lbl);
                            self.effect_popup = Some((fx_lbl.clone(), None));
                        }
                    }
                }
            }
        }
        self.last_ui_ms = update_start.elapsed().as_secs_f32() * 1000.0;
    }
}

// ===========================================================================
// Left dock (Media / Audio FX / Video FX / Titles / Export)
// ===========================================================================
impl GrainApp {
    fn render_left_dock(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.vertical(|ui| {
            // tab bar
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for &t in DockTab::ALL {
                    let active = self.dock == t;
                    let btn = egui::Button::new(RichText::new(t.label()).color(if active { CLIP_TXT } else { SUB }).size(11.0))
                        .fill(if active { ACCENT } else { Color32::TRANSPARENT })
                        .stroke(if active { Stroke::NONE } else { Stroke::new(1.0_f32, LINE) })
                        .rounding(Rounding::same(4.0));
                    if ui.add(btn).clicked() { self.dock = t; }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).enable_scrolling(self.dragging_fx_label.is_none() && self.dragging_bin_idx.is_none()).show(ui, |ui| match self.dock {
                DockTab::ProjectMedia => self.render_media_tab(ui),
                DockTab::MediaGenerator => self.render_generator_tab(ui),
                DockTab::Transitions => self.render_transitions_tab(ui),
                DockTab::VideoFx => self.render_video_fx_tab(ui),
                DockTab::ColorGrading => self.render_color_grading_tab(ui),
                DockTab::AudioFx => {}
                DockTab::Titles => self.render_titles_tab(ui),
                DockTab::Ofx => self.render_ofx_tab(ui),
                DockTab::Plugins => self.render_plugins_tab(ui),
                DockTab::Export => self.render_export_tab(ui, ctx),
                DockTab::Mixer => self.render_mixer_tab(ui),
                DockTab::Properties => {
                    self.render_clip_properties(ui);
                    self.video.render_inspector(ui);
                    self.render_keymap_ui(ui);
                }
            });
        });
        if self.dock == DockTab::AudioFx { self.render_audio_tab_window(ctx); }
    }

    /// Audio FX rewritten as a standalone `egui` window rather than a cramped
    /// dock strip. The left dock keeps its current size and layout.
    fn render_audio_tab_window(&mut self, ctx: &egui::Context) {
        let sz = self.audio.audio_fx_rack_size;
        egui::Window::new("Audio FX Rack").id(egui::Id::new("grain_audio_fx_rack"))
            .collapsible(true)
            .resizable(true)
            .drag_to_scroll(false)
            .scroll([false, true])
            .default_size(sz)
            .min_size(sz)
            .max_size(sz)
            .show(ctx, |ui| {
                // Window size is locked in app state (min == max): egui cannot
                // auto-grow/resize it to content. Only the grip below changes it.
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        audio_fx_resize_grip(ui, &mut self.audio.audio_fx_rack_size, crate::AUDIO_FX_RACK_MAX);
                    });
                });
                // Window-native vertical scroll (builder .scroll): the user
                // drag size wins; content scrolls instead of auto-resizing
                // the window to its natural size every frame.
                {
                    let mut seek = None;
                    self.audio.render_rack(
                        ui,
                        ctx,
                        &mut self.plugins,
                        &mut self.video.track_mute[2],
                        &mut self.video.music,
                        &self.audio_engine,
                        &mut seek,
                    );
                    self.video.is_playing = self.audio.is_playing;
                    self.video.track_solo[2] = self.audio.solo;
                    if let Some(t) = seek { self.seek_transport(t); }
                }
            });
    }

    /// VST2 / VST3 / Apple AudioUnit browser and insertion chain.
    ///
    /// Discovery is manual (scanning plug-ins can load third-party code), but
    /// everything after that is real: slots instantiate the plug-in, expose its
    /// parameters, and the chain is rendered into the Audio FX WAV/export path.
    fn render_plugins_tab(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Audio Plug-in Host").color(INK).size(13.0));
        ui.label(RichText::new("VST2 · VST3 · Apple Audio Units · real audio processing").color(SUB).size(10.0));
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
            let all = PluginFormat::ALL;
            if ui.add(egui::Button::new(RichText::new("↻ Rescan all").color(Color32::WHITE).size(10.0)).fill(ACCENT).rounding(Rounding::same(3.0))).clicked() {
                let note = self.plugins.scan(&all);
                self.video.status = format!("Plug-in scan — {note}");
                self.audio.status = self.video.status.clone();
            }
            for fmt in all {
                let label = match fmt {
                    PluginFormat::Vst2 => "VST2",
                    PluginFormat::Vst3 => "VST3",
                    PluginFormat::Au => "AU",
                };
                if ui.add(egui::Button::new(RichText::new(label).color(INK).size(10.0)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))).clicked() {
                    let note = self.plugins.scan(&[fmt]);
                    self.video.status = format!("{label} scan — {note}");
                    self.audio.status = self.video.status.clone();
                }
            }
            if ui.add(egui::Button::new(RichText::new("＋ Path").color(INK).size(10.0)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))).clicked() {
                if let Some(p) = media_engine::pick_folder_dialog("Add VST2 / VST3 plug-in folder") {
                    if !self.plugins.scan_paths.contains(&p) {
                        self.plugins.scan_paths.push(p);
                    }
                    self.video.status = format!("Added scan path: {}", self.plugins.scan_paths.last().map(|p| p.display().to_string()).unwrap_or_default());
                }
            }
        });
        if !self.plugins.last_scan.is_empty() {
            ui.add_space(2.0);
            ui.label(RichText::new(&self.plugins.last_scan).color(ACCENT).size(10.0));
        } else {
            ui.label(RichText::new("Scan once to populate the browser. Default OS plug-in folders are searched automatically.").color(SUB).size(11.0));
        }

        ui.add_space(6.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("FX Chain").color(ACCENT).size(11.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{} active", self.plugins.active_count())).color(SUB).size(11.0));
            });
        });
        ui.label(RichText::new("Selected slot receives plug-ins from the browser below.").color(SUB).size(11.0));

        for i in 0..self.plugins.slots.len() {
            let (name, status, enabled, has_desc, has_error) = {
                let slot = &self.plugins.slots[i];
                (
                    slot.descriptor.as_ref().map(|d| d.name.clone()).unwrap_or_else(|| "— empty —".into()),
                    slot.status(),
                    slot.enabled,
                    slot.descriptor.is_some(),
                    slot.last_error.is_some(),
                )
            };
            let selected = self.plugin_slot_sel == i;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                let sel = egui::Button::new(RichText::new(format!("{:02}", i + 1)).monospace().size(10.0).color(if selected { CLIP_TXT } else { SUB }))
                    .fill(if selected { ACCENT2 } else { TBBG })
                    .rounding(Rounding::same(3.0))
                    .min_size(vec2(24.0, 18.0));
                if ui.add(sel).clicked() { self.plugin_slot_sel = i; }
                let mut enabled = enabled;
                if has_desc && ui.checkbox(&mut enabled, "").clicked() {
                    self.plugins.set_enabled(i, enabled);
                }
                let col = if !has_desc { SUB } else if has_error { AMBER } else { INK };
                ui.add(egui::Label::new(RichText::new(name).color(col).size(10.5)).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if has_desc && ui.add(egui::Button::new(RichText::new("×").color(SUB).size(11.0)).fill(Color32::TRANSPARENT).rounding(Rounding::same(3.0))).clicked() {
                        self.plugins.remove(i);
                    }
                    ui.add(egui::Label::new(RichText::new(status).color(SUB).size(11.0)).truncate());
                });
            });
        }

        let sel = self.plugin_slot_sel.min(self.plugins.slots.len() - 1);
        let slot_desc = self.plugins.slots[sel].descriptor.clone();
        ui.add_space(4.0);
        if let Some(desc) = &slot_desc {
            ui.collapsing(RichText::new(format!("Parameters — {}", desc.name)).color(ACCENT).size(10.5), |ui| {
                let params: Vec<_> = self.plugins.slots[sel].params.iter().cloned().collect();
                if params.is_empty() {
                    ui.label(RichText::new("This plug-in exposes no automatable parameters.").color(SUB).size(11.0));
                }
                for p in params {
                    if p.max > p.min {
                        let mut v = p.value;
                        if ui.add(Slider::new(&mut v, p.min..=p.max).clamp_to_range(false).text(&p.name)).changed() {
                            self.plugins.set_param(sel, p.id, v);
                        }
                    } else {
                        ui.label(RichText::new(format!("{}: {:.3}", p.name, p.value)).color(SUB).size(10.0));
                    }
                }
            });
        }

        ui.add_space(6.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Browser").color(ACCENT).size(11.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{} found", self.plugins.descriptors.len())).color(SUB).size(11.0));
            });
        });
        ui.add(egui::TextEdit::singleline(&mut self.plugin_filter).hint_text("Filter plug-ins…").desired_width(ui.available_width()));

        let filter = self.plugin_filter.trim().to_lowercase();
        let rows: Vec<(usize, String, String, String)> = self.plugins.descriptors.iter().enumerate()
            .filter(|(_, d)| {
                filter.is_empty()
                    || d.name.to_lowercase().contains(&filter)
                    || d.vendor.to_lowercase().contains(&filter)
                    || d.format.label().to_lowercase().contains(&filter)
            })
            .map(|(i, d)| {
                let sub = if d.vendor.is_empty() {
                    format!("{} · {}", d.format.label(), d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
                } else {
                    format!("{} · {}", d.format.label(), d.vendor)
                };
                (i, d.name.clone(), sub, d.format.label().to_string())
            })
            .collect();

        egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(240.0).show(ui, |ui| {
            for (idx, name, sub, fmt) in rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                    ui.label(RichText::new(format!("{}", fmt)).color(match fmt.as_str() { "VST2" => CLIP_V, "VST3" => CLIP_O, _ => CLIP_M }).size(11.0).strong());
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(RichText::new(name).color(INK).size(10.5)).truncate());
                        ui.add(egui::Label::new(RichText::new(sub).color(SUB).size(11.0)).truncate());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("＋").color(Color32::WHITE).size(11.0)).fill(ACCENT2).rounding(Rounding::same(3.0)).min_size(vec2(22.0, 20.0))).clicked() {
                            let sr = self.audio.sample_rate;
                            self.plugins.set_sample_rate(sr);
                            let desc = self.plugins.descriptors[idx].clone();
                            let target = self.plugin_slot_sel;
                            match self.plugins.add(target, &desc) {
                                Ok(_) => {
                                    self.video.status = format!("Loaded {} → slot {}", desc.name, target + 1);
                                    self.audio.status = self.video.status.clone();
                                }
                                Err(e) => {
                                    self.video.status = format!("Could not load {}: {e}", desc.name);
                                    self.audio.status = self.video.status.clone();
                                }
                            }
                        }
                    });
                });
                ui.separator();
            }
        });
        ui.add_space(3.0);
        ui.label(RichText::new("Plug-ins are rendered in slot order when applying Audio FX or exporting WAV.").color(SUB).size(11.0));
    }

    /// Import a media file by path (also used by drag-and-drop). Dispatches by
    /// extension: audio -> real `media_engine` decode into the Audio FX rack;
    /// video -> `ContinuousVideoStream` (ffmpeg) feeds the preview + timeline;
    /// image -> decoded once as the source frame.
    /// Start an async HTTPS import (curl/wget + TLS on a thread; see fetch_url_to_file).
    fn load_media_url(&mut self, url: &str) {
        let url = url.trim().to_string();
        if self.url_fetch_rx.is_some() {
            self.video.status = "URL fetch already in progress…".into();
            return;
        }
        let display_url = url.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_url_to_file(&url));
        });
        self.url_fetch_rx = Some(rx);
        self.video.status = format!("Fetching {display_url} (curl/wget + TLS)…");
    }

    fn load_media(&mut self, path: &std::path::Path) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("media").to_string();
        let name_lower = name.to_lowercase();
        if name_lower.ends_with(".ofx.bundle") || name_lower.ends_with(".ofx") {
            let mac_bin = if path.is_dir() {
                ofx_host::resolve_bundle_binary(path).unwrap_or_else(|| {
                    path.join("Contents").join("MacOS").join(format!(
                        "{}.ofx",
                        name.trim_end_matches(".ofx.bundle").trim_end_matches(".ofx")
                    ))
                })
            } else {
                path.to_path_buf()
            };
            // Keep each plug-in's real identifier intact: display names are
            // derived from it by the UI (third_party_ofx_label/detail), and
            // applying/dragging an effect needs the true identifier.
            let loaded = ofx_host::inspect_ofx_binary(&name, path, &mac_bin);
            let mut fresh: Vec<ofx_host::OfxPluginInfo> = Vec::new();
            for p in loaded {
                if !self.ofx_plugins.iter().any(|x| x.identifier == p.identifier && x.binarypath == p.binarypath) {
                    fresh.push(p);
                }
            }
            let count = fresh.len();
            self.ofx_plugins.extend(fresh);
            self.ofx_scanned = true;
            if self.ofx_sel.is_none() && !self.ofx_plugins.is_empty() {
                self.ofx_sel = Some(self.ofx_plugins.len() - 1);
            }
            self.video.status = format!("Loaded {} OpenFX plugin(s) from {}", count, name);
            self.dock = DockTab::Ofx;
            return;
        }
        self.clear_demo_if_needed();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if matches!(ext.as_str(), "html" | "htm") {
            match load_html_card_file(path) {
                Ok(png) => {
                    self.load_media(&png.clone());
                    self.video.status = format!("Imported HTML card {name} (CSS subset rendered; JS via Node DOM stub when available)");
                }
                Err(e) => self.video.status = format!("HTML import failed: {e}"),
            }
            return;
        }
        if ext == "js" {
            match load_js_card_file(path) {
                Ok(png) => {
                    self.load_media(&png.clone());
                    self.video.status = format!("Ran JavaScript (Node DOM stub) → card: {name}");
                }
                Err(e) => self.video.status = format!("JavaScript failed: {e}"),
            }
            return;
        }
        if ext == "css" {
            match load_css_card_file(path) {
                Ok(png) => {
                    self.load_media(&png.clone());
                    self.video.status = format!("Imported stylesheet preview: {name}");
                }
                Err(e) => self.video.status = format!("CSS import failed: {e}"),
            }
            return;
        }
        if matches!(ext.as_str(), "glsl" | "frag" | "fs" | "shader") {
            match std::fs::read_to_string(path).map_err(|e| format!("read shader: {e}")).and_then(|src| parse_glsl(&src)) {
                Ok(prog) => {
                    let mut params: Vec<ofx_host::OfxParamProperty> = vec![ofx_host::OfxParamProperty {
                        name: "timeScale".into(), label: "Time Scale".into(), value: 1.0, min: -10.0, max: 10.0, default_val: 1.0,
                    }];
                    for (uname, uty) in &prog.uniforms {
                        if *uty == GlslType::Float && !params.iter().any(|p| &p.name == uname) {
                            params.push(ofx_host::OfxParamProperty {
                                name: uname.clone(), label: uname.clone(), value: 0.0, min: -100.0, max: 100.0, default_val: 0.0,
                            });
                        }
                    }
                    self.video.ofx_active = Some(OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
                        ident: format!("GLSL:{}", path.display()),
                        kind: OfxFx::classify("GLSL"),
                        mix: 100.0, intensity: 1.0, p_a: 0.5, p_b: 25.0,
                        params,
                    });
                    self.video.dirty = true;
                    self.project_dirty = true;
                    self.video.status = format!("Loaded GLSL shader {name} (staged global; tune uniforms in Properties)");
                }
                Err(e) => self.video.status = format!("GLSL shader failed to parse: {e}"),
            }
            return;
        }
        if matches!(ext.as_str(), "wav" | "mp3" | "flac" | "ogg" | "oga" | "m4a" | "aac") {
            match media_engine::decode_audio_stereo(path) {
                Ok((l, r, sr)) => {
                    let n = l.len().min(r.len());
                    let mut inter = Vec::with_capacity(n * 2);
                    for i in 0..n { inter.push(l[i]); inter.push(r[i]); }
                    let dur = (n as f32 / sr.max(1) as f32).max(0.1);
                    self.audio.samples = inter;
                    self.audio.sample_rate = sr;
                    self.plugins.set_sample_rate(sr);
                    self.audio.channels = 2;
                    self.audio.duration = dur;
                    self.audio.filename = name.clone();
                    self.audio.loaded = true;
                    self.audio.is_demo = false;
                    self.audio.playhead = 0.0;
                    self.audio.sel_start = 0.0;
                    self.audio.sel_end = dur;
                    self.audio.status = format!("Imported {} · {:.1}s · {} Hz · {} smp", name, dur, sr, n);
                    if !self.append_timeline_mode { self.video.music.clear(); }
                    self.video.music.push(MusicClip {
                        uid: fresh_clip_uid(),
                        nm: name.clone(), dur, start: self.video.playhead, vol: 80.0,
            speed: 1.0,
                        track: 0, path: Some(path.to_path_buf()),
                    });
                    if !self.media_bin.iter().any(|(_, p, _)| p == path) {
                        self.media_bin.push((name.clone(), path.to_path_buf(), dur));
                    }
                    self.reload_playback_buffer();
                    self.set_transport_playing(false);
                    self.video.status = format!("Imported audio {} ({:.1}s) → Audio FX & A2; playback ready", name, dur);
                    self.import_path = path.display().to_string();
                }
                Err(e) => {
                    self.audio.status = format!("Import failed ({}): {}", name, e);
                    self.video.status = self.audio.status.clone();
                }
            }
        } else if matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "flv" | "ts" | "mpg" | "mpeg") {
            self.video.generator_kind = bananav_suite::GeneratorKind::None;
            self.video.video_stream = None;
            self.video.media_path = Some(path.to_path_buf());
            let meta_warning = match media_engine::probe_video_meta(path) {
                Ok(m) => {
                    self.video.duration = m.duration.max(0.5);
                    self.video.fps = if m.fps > 0.0 { m.fps } else { 30.0 };
                    self.video.source_w = m.width;
                    self.video.source_h = m.height;
                    // Cache full ffprobe info for clip properties (one extra
                    // probe at import time; popup reads the cache).
                    self.media_info_cache.insert(path.to_path_buf(), media_engine::probe_media_info(path).ok());
                    let (pw, ph) = preview_dims(m.width, m.height, self.video.preview_quality);
                    self.video.fw = pw;
                    self.video.fh = ph;
                    None
                }
                Err(e) => {
                    self.video.duration = ffprobe_duration(path).unwrap_or(12.0).max(0.5);
                    Some(e)
                }
            };
            let dur = self.video.duration;
            self.video.filename = name.clone();
            self.video.loaded = true;
            self.video.dirty = true;
            if !self.append_timeline_mode {
                self.video.seq.clear();
                self.video.playhead = 0.0;
            }
            self.video.seq.push(VideoClip::new(name.clone(), dur, Some(path.to_path_buf())));
            self.video.sel = vec![self.video.seq.len() - 1];
            if !self.media_bin.iter().any(|(_, p, _)| p == path) {
                self.media_bin.push((name.clone(), path.to_path_buf(), dur));
            }
            // Decode embedded audio so the real-time engine has sound on playback.
            if let Ok((l, r, sr)) = media_engine::decode_audio_stereo(path) {
                let n = l.len().min(r.len());
                if n > 0 {
                    let mut inter = Vec::with_capacity(n * 2);
                    for i in 0..n { inter.push(l[i]); inter.push(r[i]); }
                    self.audio.samples = inter;
                    self.audio.sample_rate = sr;
                    self.plugins.set_sample_rate(sr);
                    self.audio.channels = 2;
                    self.audio.duration = n as f32 / sr.max(1) as f32;
                    self.audio.filename = name.clone();
                    self.audio.loaded = true;
                    self.audio.is_demo = false;
                    self.audio.playhead = 0.0;
                    self.audio.sel_end = self.audio.duration;
                    if !self.video.music.iter().any(|m| m.path.as_deref() == Some(path)) {
                        self.video.music.push(MusicClip {
                            uid: fresh_clip_uid(),
                            nm: name.clone(), dur: self.audio.duration, start: 0.0,
                            track: 0, vol: 80.0,
            speed: 1.0, path: Some(path.to_path_buf()),
                        });
                    }
                    self.reload_playback_buffer();
                }
            }
            self.set_transport_playing(false);
            self.video.status = format!(
                "Imported video {} · {:.1}s · {}×{} @ {:.2}fps → V1{}",
                name, dur, self.video.source_w, self.video.source_h, self.video.fps,
                meta_warning.map(|e| format!(" · metadata fallback: {}", e)).unwrap_or_default()
            );
            self.import_path = path.display().to_string();
        } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif") {
            self.video.generator_kind = bananav_suite::GeneratorKind::None;
            self.video.video_stream = None;
            self.video.media_path = Some(path.to_path_buf());
            let dur = 5.0_f32;
            if let Ok(dims) = image::image_dimensions(path) {
                self.video.source_w = dims.0;
                self.video.source_h = dims.1;
                let (pw, ph) = preview_dims(dims.0, dims.1, self.video.preview_quality);
                self.video.fw = pw;
                self.video.fh = ph;
            }
            self.video.duration = dur;
            self.video.filename = name.clone();
            self.video.loaded = true;
            self.video.dirty = true;
            if !self.append_timeline_mode {
                self.video.seq.clear();
                self.video.playhead = 0.0;
            }
            self.video.seq.push(VideoClip::new(name.clone(), dur, Some(path.to_path_buf())));
            self.video.sel = vec![self.video.seq.len() - 1];
            if !self.media_bin.iter().any(|(_, p, _)| p == path) {
                self.media_bin.push((name.clone(), path.to_path_buf(), dur));
            }
            self.set_transport_playing(false);
            self.video.status = format!("Imported image {} · {}×{} → V1 (5.0s)", name, self.video.source_w, self.video.source_h);
            self.import_path = path.display().to_string();
        } else {
            self.video.status = format!("Unsupported file type: .{} (try .wav/.mp3/.mp4/.mov/.png)", ext);
        }
    }

    fn render_media_tab(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Project Media Bin").color(INK).size(12.0));
        ui.add_space(4.0);
        ui.label(RichText::new("Drop files anywhere in the window, browse, or paste a path.").color(SUB).size(10.0));
        ui.add_space(4.0);
        ui.checkbox(&mut self.drag_drop_enabled, "✋ Enable Drag & Drop (Files, FX & Timeline)");
        ui.checkbox(&mut self.append_timeline_mode, "➕ Append imports to timeline (unchecked = replace)");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new("📂 Browse Media...").color(Color32::WHITE)).fill(ACCENT).rounding(Rounding::same(3.0))).clicked() {
                if let Some(path) = media_engine::pick_file_dialog("Import Video, Audio, or Image into Grain") {
                    self.load_media(&path);
                }
            }
            if ui.add(egui::Button::new(RichText::new("📂 +OFX Bundle").color(INK)).fill(TBBG).rounding(Rounding::same(3.0))).clicked() {
                if let Some(path) = media_engine::pick_folder_dialog("Select OpenFX (.ofx.bundle) Plugin Folder") {
                    self.load_media(&path);
                }
            }
        });
        ui.add_space(4.0);
        if ui.add(egui::Button::new(RichText::new("🎬 Load Demo Project (playable)").color(Color32::WHITE).size(10.5)).fill(ACCENT2).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width(), 24.0))).clicked() {
            self.media_bin.clear();
            self.load_demo_project();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let te = ui.add(egui::TextEdit::singleline(&mut self.import_path).hint_text("/path · https://… · .html").desired_width(150.0));
            let enter_pressed = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add(egui::Button::new(RichText::new("Import Path").color(Color32::WHITE)).fill(ACCENT2).rounding(Rounding::same(3.0))).clicked() || enter_pressed {
                let raw = self.import_path.trim().trim_matches(|c| c == '"' || c == '\'');
                let cleaned = raw.strip_prefix("file://").unwrap_or(raw).to_string();
                if cleaned.starts_with("https://") || cleaned.starts_with("http://") {
                    self.load_media_url(&cleaned);
                } else if !cleaned.is_empty() {
                    self.load_media(std::path::Path::new(&cleaned));
                }
            }
        });
        if !self.video.status.is_empty() {
            ui.add_space(3.0);
            ui.label(RichText::new(&self.video.status).color(ACCENT).size(11.0));
        }
        if !self.media_bin.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Imported Media Bin (drag to timeline or click to add)").color(ACCENT).size(10.0));
            // Folder filter (Kdenlive project-bin folders).
            let mut folder_names: Vec<String> = vec!["All".into(), "Video".into(), "Audio".into(), "Image".into(), "OFX".into(), "Other".into()];
            for f in self.bin_folders.values() {
                let f = f.trim().to_string();
                if !f.is_empty() && !folder_names.contains(&f) {
                    folder_names.push(f);
                }
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Folder:").color(SUB).size(10.0));
                egui::ComboBox::from_id_source("bin_folder_filter")
                    .selected_text(self.bin_folder_filter.clone())
                    .show_ui(ui, |ui| {
                        for f in &folder_names {
                            ui.selectable_value(&mut self.bin_folder_filter, f.clone(), f.clone());
                        }
                    });
            });
            let filter = self.bin_folder_filter.clone();
            let bin_snap = self.media_bin.clone();
            let sense = if self.drag_drop_enabled { Sense::click_and_drag() } else { Sense::click() };
            for (bi, (bname, bpath, bdur)) in bin_snap.iter().enumerate() {
                let folder = bin_folder_of(bpath, &self.bin_folders);
                if filter != "All" && folder != filter {
                    continue;
                }
                ui.horizontal(|ui| {
                    let r = ui.add(egui::Button::new(RichText::new(format!("🎞 {} ({:.1}s) · {folder}", bname, bdur)).color(INK).size(10.5))
                        .fill(PANEL2).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(170.0, 22.0)).sense(sense));
                    if self.drag_drop_enabled && r.drag_started() {
                        self.dragging_bin_idx = Some(bi);
                    }
                    if r.clicked() {
                        self.add_bin_item_to_timeline(bname, bpath, *bdur);
                    }
                    if ui.small_button("+V2").on_hover_text("Add as Picture-in-Picture overlay on V2 at playhead").clicked() {
                        self.video.overlays.push(OverlayClip { uid: fresh_clip_uid(), nm: bname.clone(), dur: (*bdur).min(10.0), start: self.video.playhead, x: 75.0, y: 75.0, s: 35.0, o: 100.0, path: Some(bpath.clone()) });
                        self.video.status = format!("Added {} to V2 overlay at {:.1}s", bname, self.video.playhead);
                    }
                    if ui.small_button("ⓘ").on_hover_text("Clip metadata").clicked() {
                        self.bin_sel = if self.bin_sel == Some(bi) { None } else { Some(bi) };
                    }
                });
            }
            // Clip metadata panel for the ⓘ-selected bin item.
            if let Some(bi) = self.bin_sel {
                if let Some((bname, bpath, bdur)) = self.media_bin.get(bi).cloned() {
                    ui.add_space(4.0);
                    ui.label(RichText::new("Clip Metadata").color(ACCENT).size(11.0));
                    let exists = bpath.exists();
                    let size_mb = std::fs::metadata(&bpath).map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
                    ui.label(RichText::new(format!("{bname} · {:.1}s · {size_mb:.2} MB · {}", bdur, if exists { "linked" } else { "MISSING" })).color(if exists { INK } else { Color32::from_rgb(232, 90, 90) }).size(10.5));
                    ui.label(RichText::new(bpath.display().to_string()).color(SUB).size(9.5));
                    let mut folder_txt = self.bin_folders.get(&bpath).cloned().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Folder:").color(SUB).size(10.0));
                        if ui.add(egui::TextEdit::singleline(&mut folder_txt).hint_text("e.g. Interviews").desired_width(130.0)).changed() {
                            if folder_txt.trim().is_empty() {
                                self.bin_folders.remove(&bpath);
                            } else {
                                self.bin_folders.insert(bpath.clone(), folder_txt.clone());
                            }
                            self.project_dirty = true;
                        }
                    });
                    if ui.small_button("Load in Clip Monitor").on_hover_text("Find this media on the timeline (adding it if needed) and show its source in the Clip monitor").clicked() {
                        let found = self.video.seq.iter().chain(self.video.extra_tracks.iter().flat_map(|t| t.iter())).find(|c| c.path.as_ref() == Some(&bpath)).map(|c| (c.uid, c.a * c.dur));
                        let (uid, src0) = match found {
                            Some(v) => v,
                            None => {
                                self.add_bin_item_to_timeline(&bname, &bpath, bdur);
                                self.video.seq.iter().chain(self.video.extra_tracks.iter().flat_map(|t| t.iter())).find(|c| c.path.as_ref() == Some(&bpath)).map(|c| (c.uid, c.a * c.dur)).unwrap_or((0, 0.0))
                            }
                        };
                        if uid != 0 {
                            self.video.monitor_clip_uid = Some(uid);
                            self.video.monitor_src_t = src0;
                            self.video.monitor_clip = true;
                            self.video.monitor_last_tl_t = -1.0;
                            self.video.dirty = true;
                            self.video.status = format!("Clip monitor: {bname}");
                        }
                    }
                }
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Timeline V1 Sequence Clips").color(SUB).size(10.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("🗑 Clear V1").clicked() {
                    self.video.seq.clear();
                    self.video.sel.clear();
                    self.video.playhead = 0.0;
                }
            });
        });
        let seq = self.video.seq.clone();
        let mut acc_t = 0.0_f32;
        for (i, c) in seq.iter().enumerate() {
            let selected = self.video.sel.contains(&i);
            let clip_start = acc_t;
            let clen = c.len();
            acc_t += clen;
            ui.horizontal(|ui| {
                let resp = ui.add(egui::Button::new(RichText::new(format!("🎬  {}  ({:.1}s @ {:.1}s)", c.name, clen, clip_start)).color(if selected { CLIP_TXT } else { INK }).size(10.5))
                    .fill(if selected { ACCENT2 } else { Color32::TRANSPARENT }).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width() - 28.0, 22.0)));
                if resp.clicked() {
                    self.video.sel = vec![i];
                    self.video.playhead = clip_start;
                    if let Some(p) = &c.path {
                        self.video.media_path = Some(p.clone());
                        self.video.video_stream = None;
                    }
                }
                if ui.small_button("✕").clicked() && i < self.video.seq.len() {
                    self.video.seq.remove(i);
                    self.video.sel.clear();
                }
            });
        }
        // V2+ clips (explicit start times) stay visible and selectable here too.
        let extra_snapshot = self.video.extra_tracks.clone();
        for (ti, track) in extra_snapshot.iter().enumerate() {
            for c in track {
                let selected = self.video.extra_sel == Some(c.uid);
                ui.horizontal(|ui| {
                    let resp = ui.add(egui::Button::new(RichText::new(format!("🎞  V{}  {}  ({:.1}s @ {:.1}s)", ti + 2, c.name, c.len(), c.start)).color(if selected { CLIP_TXT } else { INK }).size(10.0))
                        .fill(if selected { ACCENT2 } else { Color32::TRANSPARENT }).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width() - 28.0, 22.0)));
                    if resp.clicked() {
                        self.video.extra_sel = Some(c.uid);
                        self.video.sel.clear();
                        self.video.playhead = c.start;
                        self.video.seek_request = Some(c.start);
                        if let Some(p) = &c.path { self.video.media_path = Some(p.clone()); self.video.video_stream = None; }
                    }
                    if ui.small_button("✕").clicked() {
                        if let Some(t) = self.video.extra_tracks.get_mut(ti) { t.retain(|cc| cc.uid != c.uid); }
                        if self.video.extra_sel == Some(c.uid) { self.video.extra_sel = None; }
                        self.video.dirty = true;
                    }
                });
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Audio FX Rack Source").color(SUB).size(10.0));
        if ui.add(egui::Button::new(RichText::new(format!("🎵  {}  {:.1}s (click to open Audio FX)", self.audio.filename, self.audio.duration)).color(INK).size(10.5))
            .fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width(), 22.0))).clicked() {
            self.dock = DockTab::AudioFx;
        }
        ui.add_space(6.0);
        ui.label(RichText::new("V2 Overlays & A2 Music Clips").color(SUB).size(10.0));
        for i in (0..self.video.overlays.len()).rev() {
            let o = self.video.overlays[i].clone();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("🖼  {}  {:.1}s @ {:.1}s", o.nm, o.dur, o.start)).color(SUB).size(10.0));
                if ui.small_button("✕").clicked() { self.video.overlays.remove(i); }
            });
        }
        for i in (0..self.video.music.len()).rev() {
            let m = self.video.music[i].clone();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("♪  {}  {:.1}s @ {:.1}s", m.nm, m.dur, m.start)).color(SUB).size(10.0));
                if ui.small_button("✕").clicked() { self.video.music.remove(i); }
            });
        }
    }

    /// Effective BananaV preset for a by-name effect apply: an explicit user
    /// preset choice wins; otherwise pick the factory preset that matches the
    /// effect's variant (e.g. "Psyko Stripes" -> the Stripes preset of the real
    /// `Psychedelic` pack effect, instead of the factory default Clouds).
    fn effective_fx_preset(&self, name: &str, fxdef: &bv_banana::fx::Fx) -> usize {
        if self.fx_preset_idx != 0 { return self.fx_preset_idx; }
        if let Some(i) = banana_preset_for(fxdef, name) { return i; }
        self.fx_preset_idx
    }

    fn apply_video_fx_preset(&mut self, name: &str) {
        // Real third-party OFX (scanned binary on disk): stage the plug-in
        // itself; it renders through the bv-ofx worker in apply_ofx.
        if let Some(info) = ofx_plugin_by_label(&self.ofx_plugins, name) {
            let staged = ofx_fx_from_plugin(info);
            self.video.status = format!("Applied OFX plug-in: {} ({} params, {})", info.identifier, info.real_params.len(), info.binarypath.display());
            self.video.ofx_active = Some(staged);
            self.project_dirty = true;
            self.video.done = false;
            self.video.dirty = true;
            return;
        }
        // The real BananaV `Psychedelic` pack effect drives its Clouds/Stripes
        // kinds only; the "psychedelic blobs" look is the built-in contour blob
        // grade. Blob-family variants must therefore route to the built-in blob
        // grade instead of silently falling into the factory-default Clouds
        // preset of the real effect.
        let n = banana_norm(name);
        let blob_variant = n.contains("blob") && n.contains("psy");
        // BananaV pack effects/generators first: their real kernels + params
        // (instead of the approximate preset arms below, e.g. Heatwave→wave).
        // A real pack effect always wins over the loose generator-label
        // heuristics, so an effect like "Psyko Stripes" applies as a real
        // effect and is never mistaken for a stripe-pattern media generator.
        if banana_effect_name(name) && !blob_variant {
            if let Some(fxdef) = banana_find(name).filter(|f| f.kind != bv_banana::fx::Kind::Transition) {
                    let mut ps = banana_params_for(fxdef);
                    banana_apply_preset(fxdef, &mut ps, self.effective_fx_preset(name, fxdef));
                    self.video.ofx_active = Some(OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
                        ident: name.to_string(),
                        kind: OfxFx::classify(name),
                        mix: 100.0,
                        intensity: 1.0,
                        p_a: 0.5,
                        p_b: 25.0,
                        params: ps,
                    });
                    self.video.status = format!("Applied effect: {} (tune in Properties →)", name);
                    self.project_dirty = true;
                    self.video.done = false;
                    self.video.dirty = true;
                    return;
                }
            }
        match name {
            "Brightness" => { self.video.vb = 125.0; self.video.grp_open[1] = true; }
            "Contrast" => { self.video.vc = 130.0; self.video.grp_open[1] = true; }
            "Saturation" => { self.video.vs = 145.0; self.video.grp_open[1] = true; }
            "Hue" => { self.video.vh = 45.0; self.video.grp_open[1] = true; }
            "Color curves" => { self.video.curves[0].p0 = [0.25, 0.15]; self.video.curves[0].p1 = [0.75, 0.88]; self.video.grp_open[1] = true; }
            "Color wheels" => { self.video.wheel_sh = [-0.25, 0.2]; self.video.wheel_hi = [0.25, -0.15]; self.video.grp_open[1] = true; }
            "HSL" => { self.video.vhsl_s = 35.0; self.video.grp_open[1] = true; }
            "Blur" => { self.video.vbl = 4.5; self.video.grp_open[2] = true; }
            "Vignette" => { self.video.vv = 0.55; self.video.grp_open[2] = true; }
            "Film grain" => { self.video.vgr = 0.35; self.video.grp_open[2] = true; }
            "Scanlines" => { self.video.vsc = 0.45; self.video.grp_open[2] = true; }
            "Pixelate" => { self.video.vpx = 10.0; self.video.grp_open[2] = true; }
            "Posterize" => { self.video.vpo = 0.45; self.video.grp_open[2] = true; }
            "RGB split" => { self.video.vrgb = 8.0; self.video.grp_open[2] = true; }
            "Mirror" => { self.video.mirror = MirrorType::Left; self.video.grp_open[0] = true; }
            "Glitch" => { self.video.vgl = 0.4; self.video.vrgb = 6.0; self.video.grp_open[2] = true; }
            "Kaleidoscope" => { self.video.vkl = 6.0; self.video.grp_open[2] = true; }
            "Grayscale" => { self.video.look = LookType::Grayscale; self.video.grp_open[0] = true; }
            "Sepia" => { self.video.look = LookType::Sepia; self.video.grp_open[0] = true; }
            "Invert" => { self.video.look = LookType::Invert; self.video.grp_open[0] = true; }
            "3D tilt" => { self.video.vtilt = 0.35; self.video.grp_open[3] = true; }
            "Cube" => { self.video.vcube = 35.0; self.video.grp_open[3] = true; }
            "Mask" | "Bezier / Shape Mask" | "Cookie Cutter" => { self.video.vmk_type = MaskType::Ellipse; self.video.grp_open[4] = true; }
            "Text overlay" => { self.video.grp_open[4] = true; }
            "Wave" | "Wave Warp (Dual A/B)" | "Ripple & Pond Puddle" | "Heatwave & Mirage" | "Dreamy Ripple Dissolve" => { self.video.vwh = 18.0; self.video.vwv = 12.0; self.video.grp_open[3] = true; }
            "ACES 1.3 Transform" => { self.video.aces_enabled = true; self.video.grp_open[1] = true; }
            "Lift Gamma Gain Offset" => { self.video.lgg_gain = [1.12, 1.04, 0.94]; self.video.lgg_lift = [-0.02, 0.0, 0.03]; self.video.grp_open[1] = true; }
            "LUT Teal & Orange Blockbuster" => { self.video.wheel_sh = [-0.32, 0.18]; self.video.wheel_hi = [0.35, -0.18]; self.video.vc = 118.0; self.video.grp_open[1] = true; }
            "Black and White Noir" => { self.video.look = LookType::Grayscale; self.video.vc = 135.0; self.video.vv = 0.45; self.video.grp_open[0] = true; }
            "Sepia & Cyanotype" => { self.video.look = LookType::Sepia; self.video.vc = 115.0; self.video.grp_open[0] = true; }
            "Bleach Bypass" => { self.video.vs = 45.0; self.video.vc = 145.0; self.video.vgr = 0.22; self.video.grp_open[1] = true; }
            "Cross Process" => { self.video.curves[1].p0 = [0.3, 0.18]; self.video.curves[3].p1 = [0.7, 0.88]; self.video.vs = 135.0; self.video.grp_open[1] = true; }
            "Invert & Solarize" => { self.video.look = LookType::Invert; self.video.grp_open[0] = true; }
            "Posterize & Bit-Depth" | "Threshold (1-Bit B/W)" | "RetroGrade (GameBoy / CGA)" | "Cartoon & Cel Shader" => { self.video.vpo = 0.65; self.video.vc = 130.0; self.video.grp_open[2] = true; }
            "Gaussian Blur" | "Rack Defocus & Bokeh" | "Tilt-Shift Miniature" | "Directional Motion Blur" | "Radial Spin & Zoom Blur" | "Anamorphic Streak Blur" => { self.video.vbl = 6.0; self.video.grp_open[2] = true; }
            "TV Simulator (Trinitron CRT)" | "VHS Tape & Tracking" | "Holomatrix Sci-Fi HUD" => { self.video.vsc = 0.6; self.video.vrgb = 5.0; self.video.vgr = 0.25; self.video.grp_open[2] = true; }
            "Digital Glitch & Datamosh" | "Glitch Memories Transition" => { self.video.vgl = 0.55; self.video.vrgb = 9.0; self.video.grp_open[2] = true; }
            "Pixelate & Mosaic" | " Ceramic Tile Mosaic" | "Halftone Print (CMYK)" | "ASCII & Matrix Terminal" => { self.video.vpx = 12.0; self.video.grp_open[2] = true; }
            "Add Noise & Film Grain" | "Film Damage & Scratches" => { self.video.vgr = 0.45; self.video.vv = 0.35; self.video.grp_open[2] = true; }
            "3D Track Motion / Perspective" | "3D Page Peel" => { self.video.vtilt = 0.42; self.video.vyaw = 0.25; self.video.grp_open[3] = true; }
            "3D Cube & Page Turn" | "3D Cube Spin Transition" => { self.video.vcube = 42.0; self.video.grp_open[3] = true; }
            "Camera Shake (Handheld)" | "Whip / Swish Pan" => { self.video.vsk = 16.0; self.video.grp_open[2] = true; }
            "Chromatic Aberration" | "RGB Split" => { self.video.vrgb = 10.0; self.video.grp_open[2] = true; }
            "Optical Vignette" | "Cinema Letterbox (2.39:1)" => { self.video.vv = 0.65; self.video.grp_open[2] = true; }
            other => {
                if let Some(kind) = bananav_suite::GeneratorKind::from_label(other) {
                    self.video.generator_kind = kind;
                    self.video.dirty = true;
                } else if blob_variant {
                    // Psychedelic blob-family variants: the real `Psychedelic`
                    // pack effect only drives Clouds/Stripes kinds, so the blob
                    // look is the built-in contour blob grade.
                    if let Some(g) = named_fx_grade(other, self.fx_preset_idx) {
                        self.video.ofx_active = Some(OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
                            ident: other.to_string(),
                            kind: OfxFx::classify(other),
                            mix: 100.0,
                            intensity: 1.0,
                            p_a: 0.5,
                            p_b: 25.0,
                            params: grade_to_ofx_params(&g),
                        });
                    }
                } else if let Some(fxdef) = banana_find(other) {
                    let mut ps = banana_params_for(fxdef);
                    banana_apply_preset(fxdef, &mut ps, self.effective_fx_preset(other, fxdef));
                    self.video.ofx_active = Some(OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
                        ident: other.to_string(),
                        kind: OfxFx::classify(other),
                        mix: 100.0,
                        intensity: 1.0,
                        p_a: 0.5,
                        p_b: 25.0,
                        params: ps,
                    });
                } else if let Some(g) = named_fx_grade(other, self.fx_preset_idx) {
                    // Built-in named effect applied globally: store its exact
                    // grade params so preview/render match the preset effect.
                    self.video.ofx_active = Some(OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
                        ident: other.to_string(),
                        kind: OfxFx::classify(other),
                        mix: 100.0,
                        intensity: 1.0,
                        p_a: 0.5,
                        p_b: 25.0,
                        params: grade_to_ofx_params(&g),
                    });
                } else {
                    // Third-party OFX: real plug-in params by identifier.
                    let kind = OfxFx::classify(other);
                    self.video.ofx_active = Some(OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
                        ident: other.to_string(),
                        kind,
                        mix: 100.0,
                        intensity: 1.2,
                        p_a: 0.5,
                        p_b: 25.0,
                        params: ofx_host::default_ofx_plugin_params(other),
                    });
                }
            }
        }
        self.video.status = format!("Applied effect: {} (tune in Properties →)", name);
        self.project_dirty = true;
        self.video.done = false;
        self.video.dirty = true;
    }

    /// BananaV media generators: choose the live preview source and/or insert
    /// a real procedural clip onto any video track.
    fn render_generator_tab(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Media Generator").color(INK).size(13.0));
        ui.label(RichText::new("Procedural sources render real frames in the preview.").color(SUB).size(10.0));
        ui.add_space(4.0);
        ui.label(RichText::new("Preview source").color(ACCENT).size(11.0));
        for &g in bananav_suite::GeneratorKind::GENERATORS {
            let active = self.video.generator_kind == g;
            let b = egui::Button::new(RichText::new(g.label()).color(if active { CLIP_TXT } else { INK }).size(10.5))
                .fill(if active { ACCENT } else { Color32::TRANSPARENT })
                .stroke(Stroke::new(1.0_f32, LINE))
                .rounding(Rounding::same(3.0))
                .min_size(vec2(ui.available_width().max(120.0) - 8.0, 22.0));
            if ui.add(b).clicked() {
                self.video.generator_kind = g;
                self.video.dirty = true;
                self.video.status = format!("Generator source: {}", g.label());
            }
        }
        if self.video.generator_kind != bananav_suite::GeneratorKind::None {
            let mut params = self.video.generator_params.clone();
            if generator_params_ui(ui, self.video.generator_kind, &mut params, "live", self.video.playhead, &mut self.video.property_keyframes) {
                self.video.generator_params = params;
                self.video.dirty = true;
                self.project_dirty = true;
                self.video.last_frame_key.clear();
            }
        }
        ui.separator();
        ui.label(RichText::new("Insert generator clip").color(ACCENT).size(11.0));
        slider_row_f(ui, "Duration", &mut self.gen_clip_dur, 0.5, 60.0, 0.5, |v| format!("{:.1}s", v));
        let track_count = self.video.extra_tracks.len() + 1;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Track").color(SUB).size(10.5));
            for t in 0..track_count {
                let active = self.gen_clip_track == t;
                if ui.add(egui::Button::new(RichText::new(format!("V{}", t + 1)).color(if active { CLIP_TXT } else { INK }).size(10.0))
                    .fill(if active { ACCENT2 } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))).clicked() {
                    self.gen_clip_track = t;
                }
            }
        });
        if ui.add(egui::Button::new(RichText::new("＋ Add Generator Clip").color(Color32::WHITE).size(11.0)).fill(ACCENT).rounding(Rounding::same(4.0))).clicked() {
            let kind = if self.video.generator_kind == bananav_suite::GeneratorKind::None {
                bananav_suite::GeneratorKind::SmpteBars
            } else { self.video.generator_kind };
            let mut clip = VideoClip::new(kind.label().to_string(), self.gen_clip_dur.max(0.1), None);
            clip.gen = Some(kind);
            clip.gen_params = self.video.generator_params.clone();
            clip.start = self.video.playhead;
            self.video.insert_clip_on_track(clip, self.gen_clip_track);
            self.video.status = format!("Added {} clip on V{} at {:.1}s", kind.label(), self.gen_clip_track + 1, self.video.playhead);
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Tip: generator clips use the same color grade and OFX chain as imported media.").color(SUB).size(11.0));
    }

    /// Timeline transitions (Vegas-style edge fades) with a live duration control.
    fn render_transitions_tab(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Transitions").color(INK).size(13.0));
        ui.label(RichText::new("Applied to every clip edge; drag the playhead to preview.").color(SUB).size(10.0));
        ui.add_space(4.0);
        let presets: [(TransType, &str); 10] = [
            (TransType::None, "None"), (TransType::Fade, "Fade through black"),
            (TransType::Dissolve, "Dissolve"), (TransType::DipToWhite, "Dip to white"),
            (TransType::Wipe, "Wipe"), (TransType::Slide, "Slide"),
            (TransType::Zoom, "Zoom"), (TransType::CubeTurn, "Cube Turn (3D)"),
            (TransType::CardFlip, "Card Flip (3D)"), (TransType::WhipPan, "Whip Pan"),
        ];
        for (kind, label) in presets {
            let active = self.video.vtr_type == kind;
            if ui.add(egui::Button::new(RichText::new(label).color(if active { CLIP_TXT } else { INK }).size(10.5))
                .fill(if active { ACCENT } else { Color32::TRANSPARENT })
                .stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))
                .min_size(vec2(ui.available_width().max(120.0) - 8.0, 22.0))).clicked() {
                self.video.vtr_type = kind;
                self.video.vtr_banana = None;
                self.video.dirty = true;
            }
        }
        ui.separator();
        slider_row_f(ui, "Duration", &mut self.video.vtr_dur, 0.1, 5.0, 0.05, |v| format!("{:.2}s", v));
        ui.separator();
        ui.label(RichText::new("BananaV transitions (all categories)").color(ACCENT).size(11.0));
        egui::ScrollArea::vertical().max_height(190.0).auto_shrink([false, false]).show(ui, |ui| {
            let mut current_group: Option<String> = None;
            for f in bv_banana::all().iter().filter(|f| f.kind == bv_banana::fx::Kind::Transition) {
                let gname = format!("{:?}", f.group);
                if current_group.as_deref() != Some(gname.as_str()) {
                    current_group = Some(gname.clone());
                    ui.label(RichText::new(gname).color(ACCENT2).size(10.5).strong());
                }
                let active = self.video.vtr_banana.as_deref() == Some(f.id);
                if ui.add(egui::Button::new(RichText::new(f.name).color(if active { CLIP_TXT } else { INK }).size(10.5))
                    .fill(if active { ACCENT } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))
                    .min_size(vec2(ui.available_width().max(120.0) - 8.0, 22.0))).clicked() {
                    self.video.vtr_banana = Some(f.id.to_string());
                    self.video.vtr_type = TransType::Dissolve;
                    self.video.dirty = true;
                    self.project_dirty = true;
                    self.video.status = format!("BananaV transition: {}", f.name);
                }
            }
        });
        ui.label(RichText::new("Keyframes are preserved; transitions are non-destructive.").color(SUB).size(11.0));
    }

    /// Focused color-grading panel (the same real per-pixel controls as the
    /// inspector, without the unrelated track/encoder settings).
    fn render_color_grading_tab(&mut self, ui: &mut Ui) {
        let kf_before = self.video.kf_pack();
        ui.label(RichText::new("Color Grading").color(INK).size(13.0));
        ui.label(RichText::new("Live per-pixel grade · cached while paused").color(SUB).size(10.0));
        ui.add_space(4.0);
        CollapsingHeader::new(RichText::new("Primary").color(INK).size(12.0)).default_open(true).show(ui, |ui| {
            slider_row_f(ui, "Brightness", &mut self.video.vb, 0.0, 200.0, 1.0, |v| format!("{:.0}%", v));
            slider_row_f(ui, "Contrast", &mut self.video.vc, 0.0, 200.0, 1.0, |v| format!("{:.0}%", v));
            slider_row_f(ui, "Saturation", &mut self.video.vs, 0.0, 200.0, 1.0, |v| format!("{:.0}%", v));
            slider_row_f(ui, "Hue", &mut self.video.vh, -180.0, 180.0, 1.0, |v| format!("{:.0}°", v));
            slider_row_f(ui, "Blur", &mut self.video.vbl, 0.0, 20.0, 0.1, |v| format!("{:.1}", v));
            slider_row_f(ui, "Vignette", &mut self.video.vv, 0.0, 1.0, 0.01, |v| format!("{:.2}", v));
            self.video.look = select_row(ui, "Look", self.video.look, &[(LookType::None, "None"), (LookType::Grayscale, "Grayscale"), (LookType::Sepia, "Sepia"), (LookType::Invert, "Invert")]);
        });
        CollapsingHeader::new(RichText::new("Lift / Gamma / Gain (ASC-CDL)").color(INK).size(12.0)).default_open(false).show(ui, |ui| {
            let mut lift = self.video.lgg_lift;
            let mut gamma = self.video.lgg_gamma;
            let mut gain = self.video.lgg_gain;
            let mut off = self.video.lgg_offset;
            for (label, arr) in [("Lift", &mut lift), ("Gamma", &mut gamma), ("Gain", &mut gain), ("Offset", &mut off)] {
                ui.label(RichText::new(label).color(SUB).size(11.0));
                let (min, max) = if label == "Gamma" || label == "Gain" { (0.2, 2.5) } else { (-0.5, 0.5) };
                slider_row_f(ui, "R", &mut arr[0], min, max, 0.01, |v| format!("{v:+.2}"));
                slider_row_f(ui, "G", &mut arr[1], min, max, 0.01, |v| format!("{v:+.2}"));
                slider_row_f(ui, "B", &mut arr[2], min, max, 0.01, |v| format!("{v:+.2}"));
            }
            self.video.lgg_lift = lift;
            self.video.lgg_gamma = gamma;
            self.video.lgg_gain = gain;
            self.video.lgg_offset = off;
            ui.checkbox(&mut self.video.aces_enabled, "BananaV ACES 1.3");
        });
        CollapsingHeader::new(RichText::new("Curves").color(INK).size(12.0)).default_open(false).show(ui, |ui| {
            self.video.vcv_ch = select_row(ui, "Channel", self.video.vcv_ch, &[(CurveCh::Rgb, "RGB"), (CurveCh::R, "Red"), (CurveCh::G, "Green"), (CurveCh::B, "Blue")]);
            self.video.render_curves(ui);
        });
        CollapsingHeader::new(RichText::new("HSL & Grain").color(INK).size(12.0)).default_open(false).show(ui, |ui| {
            slider_row_f(ui, "HSL Saturation", &mut self.video.vhsl_s, -100.0, 100.0, 1.0, |v| format!("{:.0}", v));
            slider_row_f(ui, "Grain", &mut self.video.vgr, 0.0, 1.0, 0.01, |v| format!("{:.2}", v));
            slider_row_f(ui, "Scanlines", &mut self.video.vsc, 0.0, 1.0, 0.01, |v| format!("{:.2}", v));
            slider_row_f(ui, "Glitch", &mut self.video.vgl, 0.0, 1.0, 0.01, |v| format!("{:.2}", v));
        });
        let kf_after = self.video.kf_pack();
        if !self.video.keyframes.is_empty() && kf_after != kf_before { self.video.upsert_kf(kf_after); }
        self.video.dirty = true;
    }

    fn start_video_fx_scan(&mut self) {
        if self.video_fx_loading { return; }
        // A scan owns the flag: clear it so a cancelled/finished scan always
        // leaves the OFX tab free to retrigger a fresh scan.
        self.ofx_scanned = false;
        let (tx, rx) = std::sync::mpsc::channel();
        self.video_fx_rx = Some(rx);
        self.video_fx_loading = true;
        self.video_fx_paused = false;
        self.video_fx_cancel_requested = false;
        self.ofx_scan_pct = 0.0;
        self.video_fx_status = "Scanning OpenFX plugins… 0%".into();
        std::thread::spawn(move || {
            // Progressive probe: each discovered bundle reports its loading
            // progress (0.0..=1.0) while the scan runs, so the UI can show a
            // real percentage and repaint in realtime.
            let found = ofx_host::scan_ofx_directories_progress(&[], &mut |pct| {
                let _ = tx.send(ofx_host::OfxScanUpdate::Progress(pct));
            });
            let _ = tx.send(ofx_host::OfxScanUpdate::Found(found));
        });
    }

    fn cancel_video_fx_loading(&mut self) {
        self.video_fx_cancel_requested = true;
        self.video_fx_loading = false;
        self.video_fx_rx = None;
        self.video_fx_status = "Video FX loading cancelled.".into();
    }

    fn pump_video_fx(&mut self) {
        if !self.video_fx_loading || self.video_fx_paused { return; }
        let Some(rx) = &self.video_fx_rx else { return };
        match rx.try_recv() {
            Ok(ofx_host::OfxScanUpdate::Progress(pct)) => {
                self.ofx_scan_pct = pct.clamp(0.0, 1.0) as f32;
                self.video_fx_status = format!("Scanning OpenFX plugins… {:.0}%", (self.ofx_scan_pct * 100.0).round() as i32);
            }
            Ok(ofx_host::OfxScanUpdate::Found(found)) => {
                self.video_fx_loading = false;
                self.video_fx_rx = None;
                if self.video_fx_cancel_requested {
                    self.video_fx_cancel_requested = false;
                    self.video_fx_status = "Video FX loading cancelled.".into();
                    return;
                }
                self.ofx_plugins = found;
                if self.ofx_sel.is_none() && !self.ofx_plugins.is_empty() { self.ofx_sel = Some(0); }
                if self.ofx_sel.map(|i| i >= self.ofx_plugins.len()).unwrap_or(false) { self.ofx_sel = None; }
                self.ofx_scanned = true;
                self.video_fx_status = format!("OpenFX scan complete — {} plugin(s).", self.ofx_plugins.len());
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.video_fx_loading = false;
                self.video_fx_rx = None;
                self.video_fx_status = "Video FX scan stopped unexpectedly.".into();
            }
        }
    }

    fn render_video_fx_tab(&mut self, ui: &mut Ui) {
        if !self.ofx_scanned && !self.video_fx_loading {
            self.ofx_scanned = true;
            self.start_video_fx_scan();
        }
        self.pump_video_fx();
        if self.video_fx_loading { ui.ctx().request_repaint(); }
        if self.video_fx_loading || !self.video_fx_status.is_empty() {
            ui.add(egui::ProgressBar::new(self.ofx_scan_pct).text(if self.video_fx_paused { "Paused" } else { self.video_fx_status.as_str() }).show_percentage());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(if self.video_fx_paused { "Paused" } else { &self.video_fx_status }).color(SUB).size(10.0));
                if self.video_fx_loading {
                    if ui.small_button(if self.video_fx_paused { "Resume" } else { "Pause" }).clicked() { self.video_fx_paused = !self.video_fx_paused; }
                    if ui.small_button("Cancel").clicked() { self.cancel_video_fx_loading(); }
                } else if ui.small_button("↺ Reload").clicked() {
                    self.ofx_scanned = true;
                    self.start_video_fx_scan();
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Video FX & Third Party OpenFX").color(INK).size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("↺ Reset FX").clicked() {
                    let v = &mut self.video;
                    v.vb = 100.0; v.vc = 100.0; v.vs = 100.0; v.vh = 0.0; v.vbl = 0.0; v.vv = 0.0;
                    v.vwh = 0.0; v.vwv = 0.0; v.vtilt = 0.0; v.vyaw = 0.0; v.vcube = 0.0; v.vrgb = 0.0;
                    v.vpx = 0.0; v.vgr = 0.0; v.vsc = 0.0; v.vgl = 0.0; v.vpo = 0.0;
                    v.vkl = 0.0; v.vsk = 0.0; v.vtl = 0.0;
                    v.look = LookType::None; v.mirror = MirrorType::None;
                    v.curves = [CurvePts::default(); 4];
                    v.wheel_sh = [0.0; 2]; v.wheel_mid = [0.0; 2]; v.wheel_hi = [0.0; 2];
                    v.vhsl_b = 0; v.vhsl_h = 0.0; v.vhsl_s = 0.0; v.vhsl_l = 0.0;
                    v.vtr_type = TransType::None; v.vtr_banana = None; v.vtr_dur = 0.8;
                    v.vmk_type = MaskType::None; v.vmk_x = 50.0; v.vmk_y = 50.0; v.vmk_s = 60.0; v.vmk_f = 20.0; v.vmk_i = false;
                    v.ofx_active = None; v.keyframes.clear();
                    v.dirty = true;
                    v.status = "Reset all Video FX & OpenFX to neutral.".into();
                }
            });
        });
        ui.add_space(4.0);
        // BananaV 4-Level Effect Chain selector
        ui.horizontal_wrapped(|ui| {
            for &lvl in bananav_suite::FxChainLevel::ALL {
                let active = self.video.fx_chain_level == lvl;
                if ui.add(egui::Button::new(RichText::new(lvl.label()).color(if active { CLIP_TXT } else { SUB }).size(11.0))
                    .fill(if active { ACCENT2 } else { TBBG }).rounding(Rounding::same(3.0))).clicked() {
                    self.video.fx_chain_level = lvl;
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.video.fx_search).hint_text("🔍 Search 125+ BananaV FX, Transitions & Generators...").desired_width(180.0));
            if ui.small_button("✕").clicked() { self.video.fx_search.clear(); }
        });
        ui.horizontal_wrapped(|ui| {
            for cat in FX_CATEGORIES.iter().copied() {
                let active = self.video.fx_cat_filter == cat;
                if ui.add(egui::Button::new(RichText::new(cat).color(if active { CLIP_TXT } else { SUB }).size(11.0))
                    .fill(if active { ACCENT } else { Color32::TRANSPARENT }).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(10.0))).clicked() {
                    self.video.fx_cat_filter = cat.to_string();
                }
            }
        });
        ui.add_space(4.0);
        let effects = [
            "Brightness", "Contrast", "Saturation", "Hue", "Color curves", "Color wheels", "HSL",
            "Blur", "Vignette", "Film grain", "Scanlines", "Pixelate", "Posterize", "RGB split",
            "Mirror", "Glitch", "Kaleidoscope", "Grayscale", "Sepia", "Invert", "3D tilt", "Cube",
            "Mask", "Text overlay", "Wave",
        ];
        let mut clicked_fx: Option<String> = None;
        let mut dragged_fx: Option<String> = None;
        let sense = if self.drag_drop_enabled { Sense::click_and_drag() } else { Sense::click() };
        let q = self.video.fx_search.trim().to_lowercase();
        if self.video.fx_cat_filter == "All" || self.video.fx_cat_filter == "Core 25" {
            ui.label(RichText::new("Core Quick FX (25)").color(SUB).size(10.0));
            ui.horizontal_wrapped(|ui| {
                for e in effects.iter() {
                    if !q.is_empty() && !e.to_lowercase().contains(&q) { continue; }
                    let r = ui.add(egui::Button::new(RichText::new(format!("fx · {}", *e)).color(INK).size(10.0))
                        .fill(PANEL2).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(124.0, 26.0)).sense(sense));
                    if r.clicked() { clicked_fx = Some((*e).to_string()); }
                    if self.drag_drop_enabled && r.drag_started() { dragged_fx = Some((*e).to_string()); }
                }
            });
            ui.add_space(6.0);
        }
        ui.label(RichText::new(format!("BananaV v0.3.0 Complete Suite ({} effects/transitions/generators)", bananav_suite::BANANAV_120_VIDEO_CATALOG.len())).color(ACCENT).size(10.5));
        ui.horizontal_wrapped(|ui| {
            for def in bananav_suite::BANANAV_120_VIDEO_CATALOG {
                if self.video.fx_cat_filter == "Core 25" || self.video.fx_cat_filter == "Third Party" {
                    continue;
                }
                if !fx_cat_matches(&self.video.fx_cat_filter, def.category) {
                    continue;
                }
                if !q.is_empty() && !def.name.to_lowercase().contains(&q) && !def.category.to_lowercase().contains(&q) {
                    continue;
                }
                let r = ui.add(egui::Button::new(RichText::new(format!("🍌 {}", def.name)).color(INK).size(11.0))
                    .fill(PANEL2).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(128.0, 25.0)).sense(sense))
                    .on_hover_text(format!("[{}] {}", def.category, def.description));
                if r.clicked() { clicked_fx = Some(def.name.to_string()); }
                if self.drag_drop_enabled && r.drag_started() { dragged_fx = Some(def.name.to_string()); }
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new("Third Party (Named OpenFX Effects & Transitions)").color(ACCENT).size(11.0));
        ui.add_space(4.0);
        let ofx_entries: Vec<(String, String, String)> = self.ofx_plugins.iter()
            .map(|p| (p.identifier.clone(), ofx_host::third_party_ofx_label(p), ofx_host::third_party_ofx_detail(p)))
            .collect();
        for (i, (nm, label, detail)) in ofx_entries.iter().enumerate() {
            let is_active = self.video.ofx_active.as_ref().map(|a| &a.ident == nm).unwrap_or(false);
            let r = ui.add(egui::Button::new(RichText::new(format!("OFX · {}", label)).color(if is_active { CLIP_TXT } else { INK }).size(10.0))
                .fill(if is_active { ACCENT2 } else { PANEL2 }).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width(), 24.0)).sense(sense))
                .on_hover_text(detail.clone());
            if r.clicked() {
                self.ofx_sel = Some(i);
                clicked_fx = Some(nm.clone());
            }
            if self.drag_drop_enabled && r.drag_started() {
                self.ofx_sel = Some(i);
                dragged_fx = Some(nm.clone());
            }
        }
        if let Some(fx_name) = clicked_fx {
            self.apply_video_fx_preset(&fx_name);
            self.selected_fx = Some(fx_name);
        }
        if let Some(fx_name) = dragged_fx {
            self.dragging_fx_label = Some(fx_name);
        }
        if !self.video.status.is_empty() && !self.video.processing {
            ui.add_space(4.0);
            ui.label(RichText::new(&self.video.status).color(ACCENT).size(10.0));
        }
        // The selected-effect floating window is rendered at the top level
        // (render_selected_fx_window), never inside this scroll area.
    }

    fn render_titles_tab(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Titles").color(INK).size(12.0));
        ui.add_space(4.0);
        ui.label(RichText::new("Click a preset to add a text overlay at the playhead.").color(SUB).size(10.0));
        ui.add_space(6.0);
        let presets = [("Title", "Grain", 12.0), ("Lower Third", "LOWER THIRD", 8.0), ("Caption", "Caption", 6.0), ("Credits", "Credits", 10.0)];
        for (name, text, size) in presets {
            let r = ui.add(egui::Button::new(RichText::new(format!("T  {}  “{}”", name, text)).color(INK).size(11.0))
                .fill(PANEL2).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width(), 30.0)));
            if r.clicked() {
                self.video.texts.push(TextOverlay { uid: fresh_clip_uid(), t: text.into(), size, x: 50.0, y: if name == "Lower Third" { 80.0 } else { 50.0 }, a: self.video.playhead, b: 1e9, col: Color32::WHITE, track: 0 });
                self.video.status = format!("Added “{}” at {:.1}s.", text, self.video.playhead);
            }
        }
    }

    fn render_ofx_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("OpenFX Host").color(INK).size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("↻ Rescan").color(SUB).size(10.0)).fill(TBBG).rounding(Rounding::same(3.0))).clicked() {
                    self.ofx_scanned = true;
                    self.start_video_fx_scan();
                }
            });
        });
        ui.label(RichText::new(format!("Engine: {} · real bv-ofx host in isolated worker subprocesses (probe + render)", media_engine::engine_label())).color(SUB).size(10.0));
        if !self.video.ofx_worker_failed.is_empty() {
            ui.add_space(2.0);
            ui.label(RichText::new("Render workers that failed this session (approximate fallback used):").color(Color32::from_rgb(232, 170, 60)).size(10.0));
            let failed: Vec<(String, String)> = self.video.ofx_worker_failed.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            for (k, v) in &failed {
                ui.label(RichText::new(format!("• {k}: {v}")).color(SUB).size(9.5));
            }
            if ui.small_button("Retry failed plug-ins").on_hover_text("Clear this session's failure list; workers respawn on next render").clicked() {
                self.video.ofx_worker_failed.clear();
                self.video.dirty = true;
            }
        }
        ui.add_space(4.0);
        if !self.ofx_scanned && !self.video_fx_loading {
            self.ofx_scanned = true;
            self.start_video_fx_scan();
        }
        self.pump_video_fx();
        if self.video_fx_loading { ui.ctx().request_repaint(); }
        if self.video_fx_loading || !self.video_fx_status.is_empty() {
            ui.add(egui::ProgressBar::new(self.ofx_scan_pct).text(if self.video_fx_paused { "Paused" } else { self.video_fx_status.as_str() }).show_percentage());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(if self.video_fx_paused { "Paused" } else { &self.video_fx_status }).color(SUB).size(10.0));
                if self.video_fx_loading {
                    if ui.small_button(if self.video_fx_paused { "Resume" } else { "Pause" }).clicked() { self.video_fx_paused = !self.video_fx_paused; }
                    if ui.small_button("Cancel").clicked() { self.cancel_video_fx_loading(); }
                }
            });
        }
        let n = self.ofx_plugins.len();
        ui.label(RichText::new(format!("{} plugin(s) registered", n)).color(SUB).size(10.0));
        ui.add_space(4.0);
        let entries: Vec<(String, String, String)> = self.ofx_plugins.iter()
            .map(|p| (
                p.identifier.clone(),
                if p.enabled { ofx_host::third_party_ofx_label(p) } else { format!("{} · unavailable", ofx_host::third_party_ofx_label(p)) },
                format!("{}\n{}\n{} context(s) · {} real parameter(s)", ofx_host::third_party_ofx_detail(p), p.status, p.contexts.len(), p.real_params.len()),
            ))
            .collect();
        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
            for (i, (_nm, label, detail)) in entries.iter().enumerate() {
                let sel = self.ofx_sel == Some(i);
                let r = ui.add(egui::Button::new(RichText::new(label).color(if sel { CLIP_TXT } else { INK }).size(10.0))
                    .fill(if sel { ACCENT2 } else { Color32::TRANSPARENT }).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width(), 22.0)))
                    .on_hover_text(detail.clone());
                if r.clicked() { self.ofx_sel = Some(i); }
            }
        });
        ui.add_space(4.0);
        if let Some(i) = self.ofx_sel {
            // Snapshot display fields so we can mutate ofx_plugins freely below.
            let snap = self.ofx_plugins.get(i).map(|p| (
                p.identifier.clone(), p.apiname.clone(), p.version_major, p.version_minor, p.status.clone(), p.bundlename.clone(), p.enabled,
                p.params.iter().map(|q| (q.label.clone(), q.value, q.min, q.max)).collect::<Vec<_>>(),
            ));
            if let Some((ident, apiname, vmaj, vmin, status, bundle, plug_enabled, params)) = snap {
                ui.separator();
                ui.label(RichText::new(&ident).color(INK).size(11.0));
                ui.label(RichText::new(format!("{} {} · v{}.{} · {}", apiname, ofx_host::ofx_api_label(&apiname), vmaj, vmin, status)).color(SUB).size(11.0));
                ui.label(RichText::new(&bundle).color(SUB).size(11.0));
                ui.add_space(4.0);
                for (pi, (label, val, min, max)) in params.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).color(SUB).size(10.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.2}", val)).color(INK).font(FontId::monospace(11.0)));
                        });
                    });
                    let mut v = *val;
                    ui.add(Slider::new(&mut v, *min..=*max).show_value(false));
                    if let Some(plug) = self.ofx_plugins.get_mut(i) {
                        if let Some(pp) = plug.params.get_mut(pi) { pp.value = v; }
                    }
                }
                ui.add_space(4.0);
                let apply = ui.add_enabled(plug_enabled, egui::Button::new(RichText::new(if plug_enabled { "Apply to timeline" } else { "Unavailable in this host (see status above)" }).color(Color32::WHITE)).fill(ACCENT).rounding(Rounding::same(3.0)).min_size(vec2(ui.available_width(), 24.0)));
                if apply.clicked() {
                    if let Some(plug) = self.ofx_plugins.get(i) {
                        let mut mix = 100.0_f32; let mut intensity = 1.0_f32; let mut pa = 0.5_f32; let mut pb = 10.0_f32;
                        for q in &plug.params {
                            match q.name.as_str() {
                                "mix" => mix = q.value,
                                "intensity" => intensity = q.value,
                                "threshold" | "blur_amount" | "amplitude" => pa = q.value,
                                "radius" | "frequency" => pb = q.value,
                                _ => {}
                            }
                        }
                        let ident = plug.identifier.clone();
                        let kind = OfxFx::classify(&ident);
                        let mut staged = ofx_fx_from_plugin(plug);
                        staged.mix = mix; staged.intensity = intensity; staged.p_a = pa; staged.p_b = pb;
                        // Inspector-edited slider values (first component) win.
                        for q in &plug.params {
                            if let Some(v0) = staged.num_values.get_mut(&q.name).and_then(|v| v.first_mut()) { *v0 = q.value as f64; }
                        }
                        self.video.ofx_active = Some(staged);
                        self.video.status = format!("OFX “{}” ({:?}) applied — {} params, mix {:.0}%.", ident, kind, plug.params.len(), mix);
                        self.video.done = false;
                        self.video.dirty = true;
                    }
                }
                ui.add_space(2.0);
                if ui.add(egui::Button::new(RichText::new("Bypass OFX").color(SUB).size(10.0)).fill(TBBG).rounding(Rounding::same(3.0))).clicked() {
                    self.video.ofx_active = None;
                    self.video.status = "OFX bypassed.".into();
                    self.video.dirty = true;
                }
            }
        }
        self.render_ofx_properties_window(ui.ctx());
    }

    /// Separate full-property window for the active OFX effect. This exposes
    /// every plugin parameter, not only the four mapped render controls.
    fn render_ofx_properties_window(&mut self, ctx: &egui::Context) {
        if self.video.ofx_active.is_none() { return; }
        egui::Window::new("OFX Effect Properties").id(egui::Id::new("grain_ofx_effect_properties"))
            .collapsible(true)
            .resizable(true)
            .default_width(380.0)
            .min_width(300.0)
            .min_height(220.0)
            .show(ctx, |ui| {
                let Some(fx) = &mut self.video.ofx_active else { return };
                ui.label(RichText::new(&fx.ident).color(INK).size(12.0));
                ui.label(RichText::new(format!("{:?} · mix {:.0}%", fx.kind, fx.mix)).color(SUB).size(10.0));
                ui.separator();
                ui.horizontal(|ui| { ui.label("Mix"); ui.add(Slider::new(&mut fx.mix, 0.0..=100.0).clamp_to_range(false)); });
                ui.horizontal(|ui| { ui.label("Intensity"); ui.add(Slider::new(&mut fx.intensity, 0.0..=5.0).clamp_to_range(false)); });
                ui.horizontal(|ui| { ui.label("Primary"); ui.add(Slider::new(&mut fx.p_a, -10.0..=10.0).clamp_to_range(false)); });
                ui.horizontal(|ui| { ui.label("Secondary"); ui.add(Slider::new(&mut fx.p_b, -100.0..=100.0).clamp_to_range(false)); });
                ui.separator();
                ui.label(RichText::new("Full OFX plugin properties").color(ACCENT).size(11.0));
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for (pi, pp) in fx.params.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&pp.label).color(SUB).size(10.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{} · {:.2}", pp.name, pp.value)).color(INK).font(FontId::monospace(11.0)));
                            });
                        });
                        let min = if pp.min.is_finite() { pp.min } else { -100.0 };
                        let max = if pp.max.is_finite() && pp.max > min { pp.max } else { min + 1.0 };
                        ui.add(Slider::new(&mut pp.value, min..=max).clamp_to_range(false).show_value(false));
                        if pi % 4 == 3 { ui.add_space(2.0); }
                    }
                });
                ui.add_space(4.0);
                if ui.button("Reset properties").clicked() {
                    for pp in &mut fx.params { pp.value = pp.default_val; }
                }
                ui.label(RichText::new("Rendering uses full property data; current pixel pass maps mix/intensity/primary/secondary.").color(SUB).size(11.0));
            });
        self.video.dirty = true;
    }

    fn start_timeline_export(&mut self, out_path: std::path::PathBuf, format: ExportFormat) {
        if self.export_job.as_ref().map(|j| matches!(j.phase, ExportPhase::Rendering|ExportPhase::Audio|ExportPhase::Encoding)).unwrap_or(false) {
            self.video.status = "Export already running.".into();
            return;
        }
        let fps = self.video.fps.max(1.0);
        let duration = {
            let v = &self.video;
            let video_end = v.total();
            let overlay_end = if v.track_active(1) { v.overlays.iter().map(|o| o.start + o.dur).fold(0.0_f32, f32::max) } else { 0.0 };
            let text_end = v.texts.iter()
                .filter(|t| v.track_active(t.track))
                .map(|t| t.a.max(if t.b > 1e8 { video_end } else { t.b })).fold(0.0_f32, f32::max);
            let music_end = v.music.iter().filter(|m| v.audio_track_active(m.track)).map(|m| m.start + m.len()).fold(0.0_f32, f32::max);
            video_end.max(overlay_end).max(text_end).max(music_end)
        };
        let frame_count = ((duration * fps).ceil() as usize).max(1);
        let even_w = (self.video.source_w.max(1) as usize & !1) as u32;
        let even_h = (self.video.source_h.max(1) as usize & !1) as u32;
        if even_w == 0 || even_h == 0 {
            self.video.status = "Invalid output resolution".into();
            return;
        }
        let tmp_dir = std::env::temp_dir().join(format!("grain_timeline_export_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        if let Err(e) = std::fs::create_dir_all(&tmp_dir) {
            self.video.status = format!("Export temp dir error: {e}");
            return;
        }
        if let Some(parent) = out_path.parent() { let _ = std::fs::create_dir_all(parent); }

        let job = ExportJob {
            out_path,
            tmp_dir: tmp_dir.clone(),
            format,
            fps,
            duration,
            frame_count,
            current_frame: 0,
            phase: ExportPhase::Rendering,
            paused: false,
            cancel_requested: false,
            status: format!("Exporting… 0/{frame_count} frames"),
            audio_wav: tmp_dir.join("timeline_audio.wav"),
            audio_out: false,
            audio_notes: Vec::new(),
            even_w,
            even_h,
            orig_fw: self.video.fw,
            orig_fh: self.video.fh,
            old_playhead: self.video.playhead,
            old_dirty: self.video.dirty,
            old_kf: self.video.kf_pack(),
            orig_audio_samples: self.audio.samples.clone(),
            orig_audio_channels: self.audio.channels,
            orig_audio_sample_rate: self.audio.sample_rate,
            orig_audio_duration: self.audio.duration,
            orig_audio_playhead: self.audio.playhead,
            orig_mix_key: self.last_audio_mix_key.clone(),
            ffmpeg_rx: None,
        };
        self.video.fw = even_w as usize;
        self.video.fh = even_h as usize;
        self.video.done = false;
        self.video.progress = 0.0;
        self.video.status = job.status.clone();
        self.export_job = Some(job);
    }

    fn cancel_export_job(&mut self) {
        if let Some(job) = &mut self.export_job {
            job.cancel_requested = true;
            job.paused = false;
            job.status = "Cancelling export…".into();
        }
    }

    fn restore_after_export(&mut self, ctx: &egui::Context, job: &ExportJob) {
        self.video.render_for_file = false;
        self.video.playhead = job.old_playhead;
        self.video.dirty = job.old_dirty;
        self.video.kf_apply(job.old_kf);
        self.video.fw = job.orig_fw;
        self.video.fh = job.orig_fh;
        self.video.recompute_frame(ctx);
        self.audio.samples = job.orig_audio_samples.clone();
        self.audio.channels = job.orig_audio_channels;
        self.audio.sample_rate = job.orig_audio_sample_rate;
        self.audio.duration = job.orig_audio_duration;
        self.audio.playhead = job.orig_audio_playhead;
        self.last_audio_mix_key = job.orig_mix_key.clone();
        let _ = std::fs::remove_dir_all(&job.tmp_dir);
    }

    fn tick_export_job(&mut self, ctx: &egui::Context) {
        let Some(mut job) = self.export_job.take() else { return; };
        if matches!(job.phase, ExportPhase::Done | ExportPhase::Error | ExportPhase::Cancelled) {
            self.export_job = Some(job);
            return;
        }
        if job.cancel_requested {
            self.restore_after_export(ctx, &job);
            self.video.done = false;
            self.video.progress = 0.0;
            self.video.status = "Export cancelled.".into();
            job.phase = ExportPhase::Cancelled;
            job.status = self.video.status.clone();
            self.export_job = Some(job);
            return;
        }
        if job.paused {
            self.video.status = format!("Export paused · {}/{} frames", job.current_frame, job.frame_count);
            self.export_job = Some(job);
            return;
        }

        match job.phase {
            ExportPhase::Rendering => {
                let frames_per_tick = 1usize;
                self.video.render_for_file = true;
                for _ in 0..frames_per_tick {
                    if job.current_frame >= job.frame_count { break; }
                    let i = job.current_frame;
                    let t = i as f32 / job.fps;
                    self.video.playhead = t;
                    self.video.dirty = true;
                    self.video.apply_kf_at(t);
                    self.video.recompute_frame(ctx);
                    let expected = (job.even_w as usize) * (job.even_h as usize) * 4;
                    if self.video.last_rgba.len() != expected {
                        self.restore_after_export(ctx, &job);
                        self.video.status = format!("Export error: frame {i} produced no pixels");
                        self.video.done = false;
                        job.phase = ExportPhase::Error;
                        job.status = self.video.status.clone();
                        self.export_job = Some(job);
                        return;
                    }
                    let frame_path = job.tmp_dir.join(format!("frame_{i:05}.png"));
                    if let Err(e) = image::save_buffer(&frame_path, &self.video.last_rgba, job.even_w, job.even_h, image::ColorType::Rgba8) {
                        self.restore_after_export(ctx, &job);
                        self.video.status = format!("Export error: frame {i} png: {e}");
                        self.video.done = false;
                        job.phase = ExportPhase::Error;
                        job.status = self.video.status.clone();
                        self.export_job = Some(job);
                        return;
                    }
                    job.current_frame += 1;
                }
                self.video.progress = job.current_frame as f32 / job.frame_count.max(1) as f32;
                job.status = format!("Exporting… {}/{} frames", job.current_frame, job.frame_count);
                self.video.status = job.status.clone();
                if job.current_frame >= job.frame_count {
                    self.video.render_for_file = false;
                    job.phase = ExportPhase::Audio;
                    job.status = "Exporting… bouncing audio".into();
                    self.video.status = job.status.clone();
                }
            }
            ExportPhase::Audio => {
                job.audio_notes.clear();
                job.audio_out = false;
                if !self.audio.samples.is_empty() {
                    self.maybe_rebuild_timeline_audio();
                    if !self.audio.samples.is_empty() {
                        match self.audio.render_real(&job.audio_wav.to_string_lossy(), &mut self.plugins) {
                            Ok(notes) => { job.audio_notes = notes; job.audio_out = job.audio_wav.exists(); }
                            Err(e) => {
                                self.restore_after_export(ctx, &job);
                                self.video.status = format!("Export audio error: {e}");
                                self.video.done = false;
                                job.phase = ExportPhase::Error;
                                job.status = self.video.status.clone();
                                self.export_job = Some(job);
                                return;
                            }
                        }
                    }
                }
                job.phase = ExportPhase::Encoding;
                job.status = "Exporting… encoding with FFmpeg".into();
                self.video.status = job.status.clone();
            }
            ExportPhase::Encoding => {
                if let Some(rx) = &job.ffmpeg_rx {
                    match rx.try_recv() {
                        Ok(Ok(())) => {
                            self.restore_after_export(ctx, &job);
                            let notes = if job.audio_notes.is_empty() { String::new() } else { format!(" · {}", job.audio_notes.join(" · ")) };
                            self.video.done = true;
                            self.video.progress = 1.0;
                            self.video.status = format!(
                                "Rendered timeline → {} ({} frames · {:.3}s · {:.0} fps{}{})",
                                job.out_path.display(), job.frame_count, job.duration, job.fps,
                                if job.audio_out { " · audio" } else { "" }, notes
                            );
                            job.phase = ExportPhase::Done;
                            job.status = self.video.status.clone();
                            job.ffmpeg_rx = None;
                        }
                        Ok(Err(e)) => {
                            self.restore_after_export(ctx, &job);
                            self.video.done = false;
                            self.video.progress = 0.0;
                            self.video.status = format!("Video export error: {e}");
                            job.phase = ExportPhase::Error;
                            job.status = self.video.status.clone();
                            job.ffmpeg_rx = None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            self.video.status = "Exporting… encoding with FFmpeg".into();
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            self.restore_after_export(ctx, &job);
                            self.video.done = false;
                            self.video.progress = 0.0;
                            self.video.status = "Video export error: ffmpeg worker disconnected".into();
                            job.phase = ExportPhase::Error;
                            job.status = self.video.status.clone();
                            job.ffmpeg_rx = None;
                        }
                    }
                } else {
                    if matches!(job.format, ExportFormat::PngSequence) {
                        let out_dir = if job.out_path.extension().is_some() {
                            job.out_path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| job.out_path.clone())
                        } else {
                            job.out_path.clone()
                        };
                        if let Err(e) = std::fs::create_dir_all(&out_dir) {
                            self.restore_after_export(ctx, &job);
                            self.video.status = format!("PNG sequence export error: {e}");
                            self.video.done = false;
                            job.phase = ExportPhase::Error;
                            job.status = self.video.status.clone();
                            self.export_job = Some(job);
                            return;
                        }
                        for i in 0..job.frame_count {
                            let src = job.tmp_dir.join(format!("frame_{i:05}.png"));
                            let dst = out_dir.join(format!("frame_{i:05}.png"));
                            if src.exists() {
                                if let Err(e) = std::fs::copy(&src, &dst) {
                                    self.restore_after_export(ctx, &job);
                                    self.video.status = format!("PNG sequence export error: {e}");
                                    self.video.done = false;
                                    job.phase = ExportPhase::Error;
                                    job.status = self.video.status.clone();
                                    self.export_job = Some(job);
                                    return;
                                }
                            }
                        }
                        self.restore_after_export(ctx, &job);
                        self.video.done = true;
                        self.video.progress = 1.0;
                        self.video.status = format!("Exported PNG sequence → {} ({} frames)", out_dir.display(), job.frame_count);
                        job.phase = ExportPhase::Done;
                        job.status = self.video.status.clone();
                    } else {
                        let ffmpeg_bin = media_engine::tool_path("ffmpeg");
                        let mut args: Vec<String> = vec![
                            "-y".into(), "-loglevel".into(), "error".into(),
                            "-framerate".into(), format!("{:.6}", job.fps),
                            "-i".into(), job.tmp_dir.join("frame_%05d.png").to_string_lossy().into_owned(),
                        ];
                        match job.format {
                            ExportFormat::AnimatedGif => {
                                args.push("-vf".into());
                                args.push(format!("fps={:.3},scale={}:{},split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse", job.fps.min(30.0), job.even_w, job.even_h));
                                args.push("-loop".into()); args.push("0".into());
                            }
                            ExportFormat::AnimatedWebp => {
                                args.push("-c:v".into()); args.push("libwebp".into());
                                args.push("-vf".into()); args.push(format!("scale={}:{}", job.even_w, job.even_h));
                                args.push("-r".into()); args.push(format!("{:.6}", job.fps));
                                args.push("-loop".into()); args.push("0".into());
                                args.push("-preset".into()); args.push("picture".into());
                                args.push("-q:v".into()); args.push("80".into());
                                args.push("-an".into());
                            }
                            ExportFormat::VideoMp4 | ExportFormat::VideoMov => {
                                if job.audio_out {
                                    args.push("-i".into());
                                    args.push(job.audio_wav.to_string_lossy().into_owned());
                                }
                                let br_kbps = (self.video.venc_br.max(1.0) * 1000.0) as u32;
                                let vcodec = Self::ffmpeg_video_codec(self.video.venc_codec);
                                args.push("-c:v".into()); args.push(vcodec.into());
                                args.push("-vf".into()); args.push(format!("scale={}:{}", job.even_w, job.even_h));
                                args.push("-r".into()); args.push(format!("{:.6}", job.fps));
                                args.push("-pix_fmt".into()); args.push("yuv420p".into());
                                args.push("-b:v".into()); args.push(format!("{br_kbps}k"));
                                if job.audio_out {
                                    if self.video.export_pcm_audio {
                                        args.push("-c:a".into()); args.push("pcm_s16le".into());
                                    } else {
                                        args.push("-c:a".into()); args.push("aac".into());
                                    }
                                    args.push("-af".into()); args.push("apad".into());
                                } else {
                                    args.push("-an".into());
                                }
                                args.push("-movflags".into()); args.push("+faststart".into());
                            }
                            ExportFormat::PngSequence => {}
                        }
                        args.push("-t".into()); args.push(format!("{:.6}", job.duration));
                        args.push(job.out_path.to_string_lossy().into_owned());
                        let out_path = job.out_path.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let res = std::process::Command::new(&ffmpeg_bin).args(args.iter()).output()
                                .map_err(|e| format!("ffmpeg failed ({e}) — install FFmpeg for export (or set FFMPEG_BIN)"))
                                .and_then(|out| {
                                    if !out.status.success() {
                                        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                                        return Err(if err.is_empty() { "ffmpeg failed".into() } else { err });
                                    }
                                    if !out_path.exists() { return Err("ffmpeg produced no output file".into()); }
                                    Ok(())
                                });
                            let _ = tx.send(res);
                        });
                        job.ffmpeg_rx = Some(rx);
                        self.video.status = "Exporting… encoding with FFmpeg".into();
                    }
                }
            }
            ExportPhase::Done | ExportPhase::Error | ExportPhase::Cancelled => {}
        }

        self.export_job = Some(job);
    }

    /// Map Grain codec to a real FFmpeg encoder. On macOS, H.264 uses
    /// Apple **VideoToolbox** hardware (`h264_videotoolbox`); other platforms
    /// use `libx264`. VP9/VP8/AV1 use software encoders. FFmpeg binary is
    /// `FFMPEG_BIN` or `ffmpeg` on `PATH`.
    fn ffmpeg_video_codec(codec: CodecType) -> &'static str {
        match codec {
            CodecType::H264 => {
                #[cfg(target_os = "macos")]
                { "h264_videotoolbox" }
                #[cfg(not(target_os = "macos"))]
                { "libx264" }
            }
            CodecType::Hevc => {
                #[cfg(target_os = "macos")]
                { "hevc_videotoolbox" }
                #[cfg(not(target_os = "macos"))]
                { "libx265" }
            }
            CodecType::Vp9 => "libvpx-vp9",
            CodecType::Vp8 => "libvpx",
            CodecType::Av1 => "libaom-av1",
        }
    }

    /// RMS level (0..~1) of mono `samples` in a ±50 ms window at time `t`.
    fn mixer_rms(samples: &[f32], sr: u32, t: f32) -> f32 {
        if samples.is_empty() || sr == 0 {
            return 0.0;
        }
        let c = (t.max(0.0) * sr as f32) as i64;
        let half = (sr as i64 / 20).max(1);
        let lo = (c - half).max(0) as usize;
        let hi = ((c + half) as usize).min(samples.len());
        if hi <= lo {
            return 0.0;
        }
        let mut acc = 0.0_f64;
        for s in &samples[lo..hi] {
            acc += (*s as f64) * (*s as f64);
        }
        ((acc / (hi - lo) as f64).sqrt() as f32).min(1.5)
    }

    /// Audio mixer (Kdenlive parity): strips wired to the same lane state
    /// the timeline mix uses (`audio_track_active`, `track_gain_db`/`pan`,
    /// music-clip volumes). Meters read the actual samples at the playhead.
    fn render_mixer_tab(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Audio Mixer").color(INK).size(12.0));
        ui.add_space(2.0);
        ui.label(RichText::new("Faders, mute/solo and pan drive the timeline mix. Meters read real samples at the playhead.").color(SUB).size(10.0));
        ui.add_space(6.0);
        let t = self.video.playhead;
        // --- Master (A1) strip ---
        ui.label(RichText::new("Master · A1").color(ACCENT).size(11.0));
        let master_level = Self::mixer_rms(&self.audio.samples, self.audio.sample_rate.max(1), t);
        ui.add(egui::ProgressBar::new((master_level * 1.4).clamp(0.0, 1.0)).desired_width(ui.available_width()).show_percentage());
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.audio.mute, "Mute");
            ui.checkbox(&mut self.audio.solo, "Solo");
        });
        // Timeline lane 3 mute/solo (governs A2 music clips, lane 0).
        if self.video.track_mute.len() > 3 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Lane 3 (A2):").color(SUB).size(10.0));
                if ui.checkbox(&mut self.video.track_mute[3], "Mute").changed() {
                    self.video.dirty = true;
                    self.project_dirty = true;
                    self.last_audio_mix_key = String::new();
                }
                if ui.checkbox(&mut self.video.track_solo[3], "Solo").changed() {
                    self.video.dirty = true;
                    self.project_dirty = true;
                    self.last_audio_mix_key = String::new();
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Gain dB").color(SUB).size(10.0));
            ui.add(Slider::new(&mut self.audio.track_gain_db, -60.0..=12.0));
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pan").color(SUB).size(10.0));
            ui.add(Slider::new(&mut self.audio.track_pan, -1.0..=1.0));
        });
        ui.separator();
        // --- Music / extra audio lanes ---
        let lane_count = self.video.extra_audio_mute.len();
        if lane_count == 0 && self.video.music.is_empty() {
            ui.label(RichText::new("No audio lanes yet — add a music clip or an audio track.").color(SUB).size(10.5));
            return;
        }
        // Unique music-clip track indexes present on the timeline.
        let mut music_tracks: Vec<usize> = Vec::new();
        for m in &self.video.music {
            if !music_tracks.contains(&m.track) {
                music_tracks.push(m.track);
            }
        }
        music_tracks.sort_unstable();
        for a in 0..=lane_count.max(music_tracks.iter().copied().max().unwrap_or(0)) {
            ui.add_space(4.0);
            // Lane 0 (A2 music clips) follows audio_track_active(0) = timeline
            // lane 3, whose M/S live on the Master strip above.
            ui.label(RichText::new(format!("A{} · lane {a}", a + 1)).color(ACCENT).size(11.0));
            if a == 0 {
                ui.label(RichText::new("Mute/Solo: Master strip (lane 3)").color(SUB).size(9.5));
            } else {
                // Mute/solo wired to extra_audio state (audio_track_active(a)).
                let e = a - 1;
                let mut mute = self.video.extra_audio_mute.get(e).copied().unwrap_or(false);
                let mut solo = self.video.extra_audio_solo.get(e).copied().unwrap_or(false);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut mute, "Mute").changed() {
                        if e < self.video.extra_audio_mute.len() {
                            self.video.extra_audio_mute[e] = mute;
                        }
                        self.video.dirty = true;
                        self.project_dirty = true;
                        self.last_audio_mix_key = String::new();
                    }
                    if ui.checkbox(&mut solo, "Solo").changed() {
                        if e < self.video.extra_audio_solo.len() {
                            self.video.extra_audio_solo[e] = solo;
                        }
                        self.video.dirty = true;
                        self.project_dirty = true;
                        self.last_audio_mix_key = String::new();
                    }
                });
            }
            // Volume: sets every music clip routed to this lane.
            let lane_clips: Vec<usize> = self
                .video
                .music
                .iter()
                .enumerate()
                .filter(|(_, m)| m.track == a)
                .map(|(i, _)| i)
                .collect();
            if !lane_clips.is_empty() {
                let mut vol = self.video.music[lane_clips[0]].vol;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Vol").color(SUB).size(10.0));
                    if ui.add(Slider::new(&mut vol, 0.0..=2.0)).changed() {
                        for i in &lane_clips {
                            self.video.music[*i].vol = vol;
                        }
                        self.project_dirty = true;
                        self.last_audio_mix_key = String::new();
                    }
                });
                // Meter: RMS of this lane's decoded clip audio at playhead.
                let mut level = 0.0_f32;
                for m in &self.video.music {
                    if m.track != a {
                        continue;
                    }
                    let local = t - m.start;
                    if local < 0.0 || local > m.len() {
                        continue;
                    }
                    if let Some(path) = &m.path {
                        if let Some(dec) = self.audio_clip_cache.get(path) {
                            let sr = dec.2.max(1);
                            let src_t = local * m.speed.max(0.001);
                            let l = Self::mixer_rms(&dec.0, sr, src_t);
                            let r = Self::mixer_rms(&dec.1, sr, src_t);
                            level = level.max(l.max(r) * m.vol);
                        }
                    }
                }
                ui.add(egui::ProgressBar::new((level * 1.4).clamp(0.0, 1.0)).desired_width(ui.available_width()).show_percentage());
            } else {
                ui.label(RichText::new("(no clips on this lane)").color(SUB).size(10.0));
            }
        }
    }

    fn render_export_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Export").color(INK).size(12.0));
        ui.add_space(6.0);
        self.video.venc_codec = select_row(ui, "Codec", self.video.venc_codec, &[(CodecType::H264, "H.264"), (CodecType::Hevc, "H.265 / HEVC (not HVEC)"), (CodecType::Vp9, "VP9"), (CodecType::Vp8, "VP8"), (CodecType::Av1, "AV1")]);
        slider_row_f(ui, "Bitrate (Mbps)", &mut self.video.venc_br, 1.0, 40.0, 1.0, |v| format!("{:.0}", v));
        ui.checkbox(&mut self.video.export_pcm_audio, "PCM audio for MOV/MP4 (pcm_s16le)");
        ui.add_space(6.0);
        // Render profiles (Kdenlive parity): preset codec/bitrate/container
        // then render immediately with the same job pipeline.
        ui.label(RichText::new("Render Profiles").color(ACCENT).size(11.0));
        let export_running_p = self.export_job.as_ref().map(|j| matches!(j.phase, ExportPhase::Rendering|ExportPhase::Audio|ExportPhase::Encoding)).unwrap_or(false);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!export_running_p, egui::Button::new("Web 1080p · H.264 16 Mb/s")).clicked() {
                self.video.venc_codec = CodecType::H264;
                self.video.venc_br = 16.0;
                self.video.export_pcm_audio = true;
                let out_path = media_engine::default_export_path("grain_web_1080p.mp4");
                self.start_timeline_export(out_path, ExportFormat::VideoMp4);
            }
            if ui.add_enabled(!export_running_p, egui::Button::new("Archive · HEVC MOV 40 Mb/s")).clicked() {
                self.video.venc_codec = CodecType::Hevc;
                self.video.venc_br = 40.0;
                self.video.export_pcm_audio = true;
                let out_path = media_engine::default_export_path("grain_archive_h265.mov");
                self.start_timeline_export(out_path, ExportFormat::VideoMov);
            }
            if ui.add_enabled(!export_running_p, egui::Button::new("Animated GIF")).clicked() {
                let out_path = media_engine::default_export_path("grain_profile.gif");
                self.start_timeline_export(out_path, ExportFormat::AnimatedGif);
            }
            if ui.add_enabled(!export_running_p, egui::Button::new("PNG sequence")).clicked() {
                let out_path = media_engine::default_export_path("grain_profile_sequence/frame_00000.png");
                self.start_timeline_export(out_path, ExportFormat::PngSequence);
            }
        });
        // Proxy toggle lives with preview; surface state here too.
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.video.use_proxies, "Use proxies for preview");
            if ui.small_button("Generate proxies…").clicked() {
                self.video.proxy_generate_requested = true;
                self.video.status = "Proxy generation requested (see Project Media ▸ proxies).".into();
                self.dock = DockTab::ProjectMedia;
            }
        });
        ui.add_space(8.0);
        let export_running = self.export_job.as_ref().map(|j| matches!(j.phase, ExportPhase::Rendering|ExportPhase::Audio|ExportPhase::Encoding)).unwrap_or(false);
        let v_btn = ui.add_enabled(!export_running, egui::Button::new(RichText::new("🎬 Export Video → MP4 (FFmpeg)").color(Color32::WHITE)).fill(ACCENT).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 32.0)));
        if v_btn.clicked() {
            let out_path = media_engine::default_export_path("grain_video_export.mp4");
            self.start_timeline_export(out_path, ExportFormat::VideoMp4);
        }
        ui.add_space(4.0);
        let qt = ui.add_enabled(!export_running, egui::Button::new(RichText::new("🎬 Export H.265 / HEVC → QuickTime MOV (FFmpeg)").color(Color32::WHITE)).fill(ACCENT).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 30.0)));
        if qt.clicked() {
            self.video.venc_codec = CodecType::Hevc;
            self.video.export_pcm_audio = true; // default pcm_s16le for MOV
            let out_path = media_engine::default_export_path("grain_video_export_h265.mov");
            self.start_timeline_export(out_path, ExportFormat::VideoMov);
        }
        ui.add_space(4.0);
        let gif_anim = ui.add_enabled(!export_running, egui::Button::new(RichText::new("🎞 Export Animated GIF (FFmpeg)").color(INK)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 28.0)));
        if gif_anim.clicked() {
            let out_path = media_engine::default_export_path("grain_export.gif");
            self.start_timeline_export(out_path, ExportFormat::AnimatedGif);
        }
        ui.add_space(4.0);
        let webp_anim = ui.add_enabled(!export_running, egui::Button::new(RichText::new("🎞 Export Animated WebP (FFmpeg)").color(INK)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 28.0)));
        if webp_anim.clicked() {
            let out_path = media_engine::default_export_path("grain_export.webp");
            self.start_timeline_export(out_path, ExportFormat::AnimatedWebp);
        }
        ui.add_space(4.0);
        let seq_btn = ui.add_enabled(!export_running, egui::Button::new(RichText::new("🖼 Export PNG Sequence").color(INK)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 28.0)));
        if seq_btn.clicked() {
            let out_path = media_engine::default_export_path("grain_sequence/frame_00000.png");
            self.start_timeline_export(out_path, ExportFormat::PngSequence);
        }
        let (has_ffmpeg, has_ffprobe, has_ffplay) = media_engine::tools_available();
        let yn = |b: bool| if b { "yes" } else { "NO" };
        ui.label(RichText::new(format!(
            "FFmpeg https://www.ffmpeg.org · ffmpeg:{} ffprobe:{} ffplay:{} · FFMPEG_BIN override · macOS VideoToolbox hevc_videotoolbox / libx265 · QuickTime .mov",
            yn(has_ffmpeg), yn(has_ffprobe), yn(has_ffplay))).color(SUB).size(9.0));
        let mut dismiss_export = false;
        if let Some(job) = &mut self.export_job {
            ui.add_space(6.0);
            let running = matches!(job.phase, ExportPhase::Rendering|ExportPhase::Audio|ExportPhase::Encoding);
            ui.add(egui::ProgressBar::new(self.video.progress.clamp(0.0, 1.0)).text(job.status.clone()));
            let mut pause_clicked = false;
            let mut resume_clicked = false;
            let mut cancel_clicked = false;
            ui.horizontal(|ui| {
                if running && ui.add_enabled(!job.paused, egui::Button::new("Pause")).clicked() { pause_clicked = true; }
                if running && ui.add_enabled(job.paused, egui::Button::new("Resume")).clicked() { resume_clicked = true; }
                if running && ui.button("Cancel").clicked() { cancel_clicked = true; }
                if !running && ui.button("Dismiss").clicked() { dismiss_export = true; }
            });
            if pause_clicked { job.paused = true; job.status = format!("Export paused · {}/{} frames", job.current_frame, job.frame_count); self.video.status = job.status.clone(); }
            if resume_clicked { job.paused = false; self.video.status = "Export resumed…".into(); }
            if cancel_clicked { job.cancel_requested = true; job.paused = false; self.video.status = "Cancelling export…".into(); }
        }
        if dismiss_export { self.export_job = None; }
        ui.add_space(4.0);
        let run = ui.add(egui::Button::new(RichText::new("🖼 Export Graded Frame → PNG").color(Color32::WHITE)).fill(ACCENT2).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 30.0)));
        if run.clicked() {
            self.video.recompute_frame(ctx);
            let out_path = media_engine::default_export_path("grain_export_frame.png");
            let out_str = out_path.to_string_lossy().to_string();
            match self.video.export_png(&out_str) {
                Ok(_) => { self.video.done = true; self.video.progress = 1.0; self.video.status = format!("Exported graded frame → {}", out_str); }
                Err(e) => { self.video.done = false; self.video.progress = 0.0; self.video.status = format!("Export error: {e}"); }
            }
        }
        ui.add_space(4.0);
        let webp = ui.add(egui::Button::new(RichText::new("🖼 Export Graded Frame → WebP").color(INK)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 28.0)));
        if webp.clicked() {
            self.video.recompute_frame(ctx);
            let out_path = media_engine::default_export_path("grain_export_frame.webp");
            let out_str = out_path.to_string_lossy().to_string();
            match self.video.export_png(&out_str) {
                Ok(_) => { self.video.done = true; self.video.progress = 1.0; self.video.status = format!("Exported graded frame → {}", out_str); }
                Err(e) => { self.video.done = false; self.video.progress = 0.0; self.video.status = format!("WebP export error: {e}"); }
            }
        }
        ui.add_space(4.0);
        let gif = ui.add(egui::Button::new(RichText::new("🖼 Export Graded Frame → GIF").color(INK)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 28.0)));
        if gif.clicked() {
            self.video.recompute_frame(ctx);
            let out_path = media_engine::default_export_path("grain_export_frame.gif");
            let out_str = out_path.to_string_lossy().to_string();
            match self.video.export_png(&out_str) {
                Ok(_) => { self.video.done = true; self.video.progress = 1.0; self.video.status = format!("Exported graded frame → {}", out_str); }
                Err(e) => { self.video.done = false; self.video.progress = 0.0; self.video.status = format!("GIF export error: {e}"); }
            }
        }
        ui.add_space(4.0);
        let awav = ui.add(egui::Button::new(RichText::new("🔊 Render Audio → WAV (DSP + VST/VST3/AU)").color(INK)).fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 28.0)));
        if awav.clicked() {
            let out_path = media_engine::default_export_path("grain_audio_export.wav");
            let out_str = out_path.to_string_lossy().to_string();
            match self.audio.render_real(&out_str, &mut self.plugins) {
                Ok(notes) => {
                    self.video.done = true;
                    self.video.progress = 1.0;
                    self.video.status = format!(
                        "Rendered audio (non-destructive) → {}{}",
                        out_str,
                        if notes.is_empty() { String::new() } else { format!(" · {}", notes.join(" · ")) }
                    );
                }
                Err(e) => {
                    self.video.done = false;
                    self.video.progress = 0.0;
                    self.video.status = format!("Audio export error: {e}");
                }
            }
        }
        ui.add_space(4.0);
        let bounce = ui.add(egui::Button::new(RichText::new("💾 Bounce Audio → WAV (keep live track)").color(SUB).size(10.0)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 24.0)));
        if bounce.clicked() {
            let out_path = media_engine::default_export_path("grain_audio_bounce.wav");
            let out_str = out_path.to_string_lossy().to_string();
            match self.audio.render_real(&out_str, &mut self.plugins) {
                Ok(notes) => {
                    self.video.done = true;
                    self.video.progress = 1.0;
                    self.video.status = format!(
                        "Bounced audio → {}{}",
                        out_str,
                        if notes.is_empty() { String::new() } else { format!(" · {}", notes.join(" · ")) }
                    );
                }
                Err(e) => { self.video.done = false; self.video.progress = 0.0; self.video.status = format!("Audio bounce error: {e}"); }
            }
        }
        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new("BananaV / VEGAS Pro Project & Timeline Interchange").color(ACCENT).size(11.0));
        ui.add_space(4.0);
        let clips_meta: Vec<(String, f32, f32, f32)> = {
            let mut acc = 0.0_f32;
            let mut v = Vec::new();
            for c in &self.video.seq {
                let l = c.len();
                v.push((c.name.clone(), acc, l, c.speed));
                acc += l;
            }
            v
        };
        ui.horizontal_wrapped(|ui| {
            for (lbl, fname) in [
                ("💾 Save .veg (VEGAS Pro)", "grain_project.veg"),
                ("💾 Export .otio (OpenTimelineIO)", "grain_timeline.otio"),
                ("💾 Export .edl (CMX 3600)", "grain_timeline.edl"),
                ("💾 Export .fcpxml (Final Cut)", "grain_timeline.fcpxml"),
            ] {
                if ui.add(egui::Button::new(RichText::new(lbl).color(INK).size(10.0)).fill(PANEL2).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))).clicked() {
                    let out_p = media_engine::default_export_path(fname);
                    match bananav_suite::export_project_interchange(&out_p, "Grain_BananaV_Project", 30.0, &clips_meta) {
                        Ok(msg) => { self.video.done = true; self.video.status = msg; }
                        Err(e) => { self.video.done = false; self.video.status = format!("Interchange error: {e}"); }
                    }
                }
            }
        });
        ui.add_space(6.0);
        ui.separator();
        ui.label(RichText::new("Last export").color(ACCENT).size(11.0));
        let (bar_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
        let bp = ui.painter();
        bp.rect_filled(bar_rect, 3.0, TBBG);
        let frac = if self.video.done { 1.0_f32 } else { self.video.progress.clamp(0.0, 1.0) };
        let bar_col = if self.video.done { Color32::from_rgb(0x3b, 0xb5, 0x4a) } else if self.video.processing { AMBER } else { LINE };
        if frac > 0.0 {
            bp.rect_filled(Rect::from_min_size(bar_rect.min, vec2(bar_rect.width() * frac, bar_rect.height())), 3.0, bar_col);
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{:.0}%", frac * 100.0)).color(SUB).size(11.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(if self.video.done { "Complete" } else if self.video.processing { "Working…" } else { "Idle" }).color(if self.video.done { Color32::from_rgb(0x6b, 0xd1, 0x7b) } else { SUB }).size(11.0));
            });
        });
        if !self.video.status.is_empty() {
            ui.label(RichText::new(&self.video.status).color(SUB).size(10.0));
        }
        ui.label(RichText::new(format!("PNG: {}×{} RGBA · Audio: f32 WAV · engine {}", self.video.fw, self.video.fh, media_engine::engine_label())).color(SUB).size(11.0));
    }

    // -----------------------------------------------------------------------
    // Timeline model. The editor talks in UIDs and lanes; the legacy clip
    // vectors below are only touched when an edit is actually committed.
    // -----------------------------------------------------------------------
    fn timeline_snapshot(&self) -> (Vec<TlTrack>, Vec<TimelineItem>, HashMap<u64, ItemRef>) {
        let nv = self.video.video_track_count();
        let na = self.video.audio_track_count();
        let v = &self.video;
        let tui = &self.timeline_ui;
        let mut tracks: Vec<TlTrack> = Vec::new();

        let mut push_track = |name: &str, kind: TrackKind, height: f32, state_idx: isize, mute: bool, solo: bool| {
            let i = tracks.len();
            tracks.push(TlTrack {
                header: TrackHeader {
                    name: name.into(),
                    kind,
                    height,
                    mute,
                    solo,
                    lock: tui.locked.get(i).copied().unwrap_or(false),
                    visible: tui.visible.get(i).copied().unwrap_or(true),
                    target: tui.target.get(i).copied().unwrap_or(false),
                },
                state_idx,
            });
        };

        for i in 0..nv {
            let (mute, solo, si) = if i == 0 {
                (v.track_mute[0], v.track_solo[0], 0isize)
            } else {
                let e = i - 1;
                (v.extra_track_mute[e], v.extra_track_solo[e], (5 + e) as isize)
            };
            push_track(&format!("V{}", i + 1), TrackKind::Video, 52.0, si, mute, solo);
        }
        push_track("Overlay", TrackKind::Overlay, 34.0, 1, v.track_mute[1], v.track_solo[1]);
        push_track("A1 · Master", TrackKind::Audio, 48.0, 2, v.track_mute[2], v.track_solo[2]);
        for a in 0..na {
            let (mute, solo, si) = if a == 0 {
                (v.track_mute[3], v.track_solo[3], 3isize)
            } else {
                let e = a - 1;
                let base = 6 + v.extra_track_mute.len();
                (v.extra_audio_mute[e], v.extra_audio_solo[e], (base + e) as isize)
            };
            push_track(&format!("A{}", a + 2), TrackKind::Audio, 42.0, si, mute, solo);
        }
        // Titles are merged into video tracks; no separate `TrackKind::Text` lane.

        let end = v.total()
            .max(v.overlays.iter().map(|o| o.start + o.dur).fold(0.0_f32, f32::max))
            .max(v.music.iter().map(|m| m.start + m.len()).fold(0.0_f32, f32::max))
            .max(v.texts.iter().map(|t| t.a.max(if t.b > 1e8 { v.total() } else { t.b })).fold(0.0_f32, f32::max));

        let mut items = Vec::new();
        let mut refs = HashMap::new();
        let mut add = |item: TimelineItem, r: ItemRef| {
            refs.insert(item.uid, r);
            items.push(item);
        };
        let mk = |uid, track, start, dur, label: String, kind, compound: bool, title: bool| TimelineItem {
            uid,
            track,
            start,
            dur,
            label,
            kind,
            selected: tui.is_selected(uid),
            locked: tui.locked.get(track).copied().unwrap_or(false),
            generator: false,
            compound,
            title,
        };

        let mut acc = 0.0_f32;
        for (i, c) in v.seq.iter().enumerate() {
            let start = acc;
            acc += c.len();
            add(mk(c.uid, 0, start, c.len(), c.name.clone(), TrackKind::Video, c.compound.is_some(), false), ItemRef::V1(i));
        }
        for (ti, track) in v.extra_tracks.iter().enumerate() {
            for (i, c) in track.iter().enumerate() {
                let mut item = mk(c.uid, 1 + ti, c.start, c.len(), c.name.clone(), TrackKind::Video, c.compound.is_some(), false);
                item.generator = c.gen.is_some();
                add(item, ItemRef::Video { track: 1 + ti, index: i });
            }
        }
        for (i, o) in v.overlays.iter().enumerate() {
            add(mk(o.uid, nv, o.start, o.dur, o.nm.clone(), TrackKind::Overlay, false, false), ItemRef::Overlay(i));
        }
        // A1 is a continuous master waveform lane, not a clip lane.
        let a1_lane = nv + 1;
        let first_audio_lane = nv + 2;
        for (i, m) in v.music.iter().enumerate() {
            add(mk(m.uid, first_audio_lane + m.track, m.start, m.len(), m.nm.clone(), TrackKind::Audio, false, false), ItemRef::Music(i));
        }
        // Titles merged into video tracks (`TextOverlay.track`); no separate Text lane.
        for (i, t) in v.texts.iter().enumerate() {
            let dur = if t.b > 1e8 { (end - t.a).max(0.25) } else { (t.b - t.a).max(0.25) };
            add(mk(t.uid, t.track.min(nv.saturating_sub(1)), t.a, dur, t.t.clone(), TrackKind::Video, false, true), ItemRef::Text(i));
        }
        let _ = a1_lane;
        (tracks, items, refs)
    }

    fn set_track_state(&mut self, idx: isize, mute: Option<bool>, solo: Option<bool>) {
        if idx < 0 { return; }
        let i = idx as usize;
        let current = if i < self.video.track_mute.len() {
            Some((self.video.track_mute[i], self.video.track_solo[i]))
        } else if i >= 5 && i < 5 + self.video.extra_track_mute.len() {
            let e = i - 5;
            Some((self.video.extra_track_mute[e], self.video.extra_track_solo[e]))
        } else {
            let base = 6 + self.video.extra_track_mute.len();
            if i >= base && i < base + self.video.extra_audio_mute.len() {
                let e = i - base;
                Some((self.video.extra_audio_mute[e], self.video.extra_audio_solo[e]))
            } else { None }
        };
        let Some((cur_mute, cur_solo)) = current else { return };
        let next_mute = mute.unwrap_or(cur_mute);
        let next_solo = solo.unwrap_or(cur_solo);
        // A click that does not change state must not create an undo step.
        if next_mute == cur_mute && next_solo == cur_solo { return; }
        self.push_undo();
        if i < self.video.track_mute.len() {
            self.video.track_mute[i] = next_mute;
            self.video.track_solo[i] = next_solo;
        } else if i >= 5 && i < 5 + self.video.extra_track_mute.len() {
            let e = i - 5;
            self.video.extra_track_mute[e] = next_mute;
            self.video.extra_track_solo[e] = next_solo;
        } else {
            let base = 6 + self.video.extra_track_mute.len();
            let e = i - base;
            self.video.extra_audio_mute[e] = next_mute;
            self.video.extra_audio_solo[e] = next_solo;
        }
        if i == 2 { self.audio.mute = !self.video.track_active(2); }
        self.sync_audio_controls();
        self.video.dirty = true;
        self.project_dirty = true;
    }

    /// Visibility hides a video/FX/text lane from preview and export. Audio
    /// lanes use the eye only to dim their waveform; they stay audible.
    fn set_track_visibility(&mut self, lane: usize, state_idx: isize, kind: TrackKind, visible: bool) {
        let ui_current = self.timeline_ui.visible.get(lane).copied().unwrap_or(true);
        let model_current = if kind != TrackKind::Audio && state_idx >= 0 {
            self.video.track_visible.get(state_idx as usize).copied().unwrap_or(true)
        } else { ui_current };
        if ui_current == visible && model_current == visible { return; }
        self.push_undo();
        if lane < self.timeline_ui.visible.len() { self.timeline_ui.visible[lane] = visible; }
        if kind != TrackKind::Audio && state_idx >= 0 {
            let i = state_idx as usize;
            if i < self.video.track_visible.len() { self.video.track_visible[i] = visible; }
        }
        self.video.dirty = true;
        self.project_dirty = true;
    }

    fn item_bounds(&self, r: ItemRef) -> Option<(f32, f32)> {
        match r {
            ItemRef::V1(i) => self.video.seq.get(i).map(|c| {
                let start: f32 = self.video.seq[..i].iter().map(|c| c.len()).sum();
                (start, c.len())
            }),
            ItemRef::Video { track, index } => self.video.extra_tracks.get(track.wrapping_sub(1))
                .and_then(|t| t.get(index)).map(|c| (c.start, c.len())),
            ItemRef::Overlay(i) => self.video.overlays.get(i).map(|o| (o.start, o.dur)),
            ItemRef::Music(i) => self.video.music.get(i).map(|m| (m.start, m.len())),
            ItemRef::Text(i) => self.video.texts.get(i).map(|t| {
                let end = self.video.total();
                (t.a, if t.b > 1e8 { (end - t.a).max(0.25) } else { (t.b - t.a).max(0.25) })
            }),
        }
    }

    /// Re-resolve a snapshot ref against current vectors. A multi-item drag
    /// mutates indices as it commits, so stored indices must never be reused
    /// blindly; UID is the stable identity.
    fn live_ref_for_uid(&self, uid: u64, hint: ItemRef) -> Option<ItemRef> {
        match hint {
            ItemRef::V1(_) => self.video.seq.iter().position(|c| c.uid == uid).map(ItemRef::V1),
            ItemRef::Video { .. } => self.video.extra_tracks.iter().enumerate().find_map(|(t, track)| {
                track.iter().position(|c| c.uid == uid).map(|i| ItemRef::Video { track: t + 1, index: i })
            }),
            ItemRef::Overlay(_) => self.video.overlays.iter().position(|o| o.uid == uid).map(ItemRef::Overlay),
            ItemRef::Music(_) => self.video.music.iter().position(|m| m.uid == uid).map(ItemRef::Music),
            ItemRef::Text(_) => self.video.texts.iter().position(|t| t.uid == uid).map(ItemRef::Text),
        }
    }

    fn selected_refs(&self, refs: &HashMap<u64, ItemRef>) -> Vec<ItemRef> {
        self.timeline_ui.selection.iter()
            .filter(|uid| !self.is_uid_locked(**uid))
            .filter_map(|uid| refs.get(uid).copied())
            .collect()
    }

    fn select_uids_from_refs(&mut self, rs: &[ItemRef], refs: &HashMap<u64, ItemRef>) {
        let uids: Vec<u64> = refs.iter()
            .filter(|(_, r)| rs.contains(r))
            .map(|(uid, _)| *uid)
            .collect();
        self.timeline_ui.set_selection(uids);
        if let Some(&ItemRef::V1(i)) = rs.first() { self.video.sel = vec![i]; }
        else { self.video.sel.clear(); }
        self.video.extra_sel = rs.iter().find_map(|r| match r {
            ItemRef::Video { .. } => refs.iter().find(|(_, rr)| *rr == r).map(|(uid, _)| *uid),
            _ => None,
        });
    }

    fn is_uid_locked(&self, uid: u64) -> bool {
        self.timeline_snapshot().1.iter().find(|it| it.uid == uid).map(|it| it.locked).unwrap_or(false)
    }

    fn generate_beat_markers(&mut self) {
        let bpm = self.audio.tempo_bpm.max(1) as f32;
        let beat_sec = 60.0 / bpm;
        let end = self.timeline_end().max(self.audio.duration).max(beat_sec);
        let mut t = 0.0f32;
        let mut added = 0usize;
        while t <= end + 0.0001 {
            let exists = self.video.markers.iter().any(|m| (m.t - t).abs() < beat_sec * 0.1);
            if !exists {
                let palette = [[255,176,0],[61,174,233],[46,204,113],[231,76,60],[155,89,182],[26,188,156]];
                let color = palette[self.video.markers.len() % palette.len()];
                self.video.markers.push(Marker { t, color });
                added += 1;
            }
            t += beat_sec;
        }
        self.video.markers.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.project_dirty = true;
        self.video.status = format!("Added {added} beat markers at {bpm:.0} BPM");
    }

    fn detect_audio_beat_markers(&mut self) {
        if self.audio.samples.is_empty() || self.audio.sample_rate == 0 {
            self.video.status = "No audio loaded for beat detection.".into();
            return;
        }
        let sr = self.audio.sample_rate as usize;
        let ch = self.audio.channels.max(1) as usize;
        let win = (sr / 20).max(1); // 50ms
        let hop = (win / 2).max(1);
        let mut energies: Vec<f32> = Vec::new();
        let mut i = 0usize;
        while i < self.audio.samples.len() {
            let end = (i + win * ch).min(self.audio.samples.len());
            let mut sum = 0.0f32;
            let mut n = 0usize;
            let mut j = i;
            while j < end {
                let mut mono = 0.0f32;
                for c in 0..ch {
                    if j + c < end { mono += self.audio.samples[j + c]; }
                }
                mono /= ch as f32;
                sum += mono * mono;
                n += 1;
                j += ch;
            }
            energies.push(if n > 0 { (sum / n as f32).sqrt() } else { 0.0 });
            i += hop * ch;
        }
        if energies.len() < 3 {
            self.video.status = "Audio too short for beat detection.".into();
            return;
        }
        let mean = energies.iter().copied().sum::<f32>() / energies.len() as f32;
        let var = energies.iter().map(|e| { let d = *e - mean; d * d }).sum::<f32>() / energies.len() as f32;
        let stddev = var.sqrt();
        let threshold = mean + stddev * 1.5;
        let min_gap = 0.20f32;
        let mut last_t = -1.0f32;
        let mut added = 0usize;
        for idx in 1..energies.len().saturating_sub(1) {
            let e = energies[idx];
            if e > threshold && e >= energies[idx - 1] && e >= energies[idx + 1] {
                let t = (idx * hop) as f32 / sr as f32;
                if t - last_t >= min_gap {
                    let exists = self.video.markers.iter().any(|m| (m.t - t).abs() < 0.08);
                    if !exists {
                        let palette = [[255,176,0],[61,174,233],[46,204,113],[231,76,60],[155,89,182],[26,188,156]];
                        let color = palette[self.video.markers.len() % palette.len()];
                        self.video.markers.push(Marker { t, color });
                        added += 1;
                    }
                    last_t = t;
                }
            }
        }
        self.video.markers.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.project_dirty = true;
        self.video.status = format!("Detected {added} audio beat markers (energy-based)");
    }

    fn start_proxy_generation(&mut self) {
        if self.proxy_rx.is_some() {
            self.video.status = "Proxy generation already running…".into();
            return;
        }
        let mut paths: Vec<std::path::PathBuf> = Vec::new();
        let mut push = |p: &Option<std::path::PathBuf>| {
            if let Some(p) = p {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                let is_vid = matches!(ext.as_str(), "mp4"|"mov"|"mkv"|"webm"|"avi"|"m4v"|"flv"|"ts"|"mpg"|"mpeg");
                if is_vid && !paths.iter().any(|x| x == p) { paths.push(p.clone()); }
            }
        };
        for c in &self.video.seq { push(&c.path); }
        for t in &self.video.extra_tracks { for c in t { push(&c.path); } }
        for m in &self.video.music { push(&m.path); }
        paths.retain(|p| !self.video.proxy_paths.contains_key(p));
        if paths.is_empty() {
            self.video.status = "No new video proxies to generate.".into();
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let proxy_dir = std::env::temp_dir().join("grain_proxies");
        let _ = std::fs::create_dir_all(&proxy_dir);
        let total = paths.len();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_t = cancel.clone();
        std::thread::spawn(move || {
            for (i, src) in paths.into_iter().enumerate() {
                if cancel_t.load(std::sync::atomic::Ordering::Relaxed) { break; }
                let name = src.file_stem().and_then(|s| s.to_str()).unwrap_or("proxy");
                let dst = proxy_dir.join(format!("{name}_{}_proxy.mp4", i));
                let ffmpeg_bin = media_engine::tool_path("ffmpeg");
                let out = std::process::Command::new(&ffmpeg_bin)
                    .args(["-y","-loglevel","error","-i", &src.to_string_lossy(),
                           "-vf","scale=640:-2","-c:v","libx264","-preset","veryfast","-crf","28","-an",
                           &dst.to_string_lossy()])
                    .output();
                if let Ok(out) = out {
                    if out.status.success() && dst.exists() {
                        let _ = tx.send((src, dst));
                    }
                }
            }
            drop(tx);
        });
        self.proxy_rx = Some(rx);
        self.proxy_cancel = Some(cancel);
        self.proxy_total = total;
        self.proxy_done = 0;
        self.proxy_status = format!("Generating proxies… 0/{total}");
        self.video.status = self.proxy_status.clone();
        self.video.proxy_running = true;
        self.video.proxy_status_msg = self.proxy_status.clone();
        self.video.proxy_done = 0;
        self.video.proxy_total = total;
    }

    fn timeline_end(&self) -> f32 {
        let v = &self.video;
        v.total()
            .max(v.overlays.iter().map(|o| o.start + o.dur).fold(0.0_f32, f32::max))
            .max(v.music.iter().map(|m| m.start + m.len()).fold(0.0_f32, f32::max))
            .max(v.texts.iter().map(|t| t.a.max(if t.b > 1e8 { v.total() } else { t.b })).fold(0.0_f32, f32::max))
            .max(v.markers.iter().map(|m| m.t).fold(0.0_f32, f32::max))
    }

    /// Keep transport/project duration in sync with the edited clips. Without
    /// this, shortening a clip still leaves the playhead clamped to the old
    /// timeline length, so the edit appears not to take effect.
    fn sync_duration_to_clips(&mut self) {
        let end = self.timeline_end().max(timeline::MIN_CLIP);
        if (self.video.duration - end).abs() <= 0.001 { return; }
        self.video.duration = end;
        self.video.playhead = self.video.playhead.min(end);
        if self.audio.is_demo { self.audio.playhead = self.audio.playhead.min(end); }
        self.audio_engine.seek_seconds(self.audio.playhead as f64);
    }

    fn render_timeline(&mut self, ui: &mut Ui) -> Option<std::path::PathBuf> {
        let mut imported: Option<std::path::PathBuf> = None;
        self.timeline_ui.zoom = self.video.tl_zoom.max(timeline::MIN_ZOOM);
        self.video.tl_zoom = self.timeline_ui.zoom;

        // Toolbar: tools / edit commands / track commands.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            if ui.add(egui::Button::new(RichText::new("📂 Import").color(Color32::WHITE).size(10.5))
                .fill(ACCENT).rounding(Rounding::same(4.0))).clicked()
            {
                imported = media_engine::pick_file_dialog("Import Video, Audio, or Image onto Timeline");
            }
            ui.separator();
            for (tool, key, tip) in TimelineTool::ALL {
                let active = self.timeline_ui.tool == *tool;
                let label = format!("{} {}", key, tool.label());
                if ui.add(egui::Button::new(RichText::new(label).color(if active { CLIP_TXT } else { INK }).size(10.0))
                    .fill(if active { ACCENT2 } else { TBBG })
                    .stroke(Stroke::new(1.0_f32, if active { ACCENT } else { LINE }))
                    .rounding(Rounding::same(8.0))
                    .min_size(vec2(64.0, 24.0))).on_hover_text(*tip).clicked()
                {
                    self.timeline_ui.tool = *tool;
                }
            }
            ui.separator();
            let snap = self.timeline_ui.snap;
            if ui.add(egui::Button::new(RichText::new(if snap { "🧲 Snap ON" } else { "Snap OFF" })
                .color(if snap { CLIP_TXT } else { SUB }).size(10.0))
                .fill(if snap { ACCENT2 } else { TBBG }).rounding(Rounding::same(8.0))).clicked()
            {
                self.timeline_ui.snap = !snap;
            }
            ui.add_space(4.0);
            // Vegas/BananaV "Quantize to Frames" toggle: when on, user-driven
            // time changes snap to the project frame grid (see seek_transport).
            ui.checkbox(&mut self.quantize_to_frames, "Quantize to Frames");
            for (label, action) in [
                ("✂ Split", 0u8), ("✕ Ripple Del", 1), ("⌫ Lift", 6),
                ("⧉ Duplicate", 2), ("◆ Marker", 3), ("⧉ Group", 4), ("Ungroup", 5),
                ("♫ Beat", 7), ("Wave", 8),
            ] {
                if ui.add(egui::Button::new(RichText::new(label).color(INK).size(10.0))
                    .fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(8.0))).clicked()
                {
                    match action {
                        0 => self.split_at_playhead(),
                        1 => self.delete_selected(true),
                        6 => self.delete_selected(false),
                        2 => self.duplicate_selected(),
                        3 => { self.push_undo(); let t = self.video.playhead; self.video.add_marker(t); self.project_dirty = true; }
                        4 => self.group_selected(),
                        5 => self.ungroup_selected(),
                        7 => self.generate_beat_markers(),
                        8 => { self.timeline_ui.show_waveforms = !self.timeline_ui.show_waveforms; }
                        _ => {}
                    }
                }
            }
            ui.separator();
            for (label, action) in [
                ("+V", 0u8), ("−V", 1), ("+A", 2), ("−A", 3),
                ("+Clip", 4), ("+FX", 5), ("+Title", 6),
            ] {
                if ui.add(egui::Button::new(RichText::new(label).color(INK).size(10.0))
                    .fill(TBBG).stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))).clicked()
                {
                    self.push_undo();
                    self.project_dirty = true;
                    match action {
                        0 => {
                            self.video.add_video_track();
                            self.timeline_ui.ensure_tracks(5 + self.video.extra_tracks.len() + self.video.extra_audio_mute.len());
                        }
                        1 => { self.video.delete_video_track(); }
                        2 => {
                            self.video.add_audio_track();
                            self.timeline_ui.ensure_tracks(5 + self.video.extra_tracks.len() + self.video.extra_audio_mute.len());
                        }
                        3 => self.video.delete_audio_track(),
                        4 => {
                            let mut c = VideoClip::new(format!("clip_{}", self.video.seq.len() + 1), self.video.duration.max(1.0), self.video.media_path.clone());
                            c.a = self.video.trim_start.clamp(0.0, 0.99);
                            c.b = c.a.max(0.01) + (self.video.trim_end - self.video.trim_start).max(0.01);
                            c.b = c.b.min(1.0);
                            c.speed = self.video.speed.max(0.01);
                            self.video.insert_clip_on_track(c, self.gen_clip_track.min(self.video.video_track_count() - 1));
                        }
                        5 => self.video.overlays.push(OverlayClip {
                            uid: fresh_clip_uid(),
                            nm: format!("overlay_{}", self.video.overlays.len() + 1),
                            dur: 5.0, start: self.video.playhead,
                            x: 75.0, y: 75.0, s: 30.0, o: 100.0,
                            path: self.video.media_path.clone(),
                        }),
                        6 => self.video.texts.push(TextOverlay {
                            uid: fresh_clip_uid(),
                            t: "Title".into(), size: 10.0, x: 50.0, y: 50.0,
                            a: self.video.playhead,
                            b: (self.video.playhead + 4.0).min(self.timeline_end().max(4.0)),
                            col: Color32::WHITE, track: 0,
                        }),
                        _ => {}
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // CapCut/Kdenlive timeline zoom cluster at the corner, reading
                // [−] slider [+] [Fit]: added in reverse (right-to-left layout).
                if self.bv_icon_button(ui, "bv_zoom_fit", "F", false) {
                    let end = self.timeline_end().max(self.video.total()).max(1.0);
                    self.timeline_ui.zoom = (ui.available_width().max(200.0) / end).clamp(timeline::MIN_ZOOM, timeline::MAX_ZOOM);
                    self.video.tl_zoom = self.timeline_ui.zoom;
                }
                if self.bv_icon_button(ui, "bv_zoom_in", "＋", false) {
                    self.timeline_ui.zoom = (self.timeline_ui.zoom * 1.2).clamp(timeline::MIN_ZOOM, timeline::MAX_ZOOM);
                    self.video.tl_zoom = self.timeline_ui.zoom;
                }
                ui.add(Slider::new(&mut self.video.tl_zoom, timeline::MIN_ZOOM..=timeline::MAX_ZOOM).clamp_to_range(false).show_value(false).fixed_decimals(0));
                if self.bv_icon_button(ui, "bv_zoom_out", "－", false) {
                    self.timeline_ui.zoom = (self.timeline_ui.zoom / 1.2).clamp(timeline::MIN_ZOOM, timeline::MAX_ZOOM);
                    self.video.tl_zoom = self.timeline_ui.zoom;
                }
                ui.label(RichText::new("Zoom").color(SUB).size(10.0));
                // Status readouts live in the timeline toolbar (CapCut-style
                // minimal top bar): fps/resolution, UI/FX ms, Goose state.
                ui.add_space(10.0);
                ui.label(RichText::new(format!("{} fps · {}×{} · UI {:.1}ms · FX {:.1}ms", self.video.fps, self.video.source_w, self.video.source_h, self.last_ui_ms, self.video.last_render_ms)).color(SUB).size(10.0));
                ui.label(RichText::new(
                    if goose::GOOSE_ENABLED { "Goose: real DSP kernels" } else { "Goose: off" }
                ).color(if goose::GOOSE_ENABLED { AMBER } else { SUB }).size(10.0));
            });
        });
        // Track/clip insertions and deletions also change the timeline end.
        // Keep the transport/project duration honest for every toolbar edit.
        self.sync_duration_to_clips();

        let lane_count = 5 + self.video.extra_tracks.len() + self.video.extra_audio_mute.len();
        self.timeline_ui.shrink_tracks(lane_count);
        self.timeline_ui.ensure_tracks(lane_count);
        let (tracks, items, _refs) = self.timeline_snapshot();

        // CapCut-style slim track headers: just name + M/S/L/eye + fader, so
        // the timeline canvas gets the width (was 360px of header).
        let header_w = 248.0_f32;
        let ruler_h = 26.0_f32;
        let mut heights: Vec<f32> = tracks.iter().map(|t| t.header.height).collect();
        let mut lane_tops = Vec::with_capacity(tracks.len() + 1);
        let mut ly = ruler_h;
        for h in &heights { lane_tops.push(ly); ly += *h; }
        // Phantom lane below the last header: dropping here creates Vn+1.
        heights.push(36.0);
        lane_tops.push(ly);
        ly += 36.0;
        let total_h = ly;
        let kinds: Vec<TrackKind> = tracks.iter().map(|t| t.header.kind).collect();
        let nv = self.video.video_track_count();
        let na = self.video.audio_track_count();
        let first_audio_lane = nv + 2;
        let text_lane = first_audio_lane + na;
        let _ = text_lane;

        let end = self.timeline_end().max(1.0);
        let zoom = self.timeline_ui.zoom;
        let new_video_lane = tracks.len();
        let last_lane_bottom = lane_tops.last().copied().unwrap_or(0.0)
            + heights.last().copied().unwrap_or(0.0);
        let lane_at = |y: f32| -> Option<usize> {
            for (i, top) in lane_tops.iter().enumerate() {
                if y >= *top && y < *top + heights[i] { return Some(i); }
            }
            // Empty space below all tracks is a new Vn+1 lane: clips can always
            // be dropped onto a track that did not exist when the drag began.
            if y >= last_lane_bottom { return Some(new_video_lane); }
            None
        };
        let mut candidates = timeline::snap_candidates(&items, self.video.playhead, end);
        candidates.extend(self.video.markers.iter().map(|m| m.t));
        let zoom_now = zoom;
        let snap_t = self.timeline_ui.snap;
        let snap_time = |t: f32| {
            if snap_t {
                let mut best = t.max(0.0);
                let mut best_d = 8.0 / zoom_now.max(1.0);
                for &c in &candidates {
                    let d = (t - c).abs();
                    if d < best_d { best_d = d; best = c; }
                }
                best.max(0.0)
            } else { t.max(0.0) }
        };

        // One vertical scroll area keeps headers and lanes aligned when many
        // tracks are added; only time uses the nested horizontal scroll area.
        // **Leave timeline locked in place while dragging/trimming/changing
        // duration**: disable scrolling during an active clip/event drag; clip
        // move/trim still works. No auto-scroll on trim.
        let timeline_dragging = self.timeline_ui.drag.is_some();
        egui::ScrollArea::vertical()
            .id_source("grain_timeline_vertical")
            .auto_shrink([false, false])
            .enable_scrolling(!timeline_dragging && self.dragging_fx_label.is_none())
            .show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // Track headers -------------------------------------------------
            let (hdr, _) = ui.allocate_exact_size(vec2(header_w, total_h), Sense::hover());
            let hp = ui.painter();
            hp.rect_filled(hdr, 0.0, PANEL2);
            hp.rect_filled(Rect::from_min_size(hdr.min, vec2(header_w, ruler_h)), 0.0, PANEL);
            hp.text(pos2(hdr.left() + 8.0, hdr.top() + ruler_h / 2.0), egui::Align2::LEFT_CENTER,
                "TRACKS", FontId::monospace(11.0), SUB);
            hp.line_segment([pos2(hdr.left(), hdr.top() + ruler_h), pos2(hdr.right(), hdr.top() + ruler_h)], Stroke::new(1.0_f32, LINE));
            for (i, tr) in tracks.iter().enumerate() {
                let y = hdr.top() + lane_tops[i];
                let h = tr.header.height;
                let col = tr.header.kind.color();
                hp.rect_filled(Rect::from_min_size(pos2(hdr.left(), y), vec2(4.0, h)), 0.0, col);
                // Kdenlive-style track header: kind glyph + name, then the
                // record-target click area, M/S/L/eye buttons and fader.
                let kind_glyph = match tr.header.kind {
                    TrackKind::Video => "▦",
                    TrackKind::Overlay => "✦",
                    TrackKind::Audio => "♫",
                    TrackKind::Text => "T",
                };
                hp.text(pos2(hdr.left() + 13.0, y + h / 2.0), egui::Align2::CENTER_CENTER,
                    kind_glyph, FontId::proportional(11.0), col);
                hp.text(pos2(hdr.left() + 24.0, y + h / 2.0), egui::Align2::LEFT_CENTER,
                    &tr.header.name, FontId::proportional(10.0), if tr.header.visible { INK } else { SUB });
                let name_r = Rect::from_min_size(pos2(hdr.left() + 8.0, y), vec2(64.0, h));
                if ui.interact(name_r, Id::new(("tlhdr_target", i)), Sense::click()).on_hover_text("Toggle record target").clicked() {
                    self.timeline_ui.target[i] = !tr.header.target;
                }
                if tr.header.target {
                    hp.rect_stroke(Rect::from_min_size(pos2(hdr.left() + 5.0, y + 2.0), vec2(header_w - 10.0, h - 4.0)), 2.0, Stroke::new(1.0_f32, ACCENT));
                }
                let btn = |x: f32, label: &str, on: bool, id: &str| {
                    let r = Rect::from_center_size(pos2(hdr.left() + x, y + h / 2.0), vec2(16.0, 15.0));
                    let resp = ui.interact(r, Id::new((id, i)), Sense::click());
                    if on { hp.rect_filled(r, 2.0, ACCENT2); }
                    else if resp.hovered() { hp.rect_filled(r, 2.0, LINE); }
                    hp.text(r.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(10.0),
                        if on { CLIP_TXT } else { SUB });
                    resp.clicked()
                };
                if btn(58.0, "M", tr.header.mute, "tlhdr_m") { self.set_track_state(tr.state_idx, Some(!tr.header.mute), None); }
                if btn(76.0, "S", tr.header.solo, "tlhdr_s") { self.set_track_state(tr.state_idx, None, Some(!tr.header.solo)); }
                if btn(94.0, "L", tr.header.lock, "tlhdr_l") {
                    self.push_undo();
                    self.timeline_ui.locked[i] = !tr.header.lock;
                    self.project_dirty = true;
                }
                if btn(112.0, "👁", tr.header.visible, "tlhdr_v") {
                    self.set_track_visibility(i, tr.state_idx, tr.header.kind, !tr.header.visible);
                }
                // Full UI: per-track fader (real gain applied to A2 mixing).
                {
                    let fx0 = hdr.left() + 134.0;
                    let fw = (header_w - 144.0).max(20.0);
                    let fy = y + h * 0.5 + 4.0;
                    let fr = Rect::from_min_size(pos2(fx0, fy), vec2(fw, 7.0));
                    let gain = self.video.track_gain.get(i).copied().unwrap_or(1.0);
                    hp.rect_filled(fr, 2.0, TLBG);
                    hp.rect_filled(Rect::from_min_size(fr.min, vec2(fw * (gain / 2.0).clamp(0.0, 1.0), fr.height())), 2.0, ACCENT2);
                    hp.rect_stroke(fr, 2.0, Stroke::new(1.0_f32, LINE));
                    hp.text(pos2(fx0, y + h * 0.5 - 7.0), egui::Align2::LEFT_CENTER,
                        format!("{} {:.0}%", if tr.header.kind == TrackKind::Audio { "Vol" } else { "Lvl" }, gain * 100.0),
                        FontId::proportional(9.0), SUB);
                    let frsp = ui.interact(fr, Id::new(("tlhdr_gain", i)), Sense::click_and_drag());
                    if frsp.drag_started() { self.push_undo(); }
                    if frsp.clicked() || frsp.dragged() {
                        if let Some(q) = frsp.interact_pointer_pos() {
                            let g = ((q.x - fr.left()) / fw).clamp(0.0, 1.0) * 2.0;
                            if self.video.track_gain.len() <= i { self.video.track_gain.resize(i + 1, 1.0); }
                            self.video.track_gain[i] = g;
                            self.project_dirty = true;
                        }
                    }
                    frsp.on_hover_text("Track fader (0–200%)");
                }
                hp.line_segment([pos2(hdr.left(), y + h), pos2(hdr.right(), y + h)], Stroke::new(1.0_f32, LINE));
            }
            hp.line_segment([pos2(hdr.right(), hdr.top()), pos2(hdr.right(), hdr.bottom())], Stroke::new(1.0_f32, LINE));

            // Timeline canvas ------------------------------------------------
            let avail_w = ui.available_width().max(160.0);
            let body_w = (end * zoom + 120.0).max(avail_w);
            egui::ScrollArea::horizontal()
                .id_source("grain_timeline_scroll")
                .auto_shrink([false, false])
                .enable_scrolling(!timeline_dragging && self.dragging_fx_label.is_none())
                .show(ui, |ui| {
                    let (body, _) = ui.allocate_exact_size(vec2(body_w, total_h), Sense::hover());
                    self.video.timeline_drop_rect = Some(body);
                    let p = ui.painter_at(body);
                    let pointer = ui.input(|i| i.pointer.hover_pos());
                    let over_body = pointer.map(|q| body.contains(q)).unwrap_or(false);
                    let time_at = |x: f32| ((x - body.left()) / zoom).clamp(0.0, end);

                    if let Some(q) = pointer.filter(|q| body.contains(*q)) {
                        let lane = lane_at(q.y - body.top());
                        self.tl_drop_target = lane.map(|l| (l, time_at(q.x)));
                    } else {
                        self.tl_drop_target = None;
                    }

                    // Lane backgrounds (plus the phantom new-track lane).
                    for i in 0..lane_tops.len() {
                        let r = Rect::from_min_size(pos2(body.left(), body.top() + lane_tops[i]), vec2(body_w, heights[i]));
                        let bg = if i % 2 == 0 { TLBG } else { Color32::from_rgb(0x29, 0x29, 0x29) };
                        p.rect_filled(r, 0.0, bg);
                        p.line_segment([pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, LINE));
                    }
                    p.rect_filled(Rect::from_min_size(body.min, vec2(body_w, ruler_h)), 0.0, Color32::from_rgb(0x26, 0x26, 0x26));

                    // Ruler.
                    let step = if zoom >= 160.0 { 1.0 } else if zoom >= 80.0 { 2.0 } else if zoom >= 40.0 { 5.0 } else { 10.0 };
                    let mut t = 0.0_f32;
                    while t <= end + step {
                        let x = body.left() + t * zoom;
                        // Minor ticks (CapCut ruler subdivision), only when they have room.
                        if step * zoom >= 40.0 {
                            for k in 1..5 {
                                let mx = body.left() + (t + step * k as f32 / 5.0) * zoom;
                                p.line_segment([pos2(mx, body.top() + ruler_h - 6.0), pos2(mx, body.top() + ruler_h)], Stroke::new(1.0_f32, Color32::from_rgb(64, 64, 64)));
                            }
                        }
                        p.line_segment([pos2(x, body.top()), pos2(x, body.top() + ruler_h)], Stroke::new(1.0_f32, Color32::from_rgb(90, 90, 90)));
                        // Kdenlive-style ruler: full timecode when zoomed in
                        // enough for it to fit, compact mm:ss otherwise.
                        let ruler_label = if step * zoom >= 120.0 {
                            let fps_r = self.video.fps.max(1.0).round().max(1.0) as u64;
                            let total_f = (t * self.video.fps.max(1.0)).round().max(0.0) as u64;
                            format!("{:02}:{:02}:{:02}:{:02}",
                                total_f / (fps_r * 3600), (total_f / fps_r / 60) % 60,
                                (total_f / fps_r) % 60, total_f % fps_r)
                        } else {
                            fmt_tc(t)
                        };
                        p.text(pos2(x + 3.0, body.top() + ruler_h / 2.0), egui::Align2::LEFT_CENTER,
                            ruler_label, FontId::monospace(11.0), SUB);
                        t += step;
                    }

                    // Markers + keyframes.
                    for m in &self.video.markers {
                        let mx = body.left() + m.t * zoom;
                        let mc = Color32::from_rgb(m.color[0], m.color[1], m.color[2]);
                        p.add(egui::Shape::convex_polygon(vec![
                            pos2(mx - 5.0, body.top() + ruler_h), pos2(mx + 5.0, body.top() + ruler_h),
                            pos2(mx, body.top() + ruler_h + 9.0),
                        ], mc, Stroke::NONE));
                    }
                    for k in &self.video.keyframes {
                        let kx = body.left() + k.t * zoom;
                        p.add(egui::Shape::convex_polygon(vec![
                            pos2(kx - 4.0, body.top() + ruler_h), pos2(kx + 4.0, body.top() + ruler_h),
                            pos2(kx, body.top() + ruler_h + 7.0),
                        ], ACCENT2, Stroke::NONE));
                    }

                    // A1 master waveform.
                    let a1_lane = nv + 1;
                    let a1r = Rect::from_min_size(pos2(body.left(), body.top() + lane_tops[a1_lane] + 3.0),
                        vec2((self.video.total() * zoom).max(8.0), heights[a1_lane] - 6.0));
                    p.rect_filled(a1r, 2.0, CLIP_A);
                    if self.timeline_ui.show_waveforms { Self::draw_waveform(&p, a1r, &self.audio.samples); }
                    p.text(pos2(a1r.left() + 6.0, a1r.center().y), egui::Align2::LEFT_CENTER,
                        format!("{} · master", self.audio.filename), FontId::proportional(11.0), CLIP_TXT);

                    // Clips. Dragged clips render live at their target lane/time.
                    let drag_snapshot = self.timeline_ui.drag.clone();
                    for it in &items {
                        if it.track == a1_lane { continue; }
                        let first_drag_start = drag_snapshot.as_ref()
                            .and_then(|d| d.starts.first().copied()).unwrap_or(0.0);
                        // Live rendering + realtime length. Move shows dragged
                        // lane/time; **trim-in/out (duration change) shows live
                        // trimmed length** even while timeline scroll is locked.
                        let (render_track, render_start, render_dur) = if let Some(d) = &drag_snapshot {
                            if d.uids.contains(&it.uid) {
                                let original = d.uids.iter().position(|u| *u == it.uid)
                                    .and_then(|idx| d.starts.get(idx).copied())
                                    .unwrap_or(it.start);
                                let first = d.starts.first().copied().unwrap_or(original);
                                let dt = d.target_start - first;
                                match d.mode {
                                    TlDragMode::Move | TlDragMode::Slide => (
                                        d.target_track,
                                        (d.target_start + original - first_drag_start).max(0.0),
                                        it.dur,
                                    ),
                                    TlDragMode::TrimIn => {
                                        let dur = (it.dur - dt).max(timeline::MIN_CLIP);
                                        let st = (original + dt).max(0.0);
                                        (it.track, st, dur)
                                    }
                                    TlDragMode::TrimOut => {
                                        let dur = (it.dur + dt).max(timeline::MIN_CLIP);
                                        (it.track, original, dur)
                                    }
                                    TlDragMode::Slip => (it.track, it.start, it.dur),
                                }
                            } else { (it.track, it.start, it.dur) }
                        } else { (it.track, it.start, it.dur) };
                        let (Some(&lane_top), Some(&lane_h)) = (lane_tops.get(render_track), heights.get(render_track)) else { continue };
                        let render_dur = render_dur.max(timeline::MIN_CLIP);
                        // Titles draw as a slim band across the top of the video
                        // lane, leaving the clip body and both trim handles free.
                        let band_h = timeline::TITLE_BAND_PX.min(lane_h * 0.45).max(6.0);
                        let rect_h = if it.title { band_h } else { lane_h - 6.0 };
                        let r = Rect::from_min_size(pos2(body.left() + render_start * zoom, body.top() + lane_top + 3.0),
                            vec2((render_dur * zoom).max(8.0), rect_h));
                        let mut fill = it.kind.color();
                        if !tracks.get(render_track).map(|t| t.header.visible).unwrap_or(true) { fill = Color32::from_gray(48); }
                        p.rect_filled(r, 6.0, fill);
                        // CapCut-style gloss sheen along the top of the clip body.
                        if r.height() > 14.0 && r.width() > 12.0 {
                            p.rect_filled(Rect::from_min_size(r.min + vec2(3.0, 2.0), vec2(r.width() - 6.0, 7.0)), 3.0,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 36));
                        }
                        // Kdenlive clip depth: inner bottom shadow strip.
                        if r.height() > 12.0 && r.width() > 12.0 {
                            p.rect_filled(Rect::from_min_size(pos2(r.left() + 3.0, r.bottom() - 6.0), vec2(r.width() - 6.0, 3.0)), 1.0,
                                Color32::from_rgba_unmultiplied(0, 0, 0, 70));
                        }
                        if it.compound { p.rect_filled(Rect::from_min_size(r.min + vec2(3.0, 1.0), vec2(r.width() - 6.0, 3.0)), 1.0, CLIP_CMP); }
                        // Thumbnail / waveform strip. A2 clips show their own
                        // time slice of the decoded buffer, not the whole score.
                        if self.timeline_ui.show_waveforms && it.kind == TrackKind::Audio {
                            let range = _refs.get(&it.uid).and_then(|rr| match rr {
                                ItemRef::Music(i) => self.video.music.get(*i).map(|m| (m.start, m.dur)),
                                _ => None,
                            });
                            if let Some((start, dur)) = range {
                                Self::draw_waveform_range(&p, r, &self.audio.samples, start, dur, self.audio.sample_rate);
                            } else {
                                Self::draw_waveform(&p, r, &self.audio.samples);
                            }
                        } else if it.kind == TrackKind::Video && !it.title {
                            // Kdenlive-style filmstrip: sprocket holes along the
                            // top/bottom edges + faint frame dividers (drawn,
                            // not decoded — real frames live in the preview).
                            if r.height() >= 26.0 {
                                let mut x = r.left() + 4.0;
                                while x < r.right() - 6.0 {
                                    p.rect_filled(Rect::from_min_size(pos2(x, r.top() + 2.0), vec2(5.0, 3.0)), 1.0,
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 70));
                                    p.rect_filled(Rect::from_min_size(pos2(x, r.bottom() - 5.0), vec2(5.0, 3.0)), 1.0,
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 70));
                                    x += 12.0;
                                }
                            }
                            let div_step = 48.0_f32;
                            if r.width() > div_step {
                                let mut x = r.left() + div_step;
                                while x < r.right() - 2.0 {
                                    p.line_segment([pos2(x, r.top() + 3.0), pos2(x, r.bottom() - 3.0)],
                                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)));
                                    x += div_step;
                                }
                            }
                        }
                        // Trim handles.
                        let hw = 10.0_f32.min(r.width() * 0.33);
                        p.rect_filled(Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2(hw, (r.height() - 2.0).max(0.0))), 3.0, Color32::from_rgba_unmultiplied(255, 255, 255, 90));
                        p.rect_filled(Rect::from_min_size(pos2(r.right() - hw - 1.0, r.top() + 1.0), vec2(hw, (r.height() - 2.0).max(0.0))), 3.0, Color32::from_rgba_unmultiplied(255, 255, 255, 90));
                        let label = if it.title {
                            format!("T · {}", it.label)
                        } else {
                            format!("{}  {:.3}s", it.label, render_dur)
                        };
                        // CapCut-style clip name pill (top-left, dark chip) when
                        // the clip has room; otherwise the plain centered label.
                        let pill_w = (label.chars().count() as f32 * 6.3 + 12.0).min(r.width() - 8.0);
                        if !it.title && r.height() >= 30.0 && r.width() >= 56.0 && pill_w >= 30.0 {
                            let pill = Rect::from_min_size(pos2(r.left() + 4.0, r.top() + 3.0), vec2(pill_w, 15.0));
                            p.rect_filled(pill, 4.0, Color32::from_rgba_unmultiplied(0, 0, 0, 115));
                            p.text(pos2(pill.left() + 6.0, pill.center().y), egui::Align2::LEFT_CENTER, label,
                                FontId::proportional(10.0), CLIP_TXT);
                        } else {
                            p.text(pos2(r.left() + 5.0, r.center().y), egui::Align2::LEFT_CENTER, label,
                                FontId::proportional(if it.title { 10.0 } else { 11.0 }), CLIP_TXT);
                        }
                        let has_fx = _refs.get(&it.uid).and_then(|rr| self.video_clip(*rr)).map(|c| !c.effective_ofx_chain().is_empty()).unwrap_or(false);
                        if has_fx {
                            p.text(pos2(r.right() - 4.0, r.top() + 4.0), egui::Align2::RIGHT_TOP, "fx", FontId::proportional(9.0), AMBER);
                        }
                        if it.selected {
                            p.rect_stroke(r, 6.0, Stroke::new(2.0_f32, Color32::WHITE));
                            p.rect_stroke(r.shrink(2.0), 4.0, Stroke::new(1.0_f32, ACCENT));
                        }
                    }

                    // Drag ghost / marquee.
                    if let Some(d) = &self.timeline_ui.drag {
                        if let (Some(&lane_top), Some(&lane_h)) = (lane_tops.get(d.target_track), heights.get(d.target_track)) {
                            let ghost = Rect::from_min_size(
                                pos2(body.left() + d.target_start * zoom, body.top() + lane_top + 2.0),
                                vec2(12.0_f32.max(zoom * 0.4), lane_h - 4.0),
                            );
                            p.rect_stroke(ghost, 6.0, Stroke::new(2.0_f32, AMBER));
                        }
                    }
                    if let Some(m) = self.timeline_ui.marquee { p.rect_filled(m, 0.0, Color32::from_rgba_unmultiplied(59, 196, 232, 35)); p.rect_stroke(m, 0.0, Stroke::new(1.0_f32, ACCENT)); }

                    // Playhead — CapCut style: white line with a pill handle in
                    // the ruler and a small pointer tip under it.
                    let phx = body.left() + self.video.playhead.clamp(0.0, end) * zoom;
                    p.line_segment([pos2(phx, body.top() + 10.0), pos2(phx, body.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
                    p.rect_filled(Rect::from_center_size(pos2(phx, body.top() + 8.0), vec2(14.0, 13.0)), 4.0, Color32::WHITE);
                    p.add(egui::Shape::convex_polygon(vec![
                        pos2(phx - 5.0, body.top() + 14.0), pos2(phx + 5.0, body.top() + 14.0), pos2(phx, body.top() + 20.0),
                    ], Color32::WHITE, Stroke::NONE));

                    // Scrub on the ruler / drag markers.
                    let ruler_rect = Rect::from_min_size(body.min, vec2(body_w, ruler_h));
                    let sr = ui.interact(ruler_rect, Id::new("tl_ruler_seek"), Sense::click_and_drag());
                    if sr.drag_started() {
                        if let Some(q) = sr.interact_pointer_pos() {
                            let mut hit = None;
                            for (i, m) in self.video.markers.iter().enumerate() {
                                let mx = body.left() + m.t * zoom;
                                if (q.x - mx).abs() <= 6.0 && q.y >= body.top() + ruler_h - 2.0 {
                                    hit = Some(i); break;
                                }
                            }
                            self.video.drag_marker = hit;
                            if hit.is_some() { self.push_undo(); self.project_dirty = true; }
                        }
                    }
                    if sr.clicked() || sr.dragged() || sr.drag_released() {
                        if let Some(q) = sr.interact_pointer_pos() {
                            let t = snap_time(time_at(q.x));
                            if let Some(mi) = self.video.drag_marker {
                                if let Some(m) = self.video.markers.get_mut(mi) { m.t = t.max(0.0); }
                                self.video.markers.sort_by(|a, b| a.t.total_cmp(&b.t));
                                self.video.status = format!("Marker {}", timeline::format_tc(t, self.video.fps));
                            } else {
                                self.seek_transport(t);
                            }
                        }
                    }
                    if sr.drag_released() || !sr.dragged() && !ui.input(|i| i.pointer.any_down()) {
                        // keep drag_marker until release handled above; clear on release
                    }
                    if sr.drag_released() { self.video.drag_marker = None; }

                    // Cursor changing. Policy lives in C++ (`cpp/grain_cursor.cpp`),
                    // mapped to egui::CursorIcon via `src/cursor.rs`.
                    let tool = self.timeline_ui.tool;
                    let cursor_tool = cursor::timeline_tool_code(tool);
                    if let Some(d) = &self.timeline_ui.drag {
                        // Active drag cursor.
                        ui.ctx().set_cursor_icon(cursor::cursor_for_mode(cursor::drag_mode_code(d.mode), cursor_tool, false));
                    } else if over_body {
                        if let Some(q) = pointer {
                            if tool == TimelineTool::Hand {
                                ui.ctx().set_cursor_icon(cursor::cursor_for_tool(tool, ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary))));
                            } else if let Some((hi, hit)) = timeline::hit_item(&items, q, body.min, zoom, &lane_tops, &heights) {
                                let it = &items[hi];
                                let locked = it.locked || tracks[it.track].header.lock;
                                ui.ctx().set_cursor_icon(cursor::cursor_for_hit(cursor::drag_mode_code(hit), cursor_tool, locked));
                            } else {
                                ui.ctx().set_cursor_icon(cursor::cursor_for_tool(tool, false));
                            }
                        }
                    }

                    // Tools / drag handling.
                    let (pressed, down, released, alt, secondary) = ui.input(|i| (
                        i.pointer.button_pressed(egui::PointerButton::Primary),
                        i.pointer.button_down(egui::PointerButton::Primary),
                        i.pointer.button_released(egui::PointerButton::Primary),
                        i.modifiers.alt,
                        i.pointer.button_pressed(egui::PointerButton::Secondary),
                    ));

                    // Right click: select clip and open clip properties popup.
                    if over_body && secondary {
                        if let Some(q) = pointer {
                            if let Some((hi, _mode)) = timeline::hit_item(&items, q, body.min, zoom, &lane_tops, &heights) {
                                let it = &items[hi];
                                self.timeline_ui.select(it.uid, false);
                                if let Some(r) = _refs.get(&it.uid).copied() {
                                    self.clip_props_popup = Some(r);
                                }
                            }
                        }
                    }

                    if over_body && pressed && !sr.clicked() {
                        let Some(q) = pointer else { return; };
                        let qy = q.y - body.top();
                        if let Some(_lane) = lane_at(qy) {
                            match tool {
                                TimelineTool::Zoom => {
                                    let anchor = ((q.x - body.left()) / zoom).max(0.0);
                                    let scroll_dx = self.timeline_ui.zoom_at(if alt { 0.8 } else { 1.25 }, anchor);
                                    if scroll_dx.abs() > 0.01 {
                                        ui.scroll_with_delta(vec2(scroll_dx, 0.0));
                                        ui.ctx().request_repaint();
                                    }
                                }
                                TimelineTool::Hand => {}
                                _ => {
                                    if let Some((hi, mode)) = timeline::hit_item(&items, q, body.min, zoom, &lane_tops, &heights) {
                                        let it = &items[hi];
                                        // Only an explicit track lock blocks moving; visibility/mute/solo/target
                                        // never restrict dragging, and V1 is not special-cased.
                                        if !tracks[it.track].header.lock {
                                            if tool == TimelineTool::Razor {
                                                let t = snap_time(time_at(q.x));
                                                self.split_item_at(it.uid, t);
                                            } else {
                                                let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl, i.modifiers.shift));
                                                if !it.selected {
                                                    // Shift extends; Ctrl toggles an unselected clip on.
                                                    self.timeline_ui.select(it.uid, ctrl || shift);
                                                } else if ctrl {
                                                    // Ctrl+click toggles off; Shift+click keeps it in the range.
                                                    self.timeline_ui.select(it.uid, true);
                                                }
                                                let editable = |u: u64| {
                                                    items.iter().find(|x| x.uid == u)
                                                        .map(|x| !x.locked && !tracks[x.track].header.lock)
                                                        .unwrap_or(false)
                                                };
                                                // The clicked clip anchors the drag. If Ctrl toggled it off,
                                                // skip starting a drag — but never abandon the rest of the
                                                // timeline UI for this frame.
                                                let can_drag = self.timeline_ui.is_selected(it.uid) && editable(it.uid);
                                                if can_drag {
                                                    let mut uids = Vec::with_capacity(self.timeline_ui.selection.len());
                                                    uids.push(it.uid);
                                                    for u in &self.timeline_ui.selection {
                                                        if *u != it.uid && editable(*u) { uids.push(*u); }
                                                    }
                                                    let starts: Vec<f32> = uids.iter()
                                                        .filter_map(|u| items.iter().find(|x| x.uid == *u).map(|x| x.start))
                                                        .collect();
                                                    let mode = match tool {
                                                        TimelineTool::Slip => TlDragMode::Slip,
                                                        TimelineTool::Slide => TlDragMode::Slide,
                                                        _ => mode,
                                                    };
                                                    self.timeline_ui.drag = Some(ItemDrag {
                                                        uids, from_track: it.track, pointer_start: q,
                                                        starts, target_track: it.track,
                                                        target_start: it.start, mode,
                                                    });
                                                }
                                            }
                                        }
                                    } else if tool == TimelineTool::Select {
                                        if !ui.input(|i| i.modifiers.ctrl || i.modifiers.shift) {
                                            self.timeline_ui.clear_selection();
                                            self.video.sel.clear();
                                            self.video.extra_sel = None;
                                        }
                                        self.timeline_ui.marquee = Some(Rect::from_min_size(q, egui::Vec2::ZERO));
                                    }
                                }
                            }
                        }
                    }

                    if let Some(d) = self.timeline_ui.drag.as_mut() {
                        if down {
                            if let Some(q) = pointer {
                                let delta = (q.x - d.pointer_start.x) / zoom;
                                let first = d.starts.first().copied().unwrap_or(0.0);
                                let first_item = items.iter().find(|it| d.uids.first().copied() == Some(it.uid));
                                let first_dur = first_item.map(|it| it.dur).unwrap_or(0.0);
                                let mut ns = first + delta;
                                if snap_t && d.mode != TlDragMode::Slip && delta.abs() * zoom >= 3.0 {
                                    // Snap the edge actually being dragged; never snap slip to timeline edges.
                                    let undragged: Vec<TimelineItem> = items.iter()
                                        .filter(|it| !d.uids.contains(&it.uid)).cloned().collect();
                                    let mut drag_candidates = timeline::snap_candidates(&undragged, self.video.playhead, end);
                                    drag_candidates.extend(self.video.markers.iter().map(|m| m.t));
                                    let base = if d.mode == TlDragMode::TrimOut { first + first_dur } else { first };
                                    drag_candidates.retain(|c| (*c - base).abs() > 0.001);
                                    let mut best = base + delta;
                                    let mut best_d = 6.0 / zoom.max(1.0);
                                    let edge = best;
                                    for &c in &drag_candidates {
                                        let dd = (edge - c).abs();
                                        if dd < best_d { best_d = dd; best = c; }
                                    }
                                    ns = match d.mode {
                                        TlDragMode::TrimOut => first + best - base,
                                        _ => best,
                                    };
                                }
                                if d.mode == TlDragMode::Slip {
                                    d.target_start = ns.max(0.0);
                                } else if d.mode == TlDragMode::TrimIn || d.mode == TlDragMode::TrimOut {
                                    // Trimming changes duration; do NOT clamp to
                                    // current timeline `end`, or you can't extend
                                    // a clip past the current right edge. Trim-in
                                    // >= 0; trim-out may grow. `trim_item` enforces
                                    // `MIN_CLIP`. Keep scrolling while trimming.
                                    let trim_min = 0.0_f32;
                                    let trim_max = end + 100000.0;
                                    d.target_start = ns.clamp(trim_min, trim_max);
                                } else {
                                    d.target_start = ns.clamp(0.0, end + 100000.0);
                                }
                                if let Some(lane) = lane_at(q.y - body.top()) { d.target_track = lane; }

                            }
                        }
                    }
                    if let Some(m) = self.timeline_ui.marquee.as_mut() {
                        if down {
                            if let Some(q) = pointer { *m = Rect::from_two_pos(m.min, q); }
                        }
                    }
                    if tool == TimelineTool::Hand && down && over_body && !timeline_dragging {
                        // Pan the timeline by cursor drag. Apply to current
                        // scroll area and request a repaint so scrolling is
                        // smooth for both timeline and clips; do not start a
                        // clip drag on Hand.
                        let delta = ui.input(|i| i.pointer.delta());
                        ui.scroll_with_delta(vec2(-delta.x, -delta.y));
                        ui.ctx().request_repaint();
                    }

                    if released {
                        if let Some(m) = self.timeline_ui.marquee.take() {
                            let mut picked = Vec::new();
                            for it in &items {
                                let r = Rect::from_min_size(pos2(body.left() + it.start * zoom, body.top() + lane_tops[it.track]),
                                    vec2((it.dur * zoom).max(8.0), heights[it.track]));
                                // Locked clips can be selected; edits are blocked
                                // later by `selected_refs`, not selection itself.
                                if r.intersects(m) { picked.push(it.uid); }
                            }
                            self.timeline_ui.set_selection(picked);
                            let picked_refs = self.selected_refs(&_refs);
                            self.select_uids_from_refs(&picked_refs, &_refs);
                        }
                        if let Some(d) = self.timeline_ui.drag.take() {
                            self.commit_timeline_drag(&d, &items, &kinds, first_audio_lane, zoom);
                        }
                    }
                });
        });
            });

        // Every scrub/seek path calls `seek_transport`, which owns both clocks.
        // Do not overwrite `audio.playhead` here; `render_timeline` runs after
        // transport reconciliation and would otherwise break A/V sync.
        self.video.tl_zoom = self.timeline_ui.zoom;
        self.video.status = format!("{} · {} track(s) · {} selected",
            self.timeline_ui.tool.label(), tracks.len(), self.timeline_ui.selection.len());
        // Explicit bottom-edge drag handle: no automatic height changes.
        let r = ui.min_rect();
        let handle = Rect::from_min_size(pos2(r.left(), r.bottom() - 5.0), vec2(r.width(), 6.0));
        let resp = ui.interact(handle, Id::new("bv_timeline_resize"), Sense::click_and_drag());
        if resp.hovered() { ui.painter().rect_filled(handle, 0.0, ACCENT); }
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                let win_h = ui.input(|i| i.screen_rect().height()).max(480.0);
                self.panel_timeline_height = (p.y - r.top()).clamp(100.0, win_h * 0.75);
            }
        }
        imported
    }

    fn draw_waveform_range(p: &egui::Painter, rect: Rect, samples: &[f32], start: f32, dur: f32, sample_rate: u32) {
        if samples.is_empty() { return Self::draw_waveform(p, rect, samples); }
        let sr = sample_rate.max(1) as f32;
        let f0 = (start.max(0.0) * sr) as usize * 2;
        let f1 = ((start.max(0.0) + dur.max(0.0)) * sr).ceil() as usize * 2;
        let f1 = f1.min(samples.len()).max(f0);
        Self::draw_waveform_samples(p, rect, &samples[f0..f1]);
    }

    fn draw_waveform(p: &egui::Painter, rect: Rect, samples: &[f32]) {
        Self::draw_waveform_samples(p, rect, samples);
    }

    fn draw_waveform_samples(p: &egui::Painter, rect: Rect, samples: &[f32]) {
        let mid = rect.center().y;
        let n = 64u32;
        let bw = rect.width() / n as f32;
        let col = Color32::from_rgba_unmultiplied(255, 255, 255, 90);
        if !samples.is_empty() {
            // real peaks: min/max per column across the clip's slice of the buffer
            let per = (samples.len() as f32 / n as f32).ceil() as usize;
            for i in 0..n {
                let s0 = (i as usize * per).min(samples.len());
                let s1 = (s0 + per).min(samples.len());
                let (mut mn, mut mx) = (0.0_f32, 0.0_f32);
                for s in &samples[s0..s1] {
                    let v = *s;
                    if v < mn { mn = v; } else if v > mx { mx = v; }
                }
                let amp = (mx - mn).min(2.0) * 0.5;
                let h = amp * rect.height() * 0.9;
                let x = rect.left() + i as f32 * bw;
                p.rect_filled(Rect::from_min_max(pos2(x, mid - h / 2.0), pos2(x + bw * 0.7, mid + h / 2.0)), 0.0, col);
            }
        } else {
            // synthetic fallback when no audio is loaded
            for i in 0..n {
                let x = rect.left() + i as f32 * bw;
                let amp = ((i as f32 * 0.4).sin() * 0.5 + 0.5) * (0.45 + 0.55 * ((i as f32 * 0.13).sin()).abs());
                let h = amp * rect.height() * 0.8;
                p.rect_filled(Rect::from_min_max(pos2(x, mid - h / 2.0), pos2(x + bw * 0.7, mid + h / 2.0)), 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 55));
            }
        }
    }


    /// Commit a drag from the timeline UI. Every edit is resolved by UID so a
    /// reorder mid-drag can never retarget the wrong clip.
    fn commit_timeline_drag(
        &mut self,
        d: &ItemDrag,
        _items: &[TimelineItem],
        kinds: &[TrackKind],
        first_audio_lane: usize,
        zoom: f32,
    ) {
        let (_, _, refs) = self.timeline_snapshot();
        let first = d.starts.first().copied().unwrap_or(d.target_start);
        let delta = d.target_start - first;
        if delta.abs() <= 0.001 && d.target_track == d.from_track { return; }
        self.push_undo();
        let kinds_len = kinds.len();
        let new_video_track = kinds.iter().take_while(|k| **k == TrackKind::Video).count();
        let target_video_track = if d.target_track == kinds_len { new_video_track } else { d.target_track };
        let target_kind = if d.target_track == kinds_len {
            TrackKind::Video
        } else {
            kinds.get(d.target_track).copied().unwrap_or(TrackKind::Video)
        };

        match d.mode {
            TlDragMode::Move | TlDragMode::Slide => {
                let mut v1: Vec<(u64, f32)> = Vec::new();
                for (uid, orig) in d.uids.iter().zip(d.starts.iter()) {
                    if self.is_uid_locked(*uid) { continue; }
                    let hint = match refs.get(uid) { Some(r) => *r, None => continue };
                    let Some(r) = self.live_ref_for_uid(*uid, hint) else { continue };
                    let ns = (d.target_start + (*orig - first)).max(0.0);
                    match r {
                        ItemRef::V1(_) if target_kind == TrackKind::Video => v1.push((*uid, ns)),
                        _ => self.move_item_to(r, ns, target_video_track, target_kind, first_audio_lane, d.mode == TlDragMode::Slide),
                    }
                }
                if !v1.is_empty() {
                    if target_kind == TrackKind::Video && target_video_track == 0 {
                        self.move_v1_items(&v1);
                    } else if target_kind == TrackKind::Video {
                        let vt = target_video_track.max(1);
                        self.move_v1_items_to_extra(&v1, vt);
                    }
                }
                self.video.status = format!("Moved {} clip(s)", d.uids.len());
            }
            TlDragMode::TrimIn | TlDragMode::TrimOut => {
                let dt = (d.target_start - first).clamp(-100000.0, 100000.0);
                for uid in &d.uids {
                    if self.is_uid_locked(*uid) { continue; }
                    if let Some(&r) = refs.get(uid) { self.trim_item(r, d.mode, dt); }
                }
            }
            TlDragMode::Slip => {
                for uid in &d.uids {
                    if self.is_uid_locked(*uid) { continue; }
                    if let Some(&r) = refs.get(uid) { self.slip_item(r, delta); }
                }
            }
        }
        self.video.dirty = true;
        self.project_dirty = true;
        self.sync_duration_to_clips();
        let _ = zoom;
    }

    /// Reorder contiguous V1 clips using their desired start times.
    fn move_v1_items(&mut self, moved: &[(u64, f32)]) {
        let uids: Vec<u64> = moved.iter().map(|(u, _)| *u).collect();
        let block: Vec<(VideoClip, f32)> = self.video.seq.iter()
            .filter(|c| uids.contains(&c.uid) && !self.is_uid_locked(c.uid))
            .map(|c| {
                let start = moved.iter().find(|(u, _)| *u == c.uid).map(|(_, s)| *s).unwrap_or(0.0);
                (c.clone(), start)
            })
            .collect();
        if block.is_empty() { return; }
        let mut block = block;
        block.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.video.seq.retain(|c| !uids.contains(&c.uid));
        let mut ins = self.video.seq.len();
        let mut acc = 0.0_f32;
        for (i, c) in self.video.seq.iter().enumerate() {
            let len = c.len();
            if block[0].1 < acc + len * 0.5 { ins = i; break; }
            acc += len;
        }
        let new_uids: Vec<u64> = block.iter().map(|(c, _)| c.uid).collect();
        self.video.seq.splice(ins..ins, block.into_iter().map(|(c, _)| c));
        // Do not collapse a multi-item selection: legacy `video.sel` mirrors it,
        // but `TimelineUi::selection` is authoritative and must stay as-is.
        self.video.sel = self.video.seq.iter().enumerate()
            .filter(|(_, c)| new_uids.contains(&c.uid))
            .map(|(i, _)| i).collect();
        self.video.video_stream = None;
    }

    fn move_v1_items_to_extra(&mut self, moved: &[(u64, f32)], vt: usize) {
        if vt == 0 { return; }
        self.ensure_video_lane(vt);
        let uids: Vec<u64> = moved.iter().map(|(u, _)| *u).collect();
        let mut block: Vec<VideoClip> = self.video.seq.iter()
            .filter(|c| uids.contains(&c.uid) && !self.is_uid_locked(c.uid)).cloned().collect();
        block.sort_by(|a, b| {
            let sa = moved.iter().find(|(u, _)| *u == a.uid).map(|(_, s)| *s).unwrap_or(0.0);
            let sb = moved.iter().find(|(u, _)| *u == b.uid).map(|(_, s)| *s).unwrap_or(0.0);
            sa.total_cmp(&sb)
        });
        self.video.seq.retain(|c| !uids.contains(&c.uid));
        for mut c in block {
            let start = moved.iter().find(|(u, _)| *u == c.uid).map(|(_, s)| *s).unwrap_or(0.0);
            c.track = vt;
            c.start = start.max(0.0);
            self.video.extra_tracks[vt - 1].push(c);
        }
        self.video.video_stream = None;
    }

    fn ensure_video_lane(&mut self, lane: usize) {
        // `lane` is a video track index; V1 is lane 0. Create any number of
        // extra tracks so a clip can always be dropped onto a new lane.
        while self.video.extra_tracks.len() < lane {
            self.video.add_video_track();
        }
        self.timeline_ui.ensure_tracks(5 + self.video.extra_tracks.len() + self.video.extra_audio_mute.len());
    }

    fn move_item_to(
        &mut self,
        r: ItemRef,
        start: f32,
        lane: usize,
        kind: TrackKind,
        first_audio_lane: usize,
        ripple: bool,
    ) {
        let old = match self.item_bounds(r) { Some(v) => v, None => return };
        let uid = match r {
            ItemRef::V1(i) => self.video.seq.get(i).map(|c| c.uid),
            ItemRef::Video { track, index } => self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)).map(|c| c.uid),
            ItemRef::Music(i) => self.video.music.get(i).map(|m| m.uid),
            _ => None,
        }.unwrap_or(0);
        if self.is_uid_locked(uid) { return; }
        let start = start.max(0.0);

        match r {
            // V1 is not locked to a no-op: reorder on V1, move to any V2+ lane,
            // or convert to an overlay/audio clip. Only explicit lock blocks.
            ItemRef::V1(i) => {
                if kind == TrackKind::Video {
                    let Some(c) = self.video.seq.get(i).cloned() else { return };
                    if lane == 0 {
                        self.move_v1_items(&[(uid, start)]);
                    } else {
                        self.move_v1_items_to_extra(&[(uid, start)], lane.max(1));
                    }
                    let _ = c;
                } else if let Some(c) = self.video.seq.get(i).cloned() {
                    if self.video.seq.iter().position(|x| x.uid == uid).is_some() {
                        self.video.seq.retain(|x| x.uid != uid);
                        self.insert_converted_media(uid, &c.name, c.path.clone(), old.1, start, lane, kind, first_audio_lane);
                        self.video.video_stream = None;
                    }
                }
            }
            ItemRef::Video { track, index } => {
                let mut target = start;
                if kind == TrackKind::Video {
                    if lane == 0 {
                        if let Some(mut c) = self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)).cloned() {
                            if let Some(t) = self.video.extra_tracks.get_mut(track - 1) { t.remove(index); }
                            if ripple { self.ripple_close_video(track, old.0, old.1, uid); }
                            c.track = 0;
                            c.start = target;
                            let mut pos = self.video.seq.len();
                            let mut acc = 0.0_f32;
                            for (i, seq_c) in self.video.seq.iter().enumerate() {
                                if target < acc + seq_c.len() * 0.5 { pos = i; break; }
                                acc += seq_c.len();
                            }
                            self.video.seq.insert(pos, c);
                        }
                    } else {
                        self.ensure_video_lane(lane);
                        if let Some(mut c) = self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)).cloned() {
                            if let Some(t) = self.video.extra_tracks.get_mut(track - 1) { t.remove(index); }
                            if ripple { self.ripple_close_video(track, old.0, old.1, uid); }
                            if ripple && lane == track && old.0 < target {
                                target = (target - old.1).max(0.0);
                            }
                            c.start = target;
                            c.track = lane;
                            self.video.extra_tracks[lane - 1].push(c);
                            if ripple && lane == track { self.ripple_open_video(lane, target, old.1, uid); }
                        }
                    }
                } else if let Some(c) = self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)).cloned() {
                    if let Some(t) = self.video.extra_tracks.get_mut(track - 1) { t.remove(index); }
                    if ripple { self.ripple_close_video(track, old.0, old.1, uid); }
                    self.insert_converted_media(uid, &c.name, c.path.clone(), old.1, target, lane, kind, first_audio_lane);
                }
                self.video.video_stream = None;
            }
            ItemRef::Overlay(i) => {
                let mut target = start;
                if kind == TrackKind::Overlay {
                    if ripple {
                        self.ripple_close_overlay(old.0, old.1, uid);
                        if old.0 < target { target = (target - old.1).max(0.0); }
                    }
                    if let Some(o) = self.video.overlays.get_mut(i) { o.start = target; }
                    if ripple { self.ripple_open_overlay(target, old.1, uid); }
                } else if let Some(o) = self.video.overlays.get(i).cloned() {
                    self.video.overlays.remove(i);
                    if ripple { self.ripple_close_overlay(old.0, old.1, uid); }
                    self.insert_converted_media(uid, &o.nm, o.path.clone(), o.dur, target, lane, kind, first_audio_lane);
                }
            }
            ItemRef::Music(i) => {
                let old_track = self.video.music.get(i).map(|m| m.track).unwrap_or(0);
                let mut target = start;
                if kind == TrackKind::Audio && lane >= first_audio_lane {
                    let t = lane - first_audio_lane;
                    if ripple {
                        self.ripple_close_music(old_track, old.0, old.1, uid);
                        if old_track == t && old.0 < target {
                            target = (target - old.1).max(0.0);
                        }
                    }
                    if let Some(m) = self.video.music.get_mut(i) { m.start = target; m.track = t; }
                    if ripple && old_track == t { self.ripple_open_music(t, target, old.1, uid); }
                } else if let Some(m) = self.video.music.get(i).cloned() {
                    self.video.music.remove(i);
                    if ripple { self.ripple_close_music(old_track, old.0, old.1, uid); }
                    self.insert_converted_media(uid, &m.nm, m.path.clone(), m.dur, target, lane, kind, first_audio_lane);
                }
            }
            ItemRef::Text(i) => {
                // Titles live on video tracks. If dropped on an non-video lane,
                // keep the title on its current lane but still honor the new
                // time — text has no meaningful audio/FX representation.
                if kind == TrackKind::Video { self.ensure_video_lane(lane); }
                let max_video_track = self.video.video_track_count().saturating_sub(1);
                if let Some(t) = self.video.texts.get_mut(i) {
                    let dur = old.1;
                    t.a = start;
                    if t.b <= 1e8 { t.b = start + dur; }
                    if kind == TrackKind::Video { t.track = lane.min(max_video_track); }
                }
            }
        }
    }

    /// Convert a media clip dropped on a different track type, preserving UID
    /// and time. Conversion is lossy for generator/compound sources; undo
    /// restores the original exactly.
    fn insert_converted_media(
        &mut self,
        uid: u64,
        name: &str,
        path: Option<std::path::PathBuf>,
        dur: f32,
        start: f32,
        lane: usize,
        kind: TrackKind,
        first_audio_lane: usize,
    ) {
        match kind {
            TrackKind::Overlay => {
                self.video.overlays.push(OverlayClip {
                    uid, nm: name.to_string(), dur: dur.max(timeline::MIN_CLIP), start,
                    x: 75.0, y: 75.0, s: 32.0, o: 100.0, path,
                });
                self.video.status = format!("Moved {} → Overlay", name);
            }
            TrackKind::Audio => {
                let track = lane.saturating_sub(first_audio_lane).min(self.video.extra_audio_mute.len());
                self.video.music.push(MusicClip {
                    uid, nm: name.to_string(), dur: dur.max(timeline::MIN_CLIP), start,
                    vol: 80.0, track, path, speed: 1.0,
                });
                self.video.status = format!("Moved {} → A{}", name, track + 2);
            }
            TrackKind::Video => {
                let nv = self.video.video_track_count();
                // A lane at/after the phantom lane means "create a new Vn+1";
                // overlay/audio lane indices clamp to the last existing V lane.
                let vt = if lane >= nv { lane } else { lane.min(nv.saturating_sub(1)) };
                let mut c = VideoClip::new(name.to_string(), dur.max(timeline::MIN_CLIP), path);
                c.uid = uid;
                if vt == 0 {
                    let mut acc = 0.0_f32;
                    let mut pos = self.video.seq.len();
                    for (i, seq_c) in self.video.seq.iter().enumerate() {
                        if start < acc + seq_c.len() * 0.5 { pos = i; break; }
                        acc += seq_c.len();
                    }
                    self.video.seq.insert(pos, c);
                } else {
                    self.ensure_video_lane(vt);
                    c.track = vt;
                    c.start = start;
                    self.video.extra_tracks[vt - 1].push(c);
                }
                self.video.status = format!("Moved {} → V{}", name, vt + 1);
            }
            TrackKind::Text => {}
        }
        self.video.dirty = true;
        self.project_dirty = true;
    }

    /// Ripple move = close the source gap, then open a gap at the destination.
    /// V1 is a contiguous sequence, so removing a V1 clip already closes its
    /// gap; these helpers only apply to tracks with explicit start times.
    fn ripple_close_video(&mut self, track: usize, old_start: f32, dur: f32, skip_uid: u64) {
        if track == 0 || dur <= 0.0 { return; }
        if let Some(t) = self.video.extra_tracks.get_mut(track - 1) {
            for c in t.iter_mut() {
                if c.uid == skip_uid || c.start <= old_start + 0.001 { continue; }
                c.start = (c.start - dur).max(0.0);
            }
        }
    }

    fn ripple_open_video(&mut self, track: usize, at: f32, dur: f32, skip_uid: u64) {
        if track == 0 || dur <= 0.0 { return; }
        if let Some(t) = self.video.extra_tracks.get_mut(track - 1) {
            for c in t.iter_mut() {
                if c.uid == skip_uid || c.start < at - 0.001 { continue; }
                c.start += dur;
            }
        }
    }

    fn ripple_close_music(&mut self, track: usize, old_start: f32, dur: f32, skip_uid: u64) {
        if dur <= 0.0 { return; }
        for m in self.video.music.iter_mut() {
            if m.uid == skip_uid || m.track != track || m.start <= old_start + 0.001 { continue; }
            m.start = (m.start - dur).max(0.0);
        }
    }

    fn ripple_open_music(&mut self, track: usize, at: f32, dur: f32, skip_uid: u64) {
        if dur <= 0.0 { return; }
        for m in self.video.music.iter_mut() {
            if m.uid == skip_uid || m.track != track || m.start < at - 0.001 { continue; }
            m.start += dur;
        }
    }

    fn ripple_close_overlay(&mut self, old_start: f32, dur: f32, skip_uid: u64) {
        if dur <= 0.0 { return; }
        for o in self.video.overlays.iter_mut() {
            if o.uid == skip_uid || o.start <= old_start + 0.001 { continue; }
            o.start = (o.start - dur).max(0.0);
        }
    }

    fn ripple_open_overlay(&mut self, at: f32, dur: f32, skip_uid: u64) {
        if dur <= 0.0 { return; }
        for o in self.video.overlays.iter_mut() {
            if o.uid == skip_uid || o.start < at - 0.001 { continue; }
            o.start += dur;
        }
    }

    fn trim_item(&mut self, r: ItemRef, mode: TlDragMode, dt: f32) {
        let min_span = timeline::MIN_CLIP;
        let uid = match r {
            ItemRef::V1(i) => self.video.seq.get(i).map(|c| c.uid),
            ItemRef::Video { track, index } => self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)).map(|c| c.uid),
            ItemRef::Overlay(i) => self.video.overlays.get(i).map(|o| o.uid),
            ItemRef::Music(i) => self.video.music.get(i).map(|m| m.uid),
            ItemRef::Text(i) => self.video.texts.get(i).map(|t| t.uid),
        }.unwrap_or(0);
        if self.is_uid_locked(uid) { return; }
        match r {
            ItemRef::V1(i) => {
                if let Some(c) = self.video.seq.get_mut(i) { Self::trim_video_clip(c, mode, dt, min_span); }
            }
            ItemRef::Video { track, index } => {
                if let Some(c) = self.video.extra_tracks.get_mut(track.wrapping_sub(1)).and_then(|t| t.get_mut(index)) {
                    let right = c.start + c.len();
                    Self::trim_video_clip(c, mode, dt, min_span);
                    if mode == TlDragMode::TrimIn {
                        // Trim-in keeps the right edge fixed; only `a` changes
                        // source in-point, so explicit `start` must move too.
                        c.start = (right - c.len()).max(0.0);
                    }
                }
            }
            ItemRef::Overlay(i) => {
                if let Some(o) = self.video.overlays.get_mut(i) {
                    match mode {
                        TlDragMode::TrimIn => {
                            let d = Self::clamp_trim_in(dt, o.start, o.dur, min_span);
                            o.start += d; o.dur -= d;
                        }
                        TlDragMode::TrimOut => { o.dur = (o.dur + dt).max(min_span); }
                        _ => {}
                    }
                }
            }
            ItemRef::Music(i) => {
                if let Some(m) = self.video.music.get_mut(i) {
                    match mode {
                        TlDragMode::TrimIn => {
                            let d = Self::clamp_trim_in(dt, m.start, m.dur, min_span);
                            m.start += d; m.dur -= d;
                        }
                        TlDragMode::TrimOut => { m.dur = (m.dur + dt).max(min_span); }
                        _ => {}
                    }
                }
            }
            ItemRef::Text(i) => {
                let timeline_end = self.timeline_end();
                if let Some(t) = self.video.texts.get_mut(i) {
                    let to_end = t.b > 1e8;
                    let right = if to_end { timeline_end } else { t.b };
                    match mode {
                        TlDragMode::TrimIn => {
                            // An open-ended title keeps following the timeline:
                            // never materialise its `b > 1e8` sentinel on trim-in.
                            let d = Self::clamp_trim_in(dt, t.a, right - t.a, min_span);
                            t.a += d;
                        }
                        TlDragMode::TrimOut => {
                            // Only an explicit out-trim converts it to a fixed clip.
                            t.b = (right + dt).max(t.a + min_span);
                        }
                        _ => {}
                    }
                }
            }
        }
        self.video.dirty = true;
        self.project_dirty = true;
    }

    /// Clamp a trim-in delta so a short clip never moves backwards and a
    /// trim never collapses the clip below `MIN_CLIP`.
    fn clamp_trim_in(dt: f32, start: f32, _dur: f32, min_span: f32) -> f32 {
        let trimmable = (_dur - min_span).max(0.0);
        // Positive dt trims the in-point inward: never let a sub-MIN_CLIP clip
        // wrap that into a negative delta and move left. Negative dt extends
        // left and is only limited by the zero timeline boundary.
        if dt >= 0.0 { dt.min(trimmable) } else { dt.max(-start) }
    }

    fn trim_video_clip(c: &mut VideoClip, mode: TlDragMode, dt: f32, min_span: f32) {
        let src_sec = c.dur / c.speed.max(0.01);
        let df = dt / src_sec.max(0.001);
        let min_frac = min_span / src_sec.max(0.001);
        match mode {
            TlDragMode::TrimIn => {
                let max_a = c.b - min_frac;
                // A clip already shorter than MIN_CLIP must not snap backwards.
                if max_a > 0.0 { c.a = (c.a + df).clamp(0.0, max_a.max(c.a)); }
            }
            TlDragMode::TrimOut => {
                let min_b = (c.a + min_frac).min(1.0);
                c.b = (c.b + df).clamp(min_b, 1.0);
            }
            _ => {}
        }
    }

    fn slip_item(&mut self, r: ItemRef, dt: f32) {
        let uid = match r {
            ItemRef::V1(i) => self.video.seq.get(i).map(|c| c.uid),
            ItemRef::Video { track, index } => self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)).map(|c| c.uid),
            _ => None,
        }.unwrap_or(0);
        if self.is_uid_locked(uid) { return; }
        let edit = match r {
            ItemRef::V1(i) => self.video.seq.get(i).map(|c| (c.a, c.b, c.dur / c.speed.max(0.01))),
            ItemRef::Video { track, index } => self.video.extra_tracks.get(track.wrapping_sub(1))
                .and_then(|t| t.get(index)).map(|c| (c.a, c.b, c.dur / c.speed.max(0.01))),
            _ => None,
        };
        if let Some((a, b, src)) = edit {
            let df = dt / src.max(0.001);
            let span = b - a;
            let na = (a + df).clamp(0.0, 1.0 - span);
            let nb = na + span;
            match r {
                ItemRef::V1(i) => { if let Some(c) = self.video.seq.get_mut(i) { c.a = na; c.b = nb; } }
                ItemRef::Video { track, index } => {
                    if let Some(c) = self.video.extra_tracks.get_mut(track.wrapping_sub(1)).and_then(|t| t.get_mut(index)) { c.a = na; c.b = nb; }
                }
                _ => {}
            }
            self.video.status = format!("Slipped source in/out by {:.2}s", dt);
            self.video.dirty = true;
        }
    }

    fn split_at_playhead(&mut self) {
        let t = self.video.playhead;
        let uids = self.timeline_ui.selection.clone();
        if uids.is_empty() {
            self.video.status = "Select a clip to split, or use Razor + click.".into();
            return;
        }
        for uid in uids { if !self.is_uid_locked(uid) { self.split_item_at(uid, t); } }
    }

    fn split_item_at(&mut self, uid: u64, t: f32) {
        if self.is_uid_locked(uid) { return; }
        let (_, _, refs) = self.timeline_snapshot();
        let r = match refs.get(&uid) { Some(r) => *r, None => return };
        let (start, dur) = match self.item_bounds(r) { Some(v) => v, None => return };
        if t <= start + timeline::MIN_CLIP || t >= start + dur - timeline::MIN_CLIP { return; }
        if let ItemRef::V1(i) = r {
            if self.video.seq.get(i).map(|c| c.compound.is_some()).unwrap_or(false) { return; }
        }
        self.push_undo();
        let new_uid = fresh_clip_uid();
        match r {
            ItemRef::V1(i) => {
                let Some(c) = self.video.seq.get(i).cloned() else { return };
                let local = t - start;
                let src = c.a * c.dur + local * c.speed;
                let f = (src / c.dur.max(0.01)).clamp(c.a + 0.01, c.b - 0.01);
                let mut a = c.clone();
                a.b = f;
                let mut b = c;
                b.uid = new_uid;
                b.a = f;
                self.video.seq.splice(i..=i, vec![a, b]);
                if !self.video.sel.contains(&(i + 1)) { self.video.sel.push(i + 1); }
                self.video.sel.sort_unstable();
                self.video.video_stream = None;
            }
            ItemRef::Video { track, index } => {
                let Some(c) = self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|x| x.get(index)).cloned() else { return };
                let local = t - c.start;
                let src = c.a * c.dur + local * c.speed;
                let f = (src / c.dur.max(0.01)).clamp(c.a + 0.01, c.b - 0.01);
                let mut a = c.clone(); a.b = f;
                let mut b = c; b.uid = new_uid; b.a = f;
                if let Some(tr) = self.video.extra_tracks.get_mut(track - 1) {
                    tr.remove(index);
                    tr.splice(index..index, vec![a, b]);
                }
                self.video.extra_sel = Some(new_uid);
            }
            ItemRef::Overlay(i) => {
                if let Some(o) = self.video.overlays.get(i).cloned() {
                    let mut a = o.clone(); a.dur = (t - o.start).max(timeline::MIN_CLIP);
                    let mut b = o; b.uid = new_uid; b.start = t;
                    b.dur = (start + dur - t).max(timeline::MIN_CLIP);
                    self.video.overlays.remove(i);
                    self.video.overlays.splice(i..i, vec![a, b]);
                }
            }
            ItemRef::Music(i) => {
                if let Some(m) = self.video.music.get(i).cloned() {
                    let mut a = m.clone(); a.dur = t - m.start;
                    let mut b = m; b.uid = new_uid; b.start = t; b.dur = (start + dur - t).max(timeline::MIN_CLIP);
                    self.video.music.remove(i);
                    self.video.music.splice(i..i, vec![a, b]);
                }
            }
            ItemRef::Text(i) => {
                if let Some(x) = self.video.texts.get(i).cloned() {
                    let mut a = x.clone(); a.b = t;
                    let mut b = x; b.uid = new_uid; b.a = t;
                    self.video.texts.remove(i);
                    self.video.texts.splice(i..i, vec![a, b]);
                }
            }
        }
        // Keep the original selection and add the newly created right half.
        if !self.timeline_ui.selection.contains(&new_uid) { self.timeline_ui.selection.push(new_uid); }
        self.video.dirty = true;
        self.project_dirty = true;
        self.video.status = format!("Split at {}", timeline::format_tc(t, self.video.fps));
        self.sync_duration_to_clips();
    }

    /// Delete selected items. `ripple` pulls later items on the same track left
    /// by the removed duration (Premiere's Ripple Delete).
    fn delete_selected(&mut self, ripple: bool) {
        let (_, _, refs) = self.timeline_snapshot();
        let rs = self.selected_refs(&refs);
        if rs.is_empty() { return; }
        self.push_undo();
        let mut v1 = Vec::new();
        let mut extra: Vec<(usize, usize, f32, f32)> = Vec::new();
        let mut music: Vec<(usize, usize, f32, f32)> = Vec::new();
        let mut ov = Vec::new();
        let mut txt = Vec::new();
        for r in rs {
            match r {
                ItemRef::V1(i) => v1.push(i),
                ItemRef::Video { track, index } => {
                    if let Some((s, d)) = self.item_bounds(r) { extra.push((track, index, s, d)); }
                }
                ItemRef::Music(i) => {
                    let tr = self.video.music.get(i).map(|m| m.track).unwrap_or(0);
                    if let Some((s, d)) = self.item_bounds(r) { music.push((i, tr, s, d)); }
                }
                ItemRef::Overlay(i) => ov.push(i),
                ItemRef::Text(i) => txt.push(i),
            }
        }
        v1.sort_unstable(); v1.dedup();
        extra.sort_unstable_by(|a, b| b.1.cmp(&a.1));
        music.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        ov.sort_unstable(); ov.dedup();
        txt.sort_unstable(); txt.dedup();
        for &i in v1.iter().rev() { if i < self.video.seq.len() { self.video.seq.remove(i); } }
        for (track, index, s, d) in extra {
            if let Some(t) = self.video.extra_tracks.get_mut(track.wrapping_sub(1)) {
                if index < t.len() { t.remove(index); }
                if ripple {
                    for c in t.iter_mut() { if c.start > s + 0.001 { c.start = (c.start - d).max(0.0); } }
                }
            }
        }
        for (i, tr, s, d) in music {
            if i < self.video.music.len() { self.video.music.remove(i); }
            if ripple {
                for m in self.video.music.iter_mut() {
                    if m.track == tr && m.start > s + 0.001 { m.start = (m.start - d).max(0.0); }
                }
            }
        }
        for i in ov.into_iter().rev() { if i < self.video.overlays.len() { self.video.overlays.remove(i); } }
        for i in txt.into_iter().rev() { if i < self.video.texts.len() { self.video.texts.remove(i); } }
        self.timeline_ui.clear_selection();
        self.video.sel.clear();
        self.video.extra_sel = None;
        self.video.video_stream = None;
        self.video.dirty = true;
        self.project_dirty = true;
        self.video.status = if ripple { "Ripple deleted selected clip(s)".into() } else { "Lifted selected clip(s)".into() };
        self.sync_duration_to_clips();
    }

    fn duplicate_selected(&mut self) {
        let (_, _, refs) = self.timeline_snapshot();
        let rs = self.selected_refs(&refs);
        if rs.is_empty() { return; }
        self.push_undo();
        let mut new_sel = Vec::new();
        let mut rs = rs;
        rs.sort_unstable_by(|a, b| {
            let rank = |r: &ItemRef| match r {
                ItemRef::V1(i) => (*i as isize, 0),
                ItemRef::Video { index, .. } => (*index as isize, 1),
                ItemRef::Overlay(i) => (*i as isize, 2),
                ItemRef::Music(i) => (*i as isize, 3),
                ItemRef::Text(i) => (*i as isize, 4),
            };
            rank(b).cmp(&rank(a))
        });
        for r in rs {
            match r {
                ItemRef::V1(i) => {
                    if let Some(mut c) = self.video.seq.get(i).cloned() {
                        c.uid = fresh_clip_uid();
                        reassign_nested_uids(&mut c);
                        new_sel.push(c.uid);
                        self.video.seq.insert(i + 1, c);
                    }
                }
                ItemRef::Video { track, index } => {
                    if let Some(mut c) = self.video.extra_tracks.get(track.wrapping_sub(1)).and_then(|t| t.get(index)).cloned() {
                        c.uid = fresh_clip_uid();
                        reassign_nested_uids(&mut c);
                        c.start += c.len();
                        new_sel.push(c.uid);
                        if let Some(t) = self.video.extra_tracks.get_mut(track - 1) { t.push(c); }
                    }
                }
                ItemRef::Overlay(i) => {
                    if let Some(mut o) = self.video.overlays.get(i).cloned() {
                        o.uid = fresh_clip_uid(); o.start += o.dur;
                        new_sel.push(o.uid);
                        self.video.overlays.push(o);
                    }
                }
                ItemRef::Music(i) => {
                    if let Some(mut m) = self.video.music.get(i).cloned() {
                        m.uid = fresh_clip_uid(); m.start += m.dur;
                        new_sel.push(m.uid);
                        self.video.music.push(m);
                    }
                }
                ItemRef::Text(i) => {
                    if let Some(mut t) = self.video.texts.get(i).cloned() {
                        t.uid = fresh_clip_uid();
                        if t.b <= 1e8 {
                            let d = (t.b - t.a).max(timeline::MIN_CLIP);
                            t.a += d; t.b = t.a + d;
                        }
                        // `b > 1e8` stays open-ended: the duplicate follows the
                        // timeline end just like the original.
                        new_sel.push(t.uid);
                        self.video.texts.push(t);
                    }
                }
            }
        }
        self.video.sel = self.video.seq.iter().enumerate()
            .filter(|(_, c)| new_sel.contains(&c.uid))
            .map(|(i, _)| i).collect();
        self.timeline_ui.set_selection(new_sel);
        self.video.dirty = true;
        self.video.status = "Duplicated selected clip(s)".into();
        self.project_dirty = true;
        self.sync_duration_to_clips();
    }

    fn nudge_selected(&mut self, dt: f32) {
        if dt.abs() <= 0.0001 || self.timeline_ui.selection.is_empty() { return; }
        let uids = self.timeline_ui.selection.clone();
        let (_, items, refs) = self.timeline_snapshot();
        let mutable: Vec<u64> = uids.iter().copied()
            .filter(|uid| !self.is_uid_locked(*uid))
            .filter(|uid| refs.contains_key(uid))
            .collect();
        if mutable.is_empty() { return; }
        self.push_undo();
        let moved_count = mutable.len();
        let first_audio = 2 + self.video.video_track_count();
        for uid in mutable {
            let hint = match refs.get(&uid) { Some(r) => *r, None => continue };
            let Some(r) = self.live_ref_for_uid(uid, hint) else { continue };
            let (lane, kind) = items.iter().find(|it| it.uid == uid)
                .map(|it| (it.track, it.kind)).unwrap_or((0, TrackKind::Video));
            if let Some((s, _)) = self.item_bounds(r) {
                self.move_item_to(r, (s + dt).max(0.0), lane, kind, first_audio, false);
            }
        }
        self.video.dirty = true;
        self.project_dirty = true;
        self.video.status = format!("Nudged {} clip(s) by {:.3}s", moved_count, dt);
        self.sync_duration_to_clips();
    }

    fn group_selected(&mut self) {
        let (_, _, refs) = self.timeline_snapshot();
        let mut idxs: Vec<usize> = self.timeline_ui.selection.iter()
            .filter(|u| !self.is_uid_locked(**u))
            .filter_map(|u| match refs.get(u) { Some(ItemRef::V1(i)) => Some(*i), _ => None })
            .collect();
        idxs.sort_unstable(); idxs.dedup();
        if idxs.len() < 2 { return; }
        self.push_undo();
        let mut dur = 0.0_f32;
        let mut nested = Vec::new();
        for &i in &idxs {
            if let Some(c) = self.video.seq.get(i) { dur += c.len(); nested.push(c.clone()); }
        }
        let at = idxs[0];
        for &i in idxs.iter().rev() { if i < self.video.seq.len() { self.video.seq.remove(i); } }
        self.video.cmp_n += 1;
        let mut c = VideoClip::new(format!("Compound {} ({} clips)", self.video.cmp_n, nested.len()), dur, None);
        c.compound = Some(nested);
        self.video.seq.insert(at, c.clone());
        self.timeline_ui.set_selection(vec![c.uid]);
        self.video.sel = vec![at];
        self.video.dirty = true;
        self.video.status = "Grouped selected clips (compound)".into();
        self.project_dirty = true;
    }

    fn ungroup_selected(&mut self) {
        let (_, _, refs) = self.timeline_snapshot();
        let target = self.timeline_ui.selection.iter()
            .filter(|u| !self.is_uid_locked(**u))
            .find_map(|u| match refs.get(u) { Some(ItemRef::V1(i)) if self.video.seq.get(*i).and_then(|c| c.compound.as_ref()).is_some() => Some(*i), _ => None });
        let Some(i) = target else { return };
        let has_clips = self.video.seq.get(i)
            .and_then(|c| c.compound.as_ref()).map(|v| !v.is_empty()).unwrap_or(false);
        if !has_clips { return; }
        self.push_undo();
        let clips = self.video.seq[i].compound.take().unwrap_or_default();
        let ids: Vec<u64> = clips.iter().map(|c| c.uid).collect();
        self.video.seq.splice(i..=i, clips);
        self.timeline_ui.set_selection(ids.clone());
        self.video.sel = (i..i + ids.len()).collect();
        self.video.dirty = true;
        self.video.status = format!("Ungrouped {} clip(s)", ids.len());
        self.project_dirty = true;
    }

    /// Type-aware addition at a timeline lane/time (used by media-bin drops).
    fn add_bin_item_to_timeline_at(&mut self, name: &str, path: &std::path::Path, dur: f32, lane: usize, time: f32) {
        self.push_undo();
        self.project_dirty = true;
        let (tracks, _, _) = self.timeline_snapshot();
        let kind = tracks.get(lane).map(|t| t.header.kind).unwrap_or(TrackKind::Video);
        let nv = self.video.video_track_count();
        let first_audio = nv + 2;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let is_audio = matches!(ext.as_str(), "wav" | "mp3" | "flac" | "ogg" | "oga" | "m4a" | "aac");
        if is_audio {
            let track = if kind == TrackKind::Audio && lane >= first_audio { lane - first_audio } else { 0 };
            self.video.music.push(MusicClip {
                uid: fresh_clip_uid(), nm: name.to_string(), dur: dur.max(0.5),
                start: time.max(0.0), vol: 80.0,
            speed: 1.0, track,
                path: Some(path.to_path_buf()),
            });
            if let Ok((l, r, sr)) = media_engine::decode_audio_stereo(path) {
                let n = l.len().min(r.len());
                let mut inter = Vec::with_capacity(n * 2);
                for i in 0..n { inter.push(l[i]); inter.push(r[i]); }
                self.audio.samples = inter;
                self.audio.sample_rate = sr;
                self.audio.channels = 2;
                self.audio.duration = n as f32 / sr.max(1) as f32;
                self.audio.filename = name.to_string();
                self.audio.loaded = true;
                self.audio.is_demo = false;
                self.plugins.set_sample_rate(sr);
                self.reload_playback_buffer();
            }
            self.video.status = format!("Added {} to A{} at {:.1}s", name, track + 2, time);
            return;
        }

        if kind == TrackKind::Overlay {
            self.video.overlays.push(OverlayClip {
                uid: fresh_clip_uid(),
                nm: name.to_string(), dur: dur.max(0.5), start: time.max(0.0),
                x: 75.0, y: 75.0, s: 32.0, o: 100.0, path: Some(path.to_path_buf()),
            });
            self.video.status = format!("Added {} to Overlay at {:.1}s", name, time);
            return;
        }

        let mut clip = VideoClip::new(name.to_string(), dur.max(0.5), Some(path.to_path_buf()));
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif") { clip.dur = 5.0; }
        let vt = if kind == TrackKind::Video && lane > 0 { lane } else { 0 };
        if vt == 0 {
            clip.start = self.video.seq.iter().map(|c| c.len()).sum();
            let uid = clip.uid;
            let mut pos = self.video.seq.len();
            let mut acc = 0.0_f32;
            for (i, c) in self.video.seq.iter().enumerate() {
                if time < acc + c.len() * 0.5 { pos = i; break; }
                acc += c.len();
            }
            self.video.seq.insert(pos, clip);
            self.timeline_ui.set_selection(vec![uid]);
        } else {
            clip.track = vt;
            clip.start = time.max(0.0);
            let uid = clip.uid;
            self.ensure_video_lane(vt);
            self.video.extra_tracks[vt - 1].push(clip);
            self.timeline_ui.set_selection(vec![uid]);
        }
        self.video.media_path = Some(path.to_path_buf());
        self.video.video_stream = None;
        self.video.status = format!("Added {} to V{} at {:.1}s", name, vt + 1, time);
    }
}

// ===========================================================================
// Audio mode
// ===========================================================================
impl AudioState {
    /// Snap a time to the musical grid (1/8 note by default at 4/4).
    fn snap_time(&self, t: f32) -> f32 {
        if !self.snap_enabled { return t; }
        let beat = 60.0 / self.tempo_bpm.max(1) as f32;
        let step = (beat * 4.0 / self.time_sig_den.max(1) as f32).max(0.001);
        (t / step).round() * step
    }

    fn tick(&mut self, dt: f32, engine: &realtime_av::RealtimeAudioEngine) {
        if self.is_playing {
            let engine_time = engine.current_time_seconds() as f32;
            self.playhead = if engine.is_playing() || engine_time > self.playhead {
                engine_time.min(self.duration)
            } else {
                (self.playhead + dt).min(self.duration)
            };
            if self.playhead >= self.duration {
                self.playhead = self.duration;
                self.is_playing = false;
            }
        }
        // `processing`/`done` are set by real render calls, not fake progress.
    }


    fn start_audio_fx_load(&mut self, path: std::path::PathBuf) {
        if self.fx_loading { return; }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("audio").to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        self.fx_rx = Some(rx);
        self.fx_loading = true;
        self.fx_paused = false;
        self.fx_cancel_requested = false;
        self.fx_loading_status = format!("Loading {}…", name);
        std::thread::spawn(move || {
            let result = match media_engine::decode_audio_stereo(&path) {
                Ok((l, r, sr)) => {
                    let n = l.len().min(r.len());
                    let mut samples = Vec::with_capacity(n * 2);
                    for i in 0..n { samples.push(l[i]); samples.push(r[i]); }
                    let duration = (n as f32 / sr.max(1) as f32).max(0.1);
                    Ok(AudioFxLoad { name, path, samples, sample_rate: sr, duration })
                }
                Err(e) => Err(e),
            };
            let _ = tx.send(result);
        });
    }

    fn cancel_audio_fx_loading(&mut self) {
        self.fx_cancel_requested = true;
        self.fx_loading = false;
        self.fx_rx = None;
        self.fx_loading_status = "Audio FX loading cancelled.".into();
    }

    fn pump_audio_fx(&mut self, music: &mut Vec<MusicClip>, engine: &realtime_av::RealtimeAudioEngine, plugins: &mut PluginChain) {
        if !self.fx_loading || self.fx_paused { return; }
        let Some(rx) = &self.fx_rx else { return };
        match rx.try_recv() {
            Ok(result) => {
                self.fx_loading = false;
                self.fx_rx = None;
                if self.fx_cancel_requested {
                    self.fx_cancel_requested = false;
                    self.fx_loading_status = "Audio FX loading cancelled.".into();
                    return;
                }
                match result {
                    Ok(load) => {
                        let n = load.samples.len() / 2;
                        let mut left = Vec::with_capacity(n);
                        let mut right = Vec::with_capacity(n);
                        for i in 0..n { left.push(load.samples[i * 2]); right.push(load.samples[i * 2 + 1]); }
                        self.samples = load.samples;
                        self.sample_rate = load.sample_rate;
                        self.channels = 2;
                        self.duration = load.duration;
                        self.sel_start = 0.0;
                        self.sel_end = load.duration;
                        self.filename = load.name.clone();
                        self.loaded = true;
                        self.is_demo = false;
                        self.playhead = 0.0;
                        plugins.set_sample_rate(load.sample_rate);
                        engine.load_stereo_buffer(left, right, load.sample_rate);
                        engine.seek_seconds(0.0);
                        if !music.iter().any(|m| m.path.as_deref() == Some(load.path.as_path())) {
                            music.push(MusicClip {
                                uid: fresh_clip_uid(), nm: load.name.clone(), dur: load.duration,
                                start: 0.0, vol: 80.0,
            speed: 1.0, track: 0, path: Some(load.path.clone()),
                            });
                        }
                        self.fx_loading_status = format!("Loaded {} ({:.2}s, {} Hz)", load.name, load.duration, load.sample_rate);
                        self.status = self.fx_loading_status.clone();
                    }
                    Err(e) => { self.fx_loading_status = format!("Audio FX load failed: {e}"); }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.fx_loading = false; self.fx_rx = None; self.fx_loading_status = "Audio FX loading stopped.".into();
            }
        }
    }

    fn render_rack(&mut self, ui: &mut Ui, ctx: &egui::Context, plugins: &mut PluginChain, a1_mute: &mut bool, music: &mut Vec<MusicClip>, engine: &realtime_av::RealtimeAudioEngine, seek_out: &mut Option<f32>) {
        self.pump_audio_fx(music, engine, plugins);
        if self.fx_loading { ctx.request_repaint(); }
        // Same dark Grain palette as every other dock. The Audio FX rack must
        // never restyle the workspace into a separate light "audio editor".
        let aud_bar_bg = PANEL2;
        let aud_panel_bg = PANEL;
        let aud_btn_bg = TBBG;
        let aud_btn_border = LINE;
        let aud_dark_txt = INK;
        let aud_sub_txt = SUB;
        let aud_canvas_bg = TLBG;
        let aud_clip_bg = CLIP_A;
        let aud_wave_pk = Color32::from_rgba_unmultiplied(255, 255, 255, 125);
        let aud_wave_rms = ACCENT2;
        let aud_lcd_bg = TLBG;

        ui.vertical(|ui| {
            // 1. TOP AUDACITY TRANSPORT & TOOL DOCK
            egui::Frame::none()
                .fill(aud_bar_bg)
                .stroke(Stroke::new(1.0_f32, aud_btn_border))
                .inner_margin(egui::Margin::symmetric(6.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        // Transport buttons: Pause, Play, Stop, Skip Start, Skip End, Record, Loop
                        let pause_btn = egui::Button::new(RichText::new("❚❚").color(aud_dark_txt).size(12.0))
                            .fill(if !self.is_playing && self.playhead > 0.0 { Color32::from_rgb(0xd0, 0xd8, 0xe8) } else { aud_btn_bg })
                            .stroke(Stroke::new(1.0_f32, aud_btn_border))
                            .min_size(vec2(26.0, 24.0));
                        if ui.add(pause_btn).on_hover_text("Pause").clicked() {
                            self.is_playing = false;
                            engine.pause();
                        }

                        let play_btn = egui::Button::new(RichText::new("▶").color(Color32::from_rgb(0x1f, 0x7a, 0x3a)).size(13.0))
                            .fill(if self.is_playing { Color32::from_rgb(0xc8, 0xeb, 0xd2) } else { aud_btn_bg })
                            .stroke(Stroke::new(1.0_f32, aud_btn_border))
                            .min_size(vec2(26.0, 24.0));
                        if ui.add(play_btn).on_hover_text("Play (Space)").clicked() {
                            if self.playhead >= self.duration { self.playhead = 0.0; }
                            self.is_playing = true;
                            engine.play_from_seconds(self.playhead as f64);
                        }

                        let stop_btn = egui::Button::new(RichText::new("⏹").color(aud_sub_txt).size(12.0))
                            .fill(aud_btn_bg)
                            .stroke(Stroke::new(1.0_f32, aud_btn_border))
                            .min_size(vec2(26.0, 24.0));
                        if ui.add(stop_btn).on_hover_text("Stop").clicked() {
                            self.is_playing = false;
                            self.playhead = 0.0;
                            engine.pause();
                            engine.seek_seconds(0.0);
                        }

                        if ui.add(egui::Button::new(RichText::new("⏮").color(aud_dark_txt).size(11.0)).fill(aud_btn_bg).stroke(Stroke::new(1.0_f32, aud_btn_border)).min_size(vec2(24.0, 24.0))).on_hover_text("Skip to Start").clicked() {
                            self.playhead = 0.0;
                            engine.seek_seconds(0.0);
                        }
                        if ui.add(egui::Button::new(RichText::new("⏭").color(aud_dark_txt).size(11.0)).fill(aud_btn_bg).stroke(Stroke::new(1.0_f32, aud_btn_border)).min_size(vec2(24.0, 24.0))).on_hover_text("Skip to End").clicked() {
                            self.playhead = self.duration;
                            engine.seek_seconds(self.duration as f64);
                        }

                        let rec_btn = egui::Button::new(RichText::new("⏺").color(Color32::from_rgb(0xd6, 0x28, 0x28)).size(13.0))
                            .fill(aud_btn_bg)
                            .stroke(Stroke::new(1.0_f32, aud_btn_border))
                            .min_size(vec2(26.0, 24.0));
                        if ui.add(rec_btn).on_hover_text("Record").clicked() {
                            self.status = "Armed audio input — ready to record.".into();
                        }

                        ui.separator();

                        // Audacity Tool Palette (Selection I-beam, Envelope, Draw, Zoom, Multi)
                        for (idx, (glyph, tip)) in [
                            ("I", "Selection Tool (F1)"),
                            ("⬦", "Envelope Tool (F2)"),
                            ("✏", "Draw Tool (F3)"),
                            ("🔍", "Zoom Tool (F4)"),
                            ("✳", "Multi-Tool (F6)"),
                        ].iter().enumerate() {
                            let active = self.active_tool == idx as u8;
                            let b = egui::Button::new(RichText::new(*glyph).color(aud_dark_txt).size(11.0))
                                .fill(if active { Color32::from_rgb(0xc6, 0xd4, 0xf0) } else { aud_btn_bg })
                                .stroke(Stroke::new(1.0_f32, if active { ACCENT2 } else { aud_btn_border }))
                                .min_size(vec2(22.0, 24.0));
                            if ui.add(b).on_hover_text(*tip).clicked() {
                                self.active_tool = idx as u8;
                            }
                        }

                        ui.separator();

                        // Audio Setup / Open Audio / Export WAV buttons
                        if ui.add(egui::Button::new(RichText::new("🔊 Audio Setup").color(aud_dark_txt).size(10.5)).fill(aud_btn_bg).stroke(Stroke::new(1.0_f32, aud_btn_border)).min_size(vec2(82.0, 24.0))).clicked() {
                            if let Some(path) = media_engine::pick_file_dialog("Load Audio File into Audio FX") {
                                self.start_audio_fx_load(path);
                            }
                        }
                        if self.fx_loading {
                            ui.spinner();
                            ui.label(RichText::new(if self.fx_paused { "Paused" } else { &self.fx_loading_status }).color(aud_sub_txt).size(11.0));
                            if ui.small_button(if self.fx_paused { "Resume" } else { "Pause" }).clicked() { self.fx_paused = !self.fx_paused; }
                            if ui.small_button("Cancel").clicked() { self.cancel_audio_fx_loading(); }
                        } else if !self.fx_loading_status.is_empty() {
                            ui.label(RichText::new(&self.fx_loading_status).color(aud_sub_txt).size(11.0));
                        }

                        if ui.add(egui::Button::new(RichText::new("⬆ Share / Export").color(aud_dark_txt).size(10.5)).fill(aud_btn_bg).stroke(Stroke::new(1.0_f32, aud_btn_border)).min_size(vec2(88.0, 24.0))).clicked() {
                            let out_path = media_engine::default_export_path("grain_audio_export.wav");
                            let out_str = out_path.to_string_lossy().to_string();
                            match self.render_real(&out_str, plugins) {
                                Ok(notes) => {
                                    self.done = true;
                                    self.status = format!(
                                        "Exported WAV (non-destructive) → {}{}",
                                        out_str,
                                        if notes.is_empty() { String::new() } else { format!(" · {}", notes.join(" · ")) }
                                    );
                                }
                                Err(e) => { self.done = false; self.status = format!("Export error: {e}"); }
                            }
                        }
                    });

                    // Audacity Playback & Recording Level Meter strip (-54 dB .. 0 dB)
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("🔊 L/R").color(aud_dark_txt).size(11.0));
                        let (mrect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(40.0), 14.0), Sense::hover());
                        let mp = ui.painter();
                        mp.rect_filled(mrect, 2.0, TLBG);
                        mp.rect_stroke(mrect, 2.0, Stroke::new(1.0_f32, aud_btn_border));
                        // Compute current peak level around playhead
                        let peak = if !self.samples.is_empty() && self.is_playing {
                            let idx = ((self.playhead / self.duration.max(0.01)) * self.samples.len() as f32) as usize;
                            let s0 = idx.saturating_sub(256).min(self.samples.len());
                            let s1 = (idx + 256).min(self.samples.len());
                            self.samples[s0..s1].iter().fold(0.0_f32, |acc, &v| acc.max(v.abs())).min(1.0)
                        } else {
                            0.0
                        };
                        if peak > 0.001 {
                            let fill_w = mrect.width() * peak;
                            let mcol = if peak > 0.9 { Color32::from_rgb(0xd9, 0x38, 0x38) } else if peak > 0.7 { Color32::from_rgb(0xe6, 0xb8, 0x00) } else { Color32::from_rgb(0x3b, 0xb5, 0x4a) };
                            mp.rect_filled(Rect::from_min_size(mrect.min + vec2(1.0, 1.0), vec2((fill_w - 2.0).max(0.0), mrect.height() - 2.0)), 1.0, mcol);
                        }
                        for (db_lbl, frac) in [("-54", 0.05), ("-42", 0.22), ("-30", 0.40), ("-18", 0.62), ("-12", 0.75), ("-6", 0.88), ("0", 0.98)] {
                            let tx = mrect.left() + mrect.width() * frac;
                            mp.text(pos2(tx, mrect.center().y), egui::Align2::CENTER_CENTER, db_lbl, FontId::monospace(10.0), aud_sub_txt);
                        }
                    });
                });

            // 2. AUDACITY TIMELINE RULER (1.0, 1.2, 1.3, 1.4, 2.0 ...)
            let left_ctrl_w = 136.0;
            let ruler_h = 18.0;
            let track_h = 128.0;
            let total_track_w = ui.available_width().max(left_ctrl_w + 40.0);
            let wave_w = (total_track_w - left_ctrl_w).max(40.0);

            let (ruler_area, ruler_resp) = ui.allocate_exact_size(vec2(total_track_w, ruler_h), Sense::click_and_drag());
            {
                let rp = ui.painter();
                rp.rect_filled(ruler_area, 0.0, aud_panel_bg);
                rp.rect_stroke(ruler_area, 0.0, Stroke::new(1.0_f32, aud_btn_border));
                rp.text(pos2(ruler_area.left() + 8.0, ruler_area.center().y), egui::Align2::LEFT_CENTER, "⚙", FontId::proportional(11.0), aud_sub_txt);
                let wave_left = ruler_area.left() + left_ctrl_w;
                let ticks = 8;
                for i in 0..=ticks {
                    let frac = i as f32 / ticks as f32;
                    let tx = wave_left + frac * wave_w;
                    let t_val = frac * self.duration.max(1.0);
                    rp.line_segment([pos2(tx, ruler_area.bottom() - 5.0), pos2(tx, ruler_area.bottom())], Stroke::new(1.0_f32, aud_dark_txt));
                    rp.text(pos2(tx + 2.0, ruler_area.center().y), egui::Align2::LEFT_CENTER, format!("{:.1}", t_val), FontId::monospace(10.0), aud_dark_txt);
                }
                if ruler_resp.clicked() || ruler_resp.dragged() || ruler_resp.drag_released() {
                    if let Some(pos) = ruler_resp.interact_pointer_pos() {
                        let t = ((pos.x - wave_left) / wave_w).clamp(0.0, 1.0) * self.duration;
                        self.playhead = t;
                        *seek_out = Some(t);
                    }
                }
            }

            // 3. AUDACITY TRACK CONTROL PANEL (LEFT) + PERIWINKLE BLUE WAVEFORM CLIP (RIGHT)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let (tbox, _) = ui.allocate_exact_size(vec2(left_ctrl_w, track_h), Sense::hover());
                let tp = ui.painter();
                tp.rect_filled(tbox, 0.0, aud_panel_bg);
                tp.rect_stroke(tbox, 0.0, Stroke::new(1.0_f32, aud_btn_border));
                // Track Title Header: "× Audio 1"
                tp.text(pos2(tbox.left() + 6.0, tbox.top() + 11.0), egui::Align2::LEFT_CENTER, format!("×  {}", self.filename), FontId::proportional(10.5), aud_dark_txt);
                // Vertical amplitude scale on right edge of track header (1.0, 0.5, 0.0, -0.5, -1.0)
                let scale_x = tbox.right() - 4.0;
                for (lbl, fy) in [("1.0", 0.08), ("0.5", 0.28), ("0.0", 0.50), ("-0.5", 0.72), ("-1.0", 0.92)] {
                    tp.text(pos2(scale_x, tbox.top() + track_h * fy), egui::Align2::RIGHT_CENTER, lbl, FontId::monospace(10.0), aud_dark_txt);
                }

                // Interactive Mute / Solo / Effects / Gain / Pan widgets inside left track panel
                let inner_ctrl = Rect::from_min_size(pos2(tbox.left() + 6.0, tbox.top() + 22.0), vec2(left_ctrl_w - 30.0, track_h - 26.0));
                ui.allocate_ui_at_rect(inner_ctrl, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                        ui.horizontal(|ui| {
                            let m_btn = egui::Button::new(RichText::new("Mute").color(if self.mute { Color32::WHITE } else { aud_dark_txt }).size(11.0))
                                .fill(if self.mute { ACCENT2 } else { aud_btn_bg })
                                .stroke(Stroke::new(1.0_f32, aud_btn_border))
                                .min_size(vec2(44.0, 18.0));
                            if ui.add(m_btn).clicked() {
                                self.mute = !self.mute;
                                *a1_mute = self.mute;
                            }

                            let s_btn = egui::Button::new(RichText::new("Solo").color(if self.solo { Color32::BLACK } else { aud_dark_txt }).size(11.0))
                                .fill(if self.solo { AMBER } else { aud_btn_bg })
                                .stroke(Stroke::new(1.0_f32, aud_btn_border))
                                .min_size(vec2(44.0, 18.0));
                            if ui.add(s_btn).clicked() { self.solo = !self.solo; }
                        });

                        let fx_btn = egui::Button::new(RichText::new("Effects").color(aud_dark_txt).size(11.0))
                            .fill(if self.audio_fx_popup_open { ACCENT2 } else { aud_btn_bg })
                            .stroke(Stroke::new(1.0_f32, aud_btn_border))
                            .min_size(vec2(92.0, 18.0));
                        if ui.add(fx_btn).on_hover_text("Open Audio FX in a new window").clicked() {
                            self.audio_fx_popup_open = !self.audio_fx_popup_open;
                            self.status = format!("Active DSP: {}", self.fx_tab.label());
                        }

                        ui.horizontal(|ui| {
                            ui.label(RichText::new("−").color(aud_sub_txt).size(11.0));
                            ui.add(Slider::new(&mut self.track_gain_db, -24.0..=24.0).show_value(false));
                            ui.label(RichText::new("+").color(aud_sub_txt).size(11.0));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("L").color(aud_sub_txt).size(10.0));
                            ui.add(Slider::new(&mut self.track_pan, -1.0..=1.0).show_value(false));
                            ui.label(RichText::new("R").color(aud_sub_txt).size(10.0));
                        });
                    });
                });

                // Right Waveform Track Area
                let (wrect, wresp) = ui.allocate_exact_size(vec2(wave_w, track_h), Sense::click_and_drag());
                let wp = ui.painter();
                wp.rect_filled(wrect, 0.0, aud_canvas_bg);

                // Audacity Clip Box with light top title bar ("Audio 1.1") + periwinkle blue body
                let title_h = 16.0;
                let clip_rect = wrect.shrink2(vec2(1.0, 2.0));
                let title_rect = Rect::from_min_size(clip_rect.min, vec2(clip_rect.width(), title_h));
                let body_rect = Rect::from_min_max(pos2(clip_rect.left(), title_rect.bottom()), clip_rect.max);

                wp.rect_filled(title_rect, 0.0, PANEL2);
                wp.text(pos2(title_rect.left() + 5.0, title_rect.center().y), egui::Align2::LEFT_CENTER, format!("{} · 1.1", self.filename), FontId::proportional(11.0), aud_dark_txt);
                wp.rect_filled(body_rect, 0.0, if self.mute { Color32::from_gray(52) } else { aud_clip_bg });

                // Selection highlight overlay
                let dur = self.duration.max(0.01);
                let s0_frac = (self.sel_start / dur).clamp(0.0, 1.0);
                let s1_frac = (self.sel_end / dur).clamp(0.0, 1.0);
                if (s1_frac - s0_frac).abs() > 0.002 {
                    let sx0 = body_rect.left() + s0_frac.min(s1_frac) * body_rect.width();
                    let sx1 = body_rect.left() + s0_frac.max(s1_frac) * body_rect.width();
                    wp.rect_filled(
                        Rect::from_min_max(pos2(sx0, body_rect.top()), pos2(sx1, body_rect.bottom())),
                        0.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                    );
                }

                // 0.0 center line
                let mid = body_rect.center().y;
                wp.line_segment([pos2(body_rect.left(), mid), pos2(body_rect.right(), mid)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 24, 50, 120)));

                // Render Audacity dual-tone peak + RMS waveform
                let n = self.samples.len();
                let gain_lin = if self.mute { 0.0 } else { 10.0_f32.powf(self.track_gain_db / 20.0) };
                if n > 0 {
                    let cols = body_rect.width().max(1.0) as usize;
                    let step = (n / cols).max(1);
                    let h_half = body_rect.height() * 0.46;
                    for x in 0..cols {
                        let mut mn = 0.0_f32;
                        let mut mx = 0.0_f32;
                        let mut sq_sum = 0.0_f32;
                        let mut cnt = 0usize;
                        let base = x * step;
                        for j in 0..step {
                            if base + j < n {
                                let s = (self.samples[base + j] * gain_lin).clamp(-1.0, 1.0);
                                if s < mn { mn = s; }
                                if s > mx { mx = s; }
                                sq_sum += s * s;
                                cnt += 1;
                            }
                        }
                        let rms = if cnt > 0 { (sq_sum / cnt as f32).sqrt() } else { 0.0 };
                        let xpix = body_rect.left() + x as f32;
                        let y_top = mid - mx * h_half;
                        let y_bot = mid - mn * h_half;
                        wp.rect_filled(Rect::from_min_max(pos2(xpix, y_top), pos2(xpix + 1.0, y_bot.max(y_top + 1.0))), 0.0, aud_wave_pk);
                        let r_top = mid - rms * h_half;
                        let r_bot = mid + rms * h_half;
                        wp.rect_filled(Rect::from_min_max(pos2(xpix, r_top), pos2(xpix + 1.0, r_bot.max(r_top + 1.0))), 0.0, aud_wave_rms);
                    }
                }

                // Playhead cursor
                let phx = body_rect.left() + (self.playhead / dur).clamp(0.0, 1.0) * body_rect.width();
                wp.line_segment([pos2(phx, wrect.top()), pos2(phx, wrect.bottom())], Stroke::new(1.5_f32, Color32::WHITE));

                if wresp.clicked() {
                    if let Some(pos) = wresp.interact_pointer_pos() {
                        let t = self.snap_time(((pos.x - body_rect.left()) / body_rect.width()).clamp(0.0, 1.0) * dur);
                        self.playhead = t;
                        *seek_out = Some(t);
                        match self.active_tool {
                            0 | 4 => { self.sel_start = t; self.sel_end = t; }
                            1 => self.status = format!("Envelope point at {:.3}s — use the DSP tabs for automation.", t),
                            2 => self.status = format!("Draw tool at {:.3}s — sample painting is available in the Audio FX rack.", t),
                            3 => self.status = format!("Zoom tool anchored at {:.3}s — timeline zoom lives below.", t),
                            _ => {}
                        }
                    }
                }
                if wresp.dragged() {
                    if let Some(pos) = wresp.interact_pointer_pos() {
                        let t = self.snap_time(((pos.x - body_rect.left()) / body_rect.width()).clamp(0.0, 1.0) * dur);
                        self.playhead = t;
                        *seek_out = Some(t);
                        if matches!(self.active_tool, 0 | 4) {
                            self.sel_end = t;
                        }
                    }
                }
            });

            // 4. BOTTOM AUDACITY TRANSPORT & SELECTION COUNTER BAR
            egui::Frame::none()
                .fill(aud_bar_bg)
                .stroke(Stroke::new(1.0_f32, aud_btn_border))
                .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
                        ui.label(RichText::new(format!("Tempo: {} BPM", self.tempo_bpm)).color(aud_dark_txt).size(11.0));
                        ui.label(RichText::new(format!("Sig: {}/{}", self.time_sig_num, self.time_sig_den)).color(aud_dark_txt).size(11.0));
                        ui.checkbox(&mut self.snap_enabled, RichText::new("Snap").color(aud_dark_txt).size(11.0));

                        // Digital LCD Audio Position Readout
                        let lcd_txt = format!("{} / {}", fmt_tc(self.playhead), fmt_tc(self.duration));
                        egui::Frame::none()
                            .fill(aud_lcd_bg)
                            .rounding(Rounding::same(3.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(lcd_txt).color(Color32::from_rgb(0x88, 0xe0, 0xff)).font(FontId::monospace(10.0)));
                            });

                        let s_smp0 = (self.sel_start.min(self.sel_end) * self.sample_rate as f32) as u64;
                        let s_smp1 = (self.sel_start.max(self.sel_end) * self.sample_rate as f32) as u64;
                        ui.label(RichText::new(format!("Sel: {:09} – {:09} smp", s_smp0, s_smp1)).color(aud_sub_txt).font(FontId::monospace(11.0)));
                    });
                    ui.label(
                        RichText::new(if self.is_playing {
                            "Playing. Click and drag waveform to select audio."
                        } else {
                            "Stopped. Click and drag waveform to select audio."
                        })
                        .color(aud_sub_txt)
                        .size(11.0),
                    );
                });

            ui.add_space(6.0);

            // 5. GRAIN + BANANAV DSP FX RACK CONTROLS
            ui.horizontal_wrapped(|ui| {
                for &t in FxTab::ALL {
                    let active = self.fx_tab == t;
                    let btn = egui::Button::new(RichText::new(t.label()).color(if active { CLIP_TXT } else { SUB }).size(11.0))
                        .fill(if active { ACCENT } else { Color32::TRANSPARENT })
                        .stroke(if active { Stroke::NONE } else { Stroke::new(1.0_f32, LINE) })
                        .rounding(Rounding::same(12.0));
                    if ui.add(btn).clicked() { self.fx_tab = t; }
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(self.fx_tab.note()).color(SUB).size(10.0));
            ui.label(RichText::new(engine.status_message()).color(if engine.status_message().starts_with("CPAL audio ready") { ACCENT } else { SUB }).size(11.0));
            ui.add_space(4.0);

            let tech_opts = [
                (PitchTech::ElastiquePro, PitchTech::ElastiquePro.label()),
                (PitchTech::ElastiqueA17, PitchTech::ElastiqueA17.label()),
                (PitchTech::Fft, PitchTech::Fft.label()),
                (PitchTech::Wsola, PitchTech::Wsola.label()),
                (PitchTech::Rb, PitchTech::Rb.label()),
                (PitchTech::Bungee, PitchTech::Bungee.label()),
            ];
            match self.fx_tab {
                FxTab::Pitch => {
                    self.p_tech = select_row(ui, "Technique", self.p_tech, &tech_opts);
                    slider_row_f(ui, "Semitones", &mut self.p_amt, -24.0, 24.0, 0.01, |v| format!("{:+.2}", v));
                    self.fft_size = select_row_u32(ui, "FFT size", self.fft_size, &[512, 1024, 2048, 4096, 8192]);
                    slider_row_f(ui, "Formant / timbre", &mut self.fm_amt, -12.0, 12.0, 0.01, |v| format!("{:+.2}", v));
                    ui.checkbox(&mut self.fm_keep, "Preserve original formants");
                }
                FxTab::Time => {
                    self.t_tech = select_row(ui, "Technique", self.t_tech, &tech_opts);
                    slider_row_f(ui, "Duration factor", &mut self.t_amt, 0.4, 2.5, 0.01, |v| format!("{:.2}×", v));
                }
                FxTab::Vibrato => {
                    self.v_mode = select_row(ui, "Mode", self.v_mode, &[(VibMode::A, "a — pitch only"), (VibMode::B, "b — pitch + speed")]);
                    if self.v_mode == VibMode::A { self.v_tech = select_row(ui, "Technique", self.v_tech, &tech_opts); }
                    slider_row_f(ui, "Rate", &mut self.v_rate, 1.0, 12.0, 0.5, |v| format!("{:.1} Hz", v));
                    slider_row_f(ui, "Depth", &mut self.v_depth, 0.1, 4.0, 0.01, |v| format!("{:.2}", v));
                }
                FxTab::SpeedPitch => {
                    slider_row_f(ui, "Rate", &mut self.s_amt, 0.4, 2.5, 0.01, |v| format!("{:.2}×", v));
                    ui.checkbox(&mut self.s_sliding, "Sliding speed / pitch (Audacity)");
                    if self.s_sliding {
                        slider_row_f(ui, "Start rate", &mut self.s_start, 0.02, 4.0, 0.01, |v| format!("{:.2}×", v));
                        slider_row_f(ui, "End rate", &mut self.s_end, 0.02, 4.0, 0.01, |v| format!("{:.2}×", v));
                    }
                }
                FxTab::Bitcrush => {
                    slider_row_i(ui, "Bit depth", &mut self.b_bits, 1, 16, |v| format!("{}", v));
                    slider_row_i(ui, "Sample-rate divisor", &mut self.b_sr, 1, 40, |v| format!("{}", v));
                }
                FxTab::Vocoder => {
                    self.vc_wave = select_row(ui, "Carrier waveform", self.vc_wave, &[(VocWave::Saw, "Sawtooth"), (VocWave::Square, "Square"), (VocWave::Pulse, "Pulse"), (VocWave::Sine, "Sine")]);
                    slider_row_f(ui, "Carrier pitch", &mut self.vc_freq, 40.0, 440.0, 1.0, |v| format!("{:.0} Hz", v));
                    slider_row_i(ui, "Bands", &mut self.vc_bands, 4, 64, |v| format!("{}", v));
                }
                FxTab::Tremolo => {
                    self.tr_wave = select_row(ui, "Waveform", self.tr_wave, &[(TremWave::Sine, "Sine"), (TremWave::Triangle, "Triangle"), (TremWave::Square, "Square"), (TremWave::Saw, "Sawtooth"), (TremWave::Isaw, "Inverse saw"), (TremWave::Noise, "Noise"), (TremWave::Snoise, "Smooth noise")]);
                    slider_row_f(ui, "Rate", &mut self.tr_rate, 0.5, 20.0, 0.5, |v| format!("{:.1} Hz", v));
                    slider_row_f(ui, "Depth", &mut self.tr_depth, 0.0, 1.0, 0.05, |v| format!("{:.2}", v));
                }
                FxTab::Invert => {}
                FxTab::MultiPitch => {
                    self.mp_tech = select_row(ui, "Technique", self.mp_tech, &tech_opts);
                    let semis = [-12, -7, -5, -3, 0, 3, 5, 7, 12];
                    ui.horizontal_wrapped(|ui| {
                        for (i, s) in semis.iter().enumerate() { ui.checkbox(&mut self.mp_intervals[i], format!("{:+}", s)); }
                    });
                }
                FxTab::More => {
                    self.mf_type = select_row(ui, "Effect", self.mf_type, &[(MoreFx::Reverse, "Reverse"), (MoreFx::Echo, "Echo"), (MoreFx::Distortion, "Distortion")]);
                    if self.mf_type == MoreFx::Echo {
                        slider_row_f(ui, "Delay", &mut self.mf_delay, 10.0, 800.0, 1.0, |v| format!("{:.0} ms", v));
                        slider_row_f(ui, "Feedback", &mut self.mf_fb, 0.0, 0.95, 0.01, |v| format!("{:.2}", v));
                    }
                    if self.mf_type == MoreFx::Distortion {
                        slider_row_f(ui, "Drive", &mut self.mf_drive, 1.0, 20.0, 0.1, |v| format!("{:.1}", v));
                    }
                }
                FxTab::Studio => {
                    let opts: Vec<(StudioFx, String)> = [StudioFx::Wah, StudioFx::Flanger, StudioFx::Phaser, StudioFx::Chorus, StudioFx::Reverb, StudioFx::Fade, StudioFx::Normalize, StudioFx::Lowpass, StudioFx::Highpass, StudioFx::Ringmod, StudioFx::Autopan, StudioFx::Compressor, StudioFx::Gain, StudioFx::Bassboost, StudioFx::Telephone, StudioFx::Gate, StudioFx::Stutter, StudioFx::Vinyl, StudioFx::Octaver].iter().map(|&s| (s, s.label().to_string())).collect();
                    self.sf_type = select_row_owned(ui, "Effect", self.sf_type, &opts);
                    let f = self.sf_type.fields();
                    if f.modw { slider_row_f(ui, "Rate", &mut self.sf_rate, 0.1, 10.0, 0.1, |v| format!("{:.1} Hz", v)); slider_row_f(ui, "Depth", &mut self.sf_depth, 0.0, 1.0, 0.01, |v| format!("{:.2}", v)); }
                    if f.rev { slider_row_f(ui, "Decay", &mut self.sf_decay, 0.3, 6.0, 0.1, |v| format!("{:.1} s", v)); }
                    if f.fade { slider_row_f(ui, "Fade in", &mut self.sf_in, 0.0, 10.0, 0.1, |v| format!("{:.1} s", v)); slider_row_f(ui, "Fade out", &mut self.sf_out, 0.0, 10.0, 0.1, |v| format!("{:.1} s", v)); }
                    if f.mixw { slider_row_f(ui, "Mix", &mut self.sf_mix, 0.0, 1.0, 0.01, |v| format!("{:.2}", v)); }
                    if f.fcw { slider_row_f(ui, "Frequency", &mut self.sf_fc, 50.0, 12_000.0, 10.0, |v| format!("{:.0} Hz", v)); }
                    if f.gainw { slider_row_f(ui, "Gain", &mut self.sf_gain, -24.0, 24.0, 0.5, |v| format!("{:+.1} dB", v)); }
                }
            }

            ui.add_space(6.0);
            let run = ui.add(egui::Button::new(RichText::new(if self.processing { "Rendering…" } else { "Apply Effect & Render WAV" }).color(Color32::WHITE)).fill(ACCENT2).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 30.0)));
            if run.clicked() && !self.processing {
                self.processing = true;
                self.progress = 0.0;
                let out_path = media_engine::default_export_path("grain_audio_export.wav");
                let out_str = out_path.to_string_lossy().to_string();
                match self.render_real(&out_str, plugins) {
                    Ok(notes) => {
                        self.processing = false; self.done = true; self.progress = 1.0;
                        self.status = format!(
                            "Rendered DSP{} (non-destructive) → {}{}",
                            if plugins.active_count() > 0 { " + plug-ins" } else { "" },
                            out_str,
                            if notes.is_empty() { String::new() } else { format!(" · {}", notes.join(" · ")) }
                        );
                    }
                    Err(e) => {
                        self.processing = false; self.done = false;
                        self.status = format!("Render error: {e}");
                    }
                }
            }
            if !self.status.is_empty() {
                ui.add_space(3.0);
                ui.label(RichText::new(&self.status).color(ACCENT).size(10.0));
            }
            if plugins.active_count() > 0 {
                ui.add_space(2.0);
                ui.label(RichText::new(format!(
                    "{} plug-in slot(s) in the FX chain — Render/Export applies them in slot order.",
                    plugins.active_count()
                )).color(SUB).size(11.0));
            }
        });
        // NOTE: the Audio FX floating popup is rendered at the top level in
        // GrainApp::update (not here): a Window inside this rack's ScrollArea,
        // sharing the rack window's title/id, crashed egui.
    }

    fn render_audio_fx_popup(&mut self, ctx: &egui::Context, plugins: &mut PluginChain) {
        if !self.audio_fx_popup_open { return; }
        let mut open = true;
        let sz = self.audio_fx_popup_size;
        egui::Window::new("Audio FX").id(egui::Id::new("grain_audio_fx_popup"))
            .collapsible(true)
            .resizable(true)
            .drag_to_scroll(false)
            .scroll([false, true])
            .open(&mut open)
            .default_size(sz)
            .min_size(sz)
            .max_size(sz)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        crate::audio_fx_resize_grip(ui, &mut self.audio_fx_popup_size, crate::AUDIO_FX_POPUP_MAX);
                    });
                });
                ui.label(RichText::new("Audio FX · new window").color(INK).size(13.0));
                ui.label(RichText::new("Non-destructive DSP + VST2 / VST3 / AU chain").color(SUB).size(10.0));
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for &t in FxTab::ALL {
                        let active = self.fx_tab == t;
                        if ui.add(egui::Button::new(RichText::new(t.label()).color(if active { CLIP_TXT } else { SUB }).size(10.0))
                            .fill(if active { ACCENT } else { Color32::TRANSPARENT })
                            .stroke(Stroke::new(1.0_f32, LINE)).rounding(Rounding::same(3.0))).clicked() { self.fx_tab = t; }
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(self.fx_tab.note()).color(SUB).size(10.0));
                ui.separator();
                ui.label(RichText::new(format!("{} plug-in slot(s) active", plugins.active_count())).color(SUB).size(10.0));
                ui.add_space(4.0);
                if ui.add(egui::Button::new(RichText::new("Apply Effect & Render WAV").color(Color32::WHITE))
                    .fill(ACCENT2).rounding(Rounding::same(4.0)).min_size(vec2(ui.available_width(), 28.0))).clicked()
                {
                    let out_path = media_engine::default_export_path("grain_audio_export.wav");
                    let out_str = out_path.to_string_lossy().to_string();
                    match self.render_real(&out_str, plugins) {
                        Ok(notes) => { self.done = true; self.status = format!("Rendered → {}{}", out_str, if notes.is_empty() { String::new() } else { format!(" · {}", notes.join(" · ")) }); }
                        Err(e) => { self.done = false; self.status = format!("Render error: {e}"); }
                    }
                }
                if !self.status.is_empty() { ui.label(RichText::new(&self.status).color(ACCENT).size(10.0)); }
            });
        if !open { self.audio_fx_popup_open = false; }
    }

    fn to_lab(&self) -> AudioLabState {
        let mut st = AudioLabState::default();
        st.active_tab = match self.fx_tab {
            FxTab::Pitch => LabTab::PitchShift, FxTab::Time => LabTab::TimeStretch,
            FxTab::Vibrato => LabTab::Vibrato, FxTab::SpeedPitch => LabTab::SpeedPitch,
            FxTab::Bitcrush => LabTab::Bitcrush, FxTab::Vocoder => LabTab::Vocoder,
            FxTab::Tremolo => LabTab::Tremolo, FxTab::Invert => LabTab::Invert,
            FxTab::MultiPitch => LabTab::MultiPitch, FxTab::More => LabTab::MoreFx,
            FxTab::Studio => LabTab::StudioFx,
        };
        let tech = |p: PitchTech| match p {
            PitchTech::ElastiquePro => LabTech::ElastiquePro,
            PitchTech::ElastiqueA17 => LabTech::ElastiqueA17,
            PitchTech::Fft => LabTech::Fft,
            PitchTech::Wsola => LabTech::Wsola,
            PitchTech::Rb => LabTech::RubberbandRefined,
            PitchTech::Bungee => LabTech::Bungee,
        };
        st.pitch_tech = tech(self.p_tech);
        st.pitch_semitones = self.p_amt;
        st.fft_size = self.fft_size as usize;
        st.formant_semitones = self.fm_amt;
        st.formant_keep = self.fm_keep;
        st.time_tech = tech(self.t_tech);
        st.time_factor = self.t_amt;
        st.vibrato_pitch_only = self.v_mode == VibMode::A;
        st.vibrato_tech = tech(self.v_tech);
        st.vibrato_rate = self.v_rate;
        st.vibrato_depth = self.v_depth;
        st.speed_pitch_rate = self.s_amt;
        st.speed_pitch_start = self.s_start;
        st.speed_pitch_end = self.s_end;
        st.speed_pitch_sliding = self.s_sliding;
        st.bit_depth = self.b_bits.clamp(1, 16) as u8;
        st.sr_divisor = self.b_sr.max(1) as u32;
        st.vocoder_wave = match self.vc_wave { VocWave::Saw => CarrierWave::Saw, VocWave::Square => CarrierWave::Square, VocWave::Pulse => CarrierWave::Pulse, VocWave::Sine => CarrierWave::Sine };
        st.vocoder_freq = self.vc_freq;
        st.vocoder_bands = self.vc_bands.max(1) as usize;
        st.tremolo_wave = match self.tr_wave { TremWave::Sine => LabTrem::Sine, TremWave::Triangle => LabTrem::Triangle, TremWave::Square => LabTrem::Square, TremWave::Saw => LabTrem::Saw, TremWave::Isaw => LabTrem::InvSaw, TremWave::Noise => LabTrem::Noise, TremWave::Snoise => LabTrem::SmoothNoise };
        st.tremolo_rate = self.tr_rate;
        st.tremolo_depth = self.tr_depth;
        st.mp_tech = tech(self.mp_tech);
        st.mp_intervals = self.mp_intervals;
        st.more_type = match self.mf_type { MoreFx::Reverse => LabMore::Reverse, MoreFx::Echo => LabMore::Echo, MoreFx::Distortion => LabMore::Distortion };
        st.echo_delay_ms = self.mf_delay;
        st.echo_feedback = self.mf_fb;
        st.dist_drive = self.mf_drive;
        st.studio_type = match self.sf_type {
            StudioFx::Wah => LabStudio::Wah, StudioFx::Flanger => LabStudio::Flanger, StudioFx::Phaser => LabStudio::Phaser,
            StudioFx::Chorus => LabStudio::Chorus, StudioFx::Reverb => LabStudio::Reverb, StudioFx::Fade => LabStudio::Fade,
            StudioFx::Normalize => LabStudio::Normalize, StudioFx::Lowpass => LabStudio::Lowpass, StudioFx::Highpass => LabStudio::Highpass,
            StudioFx::Ringmod => LabStudio::RingMod, StudioFx::Autopan => LabStudio::AutoPan, StudioFx::Compressor => LabStudio::Compressor,
            StudioFx::Gain => LabStudio::Gain, StudioFx::Bassboost => LabStudio::BassBoost, StudioFx::Telephone => LabStudio::Telephone,
            StudioFx::Gate => LabStudio::Gate, StudioFx::Stutter => LabStudio::Stutter, StudioFx::Vinyl => LabStudio::Vinyl,
            StudioFx::Octaver => LabStudio::Octaver,
        };
        st.sf_rate = self.sf_rate; st.sf_depth = self.sf_depth; st.sf_decay = self.sf_decay;
        st.sf_mix = self.sf_mix; st.sf_fc = self.sf_fc; st.sf_gain_db = self.sf_gain;
        st.sf_fade_in = self.sf_in; st.sf_fade_out = self.sf_out;
        st.export_sample_rate = self.sample_rate;
        st
    }

    /// Apply the Audacity-style track strip (mute / gain / pan) and then the
    /// VST2 / VST3 / AU insertion chain. Returns one note per plug-in failure.
    fn apply_track_and_plugins(&self, l: &mut [f32], r: &mut [f32], plugins: &mut PluginChain) -> Vec<String> {
        if self.mute {
            l.fill(0.0);
            r.fill(0.0);
            return Vec::new();
        }
        let gain = 10.0_f32.powf(self.track_gain_db / 20.0);
        let pan = self.track_pan.clamp(-1.0, 1.0);
        // Constant-power pan law, shared with CPAL live playback.
        let angle = std::f32::consts::FRAC_PI_4 * (pan + 1.0);
        let lg = (gain * angle.cos()).clamp(-4.0, 4.0);
        let rg = (gain * angle.sin()).clamp(-4.0, 4.0);
        for i in 0..l.len().min(r.len()) {
            l[i] *= lg;
            r[i] *= rg;
        }
        plugins.render(l, r, self.sample_rate)
    }

    /// Run the real `rustfft` DSP chain + plug-in chain on the loaded source and write a WAV.
    fn render_real(&self, out: &str, plugins: &mut PluginChain) -> Result<Vec<String>, String> {
        let lab = self.to_lab();
        let ch = self.channels.max(1) as usize;
        let n = self.samples.len() / ch;
        let mut l = Vec::with_capacity(n);
        let mut r = Vec::with_capacity(n);
        for i in 0..n {
            l.push(self.samples[i * ch]);
            r.push(if ch > 1 { self.samples[i * ch + 1] } else { self.samples[i * ch] });
        }
        if l.is_empty() { return Err("no source samples".into()); }
        let (mut ol, mut or_) = audio_dsp::process_stereo(&l, &r, self.sample_rate, &lab);
        let notes = self.apply_track_and_plugins(&mut ol, &mut or_, plugins);
        media_engine::write_wav_f32(std::path::Path::new(out), &ol, &or_, self.sample_rate)?;
        Ok(notes)
    }


}

// >>> VIDEO_IMPL_HERE <<<

// ---- media helpers ----
/// Probe a media file's duration in seconds via `ffprobe` (best-effort; returns
/// None if ffprobe is missing or the file can't be probed).
fn ffprobe_duration(path: &std::path::Path) -> Option<f32> {
    // Single ffprobe path: full JSON probe (also resolves Homebrew installs
    // when the GUI has no shell PATH). None when ffprobe is missing/fails.
    media_engine::probe_media_info(path).ok()
        .map(|m| m.duration)
        .filter(|d| d.is_finite() && *d > 0.0)
}

// ---- color helpers (h in degrees, s/v/r/g/b in 0..1) ----
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {    let c = v * s;
    let h60 = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (h60.rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h60 as i32 {
        0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x),
        3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}
fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d == 0.0 { 0.0 } else if mx == r { 60.0 * (((g - b) / d).rem_euclid(6.0)) } else if mx == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    let s = if mx == 0.0 { 0.0 } else { d / mx };
    (h, s, mx)
}

// bezier curve LUT (replicates index.html lutOf): 256-entry map x->y in 0..255
fn lut_of(pts: CurvePts) -> [u8; 256] {
    let mut lut = [0u8; 256];
    let [p0, p1] = [pts.p0, pts.p1];
    let mut last = 0usize;
    for i in 0..=300 {
        let t = i as f32 / 300.0;
        let u = 1.0 - t;
        let x = 3.0 * u * u * t * p0[0] + 3.0 * u * t * t * p1[0] + t * t * t;
        let y = 3.0 * u * u * t * p0[1] + 3.0 * u * t * t * p1[1] + t * t * t;
        let xi = (x * 255.0).round().clamp(0.0, 255.0) as usize;
        let yv = (y * 255.0).round().clamp(0.0, 255.0) as u8;
        for k in last..=xi.min(255) { lut[k] = yv; }
        last = (xi + 1).min(256);
    }
    for k in last..256 { lut[k] = 255; }
    lut
}

impl VideoState {

    fn gen_prop_key(uid: Option<u64>, prop: &str) -> String {
        match uid {
            Some(u) => format!("gen:{}:{}", u, prop),
            None => format!("live:{}", prop),
        }
    }

    fn text_prop_key(uid: u64, prop: &str) -> String {
        format!("text:{}:{}", uid, prop)
    }

    fn animated_generator_params(&self, uid: Option<u64>, base: &bananav_suite::GeneratorParams, t: f32) -> bananav_suite::GeneratorParams {
        let mut p = base.clone();
        let pk = |prop: &str| Self::gen_prop_key(uid, prop);
        if let Some(v) = self.property_keyframes.number_at(&pk("center_x"), t) { p.center_x = v; }
        if let Some(v) = self.property_keyframes.number_at(&pk("center_y"), t) { p.center_y = v; }
        if let Some(v) = self.property_keyframes.number_at(&pk("title_size"), t) { p.title_size = v; }
        for ci in 0..4usize {
            for ri in 0..3usize {
                let key = pk(&format!("color{}_{}", ci, ri));
                if let Some(v) = self.property_keyframes.number_at(&key, t) {
                    p.colors[ci][ri] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        if let Some(v) = self.property_keyframes.string_at(&pk("title"), t) { p.title = v; }
        p
    }

    fn animated_text_overlay(&self, base: &TextOverlay, t: f32) -> TextOverlay {
        let mut out = base.clone();
        let prefix = Self::text_prop_key(base.uid, "");
        let key = |prop: &str| format!("{}{}", prefix, prop);
        if let Some(v) = self.property_keyframes.string_at(&key("t"), t) { out.t = v; }
        if let Some(v) = self.property_keyframes.number_at(&key("size"), t) { out.size = v; }
        if let Some(v) = self.property_keyframes.number_at(&key("x"), t) { out.x = v; }
        if let Some(v) = self.property_keyframes.number_at(&key("y"), t) { out.y = v; }
        if let Some(v) = self.property_keyframes.number_at(&key("a"), t) { out.a = v; }
        if let Some(v) = self.property_keyframes.number_at(&key("b"), t) { out.b = v; }
        for i in 0..3usize {
            let k = key(&format!("col_{}", i));
            if let Some(v) = self.property_keyframes.number_at(&k, t) {
                let mut c = out.col;
                let val = v.round().clamp(0.0, 255.0) as u8;
                if i == 0 { c = Color32::from_rgb(val, c.g(), c.b()); }
                if i == 1 { c = Color32::from_rgb(c.r(), val, c.b()); }
                if i == 2 { c = Color32::from_rgb(c.r(), c.g(), val); }
                out.col = c;
            }
        }
        out
    }

    fn set_preview_quality(&mut self, q: PreviewQuality) {
        self.preview_quality = q;
        let (pw, ph) = preview_dims(self.source_w, self.source_h, q);
        self.fw = pw; self.fh = ph;
        self.dirty = true;
        self.last_frame_key.clear();
    }

    fn total(&self) -> f32 {
        let mut s = 0.0_f32;
        for c in &self.seq { s += c.len(); }
        for track in &self.extra_tracks {
            for c in track { s = s.max(c.start + c.len()); }
        }
        // Do not impose a 1-second floor here. It made every clip shorter than
        // one second snap back to 1s when the transport/project duration was
        // synchronised after an edit. Callers that need a non-empty buffer
        // already apply their own minimum.
        s
    }

    /// V1 plus every extra video track.
    fn video_track_count(&self) -> usize { self.extra_tracks.len() + 1 }

    /// Insert a clip on a video track. V1 stays contiguous; V2+ use `start`.
    fn insert_clip_on_track(&mut self, clip: VideoClip, track: usize) {
        if track == 0 {
            let start: f32 = self.seq.iter().map(|c| c.len()).sum();
            let mut c = clip; c.start = start; c.track = 0;
            self.seq.push(c);
        } else if track <= self.extra_tracks.len() {
            let mut c = clip; c.track = track;
            self.extra_tracks[track - 1].push(c);
        }
        self.dirty = true;
    }

    fn add_video_track(&mut self) {
        self.extra_tracks.push(Vec::new());
        self.extra_track_mute.push(false);
        self.extra_track_solo.push(false);
        self.track_visible.push(true);
        self.status = format!("Added V{}", self.video_track_count());
    }

    fn audio_track_count(&self) -> usize { 1 + self.extra_audio_mute.len() }

    fn add_audio_track(&mut self) {
        self.extra_audio_mute.push(false);
        self.extra_audio_solo.push(false);
        self.status = format!("Added A{}", self.audio_track_count() + 1);
    }

    fn delete_audio_track(&mut self) {
        if self.extra_audio_mute.is_empty() {
            self.status = "A2 cannot be deleted — it is the primary audio track.".into();
            return;
        }
        let a = self.extra_audio_mute.len(); // A3+ index before removal
        self.extra_audio_mute.pop();
        self.extra_audio_solo.pop();
        // Keep clips instead of discarding them: move them down to A2.
        for m in &mut self.music { if m.track == a { m.track = 0; } }
        self.status = format!("Removed A{}; its clips moved to A2.", a + 2);
    }

    /// Delete the last video track, preserving its clips by appending them to
    /// V1 in timeline order instead of discarding user work.
    fn delete_video_track(&mut self) {
        if self.extra_tracks.is_empty() {
            self.status = "V1 cannot be deleted — it is the primary track.".into();
            return;
        }
        // Lane index of the track being removed (V1 is 0, V2 is 1, ...).
        let deleted_track = self.extra_tracks.len();
        let mut moved = self.extra_tracks.pop().unwrap_or_default();
        self.extra_track_mute.pop();
        self.extra_track_solo.pop();
        self.track_visible.truncate(5 + self.extra_tracks.len());
        // Titles live on video tracks too; move the ones on the removed lane
        // to V1 with their clips and shift any higher lane down.
        for t in &mut self.texts {
            if t.track == deleted_track { t.track = 0; }
            else if t.track > deleted_track { t.track -= 1; }
        }
        moved.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut start: f32 = self.seq.iter().map(|c| c.len()).sum();
        for mut c in moved {
            c.track = 0; c.start = start; start += c.len();
            self.seq.push(c);
        }
        self.dirty = true;
        self.status = format!("Removed V{}; its clips moved to V1.", self.video_track_count() + 1);
    }

    /// True when at least one track is soloed. Solo overrides mute.
    fn any_solo(&self) -> bool {
        self.track_solo.iter().any(|&s| s)
            || self.extra_track_solo.iter().any(|&s| s)
            || self.extra_audio_solo.iter().any(|&s| s)
    }

    /// Whether a timeline track contributes to the preview/export. Indices
    /// 0..5 are V1 / Overlay / A1 / A2 / Text; 5.. are V2..Vn; 6.. are A3...
    fn track_active(&self, idx: usize) -> bool {
        let (mute, solo) = if idx < self.track_mute.len() {
            (self.track_mute[idx], self.track_solo[idx])
        } else if idx >= 5 && idx < 5 + self.extra_track_mute.len() {
            let e = idx - 5;
            (self.extra_track_mute[e], self.extra_track_solo[e])
        } else if idx >= 6 + self.extra_track_mute.len()
            && idx < 6 + self.extra_track_mute.len() + self.extra_audio_mute.len()
        {
            let e = idx - (6 + self.extra_track_mute.len());
            (self.extra_audio_mute[e], self.extra_audio_solo[e])
        } else {
            return false;
        };
        let is_audio = idx == 2 || idx == 3 || idx >= 6 + self.extra_track_mute.len();
        let visible = if is_audio { true } else { self.track_visible.get(idx).copied().unwrap_or(true) };
        !mute && visible && (!self.any_solo() || solo)
    }

    fn audio_track_active(&self, a: usize) -> bool {
        if a == 0 { self.track_active(3) }
        else if a - 1 < self.extra_audio_mute.len() {
            let e = a - 1;
            !self.extra_audio_mute[e] && (!self.any_solo() || self.extra_audio_solo[e])
        } else { false }
    }

    fn add_marker(&mut self, t: f32) {
        let t = t.max(0.0);
        if let Some(i) = self.markers.iter().position(|m| (m.t - t).abs() < 0.05) {
            self.markers.remove(i);
            self.status = format!("Marker removed at {}", timeline::format_tc(t, self.fps));
        } else {
            let palette = [[255,176,0],[61,174,233],[46,204,113],[231,76,60],[155,89,182],[26,188,156]];
            let color = palette[self.markers.len() % palette.len()];
            self.markers.push(Marker { t, color });
            self.markers.sort_by(|a, b| a.t.total_cmp(&b.t));
            self.status = format!("Marker at {}", timeline::format_tc(t, self.fps));
        }
    }

    // ---- keyframes ----
    fn kf_pack(&self) -> [f32; 20] {
        [self.vb, self.vc, self.vs, self.vh, self.vbl, self.vv, self.vwh, self.vwv, self.vtilt, self.vyaw, self.vcube, self.vrgb, self.vpx, self.vgr, self.vsc, self.vgl, self.vpo, self.vkl, self.vsk, self.vtl]
    }
    fn kf_apply(&mut self, v: [f32; 20]) {
        let [vb, vc, vs, vh, vbl, vv, vwh, vwv, vtilt, vyaw, vcube, vrgb, vpx, vgr, vsc, vgl, vpo, vkl, vsk, vtl] = v;
        self.vb = vb; self.vc = vc; self.vs = vs; self.vh = vh; self.vbl = vbl; self.vv = vv;
        self.vwh = vwh; self.vwv = vwv; self.vtilt = vtilt; self.vyaw = vyaw; self.vcube = vcube; self.vrgb = vrgb;
        self.vpx = vpx; self.vgr = vgr; self.vsc = vsc; self.vgl = vgl; self.vpo = vpo; self.vkl = vkl; self.vsk = vsk; self.vtl = vtl;
    }
    fn upsert_kf(&mut self, v: [f32; 20]) {
        let t = self.playhead;
        if let Some(k) = self.keyframes.iter_mut().find(|k| (k.t - t).abs() < 0.05) {
            k.v = v;
        } else {
            self.keyframes.push(Keyframe { t, v });
            self.keyframes.sort_by(|a, b| a.t.total_cmp(&b.t));
        }
    }
    fn apply_kf_at(&mut self, t: f32) {
        let kf = &self.keyframes;
        if kf.is_empty() { return; }
        let v = if t <= kf[0].t {
            kf[0].v
        } else if t >= kf[kf.len() - 1].t {
            kf[kf.len() - 1].v
        } else {
            let mut a = &kf[0];
            let mut b = &kf[kf.len() - 1];
            for i in 0..kf.len() - 1 {
                if t >= kf[i].t && t <= kf[i + 1].t { a = &kf[i]; b = &kf[i + 1]; break; }
            }
            let f = if b.t - a.t == 0.0 { 0.0 } else { (t - a.t) / (b.t - a.t) };
            let mut out = [0.0_f32; 20];
            for i in 0..20 { out[i] = a.v[i] + (b.v[i] - a.v[i]) * f; }
            out
        };
        self.kf_apply(v);
    }

    fn tick(&mut self, dt: f32, _ctx: &egui::Context) {
        let before = self.playhead;
        if !self.keyframes.is_empty() { self.apply_kf_at(self.playhead); self.dirty = true; }
        if self.is_playing {
            // The audio engine remains the master clock and overwrites this
            // value in `GrainApp::update` whenever real audio is loaded.
            self.playhead += dt * self.speed;
            let total = self.total();
            if self.playhead >= total {
                if self.loop_playback { self.playhead = self.trim_start.max(0.0); }
                else { self.playhead = total; self.is_playing = false; }
            }
        }
        if (self.playhead - before).abs() > 1e-6 { self.dirty = true; }
        // Export sets `done`/`progress` only on real completion; never fake it.
    }

    fn ensure_src(&mut self) {
        if !self.src_pix.is_empty() { return; }
        let w = self.fw; let h = self.fh;
        let mut pix = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let fx = x as f32 / w as f32; let fy = y as f32 / h as f32;
                let (mut r, mut g, mut b) = hsv_to_rgb(fx * 300.0, 0.5, 0.72);
                let dx = fx - 0.5; let dy = fy - 0.5; let d = (dx * dx + dy * dy).sqrt();
                if d < 0.16 { r = 0.98; g = 0.93; b = 0.82; }
                else if d < 0.19 { let f = (0.19 - d) / 0.03; r = r * (1.0 - f) + 0.9 * f; g = g * (1.0 - f) + 0.85 * f; b = b * (1.0 - f) + 0.7 * f; }
                if (fx + fy).rem_euclid(0.25) < 0.05 { r *= 0.7; g *= 0.7; b *= 0.7; }
                pix.push((r * 255.0) as u8); pix.push((g * 255.0) as u8); pix.push((b * 255.0) as u8); pix.push(255);
            }
        }
        self.src_pix = pix;
    }

    /// Cache-key segment for one clip effect: kind, bypass state and every
    /// parameter value (slider params, real num/text values) so edits —
    /// including bypass toggles — always invalidate the graded frame.
    fn ofx_key_part(f: &OfxFx) -> String {
        let q = |v: f32| (v * 1000.0).round() as i64;
        let mut s = format!("{:?}|{}|{}|{}|{}|{}", f.kind, f.enabled as i32, q(f.mix), q(f.intensity), q(f.p_a), q(f.p_b));
        for p in &f.params {
            s.push_str(&format!("|{}={}", p.name, q(p.value)));
        }
        for (n, v) in &f.num_values {
            s.push_str(&format!("|#{n}="));
            for x in v {
                s.push_str(&format!("{:.3},", x));
            }
        }
        for (n, t) in &f.text_values {
            s.push_str(&format!("|@{n}={t}"));
        }
        s
    }

    fn clip_frame_key(c: &VideoClip) -> String {
        let q = |v: f32| (v * 1000.0).round() as i64;
        let nested = c.compound.as_ref()
            .map(|v| v.iter().map(Self::clip_frame_key).collect::<Vec<_>>().join(">"))
            .unwrap_or_default();
        let ofx = c.effective_ofx_chain().iter().map(Self::ofx_key_part).collect::<Vec<_>>().join("~");
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{}|{}|{}|{}",
            c.uid, q(c.start), c.track, q(c.a), q(c.b), q(c.dur), q(c.speed), c.gen, c.path,
            c.gen_params, c.compound.is_some(), nested, c.reversed, ofx
        )
    }

    /// Cheap string signature used to skip expensive per-pixel grading when the
    /// timeline is paused and no grade/source value changed.
    fn frame_key(&self) -> String { self.frame_key_with_time(true) }

    fn frame_key_with_time(&self, include_time: bool) -> String {
        let q = |v: f32| (v * 1000.0).round() as i64;
        let clips = self.seq.iter().map(Self::clip_frame_key).collect::<Vec<_>>().join(";");
        let extra = self.extra_tracks.iter().map(|t| t.iter().map(Self::clip_frame_key).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(";");
        let curves = self.curves.iter()
            .map(|c| format!("{:?}/{:?}", c.p0, c.p1))
            .collect::<Vec<_>>().join(";");
        let ofx = self.ofx_active.as_ref()
            .map(Self::ofx_key_part)
            .unwrap_or_default();
        let texts = self.texts.iter().map(|t| format!(
            "{}|{}|{}|{}|{}|{}|{}|{:?}",
            t.uid, t.t, q(t.size), q(t.x), q(t.y), q(t.a), q(t.b), t.col,
        )).collect::<Vec<_>>().join(";");
        let mut parts = Vec::new();
        let play = if include_time { q(self.playhead) } else { 0 };
        parts.push(format!("{:?}", (
            self.fw, self.fh, play, self.fps, q(self.speed),
        )));
        parts.push(format!("{:?}", (
            self.generator_kind, self.generator_params.clone(),
            self.track_mute, self.track_solo, self.track_visible.clone(),
            self.extra_track_mute.clone(), self.extra_track_solo.clone(),
            self.extra_audio_mute.clone(), self.extra_audio_solo.clone(), extra,
            self.media_path.as_ref().map(|p| p.to_string_lossy().to_string()),
        )));
        parts.push(format!("{:?}", (
            self.look, self.mirror, self.vtr_type, self.vmk_type, self.vcv_ch,
        )));
        parts.push(format!("{:?}", (
            q(self.vb), q(self.vc), q(self.vs), q(self.vh), q(self.vbl), q(self.vv),
            q(self.vwh), q(self.vwv), q(self.vtilt), q(self.vyaw),
        )));
        parts.push(format!("{:?}", (
            q(self.vcube), q(self.vrgb), q(self.vpx), q(self.vgr), q(self.vsc), q(self.vgl),
            q(self.vpo), q(self.vkl), q(self.vsk), q(self.vtl), q(self.vtr_dur),
        )));
        parts.push(curves);
        parts.push(format!("{:?}", (
            q(self.wheel_sh[0]), q(self.wheel_sh[1]),
            q(self.wheel_mid[0]), q(self.wheel_mid[1]),
            q(self.wheel_hi[0]), q(self.wheel_hi[1]), self.vhsl_b,
        )));
        parts.push(format!("{:?}", (
            q(self.vhsl_h), q(self.vhsl_s), q(self.vhsl_l),
            q(self.vmk_x), q(self.vmk_y), q(self.vmk_s), q(self.vmk_f), self.vmk_i,
        )));
        parts.push(format!("{:?}", (
            self.aces_enabled, self.aces_view,
            q(self.lgg_lift[0]), q(self.lgg_lift[1]), q(self.lgg_lift[2]),
            q(self.lgg_gamma[0]), q(self.lgg_gamma[1]), q(self.lgg_gamma[2]),
        )));
        parts.push(format!("{:?}", (
            q(self.lgg_gain[0]), q(self.lgg_gain[1]), q(self.lgg_gain[2]),
            q(self.lgg_offset[0]), q(self.lgg_offset[1]), q(self.lgg_offset[2]),
        )));
        parts.push(ofx);
        parts.push(texts);
        parts.push(clips);
        parts.push(format!("pk:{}", self.property_keyframes.rev()));
        parts.join("|")
    }

    // Per-pixel grade: brightness/contrast/sat/hue/look/curves/wheels/HSL/
    // vignette/grain/scanlines/rgb-split/pixelate/posterize/blur/mirror/mask.
    fn recompute_frame(&mut self, ctx: &egui::Context) {
        let render_start = std::time::Instant::now();
        let w = self.fw; let h = self.fh;
        // Throttle BEFORE building any cache keys.
        let rate = self.preview_fps.target_fps(self.fps).min(if self.preview_fps == PreviewFps::Unlimited { 1000.0 } else { 60.0 }).max(1.0);
        let period = std::time::Duration::from_secs_f32(1.0 / rate);
        if let Some(last) = self.last_render_instant {
            if last.elapsed() < period { return; }
        }
        // Fast idle path: paused + clean + texture exists => nothing to do.
        if !self.dirty && !self.is_playing && self.out_tex.is_some() && self.last_rgba.len() == w * h * 4 {
            return;
        }
        // Cache keys only matter when clean: when dirty they can never hit,
        // so skip building those big signature strings entirely (hot path).
        let was_dirty = self.dirty;
        let key = if was_dirty { String::new() } else { self.frame_key() };
        if !was_dirty
            && key == self.last_frame_key
            && self.out_tex.is_some()
            && self.last_rgba.len() == w * h * 4
        {
            return;
        }
        // Skip the whole per-pixel grade for static generator frames. Only
        // animated generators and real video need a new graded frame.
        let static_key = if was_dirty {
            String::new()
        } else {
            let src_ref = self.resolve_source_at(self.playhead);
            let time_variant = src_ref.gen.map(|g| g.uses_time()).unwrap_or(false)
                || (src_ref.path.is_none() && self.generator_kind.uses_time())
                || !self.property_keyframes.numbers.is_empty()
                || !self.property_keyframes.strings.is_empty()
                || !self.keyframes.is_empty()
                || self.vtr_type != TransType::None
                || self.vtl > 0.001;
            format!(
                "{}|{}",
                self.frame_key_with_time(false),
                if time_variant { (self.playhead * self.fps).round() as i64 } else { 0 }
            )
        };
        if !was_dirty
            && static_key == self.last_static_frame_key
            && self.out_tex.is_some()
            && self.last_rgba.len() == w * h * 4
        {
            return;
        }
        let src = self.source_rgba();
        let mut px: Vec<[f32; 3]> = (0..w * h).map(|i| {
            let s = i * 4;
            [src[s] as f32 / 255.0, src[s + 1] as f32 / 255.0, src[s + 2] as f32 / 255.0]
        }).collect();

        // Motion trail blends the freshly graded frame with the previous one.
        let trail_prev = if self.vtl > 0.001 && self.last_rgba.len() == w * h * 4 {
            Some(self.last_rgba.clone())
        } else {
            None
        };

        // Clip-start / clip-end transition progress (Vegas-style edge fades).
        let mut trans_kind = self.vtr_type;
        let mut trans_t = 1.0_f32;
        let mut trans_is_start = true;
        let mut trans_prog = 1.0_f32;
        let mut trans_acc = 0.0_f32;
        let mut trans_clen = 0.0_f32;
        let mut trans_into = 0.0_f32;
        let mut trans_from_end = 0.0_f32;
        let mut trans_d = 0.01_f32;
        if self.vtr_type != TransType::None {
            let mut acc = 0.0_f32;
            for c in &self.seq {
                let clen = c.len();
                if self.playhead >= acc && self.playhead <= acc + clen {
                    let into = self.playhead - acc;
                    let from_end = acc + clen - self.playhead;
                    let d = self.vtr_dur.min(clen * 0.5).max(0.01);
                    trans_acc = acc;
                    trans_clen = clen;
                    trans_into = into;
                    trans_from_end = from_end;
                    trans_d = d;
                    let edge = into.min(from_end);
                    if edge < d {
                        trans_t = (edge / d).clamp(0.0, 1.0);
                        if into <= from_end {
                            trans_is_start = true;
                            trans_prog = (into / d).clamp(0.0, 1.0);
                        } else {
                            trans_is_start = false;
                            trans_prog = (1.0 - from_end / d).clamp(0.0, 1.0);
                        }
                    }
                    break;
                }
                acc += clen;
            }
        } else {
            trans_kind = TransType::None;
        }

        // Two-frame transitions (BananaV transition kernels): fetch the
        // neighboring clip's raw frame at the edge (previous clip's tail at
        // start edges, next clip's head at end edges; black beyond the ends).
        let use_post_trans = trans_kind != TransType::None
            && trans_kind != TransType::DipToWhite
            && trans_t < 1.0;
        let mut post_neighbor: Option<Vec<[f32; 3]>> = None;
        if use_post_trans {
            let d = trans_d;
            let (nt, have_neighbor) = if trans_is_start {
                if trans_acc <= 0.0 { (0.0, false) } else { ((trans_acc - (d - trans_into)).max(0.0), true) }
            } else if trans_acc + trans_clen >= self.total() {
                (0.0, false)
            } else {
                (trans_acc + trans_clen + (d - trans_from_end), true)
            };
            if have_neighbor {
                let saved_ph = self.playhead;
                let saved_chain = self.last_source_ofx_chain.clone();
                let saved_ofx = self.last_source_ofx.clone();
                self.playhead = nt;
                let raw = self.source_rgba();
                self.playhead = saved_ph;
                self.last_source_ofx_chain = saved_chain;
                self.last_source_ofx = saved_ofx;
                if raw.len() == w * h * 4 {
                    post_neighbor = Some(raw.chunks_exact(4).map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]).collect());
                }
            } else {
                post_neighbor = Some(vec![[0.0; 3]; w * h]);
            }
        }
        let use_post_trans = use_post_trans && post_neighbor.is_some();

        let bright = self.vb / 100.0;
        let contrast = self.vc / 100.0;
        let sat = self.vs / 100.0;
        let hue = self.vh;
        let look = self.look;
        let curves_on = self.curves.iter().any(|p| (p.p0[0] - p.p0[1]).abs() > 0.004 || (p.p1[0] - p.p1[1]).abs() > 0.004);
        // LUTs are only built when curves are actually active (was every frame).
        let luts: Option<[[u8; 256]; 4]> = if curves_on {
            Some([lut_of(self.curves[0]), lut_of(self.curves[1]), lut_of(self.curves[2]), lut_of(self.curves[3])])
        } else {
            None
        };
        let wheel = |wh: [f32; 2]| -> (f32, f32, f32) {
            let mag = (wh[0] * wh[0] + wh[1] * wh[1]).sqrt();
            if mag < 0.001 { (0.0, 0.0, 0.0) } else {
                let th = wh[1].atan2(wh[0]);
                (0.5 + 0.5 * th.cos(), 0.5 + 0.5 * th.sin(), 0.5 - 0.5 * th.cos())
            }
        };
        let (sh_r, sh_g, sh_b) = wheel(self.wheel_sh);
        let (mid_r, mid_g, mid_b) = wheel(self.wheel_mid);
        let (hi_r, hi_g, hi_b) = wheel(self.wheel_hi);
        // Wheel magnitudes are frame constants (were recomputed per pixel).
        let s_mag = (self.wheel_sh[0].powi(2) + self.wheel_sh[1].powi(2)).sqrt();
        let m_mag = (self.wheel_mid[0].powi(2) + self.wheel_mid[1].powi(2)).sqrt();
        let h_mag = (self.wheel_hi[0].powi(2) + self.wheel_hi[1].powi(2)).sqrt();
        let hsl_hue = [0.0_f32, 30.0, 60.0, 120.0, 180.0, 240.0, 280.0, 320.0][self.vhsl_b as usize];

        let pblk = self.vpx.round() as usize;
        if pblk >= 2 {
            let mut i = 0;
            while i < h {
                let mut j = 0;
                while j < w {
                    let mut acc = [0.0_f32; 3]; let mut n = 0usize;
                    for yy in i..(i + pblk).min(h) { for xx in j..(j + pblk).min(w) { let p = px[yy * w + xx]; acc[0] += p[0]; acc[1] += p[1]; acc[2] += p[2]; n += 1; } }
                    let n = n as f32; acc[0] /= n; acc[1] /= n; acc[2] /= n;
                    for yy in i..(i + pblk).min(h) { for xx in j..(j + pblk).min(w) { px[yy * w + xx] = acc; } }
                    j += pblk;
                }
                i += pblk;
            }
        }

        for y in 0..h {
            for x in 0..w {
                let p = &mut px[y * w + x];
                for c in 0..3 { p[c] = (p[c] * bright - 0.5) * contrast + 0.5; }
                let (hh, ss, vv) = rgb_to_hsv(p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0), p[2].clamp(0.0, 1.0));
                let (mut rh, mut rs, mut rv) = (hh + hue, ss * sat, vv);
                if ((hh - hsl_hue + 360.0).rem_euclid(360.0)).min((hh - hsl_hue - 360.0).rem_euclid(360.0).abs()) < 22.0 {
                    rh += self.vhsl_h * 1.8;
                    rs *= 1.0 + self.vhsl_s / 100.0;
                    rv *= 1.0 + self.vhsl_l / 100.0;
                }
                let (mut r, mut g, mut b) = hsv_to_rgb(rh, rs.clamp(0.0, 1.0), rv.clamp(0.0, 1.0));
                match look {
                    LookType::Grayscale => { let l = 0.299 * r + 0.587 * g + 0.114 * b; r = l; g = l; b = l; }
                    LookType::Sepia => { let rr = 0.393 * r + 0.769 * g + 0.189 * b; let gg = 0.349 * r + 0.686 * g + 0.168 * b; let bb = 0.272 * r + 0.534 * g + 0.131 * b; r = rr; g = gg; b = bb; }
                    LookType::Invert => { r = 1.0 - r; g = 1.0 - g; b = 1.0 - b; }
                    LookType::None => {}
                }
                let lum = 0.299 * r + 0.587 * g + 0.114 * b;
                let shw = (1.0 - lum).min(1.0);
                let midw = (1.0 - (lum - 0.5).abs() * 2.0).max(0.0);
                let hiw = lum.min(1.0);
                r += sh_r * shw * s_mag * 0.25 + mid_r * midw * m_mag * 0.2 + hi_r * hiw * h_mag * 0.25;
                g += sh_g * shw * s_mag * 0.25 + mid_g * midw * m_mag * 0.2 + hi_g * hiw * h_mag * 0.25;
                b += sh_b * shw * s_mag * 0.25 + mid_b * midw * m_mag * 0.2 + hi_b * hiw * h_mag * 0.25;
                if let Some(luts) = &luts {
                    let ri = (r.clamp(0.0, 1.0) * 255.0) as usize;
                    let gi = (g.clamp(0.0, 1.0) * 255.0) as usize;
                    let bi = (b.clamp(0.0, 1.0) * 255.0) as usize;
                    r = luts[1][luts[0][ri] as usize] as f32 / 255.0;
                    g = luts[2][luts[0][gi] as usize] as f32 / 255.0;
                    b = luts[3][luts[0][bi] as usize] as f32 / 255.0;
                }
                if self.vpo > 0.0 {
                    let levels = (2.0 + (1.0 - self.vpo) * 6.0) as f32;
                    r = (r.clamp(0.0, 1.0) * levels).floor() / levels;
                    g = (g.clamp(0.0, 1.0) * levels).floor() / levels;
                    b = (b.clamp(0.0, 1.0) * levels).floor() / levels;
                }
                // Transition mask: fade to black, wipe, slide or iris-zoom.
                // (Skipped entirely when a two-frame post transition handles it.)
                let trans_mask = if use_post_trans || matches!(trans_kind, TransType::None | TransType::CubeTurn | TransType::CardFlip | TransType::WhipPan) {
                    1.0
                } else {
                    let fx = x as f32 / w as f32;
                    let fy = y as f32 / h as f32;
                    match trans_kind {
                        TransType::Fade | TransType::Dissolve => trans_t,
                        TransType::Wipe => if fx < trans_t { 1.0 } else { 0.0 },
                        TransType::Slide => if fx > 1.0 - trans_t { 1.0 } else { 0.0 },
                        TransType::Zoom => {
                            let d = ((fx - 0.5).powi(2) + (fy - 0.5).powi(2)).sqrt() * 2.0;
                            if d < trans_t.max(0.02) { 1.0 } else { 0.0 }
                        }
                        TransType::DipToWhite => trans_t,
                        _ => 1.0,
                    }
                };
                if trans_kind == TransType::DipToWhite {
                    let inv = 1.0 - trans_mask;
                    p[0] = (r * trans_mask + inv).clamp(0.0, 1.0);
                    p[1] = (g * trans_mask + inv).clamp(0.0, 1.0);
                    p[2] = (b * trans_mask + inv).clamp(0.0, 1.0);
                } else {
                    p[0] = (r * trans_mask).clamp(0.0, 1.0);
                    p[1] = (g * trans_mask).clamp(0.0, 1.0);
                    p[2] = (b * trans_mask).clamp(0.0, 1.0);
                }
            }
        }

        let shift = self.vrgb.round() as i32;
        if shift > 0 {
            let orig = px.clone();
            for y in 0..h { for x in 0..w {
                let xr = (x + shift as usize).min(w - 1);
                let xb = x.saturating_sub(shift as usize);
                px[y * w + x][0] = orig[y * w + xr][0];
                px[y * w + x][2] = orig[y * w + xb][2];
            } }
        }
        match self.mirror {
            MirrorType::Left => { for y in 0..h { for x in 0..w / 2 { px.swap(y * w + x, y * w + (w - 1 - x)); } } }
            MirrorType::Right => { for y in 0..h { for x in w / 2..w { let m = w - 1 - x; px.swap(y * w + x, y * w + m); } } }
            MirrorType::Top => { for x in 0..w { for y in 0..h / 2 { px.swap(y * w + x, (h - 1 - y) * w + x); } } }
            MirrorType::Bottom => { for x in 0..w { for y in h / 2..h { let m = h - 1 - y; px.swap(y * w + x, m * w + x); } } }
            MirrorType::None => {}
        }
        if self.vsc > 0.0 {
            for y in 0..h { if y % 2 == 1 { for x in 0..w { for c in 0..3 { px[y * w + x][c] *= 1.0 - self.vsc * 0.5; } } } }
        }
        if self.vgr > 0.0 {
            let mut seed: u64 = (self.playhead * 60.0).round() as u64 | 0x9e37_79b9;
            let mut rng = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed as f32) / (u32::MAX as f32) * 2.0 - 1.0 };
            for p in px.iter_mut() { let n = rng() * self.vgr * 0.25; for c in 0..3 { p[c] = (p[c] + n).clamp(0.0, 1.0); } }
        }
        let vig = self.vv;
        let mask_t = self.vmk_type;
        let (mx, my, ms, mf) = (self.vmk_x / 100.0, self.vmk_y / 100.0, self.vmk_s / 100.0, self.vmk_f / 100.0);
        let maski = self.vmk_i;
        for y in 0..h {
            for x in 0..w {
                let fx = x as f32 / w as f32; let fy = y as f32 / h as f32;
                let p = &mut px[y * w + x];
                if vig > 0.0 {
                    let d = ((fx - 0.5).powi(2) + (fy - 0.5).powi(2)).sqrt() * 1.4;
                    let f = (1.0 - (d - 0.6).max(0.0) * vig * 2.0).clamp(0.0, 1.0);
                    for c in 0..3 { p[c] *= f; }
                }
                if mask_t != MaskType::None {
                    let mut inside = match mask_t {
                        MaskType::Ellipse => ((fx - mx).powi(2) + (fy - my).powi(2)).sqrt() < ms,
                        MaskType::Rect => (fx - mx).abs() < ms && (fy - my).abs() < ms,
                        MaskType::Linear => (fx - mx).abs() < ms,
                        MaskType::None => true,
                    };
                    if mf > 0.0 && mask_t == MaskType::Ellipse {
                        let d = ((fx - mx).powi(2) + (fy - my).powi(2)).sqrt();
                        if d > ms - mf && d < ms + mf { inside = d < ms; }
                    }
                    if maski { inside = !inside; }
                    if !inside { for c in 0..3 { p[c] = 0.0; } }
                }
            }
        }
        if self.vbl > 0.0 {
            let r = (self.vbl / 2.0).round() as usize;
            let tmp = px.clone();
            for y in 0..h { for x in 0..w {
                let mut acc = [0.0_f32; 3]; let mut n = 0usize;
                for k in -(r as i32)..=(r as i32) {
                    let xx = (x as i32 + k).clamp(0, w as i32 - 1) as usize;
                    let p = tmp[y * w + xx]; acc[0] += p[0]; acc[1] += p[1]; acc[2] += p[2]; n += 1;
                }
                let n = n as f32; px[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            } }
        }

        // Geometric & Stylize passes: Wave (vwh / vwv), 3D Tilt/Yaw/Cube, Glitch (vgl), Kaleidoscope (vkl), Camera Shake (vsk)
        if self.vwh > 0.01 || self.vwv > 0.01 || self.vtilt.abs() > 0.01 || self.vyaw.abs() > 0.01 || self.vcube > 0.1 || self.vsk > 0.1 {
            let orig = px.clone();
            let ph_t = self.playhead * 4.0;
            let shake_dx = if self.vsk > 0.1 { ((ph_t * 17.3).sin() * self.vsk * 0.4) as i32 } else { 0 };
            let shake_dy = if self.vsk > 0.1 { ((ph_t * 23.7).cos() * self.vsk * 0.4) as i32 } else { 0 };
            let cube_scale = (1.0 - (self.vcube / 180.0)).clamp(0.35, 1.0);
            for y in 0..h {
                let fy = y as f32 / h as f32 - 0.5;
                let tilt_scale = (1.0 + fy * self.vtilt * 0.8).clamp(0.3, 2.2);
                let wave_dx = if self.vwh > 0.01 { ((fy * 18.0 + ph_t).sin() * self.vwh * 0.35) as i32 } else { 0 };
                for x in 0..w {
                    let fx = x as f32 / w as f32 - 0.5;
                    let yaw_scale = (1.0 + fx * self.vyaw * 0.8).clamp(0.3, 2.2);
                    let wave_dy = if self.vwv > 0.01 { ((fx * 18.0 + ph_t).cos() * self.vwv * 0.35) as i32 } else { 0 };
                    let sx = ((0.5 + (fx / (tilt_scale * cube_scale))) * w as f32) as i32 + wave_dx + shake_dx;
                    let sy = ((0.5 + (fy / (yaw_scale * cube_scale))) * h as f32) as i32 + wave_dy + shake_dy;
                    if sx >= 0 && sx < w as i32 && sy >= 0 && sy < h as i32 {
                        px[y * w + x] = orig[sy as usize * w + sx as usize];
                    } else {
                        px[y * w + x] = [0.0, 0.0, 0.0];
                    }
                }
            }
        }
        if self.vgl > 0.01 {
            let orig = px.clone();
            let slices = (self.vgl * 14.0).round() as usize;
            let seed_base = (self.playhead * 30.0).round() as usize;
            for s in 0..slices {
                let y0 = ((s * 73 + seed_base * 19) % h).min(h - 1);
                let band_h = ((s * 13 + 6) % 14).max(2);
                let shift = (((s * 41 + seed_base * 7) % 32) as i32 - 16) * (self.vgl * 2.0) as i32;
                for yy in y0..(y0 + band_h).min(h) {
                    for x in 0..w {
                        let sx = (x as i32 + shift).clamp(0, w as i32 - 1) as usize;
                        px[yy * w + x] = orig[yy * w + sx];
                    }
                }
            }
        }
        // Kaleidoscope sides: 0 = off (slider min 0.0), 1 = single-wedge fold.
        if self.vkl >= 1.0 {
            let orig = px.clone();
            let segs = self.vkl.round().max(1.0);
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let wedge = 2.0 * std::f32::consts::PI / segs;
            for y in 0..h {
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    let r = (dx * dx + dy * dy).sqrt();
                    let mut ang = dy.atan2(dx).rem_euclid(wedge);
                    if ang > wedge * 0.5 {
                        ang = wedge - ang;
                    }
                    let sx = (cx + r * ang.cos()).clamp(0.0, w as f32 - 1.0) as usize;
                    let sy = (cy + r * ang.sin()).clamp(0.0, h as f32 - 1.0) as usize;
                    px[y * w + x] = orig[sy * w + sx];
                }
            }
        }

        // BananaV ACES 1.3 (32-bit float) RRT/ODT + ASC-CDL Lift/Gamma/Gain/Offset pass
        bananav_suite::apply_aces_and_lgg(
            &mut px,
            self.aces_enabled,
            self.aces_view,
            self.lgg_lift,
            self.lgg_gamma,
            self.lgg_gain,
            self.lgg_offset,
        );

        // Per-clip OFX/effect chain (event-level) then staged global OFX.
        if !self.last_source_ofx_chain.is_empty() {
            let chain = self.last_source_ofx_chain.clone();
            for fx in &chain { self.apply_ofx(&mut px, w, h, fx); }
        } else if let Some(fx) = self.last_source_ofx.clone() {
            self.apply_ofx(&mut px, w, h, &fx);
        }
        if let Some(fx) = self.ofx_active.clone() { self.apply_ofx(&mut px, w, h, &fx); }

        // Two-frame transition (BananaV transition kernels, manual fallback).
        if use_post_trans {
            if let Some(npx) = &post_neighbor {
                apply_two_frame_transition(
                    &mut px, w, h, trans_kind, trans_prog, trans_is_start, npx,
                    self.playhead as f64 * self.fps as f64,
                    self.fps as f64,
                    self.total() as f64 * self.fps as f64,
                    self.vtr_banana.as_deref(),
                );
            }
        }

        if let Some(prev) = trail_prev {
            let a = 1.0 - self.vtl;
            for (i, p) in px.iter_mut().enumerate() {
                let s = i * 4;
                for c in 0..3 {
                    p[c] = (p[c] * a + prev[s + c] as f32 / 255.0 * self.vtl).clamp(0.0, 1.0);
                }
            }
        }

        let mut out = Vec::with_capacity(w * h * 4);
        for p in &px { out.push((p[0].clamp(0.0, 1.0) * 255.0) as u8); out.push((p[1].clamp(0.0, 1.0) * 255.0) as u8); out.push((p[2].clamp(0.0, 1.0) * 255.0) as u8); out.push(255); }
        // Titles are composited into the source-resolution frame buffer, so the
        // same relative type size is used by preview and FFmpeg export.
        let animated_texts: Vec<TextOverlay> = self.texts.iter()
            .map(|t| self.animated_text_overlay(t, self.playhead))
            .collect();
        let title_specs: Vec<bananav_suite::TextOverlaySpec<'_>> = animated_texts.iter()
            .filter(|t| self.track_active(t.track))
            .filter(|t| self.playhead >= t.a && (t.b >= 1e8 || self.playhead <= t.b))
            .map(|t| bananav_suite::TextOverlaySpec {
                text: &t.t,
                size_pct: t.size,
                x_pct: t.x,
                y_pct: t.y,
                color: [t.col.r(), t.col.g(), t.col.b()],
            })
            .collect();
        bananav_suite::draw_text_overlays(&mut out, w, h, &title_specs);
        self.last_rgba = out.clone();
        let img = ColorImage::from_rgba_unmultiplied([w, h], &self.last_rgba);
        // Linear filtering both ways: smooth preview scaling (no nearest shimmer).
        let opts = egui::TextureOptions { magnification: egui::TextureFilter::Linear, minification: egui::TextureFilter::Linear, ..Default::default() };
        if let Some(t) = self.out_tex.as_mut() { t.set(img, opts); }
        else { self.out_tex = Some(ctx.load_texture("grain_preview", img, opts)); }
        self.last_frame_key = key;
        self.last_static_frame_key = static_key;
        self.dirty = false;
        self.last_render_instant = Some(std::time::Instant::now());
        self.last_render_ms = render_start.elapsed().as_secs_f32() * 1000.0;
    }

    /// Resolve timeline time to a source clip, expanding compounds recursively.
    fn resolve_in_clips(clips: &[VideoClip], t: f32) -> SourceRef {
        let mut acc = 0.0_f32;
        for c in clips {
            let clen = c.len();
            if t >= acc && t <= acc + clen + 0.001 {
                let local = t - acc;
                let src_local = if c.reversed { (clen - local).clamp(0.0, clen.max(0.0)) } else { local };
                if let Some(gen) = c.gen {
                    let gen_t = if c.reversed { (c.b * c.dur - local * c.speed).max(0.0) } else { local };
                    return SourceRef { path: None, uid: Some(c.uid), gen: Some(gen), gen_params: c.gen_params.clone(), time: gen_t, ofx: c.ofx.clone(), ofx_chain: c.effective_ofx_chain() };
                }
                if let Some(nested) = &c.compound {
                    return Self::resolve_in_clips(nested, src_local);
                }
                let src_t = if c.reversed {
                    (c.b * c.dur - local * c.speed).clamp(0.0, c.dur.max(0.1))
                } else {
                    (c.a * c.dur + local * c.speed).clamp(0.0, c.dur.max(0.1))
                };
                return SourceRef {
                    path: c.path.clone(),
                    uid: Some(c.uid),
                    gen: None,
                    gen_params: c.gen_params.clone(),
                    time: src_t,
                    ofx: c.ofx.clone(),
                    ofx_chain: c.effective_ofx_chain(),
                };
            }
            acc += clen;
        }
        SourceRef {
            path: None,
            uid: None,
            gen: None,
            gen_params: bananav_suite::GeneratorParams::default(),
            time: t.max(0.0),
            ofx: None,
            ofx_chain: Vec::new(),
        }
    }

    /// Resolve one clip at an explicit timeline start (V2+ tracks).
    fn resolve_clip_at(c: &VideoClip, t: f32, start: f32) -> Option<SourceRef> {
        let clen = c.len();
        if t < start || t > start + clen + 0.001 { return None; }
        let local = (t - start).clamp(0.0, clen.max(0.0));
        let src_local = if c.reversed { (clen - local).clamp(0.0, clen.max(0.0)) } else { local };
        if let Some(gen) = c.gen {
            let gen_t = if c.reversed { (c.b * c.dur - local * c.speed).max(0.0) } else { local };
            return Some(SourceRef { path: None, uid: Some(c.uid), gen: Some(gen), gen_params: c.gen_params.clone(), time: gen_t, ofx: c.ofx.clone(), ofx_chain: c.effective_ofx_chain() });
        }
        if let Some(nested) = &c.compound {
            return Some(Self::resolve_in_clips(nested, src_local));
        }
        let src_t = if c.reversed {
            (c.b * c.dur - local * c.speed).clamp(0.0, c.dur.max(0.1))
        } else {
            (c.a * c.dur + local * c.speed).clamp(0.0, c.dur.max(0.1))
        };
        Some(SourceRef {
            path: c.path.clone(), uid: Some(c.uid), gen: None, gen_params: c.gen_params.clone(),
            time: src_t,
            ofx: c.ofx.clone(),
            ofx_chain: c.effective_ofx_chain(),
        })
    }

    fn resolve_source_at(&self, t: f32) -> SourceRef {
        let t = t.max(0.0);
        // Topmost active video track wins, so a clip placed on V2/V3 occludes V1.
        for ti in (0..self.extra_tracks.len()).rev() {
            if !self.track_active(5 + ti) { continue; }
            for c in &self.extra_tracks[ti] {
                if let Some(r) = Self::resolve_clip_at(c, t, c.start) { return r; }
            }
        }
        if !self.track_active(0) {
            return SourceRef {
                path: None, uid: None, gen: None,
                gen_params: bananav_suite::GeneratorParams::default(), time: t, ofx: None, ofx_chain: Vec::new(),
            };
        }
        Self::resolve_in_clips(&self.seq, t)
    }

    /// Source pixels for the current frame: imported image, decoded video frame
    /// (ffmpeg subprocess via `ContinuousVideoStream`), generator, or test pattern.
    fn cached_generator_frame(
        &mut self,
        kind: bananav_suite::GeneratorKind,
        w: usize,
        h: usize,
        time: f32,
        params: &bananav_suite::GeneratorParams,
    ) -> Vec<u8> {
        let tq = if kind.uses_time() { (time * 30.0).round() as i64 } else { 0 };
        let key = format!("{:?}|{}x{}|{:?}|{}", kind, w, h, params, tq);
        if let Some(frame) = self.generator_cache.get(&key) {
            return frame.clone();
        }
        let frame = bananav_suite::generate_procedural_frame_with(kind, w, h, time, params);
        if self.generator_cache.len() > 6 { self.generator_cache.clear(); }
        self.generator_cache.insert(key, frame.clone());
        frame
    }

    /// Cached resized image decode for the preview (keyed by path, size, mtime).
    fn cached_image_rgba(&mut self, path: &std::path::Path, w: usize, h: usize) -> Option<Vec<u8>> {
        let mtime = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let key = format!("img:{}:{}x{}:{}", path.display(), w, h, mtime);
        if let Some(v) = self.generator_cache.get(&key) {
            return Some(v.clone());
        }
        let img = image::open(path).ok()?;
        let rgba = img.resize_exact(w as u32, h as u32, image::imageops::FilterType::Triangle).to_rgba8().into_raw();
        if self.generator_cache.len() > 8 { self.generator_cache.clear(); }
        self.generator_cache.insert(key, rgba.clone());
        Some(rgba)
    }

    fn source_rgba(&mut self) -> Vec<u8> {
        let w = self.fw; let h = self.fh;
        self.last_source_ofx = None;
        self.last_source_ofx_chain.clear();
        self.last_source_uid = None;
        let any_video = self.track_active(0)
            || (0..self.extra_tracks.len()).any(|i| self.track_active(5 + i))
            || self.generator_kind != bananav_suite::GeneratorKind::None;
        if !any_video {
            return vec![0; w * h * 4];
        }
        let mut src = self.resolve_source_at(self.playhead);
        if self.use_proxies {
            if let Some(p) = src.path.as_ref().and_then(|p| self.proxy_paths.get(p)).cloned() {
                src.path = Some(p);
            }
        }
        self.last_source_ofx = src.ofx.clone();
        self.last_source_ofx_chain = src.ofx_chain.clone();
        self.last_source_uid = src.uid;
        if let Some(gen) = src.gen {
            let params = self.animated_generator_params(src.uid, &src.gen_params, self.playhead);
            return self.cached_generator_frame(gen, w, h, src.time, &params);
        }
        if src.path.is_none() && self.generator_kind != bananav_suite::GeneratorKind::None {
            let params = self.animated_generator_params(None, &self.generator_params, self.playhead);
            return self.cached_generator_frame(self.generator_kind, w, h, self.playhead, &params);
        }
        if let Some(path) = src.path {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            let is_img = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif");
            let is_vid = matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "flv" | "ts" | "mpg" | "mpeg");
            if is_img {
                if let Some(rgba) = self.cached_image_rgba(&path, w, h) {
                    return rgba;
                }
            } else if is_vid {
                if self.video_stream.is_none() {
                    self.video_stream = Some(realtime_av::ContinuousVideoStream::new(w as u32, h as u32, self.fps as f64));
                }
                let vf = format!("scale={}:{}", w, h);
                if let Some(vs) = self.video_stream.as_mut() {
                    if let Ok(frame) = vs.read_frame_at(&path, src.time as f64, &vf) {
                        return frame;
                    }
                    // decode failed (e.g. ffmpeg missing / bad path) -> fall through to test pattern
                    self.video_stream = None;
                }
            }
        }
        if let Some(path) = self.media_path.clone() {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif") {
                if let Some(rgba) = self.cached_image_rgba(&path, w, h) {
                    return rgba;
                }
            }
        }
        self.ensure_src();
        self.src_pix.clone()
    }

    /// Real per-pixel OpenFX-style effect, classified from the plugin identifier.
    /// Parsed GLSL shader for `path` (cached by path+mtime).
    fn glsl_program(&mut self, path: &str) -> Result<std::rc::Rc<GlslProgram>, String> {
        let mtime = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let key = format!("{path}:{mtime}");
        if let Some(r) = self.glsl_cache.get(&key) {
            return r.clone();
        }
        let parsed = std::fs::read_to_string(path)
            .map_err(|e| format!("read shader {path}: {e}"))
            .and_then(|src| parse_glsl(&src).map(std::rc::Rc::new));
        self.glsl_cache.insert(key, parsed.clone());
        parsed
    }

    /// Render `px` through the real plug-in at `binary` via its worker.
    /// Mix blends input/output; the plug-in's own parameters come from
    /// `fx.num_values`/`text_values` overlaid with the inspector sliders.
    fn apply_real_ofx(
        &mut self,
        px: &mut Vec<[f32; 3]>,
        w: usize,
        h: usize,
        fx: &OfxFx,
        binary: &std::path::Path,
        key: &str,
        mix: f32,
    ) -> Result<(), String> {
        let mut nums: std::collections::BTreeMap<String, Vec<f64>> = fx.num_values.clone();
        for p in &fx.params {
            match nums.entry(p.name.clone()).or_insert_with(Vec::new).first_mut() {
                Some(first) => *first = p.value as f64,
                None => {
                    nums.insert(p.name.clone(), vec![p.value as f64]);
                }
            }
        }
        // Per-parameter keyframes (first component) override at playhead.
        let t = self.playhead;
        for (name, v) in nums.iter_mut() {
            if let Some(av) = self.property_keyframes.number_at(&ofx_pk_key(self.last_source_uid, &fx.ident, name), t) {
                if v.is_empty() {
                    *v = vec![av as f64];
                } else {
                    v[0] = av as f64;
                }
            }
        }
        let mut values = serde_json::Map::new();
        for (name, v) in &nums {
            values.insert(name.clone(), serde_json::json!({ "num": v }));
        }
        for (name, t) in &fx.text_values {
            values.insert(name.clone(), serde_json::json!({ "text": t }));
        }
        // Transition plug-ins dropped on a clip animate with the clip's
        // own progress (unless the user keyframed/set "Transition").
        if fx.is_transition_plugin && !values.contains_key("Transition") {
            if let Some(prog) = self.clip_progress_at_playhead() {
                values.insert("Transition".into(), serde_json::json!({ "num": [prog as f64] }));
            }
        }
        let values = serde_json::Value::Object(values);
        let fps = self.fps.max(0.001) as f64;
        let duration_frames = (self.total() as f64 * fps).max(1.0);
        let time = self.playhead as f64 * fps;
        let worker = match self.ofx_workers.get_mut(key) {
            Some(wk) => wk,
            None => {
                let wk = ofx_host::OfxRenderWorker::spawn(binary, &fx.ident, fx.plugin_index)?;
                self.ofx_workers.entry(key.to_string()).or_insert(wk)
            }
        };
        let original = px.clone();
        worker.render(
            px,
            w,
            h,
            time,
            fps,
            duration_frames,
            !self.render_for_file,
            fx.is_transition_plugin,
            &values,
        )?;
        if mix < 1.0 {
            for i in 0..px.len() {
                for c in 0..3 {
                    px[i][c] = original[i][c] * (1.0 - mix) + px[i][c] * mix;
                }
            }
        }
        Ok(())
    }

    fn apply_ofx(&mut self, px: &mut Vec<[f32; 3]>, w: usize, h: usize, fx: &OfxFx) {
        if !fx.enabled { return; }
        let mix = (fx.mix / 100.0).clamp(0.0, 1.0);
        let inten = fx.intensity;
        // Real third-party OFX: render with the actual plug-in through the
        // bv-ofx host in an isolated worker subprocess. Falls through to
        // the approximate passes below only when no real binary is stored,
        // the binary is missing, or the worker failed (recorded once).
        if let Some(binary) = fx.binary_path.as_ref() {
            if binary.is_file() {
                let key = format!("{}|{}|{}", binary.display(), fx.ident, fx.plugin_index);
                if !self.ofx_worker_failed.contains_key(&key) {
                    match self.apply_real_ofx(px, w, h, fx, binary, &key, mix) {
                        Ok(()) => return,
                        Err(e) => {
                            self.ofx_workers.remove(&key);
                            self.ofx_worker_failed.insert(key, e);
                        }
                    }
                }
            }
        }
        // User GLSL shaders (ident = "GLSL:<path>"): run the subset interpreter.
        if let Some(shader_path) = fx.ident.strip_prefix("GLSL:") {
            if let Ok(prog) = self.glsl_program(shader_path) {
                let src = px.clone();
                let uniforms: Vec<(String, f32)> = fx.params.iter().map(|p| (p.name.clone(), p.value)).collect();
                if let Some(out) = eval_glsl_render(&prog, &src, w, h, self.playhead, self.fps as f64, &uniforms) {
                    let eff = (mix * inten).clamp(0.0, 1.0);
                    for (i, p) in px.iter_mut().enumerate() {
                        for c in 0..3 {
                            p[c] = p[c] * (1.0 - eff) + out[i][c] * eff;
                        }
                    }
                }
            }
            return;
        }
        // BananaV pack effects (params written on drop/apply) render with
        // their real kernels — the same code path as the preview thumbnail.
        // Transition-kind effects dropped on a clip self-transition over time.
        if let Some(fxdef) = banana_find(&fx.ident) {
            let has_banana_params = fx.params.iter().any(|p| {
                fxdef.params.iter().any(|bp| bp.name == p.name || p.name.starts_with(&format!("{}[", bp.name)))
            });
            if has_banana_params {
                let src = px.clone();
                let rendered = if fxdef.kind == bv_banana::fx::Kind::Transition {
                    banana_render_transition(
                        fxdef, &src, &src, w, h,
                        (self.playhead * 0.25).fract() as f64,
                        self.playhead as f64 * self.fps as f64,
                        self.fps as f64,
                        self.total() as f64 * self.fps as f64,
                    )
                } else {
                    banana_render_effect(
                        fxdef, &fx.params, &src, w, h,
                        self.playhead as f64 * self.fps as f64,
                        self.fps as f64,
                        self.total() as f64 * self.fps as f64,
                    )
                };
                if let Some(out) = rendered {
                    let eff = (mix * inten).clamp(0.0, 1.0);
                    for (i, p) in px.iter_mut().enumerate() {
                        for c in 0..3 {
                            p[c] = p[c] * (1.0 - eff) + out[i][c] * eff;
                        }
                    }
                    return;
                }
            }
        }
        // Named built-in effects carry their exact grade in params (written on
        // drop/apply), so a clip renders the effect that was actually dropped —
        // not the coarse 6-kind OFX approximation below.
        if let Some(g) = grade_from_ofx_params(fx) {
            let mut buf: Vec<f32> = Vec::with_capacity(px.len() * 4);
            for p in px.iter() { buf.push(p[0]); buf.push(p[1]); buf.push(p[2]); buf.push(1.0); }
            apply_grade_f32(&mut buf, w, h, &g, self.playhead);
            // Intensity scales the graded deviation (1.0 = identity blend by mix).
            let eff = (mix * inten).clamp(0.0, 1.0);
            for (i, p) in px.iter_mut().enumerate() {
                for c in 0..3 {
                    let v = buf[i * 4 + c];
                    p[c] = p[c] * (1.0 - eff) + v * eff;
                }
            }
            return;
        }
        match fx.kind {
            OfxKind::Generic => {
                let g = 1.0 + inten * 0.3;
                for p in px.iter_mut() { for c in 0..3 {
                    let orig = p[c];
                    p[c] = (orig + (orig * g - orig) * mix).clamp(0.0, 1.0);
                } }
            }
            OfxKind::Vignette => {
                let strength = inten * 0.9;
                for y in 0..h { for x in 0..w {
                    let fxp = x as f32 / w as f32; let fyp = y as f32 / h as f32;
                    let d = ((fxp - 0.5).powi(2) + (fyp - 0.5).powi(2)).sqrt() * 1.4;
                    let f = (1.0 - (d - 0.55).max(0.0) * strength * 2.5).clamp(0.0, 1.0);
                    let p = &mut px[y * w + x];
                    for c in 0..3 { p[c] = p[c] * (1.0 - mix) + p[c] * f * mix; }
                }}
            }
            OfxKind::Blur => {
                // Stored plugin params (Blur Radius) win over legacy p_a.
                let r = fx.params.iter().find(|p| p.name == "blur_amount" || p.name == "Blur Radius")
                    .map(|p| (p.value / 2.0).round().max(0.0) as usize)
                    .unwrap_or((fx.p_a * 0.5).round() as usize);
                if r >= 1 { let bl = Self::box_blur(px, w, h, r); Self::blend(px, &bl, mix); }
            }
            OfxKind::Glow => {
                // bright-pass -> blur -> screen-add; Threshold/Radius params win over p_a/p_b.
                let thr = fx.params.iter().find(|p| p.name == "threshold").map(|p| p.value).unwrap_or(fx.p_a);
                let bright: Vec<[f32;3]> = px.iter().map(|p| {
                    let lum = 0.299*p[0]+0.587*p[1]+0.114*p[2];
                    let f = ((lum - thr).max(0.0) * inten * 1.5).min(1.5);
                    [p[0]*f, p[1]*f, p[2]*f]
                }).collect();
                let r = fx.params.iter().find(|p| p.name == "radius").map(|p| p.value.round().max(1.0) as usize)
                    .unwrap_or((fx.p_b * 0.15).round().max(1.0) as usize);
                let bl = Self::box_blur(&bright, w, h, r);
                for i in 0..px.len() {
                    let p = &mut px[i];
                    for c in 0..3 { let s = p[c] + bl[i][c] * mix; p[c] = s.min(1.0); }
                }
            }
            OfxKind::Sharpen => {
                let r = 1usize;
                let bl = Self::box_blur(px, w, h, r);
                for i in 0..px.len() {
                    let p = &mut px[i];
                    for c in 0..3 {
                        let s = p[c] + inten * 0.6 * (p[c] - bl[i][c]);
                        p[c] = p[c] * (1.0 - mix) + s.clamp(0.0,1.0) * mix;
                    }
                }
            }
            OfxKind::Warp => {
                let amp = fx.p_a * 0.02;
                let freq = fx.p_b;
                let orig = px.clone();
                for y in 0..h { for x in 0..w {
                    let dx = ((y as f32 * freq * 0.1).sin() * amp * w as f32) as i32;
                    let dy = ((x as f32 * freq * 0.1).sin() * amp * h as f32) as i32;
                    let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    let p = &mut px[y * w + x]; let o = orig[sy * w + sx];
                    for c in 0..3 { p[c] = p[c] * (1.0 - mix) + o[c] * mix; }
                }}
            }
        }
    }

    fn box_blur(src: &[[f32; 3]], w: usize, h: usize, r: usize) -> Vec<[f32; 3]> {
        let mut tmp = vec![[0.0_f32; 3]; src.len()];
        // horizontal
        for y in 0..h { for x in 0..w {
            let mut acc = [0.0_f32; 3]; let mut n = 0usize;
            for k in -(r as i32)..=(r as i32) { let xx = (x as i32 + k).clamp(0, w as i32 - 1) as usize; let p = src[y * w + xx]; acc[0]+=p[0]; acc[1]+=p[1]; acc[2]+=p[2]; n+=1; }
            let n = n as f32; tmp[y * w + x] = [acc[0]/n, acc[1]/n, acc[2]/n];
        }}
        // vertical
        let mut out = vec![[0.0_f32; 3]; src.len()];
        for y in 0..h { for x in 0..w {
            let mut acc = [0.0_f32; 3]; let mut n = 0usize;
            for k in -(r as i32)..=(r as i32) { let yy = (y as i32 + k).clamp(0, h as i32 - 1) as usize; let p = tmp[yy * w + x]; acc[0]+=p[0]; acc[1]+=p[1]; acc[2]+=p[2]; n+=1; }
            let n = n as f32; out[y * w + x] = [acc[0]/n, acc[1]/n, acc[2]/n];
        }}
        out
    }

    fn blend(dst: &mut Vec<[f32; 3]>, src: &[[f32; 3]], mix: f32) {
        for i in 0..dst.len() {
            let d = &mut dst[i];
            for c in 0..3 { d[c] = d[c] * (1.0 - mix) + src[i][c] * mix; }
        }
    }


    /// Export the current graded frame (post-OFX) as a real PNG file.
    fn export_png(&self, path: &str) -> Result<(), String> {
        let w = self.fw; let h = self.fh;
        if self.last_rgba.len() != w * h * 4 {
            return Err("no frame rendered yet — move a slider first".into());
        }
        image::save_buffer(path, &self.last_rgba, w as u32, h as u32, image::ColorType::Rgba8)
            .map_err(|e| format!("png save: {e}"))
    }


    /// Clip-monitor source clip by uid: (name, timeline start, source
    /// duration, clip). Searches V1 (cumulative starts) and V2+ tracks.
    fn monitor_clip_info(&self) -> Option<(String, f32, f32, VideoClip)> {
        let uid = self.monitor_clip_uid?;
        let mut acc = 0.0_f32;
        for c in &self.seq {
            if c.uid == uid {
                return Some((c.name.clone(), acc, c.dur, c.clone()));
            }
            acc += c.len();
        }
        for tr in &self.extra_tracks {
            for c in tr {
                if c.uid == uid {
                    return Some((c.name.clone(), c.start, c.dur, c.clone()));
                }
            }
        }
        None
    }

    /// Progress (0..1) of the current source clip at the playhead.
    fn clip_progress_at_playhead(&self) -> Option<f32> {
        let uid = self.last_source_uid?;
        let mut acc = 0.0_f32;
        for c in &self.seq {
            if c.uid == uid {
                let len = c.len().max(0.001);
                return Some(((self.playhead - acc) / len).clamp(0.0, 1.0));
            }
            acc += c.len();
        }
        for tr in &self.extra_tracks {
            for c in tr {
                if c.uid == uid {
                    let len = c.len().max(0.001);
                    return Some(((self.playhead - c.start) / len).clamp(0.0, 1.0));
                }
            }
        }
        None
    }

    /// Timeline time that shows `monitor_src_t` of the monitor clip.
    fn monitor_timeline_time(&self) -> Option<f32> {
        let (_, start, _, c) = self.monitor_clip_info()?;
        let speed = c.speed.max(0.001);
        let local = if c.reversed {
            ((c.b * c.dur) - self.monitor_src_t) / speed
        } else {
            (self.monitor_src_t - (c.a * c.dur)) / speed
        };
        Some((start + local).clamp(start, start + c.len().max(0.0)))
    }

    /// Source time of timeline time `t` inside clip `c` placed at `start`.
    fn clip_source_time_at(c: &VideoClip, start: f32, t: f32) -> f32 {
        let local = (t - start).clamp(0.0, c.len().max(0.0));
        if c.reversed {
            (c.b * c.dur - local * c.speed).clamp(0.0, c.dur.max(0.1))
        } else {
            (c.a * c.dur + local * c.speed).clamp(0.0, c.dur.max(0.1))
        }
    }

    fn render_preview(&mut self, ui: &mut Ui, ctx: &egui::Context) -> Rect {
        // Only recompute pixels when the timeline or controls actually changed.
        // This keeps paused scrubbing/interaction responsive and avoids restarting
        // the ffmpeg pipe on every UI frame.
        // Clip-monitor tab: temporarily point the playhead at the monitor
        // clip's source time so the whole preview pipeline (grades, OFX,
        // transitions) renders that source frame; restore right after.
        let saved_ph = self.playhead;
        if self.monitor_clip {
            if let Some(t) = self.monitor_timeline_time() {
                if (t - self.monitor_last_tl_t).abs() > 1e-4 {
                    self.monitor_last_tl_t = t;
                    self.dirty = true;
                }
                self.playhead = t;
            }
        }
        self.recompute_frame(ctx);
        if self.monitor_clip {
            self.playhead = saved_ph;
        }
        let pw = ui.available_width();
        let ph = (pw * self.fh as f32 / self.fw.max(1) as f32).min((ui.available_height() - 28.0).max(80.0)).max(80.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(pw, ph), Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(rect, 8.0, Color32::from_rgb(8, 8, 10));
        let mon_label = if self.monitor_clip {
            match self.monitor_clip_info() {
                Some((nm, _, _, _)) => format!("Clip Monitor — {nm}"),
                None => "Clip Monitor".to_string(),
            }
        } else {
            "Project Monitor".to_string()
        };
        p.text(rect.left_top() + vec2(8.0, 6.0), egui::Align2::LEFT_TOP, mon_label, FontId::proportional(11.0), Color32::from_rgba_unmultiplied(239,240,241,180));
        // **Zoom preview**: scale image inside `rect`, centered. `preview_zoom`=1 fit;
        // >1 zoom in, <1 zoom out. Does not change `fw/fh` render resolution.
        let zoom = self.preview_zoom.clamp(PREVIEW_ZOOM_MIN, PREVIEW_ZOOM_MAX);
        let fit_scale = (rect.width() / self.fw.max(1) as f32).min(rect.height() / self.fh.max(1) as f32);
        let img_w = self.fw.max(1) as f32 * fit_scale * zoom;
        let img_h = self.fh.max(1) as f32 * fit_scale * zoom;
        let img_rect = Rect::from_center_size(rect.center(), vec2(img_w, img_h));
        // CapCut-style monitor framing: soft drop shadow under the picture.
        p.rect_filled(img_rect.translate(vec2(0.0, 6.0)), 8.0, Color32::from_rgba_unmultiplied(0, 0, 0, 110));
        if let Some(tex) = &self.out_tex {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.with_clip_rect(rect).image(tex.id(), img_rect, uv, Color32::WHITE);
            // Before/after compare with a draggable split handle (CapCut-style
            // compare slider): drag the pill to move the Before/After edge.
            if self.preview_before_after {
                let src = self.source_rgba();
                let cimg = ColorImage::from_rgba_unmultiplied([self.fw, self.fh], &src);
                if let Some(tex) = &mut self.before_tex {
                    tex.set(cimg, egui::TextureOptions::default());
                } else {
                    self.before_tex = Some(ctx.load_texture("before_preview", cimg, egui::TextureOptions::default()));
                }
                let mut pending_split: Option<f32> = None;
                if let Some(before) = &self.before_tex {
                    let mid = img_rect.left() + img_rect.width() * self.preview_ba_split;
                    let left_img = Rect::from_min_max(img_rect.left_top(), pos2(mid, img_rect.bottom()));
                    p.with_clip_rect(left_img).image(before.id(), img_rect, uv, Color32::WHITE);
                    p.line_segment([pos2(mid, img_rect.top()), pos2(mid, img_rect.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
                    p.text(pos2(img_rect.left() + 8.0, img_rect.bottom() - 10.0), egui::Align2::LEFT_BOTTOM, "Before", FontId::proportional(11.0), Color32::WHITE);
                    p.text(pos2(img_rect.right() - 8.0, img_rect.bottom() - 10.0), egui::Align2::RIGHT_BOTTOM, "After", FontId::proportional(11.0), Color32::WHITE);
                    // Draggable compare handle: white pill with a B/A chip.
                    let handle_r = Rect::from_center_size(pos2(mid, img_rect.center().y), vec2(26.0, 52.0));
                    let hr = ui.interact(handle_r, Id::new("monitor_ba_split"), Sense::click_and_drag());
                    if hr.hovered() || hr.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if hr.dragged() {
                        if let Some(ptr) = hr.interact_pointer_pos() {
                            pending_split = Some(ba_split_fraction(ptr.x, img_rect.left(), img_rect.width()));
                        }
                    }
                    let pill = Rect::from_center_size(pos2(mid, img_rect.center().y), vec2(20.0, 40.0));
                    p.rect_filled(pill, 6.0, Color32::WHITE);
                    p.text(pill.center(), egui::Align2::CENTER_CENTER, "B/A", FontId::proportional(9.0), Color32::BLACK);
                }
                if let Some(s) = pending_split { self.preview_ba_split = s; }
            }
        }
        // CapCut-style monitor frame: thin light border around the picture.
        p.rect_stroke(img_rect, 8.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 46)));
        // safe frame + center crosshair (Vegas-style)
        let safe = img_rect.shrink2(vec2(img_rect.width() * 0.05, img_rect.height() * 0.05));
        p.rect_stroke(safe, 0.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 38)));
        p.line_segment([pos2(img_rect.center().x - 8.0, img_rect.center().y), pos2(img_rect.center().x + 8.0, img_rect.center().y)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)));
        p.line_segment([pos2(img_rect.center().x, img_rect.center().y - 8.0), pos2(img_rect.center().x, img_rect.center().y + 8.0)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)));
        if self.preview_transform_mode {
            let box_rect = img_rect.shrink2(vec2(img_rect.width() * 0.09, img_rect.height() * 0.09));
            p.rect_stroke(box_rect, 0.0, Stroke::new(1.5_f32, ACCENT));
            let s = 4.0_f32;
            for cp in [box_rect.left_top(), box_rect.right_top(), box_rect.left_bottom(), box_rect.right_bottom()] {
                p.rect_filled(Rect::from_center_size(cp, vec2(s * 2.0, s * 2.0)), 1.0, BG);
                p.rect_stroke(Rect::from_center_size(cp, vec2(s * 2.0, s * 2.0)), 1.0, Stroke::new(1.5_f32, ACCENT));
            }
            p.text(box_rect.left_top() + vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM, "Transform", FontId::proportional(11.0), ACCENT);
        }
        // Text overlays are baked into `last_rgba` by `recompute_frame`, using
        // source-resolution type scaling for both preview and export.
        // overlay picture-in-picture — V2 track M/S is respected. Imported
        // image/video overlays draw their real poster frame; placeholders
        // remain for named-but-unlinked overlays.
        if self.track_active(1) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            for o in &self.overlays {
                if self.playhead < o.start || self.playhead > o.start + o.dur { continue; }
                let w = img_rect.width() * o.s / 100.0; let h = w * 9.0 / 16.0;
                let cx = img_rect.left() + o.x / 100.0 * img_rect.width(); let cy = img_rect.top() + o.y / 100.0 * img_rect.height();
                let r = Rect::from_center_size(pos2(cx, cy), vec2(w, h));
                let alpha = (255.0 * (o.o / 100.0).clamp(0.0, 1.0)) as u8;
                let tex_opts = egui::TextureOptions::default();
                let is_vid = o.path.as_ref()
                    .and_then(|p| p.extension().and_then(|e| e.to_str()))
                    .map(|e| matches!(e.to_lowercase().as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v"))
                    .unwrap_or(false);
                let tex_id: Option<egui::TextureId> = o.path.as_ref().and_then(|path| {
                    if is_vid {
                        if self.overlay_stream.is_none() {
                            self.overlay_stream = Some(realtime_av::ContinuousVideoStream::new(
                                self.fw as u32, self.fh as u32, self.fps as f64,
                            ));
                        }
                        let vf = format!("scale={}:{}", self.fw, self.fh);
                        let local = (self.playhead - o.start).max(0.0);
                        // Throttle overlay decode to the preview rate (was every UI frame).
                        let rate = self.preview_fps.target_fps(self.fps).min(if self.preview_fps == PreviewFps::Unlimited { 1000.0 } else { 60.0 }).max(1.0);
                        let bucket = (local as f64 * rate as f64).floor() as i64;
                        if self.overlay_frame_key.get(path) == Some(&bucket) {
                            if let Some(tex) = self.overlay_tex.get(path) { return Some(tex.id()); }
                        }
                        let frame = self.overlay_stream.as_mut()
                            .and_then(|vs| vs.read_frame_at(path, local as f64, &vf).ok())?;
                        self.overlay_frame_key.insert(path.clone(), bucket);
                        let cimg = ColorImage::from_rgba_unmultiplied([self.fw, self.fh], &frame);
                        if let Some(tex) = self.overlay_tex.get_mut(path) {
                            tex.set(cimg, tex_opts);
                            Some(tex.id())
                        } else {
                            let tex = ctx.load_texture(
                                format!("overlay_{}", path.to_string_lossy()), cimg, tex_opts,
                            );
                            let id = tex.id();
                            self.overlay_tex.insert(path.clone(), tex);
                            Some(id)
                        }
                    } else if let Some(tex) = self.overlay_tex.get(path) {
                        Some(tex.id())
                    } else {
                        let img = image::open(path).ok()?.to_rgba8();
                        let (iw, ih) = img.dimensions();
                        let cimg = ColorImage::from_rgba_unmultiplied([iw as usize, ih as usize], img.as_raw());
                        let tex = ctx.load_texture(
                            format!("overlay_{}", path.to_string_lossy()), cimg, tex_opts,
                        );
                        let id = tex.id();
                        self.overlay_tex.insert(path.clone(), tex);
                        Some(id)
                    }
                });
                if let Some(id) = tex_id {
                    p.image(id, r, uv, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
                } else {
                    p.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(40, 40, 40, alpha));
                    p.text(r.center(), egui::Align2::CENTER_CENTER, &o.nm, FontId::proportional(11.0), SUB);
                }
                p.rect_stroke(r, 2.0, Stroke::new(1.0_f32, ACCENT));
            }
        }
        if resp.dragged() || resp.clicked() || resp.drag_released() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * self.total();
                self.playhead = t;
                self.seek_request = Some(t);
                self.dirty = true;
            }
        }
        // slim preview toolbar
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(fmt_tc_frames(self.playhead)).color(INK).font(FontId::monospace(11.0)));
            ui.label(RichText::new(format!("frame {}", (self.playhead * self.fps.max(1.0)).round() as i64)).color(SUB).size(10.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!(
                    "eng·{} · {}×{} · {:.0}p · {:.2}×",
                    media_engine::engine_label(), self.source_w, self.source_h, self.fps, self.speed
                )).color(SUB).size(10.0));
            });
        });
        rect
    }

    fn render_inspector(&mut self, ui: &mut Ui) {
        let before = self.kf_pack();
        ui.add_space(6.0);
        ui.label(RichText::new("Properties").color(INK).size(13.0));
        ui.add_space(4.0);
        let groups: [(&str, usize); 6] = [("Basic", 0), ("Color", 1), ("Effects", 2), ("Distort", 3), ("Mask & text", 4), ("Tracks", 5)];
        for (title, gi) in groups {
            CollapsingHeader::new(RichText::new(title).color(INK).size(12.0)).default_open(self.grp_open[gi]).show(ui, |ui| {
                match gi {
                    0 => {
                        slider_row_f(ui, "Speed", &mut self.speed, 0.25, 3.0, 0.01, |v| format!("{:.2}×", v));
                        // Preview quality: Low / Medium / Source. Source = no downscale.
                        let q = select_row(ui, "Preview quality", self.preview_quality, PreviewQuality::ALL);
                        if q != self.preview_quality { self.set_preview_quality(q); }
                        // Preview fps: Low / Medium / Source. vsync=false; target 120FPS not measured.
                        let pf = select_row(ui, "Preview fps", self.preview_fps, PreviewFps::ALL);
                        if pf != self.preview_fps { self.preview_fps = pf; ui.ctx().request_repaint(); }
                        ui.checkbox(&mut self.use_proxies, "Use proxies for preview");
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!self.proxy_running, egui::Button::new("Generate Proxies (FFmpeg)")).clicked() {
                                self.proxy_generate_requested = true;
                                self.status = "Proxy generation requested…".into();
                            }
                            if ui.add_enabled(self.proxy_running, egui::Button::new("Cancel")).clicked() {
                                self.proxy_cancel_requested = true;
                            }
                            if ui.button("Clear proxies").clicked() {
                                self.proxy_paths.clear();
                                self.proxy_status_msg = "Proxies cleared.".into();
                                self.status = self.proxy_status_msg.clone();
                            }
                        });
                        ui.label(RichText::new(format!("Proxies mapped: {}", self.proxy_paths.len())).color(SUB).size(10.5));
                        if !self.proxy_paths.is_empty() {
                            egui::CollapsingHeader::new(RichText::new("Proxy mappings").size(10.5)).show(ui, |ui| {
                                let mut remove: Option<std::path::PathBuf> = None;
                                let mut relink: Option<(std::path::PathBuf, std::path::PathBuf)> = None;
                                let proxy_items: Vec<(std::path::PathBuf, std::path::PathBuf)> = self.proxy_paths.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                                for (src, dst) in proxy_items {
                                    ui.horizontal(|ui| {
                                        let sname = src.file_name().and_then(|n| n.to_str()).unwrap_or("src");
                                        let dname = dst.file_name().and_then(|n| n.to_str()).unwrap_or("proxy");
                                        ui.label(RichText::new(format!("{sname} → {dname}")).color(SUB).size(10.0));
                                        if ui.small_button("Remove").clicked() { remove = Some(src.clone()); }
                                        if ui.small_button("Relink").clicked() {
                                            if let Some(p) = media_engine::pick_file_dialog("Select proxy media") {
                                                relink = Some((src.clone(), p));
                                            }
                                        }
                                    });
                                }
                                if let Some(k) = remove { self.proxy_paths.remove(&k); self.proxy_status_msg = "Proxy mapping removed.".into(); }
                                if let Some((src, dst)) = relink { self.proxy_paths.insert(src, dst); self.proxy_status_msg = "Proxy relinked.".into(); self.status = self.proxy_status_msg.clone(); }
                            });
                        }
                        if self.proxy_running {
                            let ratio = if self.proxy_total > 0 { self.proxy_done as f32 / self.proxy_total.max(1) as f32 } else { 0.0 };
                            ui.add(egui::ProgressBar::new(ratio.clamp(0.0, 1.0)).text(format!("{}/{}", self.proxy_done, self.proxy_total)));
                        }
                        if self.proxy_running || !self.proxy_status_msg.is_empty() {
                            ui.label(RichText::new(&self.proxy_status_msg).color(SUB).size(11.0));
                        }
                        // Zoom preview (not render resolution). fit=1.0.
                        slider_row_f(ui, "Zoom preview", &mut self.preview_zoom, PREVIEW_ZOOM_MIN, PREVIEW_ZOOM_MAX, 0.05, |v| format!("{:.0}%", v * 100.0));
                        if ui.button("Fit preview").clicked() { self.preview_zoom = 1.0; }
                        // Lua scripting. `LUA_ENABLED` honest; no fake.
                        ui.label(RichText::new(if lua::LUA_ENABLED { "Lua 5.4 (mlua)" } else { "Lua (build with --features lua)" }).color(SUB).size(11.0));
                        ui.add(egui::TextEdit::multiline(&mut self.lua_script).desired_rows(3));
                        if ui.button("Run Lua").clicked() {
                            match lua::eval_lua(&self.lua_script) {
                                Ok(out) => self.status = format!("Lua: {out}"),
                                Err(e) => self.status = format!("Lua error: {e}"),
                            }
                        }
                        let old_vtr = self.vtr_type;
                        self.vtr_type = select_row(ui, "Transition (clip start & end)", self.vtr_type, &[(TransType::None, "None"), (TransType::Fade, "Fade through black"), (TransType::Dissolve, "Dissolve"), (TransType::DipToWhite, "Dip to white"), (TransType::Wipe, "Wipe"), (TransType::Slide, "Slide"), (TransType::Zoom, "Zoom"), (TransType::CubeTurn, "Cube Turn (3D)"), (TransType::CardFlip, "Card Flip (3D)"), (TransType::WhipPan, "Whip Pan")]);
                        if self.vtr_type != old_vtr { self.vtr_banana = None; }
                        slider_row_f(ui, "Duration", &mut self.vtr_dur, 0.1, 3.0, 0.1, |v| format!("{:.1} s", v));
                        self.look = select_row(ui, "Look", self.look, &[(LookType::None, "None"), (LookType::Grayscale, "Grayscale"), (LookType::Sepia, "Sepia"), (LookType::Invert, "Invert")]);
                        self.mirror = select_row(ui, "Mirror", self.mirror, &[(MirrorType::None, "None"), (MirrorType::Left, "Left → right"), (MirrorType::Right, "Right → left"), (MirrorType::Top, "Top → bottom"), (MirrorType::Bottom, "Bottom → top")]);
                        ui.checkbox(&mut self.preview_transform_mode, "Show transform handles in preview");
                    }
                    1 => {
                        slider_row_f(ui, "Brightness", &mut self.vb, 0.0, 200.0, 1.0, |v| format!("{}%", v as i32));
                        slider_row_f(ui, "Contrast", &mut self.vc, 0.0, 200.0, 1.0, |v| format!("{}%", v as i32));
                        slider_row_f(ui, "Saturation", &mut self.vs, 0.0, 300.0, 1.0, |v| format!("{}%", v as i32));
                        slider_row_f(ui, "Hue", &mut self.vh, 0.0, 360.0, 1.0, |v| format!("{}°", v as i32));
                        ui.label(RichText::new("Color curves").color(SUB).size(11.0));
                        self.vcv_ch = select_row(ui, "Channel", self.vcv_ch, &[(CurveCh::Rgb, "RGB"), (CurveCh::R, "Red"), (CurveCh::G, "Green"), (CurveCh::B, "Blue")]);
                        self.render_curves(ui);
                        ui.label(RichText::new("Color wheels — shadows · midtones · highlights").color(SUB).size(11.0));
                        ui.horizontal(|ui| { self.render_wheel(ui, "sh", 0); self.render_wheel(ui, "mid", 1); self.render_wheel(ui, "hi", 2); });
                        ui.label(RichText::new("HSL by color").color(SUB).size(11.0));
                        self.vhsl_b = select_row_u8(ui, "Color", self.vhsl_b, &["Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Purple", "Magenta"]);
                        slider_row_f(ui, "Hue", &mut self.vhsl_h, -100.0, 100.0, 1.0, |v| format!("{:+}", v as i32));
                        slider_row_f(ui, "Saturation", &mut self.vhsl_s, -100.0, 100.0, 1.0, |v| format!("{:+}", v as i32));
                        slider_row_f(ui, "Luminance", &mut self.vhsl_l, -100.0, 100.0, 1.0, |v| format!("{:+}", v as i32));
                    }
                    2 => {
                        slider_row_f(ui, "Blur", &mut self.vbl, 0.0, 12.0, 0.5, |v| format!("{}px", v as i32));
                        slider_row_f(ui, "Vignette", &mut self.vv, 0.0, 1.0, 0.05, |v| format!("{:.2}", v));
                        slider_row_f(ui, "Film grain", &mut self.vgr, 0.0, 1.0, 0.05, |v| format!("{:.2}", v));
                        slider_row_f(ui, "Scanlines", &mut self.vsc, 0.0, 1.0, 0.05, |v| format!("{:.2}", v));
                        slider_row_f(ui, "Pixelate (px)", &mut self.vpx, 0.0, 60.0, 1.0, |v| format!("{:.0}", v));
                        slider_row_f(ui, "Glitch", &mut self.vgl, 0.0, 1.0, 0.05, |v| format!("{:.2}", v));
                        slider_row_f(ui, "Posterize", &mut self.vpo, 0.0, 1.0, 0.05, |v| format!("{:.2}", v));
                        slider_row_f(ui, "RGB split (px)", &mut self.vrgb, 0.0, 40.0, 1.0, |v| format!("{:.0}", v));
                        slider_row_f(ui, "Kaleidoscope", &mut self.vkl, 0.0, 12.0, 1.0, |v| format!("{:.0}", v));
                        slider_row_f(ui, "Camera shake", &mut self.vsk, 0.0, 40.0, 1.0, |v| format!("{:.0}", v));
                        slider_row_f(ui, "Motion trail", &mut self.vtl, 0.0, 0.9, 0.05, |v| format!("{:.2}", v));
                    }
                    3 => {
                        slider_row_f(ui, "Wave — horizontal", &mut self.vwh, 0.0, 60.0, 0.5, |v| format!("{:.2}", v));
                        slider_row_f(ui, "Wave — vertical", &mut self.vwv, 0.0, 60.0, 0.5, |v| format!("{:.2}", v));
                        slider_row_f(ui, "3D tilt", &mut self.vtilt, -1.0, 1.0, 0.01, |v| format!("{:.2}", v));
                        slider_row_f(ui, "3D yaw", &mut self.vyaw, -1.0, 1.0, 0.01, |v| format!("{:.2}", v));
                        slider_row_f(ui, "Cube rotation (°)", &mut self.vcube, 0.0, 90.0, 0.5, |v| format!("{:.2}", v));
                    }
                    4 => {
                        self.vmk_type = select_row(ui, "Mask", self.vmk_type, &[(MaskType::None, "None"), (MaskType::Ellipse, "Ellipse"), (MaskType::Rect, "Rectangle"), (MaskType::Linear, "Linear gradient")]);
                        if self.vmk_type != MaskType::None {
                            slider_row_f(ui, "Center X %", &mut self.vmk_x, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                            slider_row_f(ui, "Center Y %", &mut self.vmk_y, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                            slider_row_f(ui, "Size %", &mut self.vmk_s, 5.0, 100.0, 1.0, |v| format!("{}", v as i32));
                            slider_row_f(ui, "Feather (px)", &mut self.vmk_f, 0.0, 80.0, 1.0, |v| format!("{}", v as i32));
                            ui.checkbox(&mut self.vmk_i, "Invert mask");
                        }
                        ui.label(RichText::new("Text overlay").color(SUB).size(11.0));
                        ui.text_edit_singleline(&mut self.vtx_text);
                        slider_row_f(ui, "Size (% of height)", &mut self.vtx_size, 3.0, 25.0, 1.0, |v| format!("{}", v as i32));
                        slider_row_f(ui, "X %", &mut self.vtx_x, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                        slider_row_f(ui, "Y %", &mut self.vtx_y, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                        slider_row_f(ui, "Start (s)", &mut self.vtx_a, 0.0, 60.0, 0.1, |v| format!("{:.1}", v));
                        slider_row_f(ui, "End (s, 0 = to end)", &mut self.vtx_b, 0.0, 60.0, 0.1, |v| format!("{:.1}", v));
                        ui.horizontal(|ui| { ui.label(RichText::new("Color").color(SUB).size(11.0)); ui.color_edit_button_srgba(&mut self.vtx_col); });
                        if ui.add(egui::Button::new("+ Add text").fill(TBBG).rounding(Rounding::same(20.0))).clicked() {
                            self.texts.push(TextOverlay { uid: fresh_clip_uid(), t: if self.vtx_text.is_empty() { "Text".into() } else { self.vtx_text.clone() }, size: self.vtx_size, x: self.vtx_x, y: self.vtx_y, a: self.vtx_a, b: if self.vtx_b == 0.0 { 1e9 } else { self.vtx_b }, col: self.vtx_col, track: 0 });
                        }
                        for i in (0..self.texts.len()).rev() {
                            ui.horizontal(|ui| {
                                let t = &self.texts[i];
                                ui.label(RichText::new(format!("“{}” {:.1}s–{}", t.t, t.a, if t.b > 1e8 { "end".to_string() } else { format!("{:.1}s", t.b) })).color(SUB).size(11.0));
                                if ui.small_button("✕").clicked() { self.texts.remove(i); }
                            });
                        }
                    }
                    5 => {
                        ui.label(RichText::new("Overlay track (V2) — picture-in-picture").color(SUB).size(11.0));
                        slider_row_f(ui, "Starts at (s)", &mut self.vov_t, 0.0, 60.0, 0.1, |v| format!("{:.1}", v));
                        slider_row_f(ui, "X %", &mut self.vov_x, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                        slider_row_f(ui, "Y %", &mut self.vov_y, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                        slider_row_f(ui, "Size %", &mut self.vov_s, 5.0, 100.0, 1.0, |v| format!("{}", v as i32));
                        slider_row_f(ui, "Opacity %", &mut self.vov_o, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                        if ui.small_button("+ Add overlay").clicked() {
                            self.overlays.push(OverlayClip { uid: fresh_clip_uid(), nm: format!("overlay_{}", self.overlays.len() + 1), dur: 5.0, start: self.vov_t, x: self.vov_x, y: self.vov_y, s: self.vov_s, o: self.vov_o, path: self.media_path.clone() });
                        }
                        ui.label(RichText::new("Music track (A2)").color(SUB).size(11.0));
                        slider_row_f(ui, "Starts at (s)", &mut self.vmu_t, 0.0, 60.0, 0.1, |v| format!("{:.1}", v));
                        slider_row_f(ui, "Volume %", &mut self.vmu_v, 0.0, 100.0, 1.0, |v| format!("{}", v as i32));
                        if ui.small_button("+ Add music").clicked() {
                            self.music.push(MusicClip {
                                uid: fresh_clip_uid(),
                                nm: format!("music_{}", self.music.len() + 1), dur: 8.0,
                                track: 0, start: self.vmu_t, vol: self.vmu_v, speed: 1.0, path: self.media_path.clone(),
                            });
                        }
                    }
                    _ => {}
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("◆ Add keyframe").fill(TBBG).rounding(Rounding::same(4.0))).clicked() { self.upsert_kf(self.kf_pack()); }
            if ui.add(egui::Button::new("Clear keyframes").fill(TBBG).rounding(Rounding::same(4.0))).clicked() { self.keyframes.clear(); }
        });
        ui.label(RichText::new(if self.keyframes.is_empty() { "No keyframes — sliders are constant.".into() } else { format!("{} keyframe(s): {}", self.keyframes.len(), self.keyframes.iter().map(|k| format!("{:.1}s", k.t)).collect::<Vec<_>>().join(", ")) }).color(SUB).size(10.0));
        ui.add_space(8.0);
        CollapsingHeader::new(RichText::new("BananaV ACES 1.3 · LGG · Scopes · Generators").color(ACCENT).size(12.0))
            .default_open(true)
            .show(ui, |ui| {
                ui.checkbox(&mut self.aces_enabled, "Enable ACES 1.3 (32-bit float RRT + ODT)");
                self.aces_view = select_row(
                    ui,
                    "ACES ODT View",
                    self.aces_view,
                    &[
                        (bananav_suite::AcesViewTransform::SrgbRec709, "ACES 1.3 sRGB / Rec.709"),
                        (bananav_suite::AcesViewTransform::Rec2020Pq, "ACES 1.3 Rec.2020 PQ (HDR10)"),
                        (bananav_suite::AcesViewTransform::DciP3, "ACES 1.3 DCI-P3 D65"),
                        (bananav_suite::AcesViewTransform::AcesCctLog, "ACEScct Working Log"),
                        (bananav_suite::AcesViewTransform::LinearAces2065, "ACES2065-1 Scene Linear"),
                    ],
                );
                ui.add_space(4.0);
                ui.label(RichText::new("ASC-CDL Lift / Gamma / Gain / Offset (Master)").color(SUB).size(11.0));
                let mut m_lift = self.lgg_lift[0];
                let mut m_gamma = self.lgg_gamma[0];
                let mut m_gain = self.lgg_gain[0];
                let mut m_off = self.lgg_offset[0];
                slider_row_f(ui, "Lift (Shadows)", &mut m_lift, -0.5, 0.5, 0.01, |v| format!("{:+.2}", v));
                slider_row_f(ui, "Gamma (Midtones)", &mut m_gamma, 0.2, 2.5, 0.01, |v| format!("{:.2}", v));
                slider_row_f(ui, "Gain (Highlights)", &mut m_gain, 0.2, 2.5, 0.01, |v| format!("{:.2}", v));
                slider_row_f(ui, "Offset", &mut m_off, -0.5, 0.5, 0.01, |v| format!("{:+.2}", v));
                self.lgg_lift = [m_lift; 3];
                self.lgg_gamma = [m_gamma; 3];
                self.lgg_gain = [m_gain; 3];
                self.lgg_offset = [m_off; 3];

                ui.add_space(4.0);
                let prev_generator = self.generator_kind;
                let mut generator_options: Vec<(bananav_suite::GeneratorKind, &'static str)> =
                    vec![(bananav_suite::GeneratorKind::None, "Source Media (Off)")];
                generator_options.extend(
                    bananav_suite::GeneratorKind::GENERATORS
                        .iter()
                        .map(|&g| (g, g.label())),
                );
                self.generator_kind = select_row(
                    ui,
                    "Generator Source",
                    self.generator_kind,
                    &generator_options,
                );
                if prev_generator != self.generator_kind { self.dirty = true; }
                if self.generator_kind != bananav_suite::GeneratorKind::None {
                    let mut params = self.generator_params.clone();
                    if generator_params_ui(ui, self.generator_kind, &mut params, "live", self.playhead, &mut self.property_keyframes) {
                        self.generator_params = params;
                        self.dirty = true;
                    }
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.show_scopes, "Live Video Scope");
                    self.scope_kind = select_row(
                        ui,
                        "",
                        self.scope_kind,
                        &[
                            (bananav_suite::VideoScopeKind::Histogram, "Histogram"),
                            (bananav_suite::VideoScopeKind::WaveformLuma, "Waveform"),
                            (bananav_suite::VideoScopeKind::RgbParade, "RGB Parade"),
                            (bananav_suite::VideoScopeKind::Vectorscope, "Vectorscope"),
                        ],
                    );
                });
                if self.show_scopes && !self.last_rgba.is_empty() {
                    let (srect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 82.0), Sense::hover());
                    let sp = ui.painter();
                    sp.rect_filled(srect, 3.0, BG);
                    sp.rect_stroke(srect, 3.0, Stroke::new(1.0_f32, LINE));
                    let fw = self.fw.max(1);
                    let fh = self.fh.max(1);
                    let step_x = (fw / 180).max(1);
                    let step_y = (fh / 80).max(1);
                    let inner = srect.shrink(3.0);
                    match self.scope_kind {
                        bananav_suite::VideoScopeKind::Histogram => {
                            let mut bins = [0u32; 64];
                            for px in self.last_rgba.chunks_exact(4) {
                                let luma = ((px[0] as u32 * 299 + px[1] as u32 * 587 + px[2] as u32 * 114) / 1000).min(255);
                                bins[(luma as usize * 63) / 255] += 1;
                            }
                            let max_b = (*bins.iter().max().unwrap_or(&1)).max(1) as f32;
                            let bw = inner.width() / 64.0;
                            for (bi, &cnt) in bins.iter().enumerate() {
                                let h = (cnt as f32 / max_b) * (inner.height() - 2.0);
                                let x = inner.left() + bi as f32 * bw;
                                sp.rect_filled(
                                    Rect::from_min_max(pos2(x, inner.bottom() - h), pos2(x + bw * 0.85, inner.bottom())),
                                    0.0,
                                    ACCENT,
                                );
                            }
                        }
                        bananav_suite::VideoScopeKind::WaveformLuma => {
                            for y in (0..fh).step_by(step_y) {
                                for x in (0..fw).step_by(step_x) {
                                    let i = ((y * fw + x) * 4) as usize;
                                    if i + 2 >= self.last_rgba.len() { continue; }
                                    let p = &self.last_rgba[i..i + 3];
                                    let luma = (p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114) / 255.0;
                                    let at = pos2(
                                        inner.left() + x as f32 / fw as f32 * inner.width(),
                                        inner.bottom() - luma * inner.height(),
                                    );
                                    sp.circle_filled(at, 0.8, Color32::from_rgba_unmultiplied(120, 235, 200, 55));
                                }
                            }
                        }
                        bananav_suite::VideoScopeKind::RgbParade => {
                            for (ci, col) in [
                                Color32::from_rgba_unmultiplied(255, 70, 70, 60),
                                Color32::from_rgba_unmultiplied(70, 235, 90, 60),
                                Color32::from_rgba_unmultiplied(80, 140, 255, 60),
                            ].into_iter().enumerate() {
                                let third = inner.width() / 3.0;
                                sp.line_segment(
                                    [pos2(inner.left() + (ci + 1) as f32 * third, inner.top()), pos2(inner.left() + (ci + 1) as f32 * third, inner.bottom())],
                                    Stroke::new(1.0_f32, LINE),
                                );
                                for y in (0..fh).step_by(step_y) {
                                    for x in (0..fw).step_by(step_x) {
                                        let i = ((y * fw + x) * 4) as usize;
                                        if i + ci >= self.last_rgba.len() { continue; }
                                        let v = self.last_rgba[i + ci] as f32 / 255.0;
                                        let at = pos2(
                                            inner.left() + ci as f32 * third + x as f32 / fw as f32 * third,
                                            inner.bottom() - v * inner.height(),
                                        );
                                        sp.circle_filled(at, 0.7, col);
                                    }
                                }
                            }
                        }
                        bananav_suite::VideoScopeKind::Vectorscope => {
                            let c = inner.center();
                            let rad = inner.height() * 0.46;
                            for r in [0.33_f32, 0.66, 1.0] {
                                sp.circle_stroke(c, rad * r, Stroke::new(1.0_f32, Color32::from_rgb(52, 62, 58)));
                            }
                            sp.line_segment([pos2(c.x - rad, c.y), pos2(c.x + rad, c.y)], Stroke::new(1.0_f32, Color32::from_rgb(52, 62, 58)));
                            sp.line_segment([pos2(c.x, c.y - rad), pos2(c.x, c.y + rad)], Stroke::new(1.0_f32, Color32::from_rgb(52, 62, 58)));
                            for y in (0..fh).step_by(step_y) {
                                for x in (0..fw).step_by(step_x) {
                                    let i = ((y * fw + x) * 4) as usize;
                                    if i + 2 >= self.last_rgba.len() { continue; }
                                    let r = self.last_rgba[i] as f32 / 255.0 - 0.5;
                                    let g = self.last_rgba[i + 1] as f32 / 255.0 - 0.5;
                                    let b = self.last_rgba[i + 2] as f32 / 255.0 - 0.5;
                                    let cb = (b - r) * 1.4;
                                    let cr = (r - g) * 1.4;
                                    let at = c + vec2(cb * rad, -cr * rad);
                                    if inner.contains(at) {
                                        sp.circle_filled(at, 0.8, Color32::from_rgba_unmultiplied(90, 240, 170, 55));
                                    }
                                }
                            }
                        }
                    }
                }
            });
        let after = self.kf_pack();
        if before != after {
            self.dirty = true;
            if !self.keyframes.is_empty() { self.upsert_kf(after); }
        }
    }

    fn render_curves(&mut self, ui: &mut Ui) {
        let s = 170.0;
        let (rect, _r) = ui.allocate_exact_size(vec2(s, s), Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(rect, 2.0, BG);
        let g = Stroke::new(1.0_f32, Color32::from_rgb(70, 70, 70));
        for i in 1..4 {
            let t = i as f32 / 4.0 * s;
            p.line_segment([pos2(rect.left() + t, rect.top()), pos2(rect.left() + t, rect.bottom())], g);
            p.line_segment([pos2(rect.left(), rect.top() + t), pos2(rect.right(), rect.top() + t)], g);
        }
        let ch = self.vcv_ch as usize;
        let pts = self.curves[ch];
        let col = match self.vcv_ch { CurveCh::Rgb => Color32::from_rgb(140, 140, 140), CurveCh::R => Color32::from_rgb(228, 68, 68), CurveCh::G => Color32::from_rgb(75, 200, 75), CurveCh::B => Color32::from_rgb(68, 136, 255) };
        let [p0, p1] = [pts.p0, pts.p1];
        let mut last = pos2(rect.left(), rect.bottom());
        for i in 1..=40 {
            let t = i as f32 / 40.0; let u = 1.0 - t;
            let x = 3.0 * u * u * t * p0[0] + 3.0 * u * t * t * p1[0] + t * t * t;
            let y = 3.0 * u * u * t * p0[1] + 3.0 * u * t * t * p1[1] + t * t * t;
            let cur = pos2(rect.left() + x * s, rect.bottom() - y * s);
            p.line_segment([last, cur], Stroke::new(2.0_f32, col));
            last = cur;
        }
        for (i, q) in [p0, p1].iter().enumerate() {
            let cp = pos2(rect.left() + q[0] * s, rect.bottom() - q[1] * s);
            p.circle_filled(cp, 5.0, ACCENT2);
            let hr = Rect::from_center_size(cp, vec2(16.0, 16.0));
            let r = ui.interact(hr, Id::new(("curve", ch, i)), Sense::drag());
            if r.dragged() {
                if let Some(pos) = r.interact_pointer_pos() {
                    let nx = ((pos.x - rect.left()) / s).clamp(0.0, 1.0);
                    let ny = (1.0 - (pos.y - rect.top()) / s).clamp(0.0, 1.0);
                    if i == 0 { self.curves[ch].p0 = [nx, ny]; } else { self.curves[ch].p1 = [nx, ny]; }
                }
            }
        }
        if ui.small_button("Reset channel").clicked() { self.curves[ch] = CurvePts::default(); }
    }

    fn render_wheel(&mut self, ui: &mut Ui, id: &str, idx: usize) {
        let s = 84.0;
        let (rect, _r) = ui.allocate_exact_size(vec2(s, s), Sense::drag());
        let val = match idx { 0 => &mut self.wheel_sh, 1 => &mut self.wheel_mid, _ => &mut self.wheel_hi };
        let p = ui.painter();
        let cx = rect.center().x; let cy = rect.center().y;
        let r = s / 2.0 - 2.0;
        p.circle_filled(rect.center(), r, Color32::from_rgb(40, 40, 40));
        p.circle_stroke(rect.center(), r, Stroke::new(1.0_f32, LINE));
        p.line_segment([pos2(rect.left() + 2.0, cy), pos2(rect.right() - 2.0, cy)], Stroke::new(1.0_f32, Color32::from_rgb(60, 60, 60)));
        p.line_segment([pos2(cx, rect.top() + 2.0), pos2(cx, rect.bottom() - 2.0)], Stroke::new(1.0_f32, Color32::from_rgb(60, 60, 60)));
        let px = cx + val[0] * r; let py = cy + val[1] * r;
        p.circle_filled(pos2(px, py), 5.0, ACCENT2);
        let hr = Rect::from_center_size(pos2(px, py), vec2(20.0, 20.0));
        let resp = ui.interact(hr, Id::new(("wheel", id)), Sense::drag());
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let dx = (pos.x - cx) / r; let dy = (pos.y - cy) / r;
                let m = (dx * dx + dy * dy).sqrt();
                if m > 1.0 { val[0] = dx / m; val[1] = dy / m; } else { val[0] = dx; val[1] = dy; }
            }
        }
        if resp.double_clicked() { val[0] = 0.0; val[1] = 0.0; }
    }
}

fn select_row_u8(ui: &mut Ui, label: &str, current: u8, opts: &[&str]) -> u8 {
    let mut sel = current;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(SUB).size(12.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let txt = opts.get(sel as usize).copied().unwrap_or("");
            ComboBox::from_id_source(label).selected_text(txt).show_ui(ui, |ui| {
                for (i, o) in opts.iter().enumerate() { ui.selectable_value(&mut sel, i as u8, *o); }
            });
        });
    });
    sel
}

// ===========================================================================
// Shared UI helpers + timecode + main
// ===========================================================================
fn parse_timecode(input: &str, fps: f32) -> Option<f32> {
    let input = input.trim();
    if input.is_empty() { return None; }
    if let Ok(seconds) = input.parse::<f32>() { return seconds.is_finite().then(|| seconds.max(0.0)); }
    let parts: Vec<&str> = input.split(':').map(str::trim).collect();
    if parts.iter().any(|p| p.is_empty()) { return None; }
    let nums: Vec<f64> = parts.iter().filter_map(|p| p.parse::<f64>().ok()).collect();
    if nums.len() != parts.len() { return None; }
    let fps = fps.max(1.0) as f64;
    let t = match nums.len() {
        1 => nums[0],
        2 => nums[0] * 60.0 + nums[1],
        3 => nums[0] * 3600.0 + nums[1] * 60.0 + nums[2],
        4 => nums[0] * 3600.0 + nums[1] * 60.0 + nums[2] + nums[3] / fps,
        _ => return None,
    };
    (t.is_finite() && t >= 0.0).then_some(t as f32)
}

fn fmt_tc(sec: f32) -> String {
    let m = (sec / 60.0) as u32;
    let s = sec - (m as f32) * 60.0;
    format!("{:02}:{:05.2}", m, s)
}

fn fmt_tc_frames(sec: f32) -> String {
    let fps = 30.0_f32;
    let total = sec.max(0.0);
    let h = (total / 3600.0) as u32;
    let m = ((total - h as f32 * 3600.0) / 60.0) as u32;
    let s = (total - h as f32 * 3600.0 - m as f32 * 60.0) as u32;
    let ff = ((total - total.floor()) * fps) as u32;
    format!("{:02}:{:02}:{:02}:{:02}", h, m, s, ff)
}

fn slider_row_f(ui: &mut Ui, label: &str, v: &mut f32, min: f32, max: f32, step: f64, fmt: impl Fn(f32) -> String) {
    let val = fmt(*v);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(SUB).size(12.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.label(RichText::new(val).color(INK).font(FontId::monospace(11.0))); });
    });
    // Breakable: min/max are the drag range, not a hard limit — typed values
    // past either end are kept (callers' render paths tolerate overshoot).
    ui.add(Slider::new(v, min..=max).clamp_to_range(false).step_by(step).show_value(false));
}

fn slider_row_i(ui: &mut Ui, label: &str, v: &mut i32, min: i32, max: i32, fmt: impl Fn(i32) -> String) {
    let val = fmt(*v);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(SUB).size(12.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.label(RichText::new(val).color(INK).font(FontId::monospace(11.0))); });
    });
    ui.add(Slider::new(v, min..=max).clamp_to_range(false).show_value(false));
}

fn generator_color_row(
    ui: &mut Ui,
    label: &str,
    c: &mut [u8; 3],
    key_prefix: &str,
    color_index: usize,
    playhead: f32,
    keys: &mut PropertyKeyframes,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(SUB).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut col = Color32::from_rgb(c[0], c[1], c[2]);
            if ui.color_edit_button_srgba(&mut col).changed() {
                *c = [col.r(), col.g(), col.b()];
                changed = true;
            }
            let key_r = format!("{}:color{}_0", key_prefix, color_index);
            let key_g = format!("{}:color{}_1", key_prefix, color_index);
            let key_b = format!("{}:color{}_2", key_prefix, color_index);
            let has = keys.has_number(&key_r, playhead) || keys.has_number(&key_g, playhead) || keys.has_number(&key_b, playhead);
            if ui.small_button(if has { "◆" } else { "◇" }).clicked() {
                if has {
                    keys.remove_number(&key_r, playhead);
                    keys.remove_number(&key_g, playhead);
                    keys.remove_number(&key_b, playhead);
                } else {
                    keys.set_number(&key_r, playhead, c[0] as f32);
                    keys.set_number(&key_g, playhead, c[1] as f32);
                    keys.set_number(&key_b, playhead, c[2] as f32);
                }
                changed = true;
            }
        });
    });
    changed
}

/// Screenshot-style generator controls. Only controls that really drive the
/// selected generator are shown, so no parameter is decorative.
fn generator_params_ui(
    ui: &mut Ui,
    kind: bananav_suite::GeneratorKind,
    params: &mut bananav_suite::GeneratorParams,
    key_prefix: &str,
    playhead: f32,
    keys: &mut PropertyKeyframes,
) -> bool {
    use bananav_suite::GeneratorKind as G;
    let mut changed = false;
    ui.label(RichText::new("Generator").color(ACCENT).size(11.0));

    match kind {
        G::FourColorGradient => {
            for (label, value) in [("Center X", &mut params.center_x), ("Center Y", &mut params.center_y)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(SUB).size(11.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut v = *value;
                        if ui.add(egui::DragValue::new(&mut v).speed(0.01).clamp_range(-1.0..=1.0).fixed_decimals(3)).changed() {
                            *value = v;
                            changed = true;
                        }
                        let prop = if label == "Center X" { "center_x" } else { "center_y" };
                        let key = format!("{}:{}", key_prefix, prop);
                        if ui.small_button(if keys.has_number(&key, playhead) { "◆" } else { "◇" }).clicked() {
                            if keys.has_number(&key, playhead) { keys.remove_number(&key, playhead); }
                            else { keys.set_number(&key, playhead, *value); }
                            changed = true;
                        }
                    });
                });
            }
            ui.add_space(2.0);
            ui.label(RichText::new("Four corner colors").color(SUB).size(11.0));
            for (i, label) in ["Upper Left Color", "Upper Right Color", "Lower Left Color", "Lower Right Color"].into_iter().enumerate() {
                changed |= generator_color_row(ui, label, &mut params.colors[i], key_prefix, i, playhead, keys);
            }
        }
        G::TextTitle => {
            if ui.text_edit_singleline(&mut params.title).changed() {
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Size (% of source height)").color(SUB).size(11.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::DragValue::new(&mut params.title_size).speed(0.1).clamp_range(2.0..=30.0).fixed_decimals(1)).changed() {
                        changed = true;
                    }
                    let key = format!("{}:title_size", key_prefix);
                    if ui.small_button(if keys.has_number(&key, playhead) { "◆" } else { "◇" }).clicked() {
                        if keys.has_number(&key, playhead) { keys.remove_number(&key, playhead); }
                        else { keys.set_number(&key, playhead, params.title_size); }
                        changed = true;
                    }
                });
            });
            // Keyframe the title text content at the current playhead.
            ui.horizontal(|ui| {
                ui.label(RichText::new("Title text keyframe").color(SUB).size(11.0));
                if ui.small_button(if keys.has_string(&format!("{}:title", key_prefix), playhead) { "◆" } else { "◇" }).clicked() {
                    if keys.has_string(&format!("{}:title", key_prefix), playhead) { keys.remove_string(&format!("{}:title", key_prefix), playhead); }
                    else { keys.set_string(&format!("{}:title", key_prefix), playhead, params.title.clone()); }
                    changed = true;
                }
            });
            changed |= generator_color_row(ui, "Text Color", &mut params.colors[3], key_prefix, 3, playhead, keys);
            changed |= generator_color_row(ui, "Background Left", &mut params.colors[0], key_prefix, 0, playhead, keys);
            changed |= generator_color_row(ui, "Background Right", &mut params.colors[1], key_prefix, 1, playhead, keys);
        }
        G::SolidColor => changed |= generator_color_row(ui, "Solid Color", &mut params.colors[0], key_prefix, 0, playhead, keys),
        G::ColorGradient => {
            for (i, label) in ["Stop 1", "Stop 2", "Stop 3", "Stop 4"].into_iter().enumerate() {
                changed |= generator_color_row(ui, label, &mut params.colors[i], key_prefix, i, playhead, keys);
            }
        }
        G::Checkerboard => { changed |= generator_color_row(ui, "Light Square", &mut params.colors[1], key_prefix, 1, playhead, keys); changed |= generator_color_row(ui, "Dark Square", &mut params.colors[0], key_prefix, 0, playhead, keys); }
        G::PerlinNoiseTexture => { changed |= generator_color_row(ui, "Low Value", &mut params.colors[0], key_prefix, 0, playhead, keys); changed |= generator_color_row(ui, "High Value", &mut params.colors[1], key_prefix, 1, playhead, keys); }
        G::CreditRoll => { changed |= generator_color_row(ui, "Background", &mut params.colors[0], key_prefix, 0, playhead, keys); changed |= generator_color_row(ui, "Text Color", &mut params.colors[3], key_prefix, 3, playhead, keys); }
        G::TimecodeBurnIn => { changed |= generator_color_row(ui, "Background", &mut params.colors[0], key_prefix, 0, playhead, keys); changed |= generator_color_row(ui, "Text Color", &mut params.colors[3], key_prefix, 3, playhead, keys); }
        G::TestGrid => { changed |= generator_color_row(ui, "Background", &mut params.colors[0], key_prefix, 0, playhead, keys); changed |= generator_color_row(ui, "Cage", &mut params.colors[1], key_prefix, 1, playhead, keys); changed |= generator_color_row(ui, "Accent", &mut params.colors[3], key_prefix, 3, playhead, keys); }
        G::SmpteBars | G::None | G::Black | G::White => {
            ui.label(RichText::new("No adjustable parameters for this generator.").color(SUB).size(11.0));
        }
        G::RadialGradient => {
            for (label, value) in [("Center X", &mut params.center_x), ("Center Y", &mut params.center_y)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(SUB).size(11.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut v = *value;
                        if ui.add(egui::DragValue::new(&mut v).speed(0.01).clamp_range(-1.0..=1.0).fixed_decimals(3)).changed() {
                            *value = v; changed = true;
                        }
                        let prop = if label == "Center X" { "center_x" } else { "center_y" };
                        let key = format!("{}:{}", key_prefix, prop);
                        if ui.small_button(if keys.has_number(&key, playhead) { "◆" } else { "◇" }).clicked() {
                            if keys.has_number(&key, playhead) { keys.remove_number(&key, playhead); }
                            else { keys.set_number(&key, playhead, *value); }
                            changed = true;
                        }
                    });
                });
            }
            ui.add_space(2.0);
            ui.label(RichText::new("Four corner colors").color(SUB).size(11.0));
            for (i, label) in ["Inner Color", "Mid Color", "Outer Color", "Edge Color"].into_iter().enumerate() {
                changed |= generator_color_row(ui, label, &mut params.colors[i], key_prefix, i, playhead, keys);
            }
        }
        G::StripePattern => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Angle").color(SUB).size(11.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut v = params.center_x;
                    if ui.add(egui::DragValue::new(&mut v).speed(0.01).clamp_range(-1.0..=1.0).fixed_decimals(3)).changed() {
                        params.center_x = v; changed = true;
                    }
                    let key = format!("{}:center_x", key_prefix);
                    if ui.small_button(if keys.has_number(&key, playhead) { "◆" } else { "◇" }).clicked() {
                        if keys.has_number(&key, playhead) { keys.remove_number(&key, playhead); }
                        else { keys.set_number(&key, playhead, params.center_x); }
                        changed = true;
                    }
                });
            });
            changed |= generator_color_row(ui, "Stripe Color A", &mut params.colors[0], key_prefix, 0, playhead, keys);
            changed |= generator_color_row(ui, "Stripe Color B", &mut params.colors[1], key_prefix, 1, playhead, keys);
        }
        G::ConcentricRings => {
            for (label, value) in [("Center X", &mut params.center_x), ("Center Y", &mut params.center_y)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(SUB).size(11.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut v = *value;
                        if ui.add(egui::DragValue::new(&mut v).speed(0.01).clamp_range(-1.0..=1.0).fixed_decimals(3)).changed() {
                            *value = v; changed = true;
                        }
                        let prop = if label == "Center X" { "center_x" } else { "center_y" };
                        let key = format!("{}:{}", key_prefix, prop);
                        if ui.small_button(if keys.has_number(&key, playhead) { "◆" } else { "◇" }).clicked() {
                            if keys.has_number(&key, playhead) { keys.remove_number(&key, playhead); }
                            else { keys.set_number(&key, playhead, *value); }
                            changed = true;
                        }
                    });
                });
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Ring Count").color(SUB).size(11.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::DragValue::new(&mut params.title_size).speed(0.1).clamp_range(2.0..=40.0).fixed_decimals(1)).changed() {
                        changed = true;
                    }
                    let key = format!("{}:title_size", key_prefix);
                    if ui.small_button(if keys.has_number(&key, playhead) { "◆" } else { "◇" }).clicked() {
                        if keys.has_number(&key, playhead) { keys.remove_number(&key, playhead); }
                        else { keys.set_number(&key, playhead, params.title_size); }
                        changed = true;
                    }
                });
            });
            changed |= generator_color_row(ui, "Ring Color", &mut params.colors[0], key_prefix, 0, playhead, keys);
            changed |= generator_color_row(ui, "Background", &mut params.colors[3], key_prefix, 3, playhead, keys);
        }
        G::Plasma => {
            changed |= generator_color_row(ui, "Low Color", &mut params.colors[0], key_prefix, 0, playhead, keys);
            changed |= generator_color_row(ui, "High Color", &mut params.colors[3], key_prefix, 3, playhead, keys);
        }
        G::Scanlines => {
            changed |= generator_color_row(ui, "Background", &mut params.colors[0], key_prefix, 0, playhead, keys);
        }
        G::LensFlare => {
            for (label, value) in [("Center X", &mut params.center_x), ("Center Y", &mut params.center_y)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(SUB).size(11.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut v = *value;
                        if ui.add(egui::DragValue::new(&mut v).speed(0.01).clamp_range(-1.0..=1.0).fixed_decimals(3)).changed() {
                            *value = v; changed = true;
                        }
                        let prop = if label == "Center X" { "center_x" } else { "center_y" };
                        let key = format!("{}:{}", key_prefix, prop);
                        if ui.small_button(if keys.has_number(&key, playhead) { "◆" } else { "◇" }).clicked() {
                            if keys.has_number(&key, playhead) { keys.remove_number(&key, playhead); }
                            else { keys.set_number(&key, playhead, *value); }
                            changed = true;
                        }
                    });
                });
            }
            changed |= generator_color_row(ui, "Background", &mut params.colors[0], key_prefix, 0, playhead, keys);
            changed |= generator_color_row(ui, "Flare Color", &mut params.colors[3], key_prefix, 3, playhead, keys);
        }
    }
    changed
}

fn select_row<T: PartialEq + Copy>(ui: &mut Ui, label: &str, current: T, opts: &[(T, &'static str)]) -> T {
    let mut sel = current;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(SUB).size(12.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let txt = opts.iter().find(|(t, _)| *t == sel).map(|(_, s)| *s).unwrap_or("");
            ComboBox::from_id_source(label).selected_text(txt).show_ui(ui, |ui| { for (t, s) in opts { ui.selectable_value(&mut sel, *t, *s); } });
        });
    });
    sel
}

fn select_row_owned<T: PartialEq + Copy>(ui: &mut Ui, label: &str, current: T, opts: &[(T, String)]) -> T {
    let mut sel = current;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(SUB).size(12.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let txt = opts.iter().find(|(t, _)| *t == sel).map(|(_, s)| s.as_str()).unwrap_or("");
            ComboBox::from_id_source(label).selected_text(txt).show_ui(ui, |ui| { for (t, s) in opts { ui.selectable_value(&mut sel, *t, s.as_str()); } });
        });
    });
    sel
}

fn select_row_u32(ui: &mut Ui, label: &str, current: u32, opts: &[u32]) -> u32 {
    let mut sel = current;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(SUB).size(12.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ComboBox::from_id_source(label).selected_text(format!("{}", sel)).show_ui(ui, |ui| { for &o in opts { ui.selectable_value(&mut sel, o, format!("{}", o)); } });
        });
    });
    sel
}

fn main() -> eframe::Result<()> {
    // `grain elastique <shifts...> INPUT [-o OUT]` → headless pitch/time render
    // using the real audio_dsp engine + media_engine decode/export. Otherwise GUI.
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--ofx-probe" {
        // Child-process OFX probe (see ofx_host::inspect_ofx_binary): a
        // misbehaving plug-in can abort this process, never the editor.
        std::process::exit(ofx_host::ofx_probe_main(&args[2..]));
    }
    if args.len() > 1 && args[1] == "--ofx-render" {
        // Child-process OFX render worker (see ofx_host::OfxRenderWorker):
        // real bv-ofx instances run here, isolated from the editor.
        std::process::exit(ofx_host::ofx_render_worker_main(&args[2..]));
    }
    if args.len() > 1 && args[1] == "elastique" {
        let code = elastique_cli::run_elastique_cli(&args[1..]);
        std::process::exit(code);
    }
    if args.len() > 1 && args[1] == "gpui" {
        gpui_ui::launch_gpui_shell();
        return Ok(());
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 760.0]).with_min_inner_size([640.0, 480.0]).with_resizable(true).with_decorations(false),
        // 120 FPS target. egui still uses hardware acceleration; no forced vsync cap.
        vsync: false,
        multisampling: 4,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };
    eframe::run_native("Grain — audio · video lab", opts, Box::new(|_cc| Ok(Box::new(GrainApp::default()))))
}

#[cfg(test)]
mod tests {
    use super::{fresh_clip_uid, grade_from_ofx_params, grade_to_ofx_params, named_fx_grade, timeline, GrainApp, ItemRef, MusicClip, OfxFx, TextOverlay, TlDragMode, TrackKind, VideoClip};

    fn clear_timeline_for_test(app: &mut GrainApp) {
        app.video.seq.clear();
        app.video.extra_tracks = vec![Vec::new()];
        app.video.overlays.clear();
        app.video.music.clear();
        app.video.texts.clear();
        app.video.markers.clear();
    }

    #[test]
    fn fx_drop_target_uses_sequential_v1_layout() {
        // V1 clips have start=0 fields; timeline positions are sequential sums.
        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.video.seq.push(VideoClip::new("a".into(), 2.0, None));
        app.video.seq.push(VideoClip::new("b".into(), 3.0, None));
        assert_eq!(app.clip_ref_at_timeline_lane_time(0, 0.5), Some(ItemRef::V1(0)));
        assert_eq!(app.clip_ref_at_timeline_lane_time(0, 2.5), Some(ItemRef::V1(1)));
        assert_eq!(app.clip_ref_at_timeline_lane_time(0, 4.9), Some(ItemRef::V1(1)));
        assert_eq!(app.clip_ref_at_timeline_lane_time(0, 5.5), None);
    }

    #[test]
    fn named_fx_grade_params_roundtrip_and_render_named_effect() {
        // Regression: dropping "Grayscale"/"Contrast" on a clip used to render
        // as the generic OFX gain boost. Named grades must round-trip and render.
        let g = named_fx_grade("Grayscale", 0).expect("grayscale is a named grade");
        assert_eq!(g.look, 1);
        assert_eq!(named_fx_grade("Contrast", 0).unwrap().vc, 130.0);
        let fx = OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
            ident: "Grayscale".into(),
            kind: super::OfxKind::Generic,
            mix: 100.0, intensity: 1.0, p_a: 0.5, p_b: 25.0,
            params: grade_to_ofx_params(&g),
        };
        let back = grade_from_ofx_params(&fx).expect("grade params decode");
        assert_eq!(back.look, 1);
        let mut app = GrainApp::default();
        let mut px = vec![[1.0_f32, 0.0, 0.0]];
        app.video.apply_ofx(&mut px, 1, 1, &fx);
        let l = 0.299_f32;
        assert!((px[0][0] - l).abs() < 0.02 && (px[0][1] - l).abs() < 0.02 && (px[0][2] - l).abs() < 0.02, "expected gray, got {:?}", px[0]);
        // Every effect (incl. third-party identifiers) previews animated.
        let glow = super::fx_thumb_grade("com.example.S_Glow", 0);
        assert!(glow.animated && glow.glow > 0.0, "third-party glow fallback must bloom");
        assert!(super::fx_thumb_grade("Anything At All", 0).animated);
    }

    #[test]
    fn zebrafy_is_light_zebra_contour_bands() {
        // Zebrafy = BananaV Light Zebra: luma .25 -> dark navy band color,
        // luma .5 -> warm yellow band color (band1 kernel, count 6, t=0).
        let g = named_fx_grade("Zebrafy", 0).expect("Zebrafy is a named effect");
        assert_eq!(g.zebra, 1);
        assert!(g.animated);
        let src: Vec<u8> = vec![64, 64, 64, 255, 128, 128, 128, 255];
        let out = super::apply_fx_thumb_grade(&src, 2, 1, &g, 0.0);
        // pixel 0 (luma ~0.25): near c1 (0.05, 0.03, 0.12)
        assert!(out[0] < 40 && out[1] < 40 && out[2] > out[1], "dark band expected, got {:?}", &out[0..3]);
        // pixel 1 (luma ~0.5): warm yellow c2 (1.0, 0.85, 0.3)
        assert!(out[4] > 230 && out[5] > 180 && out[6] < 110, "yellow band expected, got {:?}", &out[4..7]);
        // Exposure Zebra is the other zebra kernel (mode 2), not Light Zebra.
        assert_eq!(named_fx_grade("Exposure Zebra", 0).unwrap().zebra, 2);
    }

    #[test]
    fn banana_preset_for_picks_named_variant_for_stripes() {
        // "Psyko Stripes" (alias of the real BananaV `Psychedelic` effect) must
        // bake the Stripes preset (Trip Stripes) when applied by name, not the
        // factory default (Clouds) that made the effect look nothing like the
        // requested psychedelic stripes.
        let fxdef = super::banana_find("Psyko Stripes").expect("Psyko Stripes resolves to the real BananaV effect");
        let idx = super::banana_preset_for(fxdef, "Psyko Stripes").expect("stripes preset for psychedelic stripes");
        assert_eq!(idx, 2, "Trip Stripes preset (1-based) must be selected");
        let mut ps = super::banana_params_for(fxdef);
        super::banana_apply_preset(fxdef, &mut ps, idx);
        let kind = ps.iter().find(|p| p.name == "kind").map(|p| p.value);
        assert_eq!(kind, Some(1.0), "Psyko Stripes must bake the Stripes kind, got {:?}", kind);
    }

    #[test]
    fn banana_effect_name_prefers_real_effect_over_generator_heuristic() {
        // The loose "stripe" generator heuristic would swallow "Psyko Stripes";
        // the real pack effect must win when the user applies an effect.
        assert_eq!(super::bananav_suite::GeneratorKind::from_label("Psyko Stripes"), Some(super::bananav_suite::GeneratorKind::StripePattern));
        assert!(super::banana_find("Psyko Stripes").is_some());
        assert!(super::banana_effect_name("Psyko Stripes"), "real effect must win over the stripe generator heuristic");
        assert!(super::banana_effect_name("Brightness"));
    }

    #[test]
    fn effect_families_named_variants_resolve_to_intended_grades() {
        // Zebra / warp / wave families: every user-facing spelling must hit its
        // intended grade field (no family falling into an adjacent look).
        assert_eq!(named_fx_grade("Zebrafy", 0).unwrap().zebra, 1);
        assert_eq!(named_fx_grade("Light Zebra", 0).unwrap().zebra, 1);
        assert_eq!(named_fx_grade("Exposure Zebra", 0).unwrap().zebra, 2);
        assert_eq!(named_fx_grade("Fisheye & Barrel Lens", 0).unwrap().warp_mode, 1);
        assert_eq!(named_fx_grade("Swirl & Vortex", 0).unwrap().warp_mode, 3);
        assert_eq!(named_fx_grade("Wave Warp (Dual A/B)", 0).unwrap().wave, 6.0);
        assert_eq!(named_fx_grade("3D Cube & Page Turn", 0).unwrap().warp_mode, 5);
    }

    #[test]
    fn transition_kernels_resolve_across_the_transition_catalog() {
        // Every real BananaV transition kernel the UI can select must resolve
        // for the render/apply path — no transition may dead-end in a generic
        // fallback when the user picks it from the Transitions panel.
        let transitions = bv_banana::all().iter().filter(|f| f.kind == bv_banana::fx::Kind::Transition);
        let n = transitions.clone().count();
        assert!(n > 20, "expected a deep transition catalog, got {n}");
        for f in bv_banana::all().iter().filter(|f| f.kind == bv_banana::fx::Kind::Transition) {
            assert!(super::banana_find(f.id).is_some(), "real transition kernel {} must resolve", f.id);
        }
    }

    #[test]
    fn banana_picks_named_variant_for_blobs_uses_built_in_blob_grade() {
        // "Psyko Blobs" (spaced / typo'd / compact spellings) must resolve to the
        // psychedelic blob look and bake the blob contour grade — not silently
        // fall into the factory-default Clouds preset of the real `Psychedelic`
        // pack effect (which only drives Clouds/Stripes kinds).
        assert!(super::banana_find("Psyko Blobs").is_some(), "Psyko Blobs must resolve to the real psychedelic family");
        assert!(super::banana_find("Psychedelic Blobs").is_some(), "Psychedelic Blobs must resolve to the real psychedelic family");
        for n in ["Psyko Blobs", "Psykedelic Blobs", "PsykoBlobs", "Psychedelic Blobs"] {
            let g = named_fx_grade(n, 0).expect("psychedelic blob grade");
            assert!((g.blobs - 1.0).abs() < 1e-6, "{n} must bake the blob contour grade, got {}", g.blobs);
            assert!(g.psyche == 0.0, "{n} must not fall back to the stripes look");
        }
        // Applying by name must store the blob grade (not the Clouds preset).
        let mut app = GrainApp::default();
        app.apply_video_fx_preset("Psyko Blobs");
        let ofx = app.video.ofx_active.as_ref().expect("Psyko Blobs must apply an effect");
        assert_eq!(ofx.ident, "Psyko Blobs");
        let blob = ofx.params.iter().find(|p| p.name == "fx_blobs").expect("fx_blobs param must exist");
        assert!((blob.value - 1.0).abs() < 1e-6, "Psyko Blobs must bake the blob grade, got {}", blob.value);
        assert_eq!(ofx.params.iter().find(|p| p.name == "fx_psyche").map(|p| p.value), Some(0.0), "Psyko Blobs must not bake stripes");
    }

    #[test]
    fn ba_split_fraction_clamps_to_usable_range() {
        // Draggable B/A compare slider: center = 0.5, edges clamp so neither
        // side collapses, pointers outside the picture saturate at the clamps.
        assert!((super::ba_split_fraction(500.0, 0.0, 1000.0) - 0.5).abs() < 1e-6);
        assert_eq!(super::ba_split_fraction(0.0, 0.0, 1000.0), 0.05);
        assert_eq!(super::ba_split_fraction(1000.0, 0.0, 1000.0), 0.95);
        assert_eq!(super::ba_split_fraction(-50.0, 0.0, 1000.0), 0.05);
        assert_eq!(super::ba_split_fraction(5000.0, 0.0, 1000.0), 0.95);
        assert!((super::ba_split_fraction(350.0, 100.0, 500.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn svg_icons_rasterize_with_content() {
        // SVG-first icon pipeline: bundled SVGs must parse via usvg/resvg and
        // rasterize to non-empty pixels (transparent corners, opaque center).
        for (name, svg) in [
            ("play", include_bytes!("../assets/icons/play.svg") as &[u8]),
            ("undo", include_bytes!("../assets/icons/undo.svg") as &[u8]),
            ("redo", include_bytes!("../assets/icons/redo.svg") as &[u8]),
            ("save", include_bytes!("../assets/icons/save.svg") as &[u8]),
        ] {
            let (w, h, data) = super::rasterize_svg_pixels(svg, 96)
                .unwrap_or_else(|| panic!("{name}.svg must rasterize"));
            assert_eq!((w, h), (96, 96));
            assert_eq!(data.len(), 96 * 96 * 4);
            let corner_a = data[3];
            let center_a = data[(48 * 96 + 48) * 4 + 3];
            assert_eq!(corner_a, 0, "{name}: rounded-tile corner must be transparent");
            assert_eq!(center_a, 255, "{name}: tile center must be opaque");
            let opaque = data.chunks_exact(4).filter(|p| p[3] > 200).count();
            assert!(opaque > 4000, "{name}: expected substantial coverage, got {opaque}");
        }
        // Garbage input fails cleanly (PNG fallback takes over at load).
        assert!(super::rasterize_svg_pixels(b"not svg", 96).is_none());
    }

    #[test]
    fn window_control_icons_rasterize_as_svg() {
        // Windows 10-style caption glyphs as SVG icons (close = X, minimize =
        // bar, maximize = square, restore = inset square). Stroke-only glyphs
        // keep transparent interiors, so assert real stroke coverage.
        for (name, svg) in [
            ("win_close", include_bytes!("../assets/icons/win_close.svg") as &[u8]),
            ("win_min", include_bytes!("../assets/icons/win_min.svg") as &[u8]),
            ("win_max", include_bytes!("../assets/icons/win_max.svg") as &[u8]),
            ("win_restore", include_bytes!("../assets/icons/win_restore.svg") as &[u8]),
        ] {
            let (w, h, data) = super::rasterize_svg_pixels(svg, 96)
                .unwrap_or_else(|| panic!("{name}.svg must rasterize"));
            assert_eq!((w, h), (96, 96));
            assert_eq!(data.len(), 96 * 96 * 4);
            let opaque = data.chunks_exact(4).filter(|p| p[3] > 200).count();
            assert!(opaque > 300, "{name}: expected stroke coverage, got {opaque}");
        }
        assert!(super::rasterize_svg_pixels(b"<svg", 96).is_none());
    }

    #[test]
    fn ui_size_is_independent_of_video_resolution() {
        // Changing the project/video resolution must never resize the UI:
        // only the user's explicit slider (10%..250%) controls UI size.
        let mut app = GrainApp::default();
        assert!((app.effective_ui_scale() - 1.0).abs() < 1e-6, "default = follow system (100%)");
        for h in [480, 720, 1080, 1440, 2160, 4320] {
            app.video.source_h = h;
            assert!((app.effective_ui_scale() - 1.0).abs() < 1e-6, "resolution changed the UI size at height {h}");
        }
        // The full slider range maps directly to the multiplier.
        for pct in [0.10_f32, 0.5, 1.0, 1.25, 2.0, 2.5] {
            app.ui_scale = pct;
            assert_eq!(app.effective_ui_scale(), pct, "slider must control UI size directly");
        }
    }

    #[test]
    fn breakable_slider_overshoot_survives_params_and_render() {
        // A strength pushed past its old 0..=1 cap (breakable slider) must be
        // representable in the baked params, survive the params->grade
        // round-trip, and visibly strengthen the render.
        let mut g = named_fx_grade("Psyko Blobs", 0).unwrap();
        g.blobs = 2.5;
        let params = grade_to_ofx_params(&g);
        let p = params.iter().find(|x| x.name == "fx_blobs").expect("fx_blobs param must exist");
        assert!(p.max >= 2.5, "fx_blobs slider range must allow overshoot (max={})", p.max);
        let mut app = GrainApp::default();
        app.apply_video_fx_preset("Psyko Blobs");
        let mut fx = app.video.ofx_active.clone().expect("Psyko Blobs must apply an effect");
        for prm in fx.params.iter_mut() {
            if prm.name == "fx_blobs" { prm.value = 2.5; }
        }
        let round = grade_from_ofx_params(&fx).expect("grade params must rebuild a grade");
        assert!((round.blobs - 2.5).abs() < 1e-6, "overshoot must round-trip, got {}", round.blobs);
        // Render: blobs=2.5 must differ from (stronger than) blobs=1.0.
        let (w, h) = (16_u32, 16_u32);
        let src: Vec<u8> = (0..(w * h * 4) as usize).map(|i| if i % 4 == 3 { 255 } else { 128 }).collect();
        let mut g1 = named_fx_grade("Psyko Blobs", 0).unwrap();
        let out1 = super::apply_fx_thumb_grade(&src, w, h, &g1, 0.0);
        g1.blobs = 2.5;
        let out25 = super::apply_fx_thumb_grade(&src, w, h, &g1, 0.0);
        assert_ne!(out1, out25, "overshoot blobs=2.5 must strengthen the render beyond blobs=1.0");
    }

    #[test]
    fn catalog_families_map_to_real_grades() {
        // Previously hash-fallback effects now map to their intended treatment.
        assert_eq!(named_fx_grade("Psychedelic Stripes", 0).unwrap().psyche, 1.0);
        assert_eq!(named_fx_grade("PsykoStripes", 0).unwrap().psyche, 1.0);
        assert_eq!(named_fx_grade("Psychedelic Blobs", 0).unwrap().blobs, 1.0);
        assert_eq!(named_fx_grade("PsykoBlobs", 0).unwrap().blobs, 1.0);
        assert_eq!(named_fx_grade("Kaleidoscope", 0).unwrap().kaleido, 6.0);
        assert_eq!(named_fx_grade("Fisheye & Barrel Lens", 0).unwrap().warp_mode, 1);
        assert_eq!(named_fx_grade("Swirl & Vortex", 0).unwrap().warp_mode, 3);
        assert_eq!(named_fx_grade("Duotone & Tritone", 0).unwrap().duotone, 2);
        assert_eq!(named_fx_grade("Checkerboard Generator", 0).unwrap().pattern, 1);
        assert_eq!(named_fx_grade("SMPTE HD Color Bars", 0).unwrap().pattern, 2);
        // Kaleidoscope folds corner samples to the mirror sector (center kept).
        let g = named_fx_grade("Kaleidoscope", 0).unwrap();
        let src: Vec<u8> = (0..(3 * 3 * 4)).map(|i| (i * 7 % 251) as u8).collect();
        let out = super::apply_fx_thumb_grade(&src, 3, 3, &g, 0.0);
        assert_eq!(out.len(), 36);
        // Psychedelic stripes animate with time.
        let p = named_fx_grade("Psychedelic Stripes", 0).unwrap();
        let a = super::apply_fx_thumb_grade(&src, 3, 3, &p, 0.0);
        let b = super::apply_fx_thumb_grade(&src, 3, 3, &p, 1.25);
        assert_ne!(a, b, "Psykedelic Stripes preview must animate");
        // Checkerboard pattern: two horizontally adjacent blocks differ.
        let cg = named_fx_grade("Checkerboard Generator", 0).unwrap();
        let big: Vec<u8> = vec![128u8; 64 * 32 * 4];
        let cout = super::apply_fx_thumb_grade(&big, 64, 32, &cg, 0.0);
        let px0 = &cout[0..4];
        let px1 = &cout[(40 * 4)..(40 * 4 + 4)];
        assert_ne!(px0, px1, "checkerboard blocks must alternate");
    }

    #[test]
    fn banana_kernels_render_zebrafy_and_cross_dissolve() {
        // Zebrafy routes to BananaV's real LightZebra kernel.
        let fxdef = super::banana_find("Zebrafy").expect("Zebrafy maps to LightZebra");
        assert_eq!(fxdef.id, "LightZebra");
        let params = super::banana_params_for(fxdef);
        let src: Vec<[f32; 3]> = (0..16).map(|i| { let v = 0.1 + (i % 8) as f32 * 0.11; [v, v, v] }).collect();
        let out = super::banana_render_effect(fxdef, &params, &src, 8, 2, 0.0, 30.0, 300.0).expect("banana Zebrafy render");
        assert!(out.iter().any(|c| c[0] > 0.8 && c[1] > 0.6 && c[2] < 0.5), "yellow band expected, got {:?}", out);
        assert!(out.iter().any(|c| c[2] > c[0] && c[0] < 0.35), "navy band expected, got {:?}", out);
        // Cross-dissolve at progress .5 mixes outgoing/incoming.
        let tdef = super::banana_find("CrossDissolve").expect("cross dissolve exists");
        let red = vec![[1.0, 0.0, 0.0]; 16];
        let blue = vec![[0.0, 0.0, 1.0]; 16];
        let mid = super::banana_render_transition(tdef, &red, &blue, 4, 4, 0.5, 0.0, 30.0, 300.0).expect("transition render");
        let c = mid[5];
        assert!((c[0] - 0.5).abs() < 0.25 && (c[2] - 0.5).abs() < 0.25, "mid mix expected, got {c:?}");
    }

    #[test]
    fn dissolve_glow_is_real_glow_dissolve() {
        // Regression: "Dissolve Glow / Flash" used to fall into a lumped
        // wave+rgb-split+blur grade. It must resolve to the real BananaV
        // GlowDissolve transition kernel (dissolve with a light bloom that
        // swells mid-transition), and its grade fallback must be additive glow.
        let fxdef = super::banana_find("Dissolve Glow / Flash").expect("Dissolve Glow maps to a pack kernel");
        assert_eq!(fxdef.id, "GlowDissolve");
        assert_eq!(format!("{:?}", fxdef.kind), "Transition");
        let gray = vec![[0.62_f32, 0.58, 0.5]; 64];
        let mid = super::banana_render_transition(fxdef, &gray, &gray, 8, 8, 0.5, 15.0, 30.0, 300.0).expect("glow dissolve render");
        let c = mid[27];
        assert!(c[0] > 0.66 && c[0] > gray[0][0], "mid-transition bloom must brighten, got {c:?} from {:?}", gray[0]);
        let ends = super::banana_render_transition(fxdef, &gray, &gray, 8, 8, 0.0, 0.0, 30.0, 300.0).expect("glow dissolve at 0");
        assert!((ends[27][0] - gray[0][0]).abs() < 0.06, "at progress 0 there must be no bloom, got {:?}", ends[27]);
        let g = super::named_fx_grade("Dissolve Glow / Flash", 0).expect("named grade");
        assert!(g.glow > 0.5 && g.wave == 0.0 && g.rgb_split == 0.0 && !g.blur, "grade must be additive glow only: glow={} wave={} rgb={}", g.glow, g.wave, g.rgb_split);
        // Every other transition in the old lump has its own correct grade/kernel.
        assert_eq!(super::banana_find("Push & Slide").map(|f| f.id), Some("SlidePush"));
        assert_eq!(super::banana_find("Whip / Swish Pan").map(|f| f.id), Some("WhipPan"));
        assert_eq!(super::banana_find("Film Roll & Shutter").map(|f| f.id), Some("FilmRoll"));
        assert_eq!(super::banana_find("Linear & Clock Wipe").map(|f| f.id), Some("LineWipe"));
        let iris = super::named_fx_grade("Iris Diamond / Circle", 0).expect("iris grade");
        assert!(iris.vignette > 0.7 && iris.wave == 0.0, "iris must close in, not wave: vignette={} wave={}", iris.vignette, iris.wave);
    }

    #[test]
    fn chroma_key_shape_mask_and_catalog_coverage() {
        // Chroma key: green goes transparent, red stays.
        let g = super::named_fx_grade("Chroma Keyer (Green/Blue Screen)", 0).expect("chroma grade");
        assert_eq!(g.key_mode, 1);
        let mut px: Vec<f32> = vec![0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
        super::apply_grade_f32(&mut px, 2, 1, &g, 0.0);
        assert_eq!(px[3], 0.0, "green keyed out");
        assert_eq!(px[7], 1.0, "red kept");
        // Shape mask: corners cut, center kept.
        let m = super::named_fx_grade("Bezier / Shape Mask", 0).expect("mask grade");
        assert_eq!(m.shape_mask, 1);
        let mut px2 = vec![0.8_f32; 16 * 4];
        for i in (0..16).step_by(1) { px2[i * 4 + 3] = 1.0; }
        super::apply_grade_f32(&mut px2, 4, 4, &m, 0.0);
        assert_eq!(px2[3], 0.0, "corner must be cut");
        assert!(px2[10 * 4 + 3] > 0.9, "center must be kept");
        // Catalog now lists the full banana pack (218 kernels) plus grades.
        assert!(super::bananav_suite::BANANAV_120_VIDEO_CATALOG.len() >= 260);
        assert!(super::bananav_suite::BANANAV_120_VIDEO_CATALOG.iter().any(|d| d.name == "Dissolve Glow / Flash"), "catalog must expose the dissolve glow transition");
        assert!(super::bananav_suite::BANANAV_120_VIDEO_CATALOG.iter().any(|d| d.name == "Super Glow Dissolve"), "catalog must expose the Super Glow Dissolve kernel");
    }

    #[test]
    fn banana_catalog_entries_resolve_to_real_or_builtin_effects() {
        // Every catalog entry should have either a real BananaV kernel behind
        // it or an honest built-in grade; no catalog row may be a dead end.
        for def in super::bananav_suite::BANANAV_120_VIDEO_CATALOG {
            // Generators have their own live-kind coverage test; this check is
            // for effect/transition rows that must resolve to a real kernel or
            // built-in grade.
            if def.category == "Generators" {
                continue;
            }
            assert!(
                super::banana_find(def.name).is_some() || super::named_fx_grade(def.name, 0).is_some(),
                "catalog effect has no real or built-in implementation: {} ({})",
                def.name,
                def.category
            );
        }
    }

    #[test]
    fn fx_categories_cover_the_whole_banana_catalog() {
        // No catalog category may live outside the FX tab category list, or
        // its effects would be unreachable from the category pills.
        for def in super::bananav_suite::BANANAV_120_VIDEO_CATALOG {
            assert!(
                super::FX_CATEGORIES.contains(&def.category),
                "catalog category missing from FX_CATEGORIES: {}",
                def.category
            );
        }
        // The documented category semantics must all exist.
        for required in ["All", "Core 25", "Color & ACES", "Blur & Sharpen", "Light & Glow", "Warp & 3D", "Stylize & Retro", "Key & Mask", "Transitions (GLSL)", "Generators", "Third Party"] {
            assert!(super::FX_CATEGORIES.contains(&required), "FX category missing: {required}");
        }
    }

    #[test]
    fn newest_catalog_effects_resolve_to_real_kernels() {
        // The latest catalog additions must keep the honest-real guarantee:
        // every new effect row resolves to a real BananaV kernel.
        for name in [
            "Film Burn", "Rim Light", "Glare", "Fisheye", "Magnifier", "Polar", "Film Grain",
            "Old Film", "Video Tape", "Bad Reception",
        ] {
            assert!(super::banana_find(name).is_some(), "new catalog effect must resolve to a real BananaV kernel: {name}");
        }
    }

    #[test]
    fn unlimited_preview_fps_and_banana_preset_bake() {
        assert_eq!(super::PreviewFps::Unlimited.target_fps(30.0), 1000.0);
        assert!(super::PreviewFps::ALL.iter().any(|(f, _)| *f == super::PreviewFps::Unlimited));
        // Swatch idx 2 maps to BananaV preset #1 ("Solar Colors" for LightZebra: count=3, hard=0).
        let fxdef = super::banana_find("Zebrafy").expect("LightZebra");
        let mut params = super::banana_params_for(fxdef);
        super::banana_apply_preset(fxdef, &mut params, 2);
        let count = params.iter().find(|p| p.name == "count").expect("count param");
        assert_eq!(count.value, 3.0);
    }

    #[test]
    fn cube_warp_goes_black_edge_on() {
        let g = named_fx_grade("3D Cube & Page Turn", 0).expect("cube warp grade");
        assert_eq!(g.warp_mode, 5);
        let src: Vec<u8> = vec![128u8; 8 * 2 * 4];
        let flat = super::apply_fx_thumb_grade(&src, 8, 2, &g, 0.0);
        assert_eq!(flat[0], 128, "t=0 plane is flat (identity sample)");
        // t=2.6: yaw ~1.82 rad, cos ~ -0.25 → corners sample outside → black there.
        let edge = super::apply_fx_thumb_grade(&src, 8, 2, &g, 2.6);
        assert_eq!(&edge[0..3], &[0, 0, 0], "edge-on plane corners must be black, got {:?}", &edge[0..3]);
    }

    #[test]
    fn turbulent_displace_is_real_turbulence() {
        // BananaV routing: Turbulent Displace = the Turbulence kernel (fBm flow),
        // not a sine wave. Grade fallback likewise uses noise displacement.
        assert_eq!(super::banana_find("Turbulent Displace").map(|f| f.id), Some("Turbulence"));
        let g = named_fx_grade("Turbulent Displace", 0).expect("turbulent grade");
        assert!(g.turbulence > 0.0 && g.wave == 0.0, "turbulence must not be the sine wave");
        // Horizontal gradient: displacement moves samples horizontally → center
        // pixel differs from source, and the field changes over time.
        let mut src: Vec<u8> = Vec::new();
        for y in 0..8 { for x in 0..16 { let v = (x * 16) as u8; src.extend_from_slice(&[v, v, v, 255]); } }
        let a = super::apply_fx_thumb_grade(&src, 16, 8, &g, 0.0);
        let b = super::apply_fx_thumb_grade(&src, 16, 8, &g, 1.3);
        assert_ne!(&a[4 * 4 * 16 + 8 * 4..4 * 4 * 16 + 8 * 4 + 3], &src[4 * 4 * 16 + 8 * 4..4 * 4 * 16 + 8 * 4 + 3], "turbulence must displace samples");
        assert_ne!(a, b, "turbulence field must flow with time");
    }

    #[test]
    fn lightning_is_not_a_wave() {
        // BananaV routing: composite catalog name resolves to the Lightning
        // generator kernel, which strikes bright bolts over a mid-gray frame.
        let fxdef = super::banana_find("Lightning & Plasma Bolt").expect("lightning kernel");
        assert_eq!(fxdef.id, "Lightning");
        let params = super::banana_params_for(fxdef);
        let src: Vec<[f32; 3]> = vec![[0.5, 0.5, 0.5]; 32 * 32];
        let out = super::banana_render_effect(fxdef, &params, &src, 32, 32, 37.0, 30.0, 300.0).expect("lightning render");
        // Generator composites over the picture: a non-bolt corner keeps the source gray.
        let corner_luma = 0.299 * out[0][0] + 0.587 * out[0][1] + 0.114 * out[0][2];
        assert!(corner_luma > 0.3, "generator must composite over source, corner luma {corner_luma}");
        let max_luma = out.iter().map(|c| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).fold(0.0f32, f32::max);
        assert!(max_luma > 0.7, "bolt core should strike well above the 0.5 gray source, max luma {max_luma}");
        // Grade fallback: bolt field, no sine wave.
        let g = named_fx_grade("Lightning & Plasma Bolt", 0).expect("lightning grade");
        assert!(g.bolt > 0.0 && g.wave == 0.0, "lightning grade must be bolt, not wave: wave={}", g.wave);
        let gray: Vec<u8> = vec![128u8; 16 * 16 * 4];
        let bolted = super::apply_fx_thumb_grade(&gray, 16, 16, &g, 0.7);
        assert!(bolted.iter().copied().max().unwrap_or(0) > 200, "bolt fallback must add a bright strike");
    }

    #[test]
    fn resolution_presets_and_dpi_defaults() {
        assert!(super::resolution_presets().iter().any(|(_, w, h)| *w == 1920 && *h == 1080));
        assert!(super::resolution_presets().iter().any(|(_, w, h)| *w == 1080 && *h == 1920));
        let app = GrainApp::default();
        assert_eq!(app.ui_scale, 0.0, "0 = follow system DPI until the user picks a scale");
    }

    #[test]
    fn html_card_parse_and_fetch_validation() {
        let html = "<html><head><title>T</title><style>body{background-color:#102030} h1{color:#f00} .big{font-size:32px}</style></head>\
                    <body><h1 class=\"big\">Hello &amp; Welcome</h1><p style=\"color: rgb(0,255,0)\">second line</p></body></html>";
        let (lines, bg, _scripts) = super::parse_html_card(html);
        assert_eq!(bg, [16, 32, 48]);
        assert!(lines.iter().any(|l| l.text.contains("Hello")), "h1 line: {:?}", lines);
        assert!(lines.iter().any(|l| l.color == [0, 255, 0]), "inline green: {:?}", lines);
        let err = super::fetch_url_to_file("ftp://example.com/x.mp4").unwrap_err();
        assert!(err.contains("https"), "scheme validation: {err}");
    }

    #[test]
    fn js_runs_in_node_dom_stub_when_available() {
        if std::process::Command::new("node").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
            return; // Node absent in this environment: JS execution is optional by design.
        }
        let out = super::run_js_texts(&[
            "document.getElementById('t').textContent = 'from-js'; console.log('hello-log');".to_string(),
        ]).expect("node run");
        assert!(out.iter().any(|s| s.contains("from-js")), "DOM text captured: {out:?}");
        assert!(out.iter().any(|s| s.contains("hello-log")), "console captured: {out:?}");
    }

    #[test]
    fn glsl_shaders_evaluate() {
        // Classic fragment form: invert the source texture.
        let prog = super::parse_glsl(
            "uniform sampler2D tex; void main(){ gl_FragColor = vec4(1.0 - texture2D(tex, gl_FragCoord.xy / resolution).rgb, 1.0); }",
        ).expect("parse invert shader");
        let src: Vec<[f32; 3]> = vec![[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let out = super::eval_glsl_render(&prog, &src, 2, 1, 0.0, 30.0, &[]).expect("eval invert");
        assert!((out[0][0] - 0.0).abs() < 0.05 && (out[0][1] - 1.0).abs() < 0.05, "inverted red: {:?}", out[0]);
        assert!((out[1][2] - 0.0).abs() < 0.05 && (out[1][0] - 1.0).abs() < 0.05, "inverted blue: {:?}", out[1]);
        // ShaderToy form with a loop and time uniform.
        let toy = super::parse_glsl(
            "void mainImage(out vec4 fragColor, in vec2 fragCoord){ float v = 0.0; for(int i = 0; i < 4; i++){ v += 0.25; } fragColor = vec4(v * 0.25 + iTime * 0.0, fragCoord.x / 8.0, 0.0, 1.0); }",
        ).expect("parse shadertoy");
        let src2: Vec<[f32; 3]> = vec![[0.0; 3]; 8];
        let out2 = super::eval_glsl_render(&toy, &src2, 8, 1, 2.0, 30.0, &[]).expect("eval shadertoy");
        assert!((out2[0][0] - 0.25).abs() < 0.01, "loop sum: {:?}", out2[0]);
        assert!(out2[7][1] > out2[0][1], "fragCoord ramp: {:?}", out2);
        // Broken shader is a clean parse error, not a crash.
        assert!(super::parse_glsl("void main( {").is_err());
    }

    #[test]
    fn glsl_matrices_and_load_sanitization() {
        // mat2 rotation by 90°: (x,y) -> (-y, x) around the center, sampling tex.
        let prog = super::parse_glsl(
            "uniform sampler2D tex; void main(){ mat2 r = mat2(0.0, -1.0, 1.0, 0.0); vec2 uv = gl_FragCoord.xy / resolution; vec2 q = r * (uv - 0.5) + 0.5; gl_FragColor = texture2D(tex, q); }",
        ).expect("parse mat2 shader");
        let src: Vec<[f32; 3]> = vec![[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let out = super::eval_glsl_render(&prog, &src, 2, 1, 0.0, 30.0, &[]).expect("eval mat2");
        assert_ne!(out[0], src[0], "rotation must move samples: {:?}", out[0]);
        // Corrupt numeric fields in a saved project are sanitized on load.
        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.video.seq.push(VideoClip::new("x".into(), 2.0, None));
        let path = std::env::temp_dir().join(format!("grain_sanitize_nan_{}.grain", std::process::id()));
        assert!(app.save_project_to(&path));
        let mut text = std::fs::read_to_string(&path).unwrap();
        if let Some(pos) = text.find("\"dur\":") {
            let after = &text[pos + 6..];
            let end = after.find([',', '\n']).unwrap_or(after.len());
            text.replace_range(pos + 6..pos + 6 + end, " -5.0");
            std::fs::write(&path, &text).unwrap();
            let mut loaded = GrainApp::default();
            assert!(loaded.load_project(&path));
            assert_eq!(loaded.video.seq[0].dur, 1.0, "invalid dur sanitized to 1.0");
        }
    }

    #[test]
    fn fx_categories_all_and_bundle_resolution() {
        // "All" matches every catalog category; specific cats match exactly.
        assert!(super::fx_cat_matches("All", "Warp & 3D"));
        assert!(super::fx_cat_matches("Color & ACES", "Color & ACES"));
        assert!(!super::fx_cat_matches("Color & ACES", "Warp & 3D"));
        assert!(super::FX_CATEGORIES.contains(&"Third Party"));
        assert!(super::FX_CATEGORIES.contains(&"All"));
        // Bundle binary resolution prefers the real binary over resources.
        let base = std::env::temp_dir().join(format!("grain_bundle_test_{}", std::process::id()));
        let macos = base.join("TestPlug.ofx.bundle").join("Contents").join("MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(macos.join("Info.plist"), b"plist").unwrap();
        std::fs::write(macos.join("TestPlug.ofx"), b"MZfake").unwrap();
        let resolved = super::ofx_host::resolve_bundle_binary(&base.join("TestPlug.ofx.bundle")).expect("bundle binary");
        assert_eq!(resolved.extension().and_then(|e| e.to_str()), Some("ofx"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ofx_frame_key_tracks_bypass_and_params() {
        // Toggling bypass or editing a real parameter must change the
        // frame cache key, or the paused preview would keep the old grade.
        let base = OfxFx {
            ident: "com.example.Foo".into(),
            num_values: [("amount".to_string(), vec![1.0])].into(),
            ..Default::default()
        };
        let k1 = super::VideoState::ofx_key_part(&base);
        let mut off = base.clone();
        off.enabled = false;
        assert_ne!(k1, super::VideoState::ofx_key_part(&off), "bypass must invalidate");
        let mut tweaked = base.clone();
        tweaked.num_values.get_mut("amount").unwrap()[0] = 0.25;
        assert_ne!(k1, super::VideoState::ofx_key_part(&tweaked), "param edit must invalidate");
        assert_eq!(k1, super::VideoState::ofx_key_part(&base), "stable otherwise");
        // Disabled effects really are skipped at render.
        let mut v = GrainApp::default();
        let mut px = vec![[1.0_f32, 0.0, 0.0]];
        v.video.apply_ofx(&mut px, 1, 1, &off);
        assert_eq!(px[0], [1.0, 0.0, 0.0]);
    }

    #[test]
    fn halftone_dots_and_bulk_clip_lookup() {
        // Grade fallback: dot centers are ink-dark, cell corners stay paper.
        let g = named_fx_grade("Halftone Print (CMYK)", 0).expect("halftone grade");
        assert!(g.halftone > 0.0);
        let src: Vec<u8> = vec![128u8; 8 * 8 * 4];
        let out = super::apply_fx_thumb_grade(&src, 8, 8, &g, 0.0);
        let center = &out[(4 * 8 + 4) * 4..(4 * 8 + 4) * 4 + 3];
        let corner = &out[0..3];
        assert!(center[0] < corner[0], "dot center darker than paper corner: {center:?} vs {corner:?}");
        // App routing: BananaV's real Halftone kernel wins by alias.
        assert_eq!(super::banana_find("Halftone Print (CMYK)").map(|f| f.id), Some("Halftone"));
        // Bulk clip lookup by uid (selected-clips bulk apply/drop).
        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.video.seq.push(VideoClip::new("a".into(), 2.0, None));
        app.video.seq.push(VideoClip::new("b".into(), 2.0, None));
        let uid_b = app.video.seq[1].uid;
        assert!(app.video_clip_mut_by_uid(uid_b).is_some());
        assert!(app.video_clip_mut_by_uid(999999).is_none());
    }

    #[test]
    fn named_ofx_plugins_keep_real_identifiers() {
        // Regression: identifiers were overwritten with display strings.
        let plugins = super::ofx_host::default_named_ofx_plugins();
        assert!(!plugins.is_empty());
        for p in &plugins {
            assert!(p.identifier.contains('.'), "identifier should be reverse-domain, got {}", p.identifier);
            assert!(!p.identifier.contains(" ("), "identifier must not be a display string: {}", p.identifier);
            let label = super::ofx_host::third_party_ofx_label(p);
            assert!(label.contains(" · "), "label should carry kind suffix: {label}");
        }
    }

    #[test]
    fn floating_windows_render_without_panic() {
        // Regression: the Audio FX rack window and the Audio FX popup shared
        // the window id "Audio FX" (and the popup was nested inside the
        // rack's scroll area), crashing egui when both showed together.
        use super::egui::{Context as EguiContext, RawInput, Rect, pos2, vec2};
        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.video.seq.push(VideoClip::new("clip".into(), 4.0, None));
        let g = named_fx_grade("Brightness", 0).unwrap();
        app.video.seq[0].ofx_chain.push(OfxFx { enabled: true, binary_path: None, plugin_index: 0, num_values: Default::default(), text_values: Default::default(), is_transition_plugin: false,
            ident: "Brightness".into(),
            kind: super::OfxKind::Generic,
            mix: 100.0, intensity: 1.0, p_a: 0.5, p_b: 25.0,
            params: grade_to_ofx_params(&g),
        });
        app.effect_popup = Some(("Brightness".into(), Some(ItemRef::V1(0))));
        app.clip_props_popup = Some(ItemRef::V1(0));
        app.selected_fx = Some("Brightness".into());
        app.audio.audio_fx_popup_open = true;
        let ctx = EguiContext::default();
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        for _ in 0..3 {
            let _ = ctx.run(raw.clone(), |ctx| {
                app.render_effect_popup(ctx);
                app.render_clip_props_popup(ctx);
                app.render_selected_fx_window(ctx);
                app.audio.render_audio_fx_popup(ctx, &mut app.plugins);
                app.render_audio_tab_window(ctx);
            });
        }
    }

    #[test]
    fn audio_fx_windows_do_not_auto_grow_beyond_max() {
        // Regression: resizable egui windows auto-grow toward their content's
        // minimum size; the Audio FX windows must stop automatically growing and
        // instead stay within their configured max bounds (content scrolls).
        use super::egui::{Context as EguiContext, RawInput, Rect, pos2, vec2};
        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.audio.audio_fx_popup_open = true;
        use super::DockTab;
        app.dock = DockTab::AudioFx;
        let ctx = EguiContext::default();
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let mut popup_rect: Option<Rect> = None;
        let mut rack_rect: Option<Rect> = None;
        let locked_popup = app.audio.audio_fx_popup_size;
        let locked_rack = app.audio.audio_fx_rack_size;
        for _ in 0..4 {
            let _ = ctx.run(raw.clone(), |ctx| {
                app.audio.render_audio_fx_popup(ctx, &mut app.plugins);
                app.render_audio_tab_window(ctx);
            });
            let r = ctx.memory(|m| m.area_rect(egui::Id::new("grain_audio_fx_popup")));
            let r2 = ctx.memory(|m| m.area_rect(egui::Id::new("grain_audio_fx_rack")));
            let Some(r) = r else { panic!("audio fx popup window rect must exist"); };
            let Some(r2) = r2 else { panic!("audio fx rack window rect must exist"); };
            // Must stay inside the configured max bounds (no auto-grow past them).
            assert!(r.size().x <= super::AUDIO_FX_POPUP_MAX.x + 0.5, "popup grew wider than max: {:?}", r.size());
            assert!(r.size().y <= super::AUDIO_FX_POPUP_MAX.y + 0.5, "popup grew taller than max: {:?}", r.size());
            assert!(r2.size().x <= super::AUDIO_FX_RACK_MAX.x + 0.5, "rack grew wider than max: {:?}", r2.size());
            assert!(r2.size().y <= super::AUDIO_FX_RACK_MAX.y + 0.5, "rack grew taller than max: {:?}", r2.size());
            if let Some(prev) = popup_rect {
                // Repeated frames must not keep growing either window.
                assert!((r.size() - prev.size()).length() < f32::EPSILON, "popup window keeps growing: {prev:?} -> {r:?}");
            }
            if let Some(prev) = rack_rect {
                assert!((r2.size() - prev.size()).length() < f32::EPSILON, "rack window keeps growing: {prev:?} -> {r2:?}");
            }
            // With the grip untouched, sizes stay locked in app state.
            assert_eq!(app.audio.audio_fx_popup_size, locked_popup, "popup size changed without a grip drag");
            assert_eq!(app.audio.audio_fx_rack_size, locked_rack, "rack size changed without a grip drag");
            popup_rect = Some(r);
            rack_rect = Some(r2);
        }
    }

    #[test]
    fn quantize_to_frames_snaps_video_playhead_when_on() {
        // "Quantize to Frames" toggle: on -> user seeks snap to the fps frame
        // grid; off -> exact time preserved.
        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.video.seq.push(VideoClip::new("clip".into(), 4.0, None));
        app.quantize_to_frames = true;
        app.seek_transport(0.031); // fps 30 -> frame 0.0333
        let snapped = app.video.playhead;
        assert!((snapped - (1.0 / 30.0)).abs() < 1e-4, "quantized playhead should snap to frame 1: {snapped}");
        app.quantize_to_frames = false;
        app.seek_transport(0.031);
        assert!((app.video.playhead - 0.031).abs() < 1e-6, "disabled toggle keeps exact time: {}", app.video.playhead);
    }

    #[test]
    fn resample_stereo_never_indexes_len() {
        let l = vec![0.5f32; 10054800];
        let r = vec![0.5f32; 10054800];
        let (ol, or_) = GrainApp::resample_stereo(&l, &r, 48000, 44100);
        assert!(!ol.is_empty() && !or_.is_empty());
        // len-1 boundary
        let (ol1, or1) = GrainApp::resample_stereo(&[1.0], &[1.0], 1, 2);
        assert!(!ol1.is_empty() && !or1.is_empty());
    }

    #[test]
    fn undo_restores_timeline_interaction_state() {
        let mut app = GrainApp::default();
        let zoom = app.timeline_ui.zoom;
        app.push_undo();
        app.timeline_ui.zoom = 240.0;
        app.timeline_ui.locked[0] = true;
        app.timeline_ui.selection = vec![42];
        app.timeline_ui.snap = false;
        app.undo();
        assert_eq!(app.timeline_ui.zoom, zoom);
        assert!(!app.timeline_ui.locked[0]);
        assert!(app.timeline_ui.selection.is_empty());
        assert!(app.timeline_ui.snap);
    }

    #[test]
    fn grain_project_roundtrip_restores_timeline() {
        let mut app = GrainApp::default();
        app.video.seq.clear();
        let c = VideoClip::new("roundtrip".into(), 2.0, None);
        let uid = c.uid;
        app.video.seq.push(c);
        app.timeline_ui.zoom = 123.5;
        app.timeline_ui.locked[0] = true;
        app.timeline_ui.selection = vec![uid];
        app.timeline_ui.snap = false;
        let path = std::env::temp_dir().join(format!("grain_timeline_roundtrip_{}.grain", std::process::id()));
        assert!(app.save_project_to(&path), "save failed");
        let mut loaded = GrainApp::default();
        assert!(loaded.load_project(&path), "load failed");
        assert_eq!(loaded.video.seq.len(), 1);
        assert_eq!(loaded.video.seq[0].uid, uid);
        assert!((loaded.timeline_ui.zoom - 123.5).abs() < 0.01);
        assert!(loaded.timeline_ui.locked[0]);
        assert_eq!(loaded.timeline_ui.selection, vec![uid]);
        assert!(!loaded.timeline_ui.snap);
        assert!(loaded.undo_stack.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn four_color_generator_controls_render_and_roundtrip() {
        use super::bananav_suite::{self, GeneratorKind, GeneratorParams};

        let mut params = GeneratorParams::default();
        params.center_x = 0.25;
        params.center_y = -0.5;
        params.colors[0] = [255, 0, 0];
        params.colors[3] = [0, 0, 255];
        let px = bananav_suite::generate_procedural_frame_with(
            GeneratorKind::FourColorGradient, 8, 8, 0.0, &params,
        );
        assert_eq!(&px[0..3], &[255, 0, 0], "upper-left corner must use its color");
        assert_eq!(&px[(7 * 8 + 7) * 4..(7 * 8 + 7) * 4 + 3], &[0, 0, 255], "lower-right corner must use its color");

        let mut app = GrainApp::default();
        app.video.seq.clear();
        let mut c = VideoClip::new("four-color".into(), 2.0, None);
        c.gen = Some(GeneratorKind::FourColorGradient);
        c.gen_params = params.clone();
        app.video.seq.push(c);
        app.video.generator_kind = GeneratorKind::FourColorGradient;
        app.video.generator_params = params.clone();
        let path = std::env::temp_dir().join(format!("grain_four_color_{}.grain", std::process::id()));
        assert!(app.save_project_to(&path), "save failed");
        let mut loaded = GrainApp::default();
        assert!(loaded.load_project(&path), "load failed");
        assert_eq!(loaded.video.seq[0].gen, Some(GeneratorKind::FourColorGradient));
        assert_eq!(loaded.video.seq[0].gen_params, params);
        assert_eq!(loaded.video.generator_kind, GeneratorKind::FourColorGradient);
        assert_eq!(loaded.video.generator_params, params);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn demo_project_contains_every_real_generator() {
        use super::bananav_suite::GeneratorKind as G;
        let app = GrainApp::default();
        let actual: Vec<G> = app.video.seq.iter().filter_map(|c| c.gen).collect();
        assert_eq!(actual, G::GENERATORS.to_vec());
        assert!(app.video.extra_tracks[0].iter().any(|c| {
            c.gen == Some(G::TestGrid) && c.track == 1 && c.start > 0.0
        }));
    }

    #[test]
    fn duration_control_edits_visible_timeline_length() {
        let mut c = VideoClip::new("speedy".into(), 4.0, None);
        c.speed = 2.0;
        c.a = 0.25;
        c.b = 0.75;
        assert!((c.len() - 1.0).abs() < 0.001, "source span/speed not honoured");

        c.set_timeline_len(0.5, timeline::MIN_CLIP);
        assert!((c.len() - 0.5).abs() < 0.001, "Duration must set visible clip length");

        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.video.seq.push(c);
        app.sync_duration_to_clips();
        assert!((app.video.duration - 0.5).abs() < 0.001, "project duration must follow clips");
    }

    #[test]
    fn dragging_out_edge_shorter_syncs_project_duration() {
        let mut app = GrainApp::default();
        clear_timeline_for_test(&mut app);
        app.video.seq.push(VideoClip::new("trim".into(), 2.0, None));
        app.sync_duration_to_clips();
        assert!((app.video.duration - 2.0).abs() < 0.001);

        app.trim_item(ItemRef::V1(0), TlDragMode::TrimOut, -0.5);
        app.sync_duration_to_clips();
        assert!((app.video.seq[0].len() - 1.5).abs() < 0.001, "trim-out must shorten");
        assert!((app.video.duration - 1.5).abs() < 0.001, "transport must follow trim");
    }

    #[test]
    fn title_font_scales_with_source_resolution() {
        use super::bananav_suite::{draw_text_overlays, TextOverlaySpec};
        let count = |w: usize, h: usize| -> usize {
            let mut px = vec![0u8; w * h * 4];
            draw_text_overlays(&mut px, w, h, &[TextOverlaySpec {
                text: "GRAIN", size_pct: 10.0, x_pct: 50.0, y_pct: 50.0,
                color: [255, 255, 255],
            }]);
            px.as_chunks::<4>().0.iter().filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200).count()
        };
        let small = count(640, 360);
        let large = count(1280, 720);
        assert!(small > 0, "small title produced no pixels");
        assert!(large > small * 3, "title did not scale with source height: {small} -> {large}");
    }

    #[test]
    fn legacy_generator_params_still_deserialize() {
        use super::bananav_suite::GeneratorParams;
        let old = r#"{"center_x":0.25,"center_y":-0.5,"colors":[[1,2,3],[4,5,6],[7,8,9],[10,11,12]]}"#;
        let p: GeneratorParams = serde_json::from_str(old).expect("old .grain params must still load");
        assert_eq!(p.center_x, 0.25);
        assert_eq!(p.colors[3], [10, 11, 12]);
        assert_eq!(p.title, "GRAIN TITLE");
        assert_eq!(p.title_size, 12.0);
    }

    #[test]
    fn moving_v1_to_overlay_preserves_uid_and_time() {
        let mut app = GrainApp::default();
        app.video.seq.clear();
        let c = VideoClip::new("to_overlay".into(), 2.0, None);
        let uid = c.uid;
        app.video.seq.push(c);
        let overlay_lane = app.video.video_track_count();
        let first_audio = overlay_lane + 2;
        app.move_item_to(ItemRef::V1(0), 3.5, overlay_lane, TrackKind::Overlay, first_audio, false);
        assert!(app.video.seq.is_empty());
        assert_eq!(app.video.overlays.len(), 1);
        assert_eq!(app.video.overlays[0].uid, uid);
        assert!((app.video.overlays[0].start - 3.5).abs() < 0.001);
    }

    #[test]
    fn explicit_lock_blocks_move() {
        let mut app = GrainApp::default();
        app.video.seq.clear();
        app.video.seq.push(VideoClip::new("locked".into(), 1.0, None));
        let uid = app.video.seq[0].uid;
        app.timeline_ui.locked[0] = true;
        let first_audio = app.video.video_track_count() + 2;
        app.move_item_to(ItemRef::V1(0), 9.0, 0, TrackKind::Video, first_audio, false);
        assert_eq!(app.video.seq.len(), 1);
        assert_eq!(app.video.seq[0].uid, uid);
    }

    #[test]
    fn duplicated_compound_gets_fresh_nested_uids() {
        let mut app = GrainApp::default();
        app.video.seq.clear();
        let mut child = VideoClip::new("child".into(), 1.0, None);
        child.uid = fresh_clip_uid();
        let child_uid = child.uid;
        let mut parent = VideoClip::new("parent".into(), 2.0, None);
        parent.compound = Some(vec![child]);
        let parent_uid = parent.uid;
        app.video.seq.push(parent);
        app.timeline_ui.selection = vec![parent_uid];
        app.duplicate_selected();
        assert_eq!(app.video.seq.len(), 2);
        let dup = app.video.seq.iter().find(|c| c.uid != parent_uid).unwrap();
        let dup_child = dup.compound.as_ref().unwrap()[0].uid;
        assert_ne!(dup_child, child_uid);
        assert_ne!(dup_child, parent_uid);
        assert_ne!(dup_child, dup.uid);
    }

    #[test]
    fn short_audio_clip_trim_in_never_moves_backwards() {
        let mut app = GrainApp::default();
        app.video.music.clear();
        app.video.music.push(MusicClip {
            uid: fresh_clip_uid(), nm: "short".into(), dur: 0.02, start: 5.0,
            vol: 80.0,
            speed: 1.0, track: 0, path: None,
        });
        app.trim_item(ItemRef::Music(0), TlDragMode::TrimIn, 2.0);
        assert!((app.video.music[0].start - 5.0).abs() < 0.001);
        assert!((app.video.music[0].dur - 0.02).abs() < 0.001);
    }

    #[test]
    fn open_ended_title_survives_trim_in() {
        let mut app = GrainApp::default();
        app.video.texts.push(TextOverlay {
            uid: fresh_clip_uid(), t: "to end".into(), size: 24.0, x: 0.0, y: 0.0,
            a: 1.0, b: 1e9, col: egui::Color32::WHITE, track: 0,
        });
        app.trim_item(ItemRef::Text(0), TlDragMode::TrimIn, -0.5);
        assert!(app.video.texts[0].b > 1e8, "trim-in must keep the open-ended sentinel");
        app.trim_item(ItemRef::Text(0), TlDragMode::TrimOut, -1.0);
        assert!(app.video.texts[0].b <= 1e8, "explicit trim-out materialises the end");
    }

    #[test]
    fn load_sanitizes_parallel_track_arrays() {
        let mut app = GrainApp::default();
        app.video.seq.clear();
        app.audio.samples.clear();
        let path = std::env::temp_dir().join(format!("grain_sanitize_{}.grain", std::process::id()));
        assert!(app.save_project_to(&path));
        let mut doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        doc["extra_tracks"] = serde_json::json!([[]]);
        doc["extra_track_mute"] = serde_json::json!([]);
        doc["extra_track_solo"] = serde_json::json!([]);
        doc["extra_audio_mute"] = serde_json::json!([]);
        doc["extra_audio_solo"] = serde_json::json!([]);
        doc["track_visible"] = serde_json::json!([true]);
        std::fs::write(&path, doc.to_string()).unwrap();
        let mut loaded = GrainApp::default();
        assert!(loaded.load_project(&path), "malformed project should be repaired, not rejected");
        assert_eq!(loaded.video.extra_track_mute.len(), 1);
        assert_eq!(loaded.video.extra_track_solo.len(), 1);
        assert!(loaded.video.extra_audio_mute.is_empty());
        assert!(loaded.video.extra_audio_solo.is_empty());
        let _ = loaded.timeline_snapshot();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn deleting_video_track_remaps_its_titles() {
        let mut app = GrainApp::default();
        app.video.add_video_track();
        app.video.add_video_track();
        app.video.texts.push(TextOverlay {
            uid: fresh_clip_uid(), t: "on V3".into(), size: 24.0, x: 0.0, y: 0.0,
            a: 0.0, b: 2.0, col: egui::Color32::WHITE, track: 2,
        });
        app.video.delete_video_track();
        assert_eq!(app.video.texts[0].track, 0);
    }

    #[test]
    fn ripple_move_on_v2_closes_source_gap_and_opens_target_gap() {
        let mut app = GrainApp::default();
        app.video.extra_tracks = vec![Vec::new()];
        app.video.extra_track_mute = vec![false];
        app.video.extra_track_solo = vec![false];
        let make = |name: &str, start: f32| {
            let mut c = VideoClip::new(name.into(), 2.0, None);
            c.uid = fresh_clip_uid();
            c.track = 1;
            c.start = start;
            c
        };
        let a = make("A", 0.0);
        let b = make("B", 2.0);
        let c = make("C", 4.0);
        let b_uid = b.uid;
        app.video.extra_tracks[0] = vec![a, b, c];
        // Ripple-move B from 2s to the old 8s position (6s after gap close).
        app.move_item_to(ItemRef::Video { track: 1, index: 1 }, 8.0, 1, TrackKind::Video, 3, true);
        let track = &app.video.extra_tracks[0];
        let by_name = |n: &str| track.iter().find(|c| c.name == n).unwrap().start;
        assert!((by_name("A") - 0.0).abs() < 0.001);
        assert!((by_name("C") - 2.0).abs() < 0.001, "source gap must close");
        assert!((by_name("B") - 6.0).abs() < 0.001, "target time follows the closed gap");
        assert!(track.iter().any(|c| c.uid == b_uid));
    }

    #[test]
    fn v1_move_to_v2_leaves_no_source_gap() {
        let mut app = GrainApp::default();
        app.video.seq.clear();
        app.video.extra_tracks = vec![Vec::new()];
        app.video.extra_track_mute = vec![false];
        app.video.extra_track_solo = vec![false];
        app.video.seq.push(VideoClip::new("first".into(), 2.0, None));
        app.video.seq.push(VideoClip::new("second".into(), 3.0, None));
        app.move_item_to(ItemRef::V1(0), 5.0, 1, TrackKind::Video, 3, true);
        assert_eq!(app.video.seq.len(), 1);
        assert_eq!(app.video.extra_tracks[0].len(), 1);
        let (_, items, _) = app.timeline_snapshot();
        let remaining = items.iter().find(|it| it.kind == TrackKind::Video && it.track == 0).unwrap();
        assert!((remaining.start - 0.0).abs() < 0.001, "V1 stays contiguous");
    }

    #[test]
    fn unchanged_track_state_does_not_pollute_undo() {
        let mut app = GrainApp::default();
        assert!(app.undo_stack.is_empty());
        app.set_track_state(0, Some(false), None);
        assert!(app.undo_stack.is_empty());
        app.set_track_state(0, Some(true), None);
        assert_eq!(app.undo_stack.len(), 1);
    }

    #[test]
    fn otio_export_is_not_marked_as_current_project() {
        let mut app = GrainApp::default();
        app.project_path = None;
        app.project_dirty = true;
        let path = std::env::temp_dir().join(format!("grain_interchange_{}.otio", std::process::id()));
        assert!(app.save_project_to(&path));
        assert!(app.project_path.is_none());
        assert!(app.project_dirty, "one-way OTIO export must not clear project dirty state");
        let _ = std::fs::remove_file(&path);
    }
}
