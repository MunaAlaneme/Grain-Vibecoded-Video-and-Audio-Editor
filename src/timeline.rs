//! Timeline editing engine.
//!
//! This module owns the *interaction model* of the NLE timeline: tools,
//! snapping, selection, drag state and the normalized item list that the UI
//! hit-tests against. The actual clips still live in `VideoState`; this module
//! deliberately works on a lightweight snapshot so the editor can treat V1,
//! V2..Vn, overlays, music and text as one uniform sequence — the way Premiere
//! Pro / Filmora do.

use egui::{Color32, Pos2, Rect};

/// Smallest editable clip length (seconds).
pub const MIN_CLIP: f32 = 0.05;

/// Breakable timeline zoom bounds (zoom is stored as px-per-second-ish).
/// The old hard ceiling (8.0..=400.0) silently clamped every zoom operation;
/// users can now push from 0.5x up to 4000x.
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 4000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TrackKind {
    Video,
    Overlay,
    Audio,
    Text,
}

impl TrackKind {
    pub fn color(self) -> Color32 {
        match self {
            TrackKind::Video => Color32::from_rgb(0x2f, 0x80, 0xed),
            TrackKind::Overlay => Color32::from_rgb(0x8e, 0x5a, 0xd8),
            TrackKind::Audio => Color32::from_rgb(0x21, 0xa0, 0x6a),
            TrackKind::Text => Color32::from_rgb(0xd9, 0x8b, 0x22),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TrackKind::Video => "V",
            TrackKind::Overlay => "FX",
            TrackKind::Audio => "A",
            TrackKind::Text => "T",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum TimelineTool {
    #[default]
    Select,
    Razor,
    Slip,
    Slide,
    Zoom,
    Hand,
}

impl TimelineTool {
    pub const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Select, "V", "Selection — move / trim / select clips"),
        (Self::Razor, "C", "Razor — click a clip to split it"),
        (Self::Slide, "U", "Slide — move a clip and close the gap"),
        (Self::Slip, "Y", "Slip — change in/out without moving the clip"),
        (Self::Zoom, "Z", "Zoom — click to zoom in, Alt-click to zoom out"),
        (Self::Hand, "H", "Hand — pan the timeline"),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Razor => "Razor",
            Self::Slip => "Slip",
            Self::Slide => "Slide",
            Self::Zoom => "Zoom",
            Self::Hand => "Hand",
        }
    }

    pub fn from_key(key: egui::Key) -> Option<Self> {
        match key {
            egui::Key::V => Some(Self::Select),
            egui::Key::C => Some(Self::Razor),
            egui::Key::U => Some(Self::Slide),
            egui::Key::Y => Some(Self::Slip),
            egui::Key::Z => Some(Self::Zoom),
            egui::Key::H => Some(Self::Hand),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragMode {
    Move,
    TrimIn,
    TrimOut,
    Slip,
    Slide,
}

/// A clip as seen by the timeline UI, independent of its backing storage.
#[derive(Clone, Debug)]
pub struct TimelineItem {
    pub uid: u64,
    pub track: usize,
    pub start: f32,
    pub dur: f32,
    pub label: String,
    pub kind: TrackKind,
    pub selected: bool,
    pub locked: bool,
    pub generator: bool,
    pub compound: bool,
    /// Titles are merged into video tracks, but they occupy a thin band at the
    /// top of the lane so they cannot swallow the clip's trim handles.
    pub title: bool,
}

/// Height of that title band in pixels, clamped per lane by the caller.
pub const TITLE_BAND_PX: f32 = 12.0;

impl TimelineItem {
    pub fn end(&self) -> f32 {
        self.start + self.dur
    }

    pub fn contains(&self, t: f32) -> bool {
        t >= self.start && t < self.end()
    }
}

#[derive(Clone)]
pub struct TrackHeader {
    pub name: String,
    pub kind: TrackKind,
    pub height: f32,
    pub mute: bool,
    pub solo: bool,
    pub lock: bool,
    pub visible: bool,
    pub target: bool,
}

#[derive(Clone)]
pub struct ItemDrag {
    pub uids: Vec<u64>,
    pub from_track: usize,
    pub pointer_start: Pos2,
    pub starts: Vec<f32>,
    pub target_track: usize,
    pub target_start: f32,
    pub mode: DragMode,
}

/// Interaction state for the timeline, owned by `GrainApp`.
pub struct TimelineUi {
    pub tool: TimelineTool,
    pub snap: bool,
    pub zoom: f32,
    pub selection: Vec<u64>,
    pub drag: Option<ItemDrag>,
    pub marquee: Option<Rect>,
    pub hover: Option<u64>,
    /// Per-track lock / visibility / target-record flags (indexed by lane).
    pub locked: Vec<bool>,
    pub visible: Vec<bool>,
    pub target: Vec<bool>,
    pub audio_track_count: usize,
    pub show_waveforms: bool,
}

impl Default for TimelineUi {
    fn default() -> Self {
        Self {
            tool: TimelineTool::Select,
            snap: true,
            zoom: 60.0,
            selection: Vec::new(),
            drag: None,
            marquee: None,
            hover: None,
            locked: vec![false; 8],
            visible: vec![true; 8],
            target: vec![false; 8],
            audio_track_count: 2,
            show_waveforms: true,
        }
    }
}

impl TimelineUi {
    pub fn ensure_tracks(&mut self, n: usize) {
        if self.locked.len() < n { self.locked.resize(n, false); }
        if self.visible.len() < n { self.visible.resize(n, true); }
        if self.target.len() < n { self.target.resize(n, false); }
    }

    pub fn shrink_tracks(&mut self, n: usize) {
        self.locked.truncate(n);
        self.visible.truncate(n);
        self.target.truncate(n);
    }

    pub fn is_selected(&self, uid: u64) -> bool {
        self.selection.contains(&uid)
    }

    pub fn select(&mut self, uid: u64, additive: bool) {
        if additive {
            if let Some(i) = self.selection.iter().position(|&u| u == uid) {
                self.selection.remove(i);
            } else {
                self.selection.push(uid);
            }
        } else if !self.is_selected(uid) {
            self.selection.clear();
            self.selection.push(uid);
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    pub fn set_selection(&mut self, uids: Vec<u64>) {
        self.selection = uids;
    }

    /// Snap a time to the nearest candidate within `threshold_px / zoom`.
    pub fn snap_time(&self, t: f32, candidates: &[f32], zoom: f32, threshold_px: f32) -> f32 {
        if !self.snap || zoom <= 0.0 { return t; }
        let threshold = threshold_px / zoom;
        let mut best = t;
        let mut best_d = threshold;
        for &c in candidates {
            let d = (t - c).abs();
            if d < best_d {
                best_d = d;
                best = c;
            }
        }
        best.max(0.0)
    }

    /// Zoom around `anchor_time`. Returns the horizontal scroll delta (px)
    /// the caller must apply so the time under the pointer stays stationary.
    pub fn zoom_at(&mut self, factor: f32, anchor_time: f32) -> f32 {
        let old = self.zoom;
        let new = (old * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new - old).abs() <= 0.01 { return 0.0; }
        self.zoom = new;
        // scroll_offset_new - scroll_offset_old = anchor_time * (old - new)
        anchor_time * (old - new)
    }
}

/// Build the snap candidate set: start/end of every clip, zero, the playhead,
/// and whole-second ruler marks near the visible range.
pub fn snap_candidates(items: &[TimelineItem], playhead: f32, end: f32) -> Vec<f32> {
    let mut v = Vec::with_capacity(items.len() * 2 + 16);
    v.push(0.0);
    v.push(playhead);
    for it in items {
        v.push(it.start);
        v.push(it.end());
    }
    let mut s = 0.0_f32;
    while s <= end {
        v.push(s);
        s += 1.0;
    }
    v
}

/// Hit-test a normalized item list in timeline canvas coordinates.
pub fn hit_item(items: &[TimelineItem], p: Pos2, origin: Pos2, zoom: f32, lane_tops: &[f32], heights: &[f32]) -> Option<(usize, DragMode)> {
    let t = (p.x - origin.x) / zoom;
    let mut lane = None;
    for (i, top) in lane_tops.iter().enumerate() {
        let y0 = origin.y + *top;
        if p.y >= y0 && p.y < y0 + heights.get(i).copied().unwrap_or(30.0) {
            lane = Some(i);
            break;
        }
    }
    let lane = lane?;
    let lane_top = origin.y + lane_tops[lane];
    let lane_h = heights.get(lane).copied().unwrap_or(30.0);
    let title_h = TITLE_BAND_PX.min(lane_h * 0.45).max(6.0);
    let zoom = zoom.max(1.0);
    // Topmost rendered clip wins; `items` is in painter order.
    for (i, it) in items.iter().enumerate().rev() {
        // Locked clips are still hit-testable: the caller decides whether an
        // explicit lock blocks editing. Skipping them made locked clips
        // impossible to select or even show a locked cursor.
        if it.track != lane { continue; }
        // A title only owns its thin top band. Underlying video clips keep the
        // rest of the lane, including both trim handles.
        if it.title && p.y > lane_top + title_h { continue; }
        let rendered_dur = (it.dur * zoom).max(8.0) / zoom;
        let hit_end = it.start + rendered_dur;
        if t < it.start || t >= hit_end { continue; }
        let edge_px = (12.0 / zoom).min(rendered_dur * 0.33).max(0.0);
        // Half-open span: an exact shared edge belongs to the next clip.
        if t - it.start < edge_px { return Some((i, DragMode::TrimIn)); }
        if hit_end - t <= edge_px { return Some((i, DragMode::TrimOut)); }
        return Some((i, DragMode::Move));
    }
    None
}

/// Timecode formatting shared by the ruler, playhead and transport.
pub fn format_tc(seconds: f32, fps: f32) -> String {
    let fps = if fps.is_finite() { fps.max(1.0).round() as u32 } else { 30 };
    let total_frames = (seconds.max(0.0) * fps as f32).round() as u64;
    let fr = total_frames % fps as u64;
    let total_sec = total_frames / fps as u64;
    let s = total_sec % 60;
    let m = (total_sec / 60) % 60;
    let h = total_sec / 3600;
    format!("{:02}:{:02}:{:02}:{:02}", h, m, s, fr)
}

/// Apply a ripple delete to a snapshot: remove the selected items and pull all
/// later items left by the removed span (only on the same track, like Premiere's
/// ripple delete when "all tracks" is off).
pub fn ripple_shift(items: &mut [TimelineItem], removed: &[TimelineItem]) {
    for it in items.iter_mut() {
        if removed.iter().any(|r| r.uid == it.uid) { continue; }
        let shift: f32 = removed.iter()
            .filter(|r| r.track == it.track && r.start + r.dur <= it.start + 0.0001)
            .map(|r| r.dur)
            .sum();
        it.start = (it.start - shift).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(uid: u64, track: usize, start: f32, dur: f32) -> TimelineItem {
        TimelineItem {
            uid, track, start, dur, label: String::new(), kind: TrackKind::Video,
            selected: false, locked: false, generator: false, compound: false, title: false,
        }
    }

    #[test]
    fn hit_item_prefers_topmost_and_trims_shared_edge() {
        let items = vec![item(1, 0, 0.0, 2.0), item(2, 0, 2.0, 2.0)];
        let tops = [0.0];
        let heights = [40.0];
        // Exact shared edge belongs to the next clip (half-open spans).
        let hit = hit_item(&items, Pos2::new(120.0, 10.0), Pos2::new(0.0, 0.0), 60.0, &tops, &heights).unwrap();
        assert_eq!(items[hit.0].uid, 2);
    }

    #[test]
    fn title_band_does_not_block_underlying_clip_trim() {
        let mut clip = item(1, 0, 0.0, 2.0);
        let mut title = item(2, 0, 0.0, 2.0);
        title.title = true;
        // Painter order: title after clip.
        let items = vec![clip.clone(), title.clone()];
        let hit = hit_item(&items, Pos2::new(115.0, 25.0), Pos2::ZERO, 60.0, &[0.0], &[40.0]).unwrap();
        assert_eq!(items[hit.0].uid, clip.uid, "clip trim edge must win below title band");
        assert_eq!(hit.1, DragMode::TrimOut);

        clip.title = false;
        let hit = hit_item(&items, Pos2::new(30.0, 4.0), Pos2::ZERO, 60.0, &[0.0], &[40.0]).unwrap();
        assert_eq!(items[hit.0].uid, title.uid, "title must still be selectable in its band");
    }

    #[test]
    fn locked_clips_are_still_hittable() {
        let mut it = item(1, 0, 0.0, 2.0);
        it.locked = true;
        assert!(hit_item(&[it], Pos2::new(30.0, 10.0), Pos2::ZERO, 60.0, &[0.0], &[40.0]).is_some());
    }

    #[test]
    fn zoom_at_returns_anchor_preserving_scroll_delta() {
        let mut ui = TimelineUi { zoom: 60.0, ..Default::default() };
        let delta = ui.zoom_at(2.0, 10.0);
        assert_eq!(ui.zoom, 120.0);
        assert!((delta - (60.0 - 120.0) * 10.0).abs() < 0.001);
    }

    #[test]
    fn zoom_at_limits_are_breakable() {
        // The old hard 8..=400 ceiling silently ate zoom requests; users can
        // now push to the wide breakable bounds instead.
        let mut ui = TimelineUi { zoom: 60.0, ..Default::default() };
        ui.zoom_at(1000.0, 0.0);
        assert_eq!(ui.zoom, MAX_ZOOM);
        ui.zoom_at(0.00001, 0.0);
        assert_eq!(ui.zoom, MIN_ZOOM);
    }

    #[test]
    fn ripple_shift_never_goes_negative() {
        let mut items = vec![item(1, 0, 1.0, 1.0)];
        let removed = vec![item(2, 0, 0.0, 0.5)];
        ripple_shift(&mut items, &removed);
        assert_eq!(items[0].start, 0.5);
        assert!(items.iter().all(|it| it.start >= 0.0));
    }
}
