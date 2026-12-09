# Kdenlive / Shotcut parity roadmap for Grain

This is a phased plan. "Everything" from both NLEs is not realistic in one pass,
so work is grouped by impact. Statuses are honest: done / partial / missing.

## Already strong in Grain
- Multi-track non-destructive timeline (V1/V2+, overlays, audio tracks)
- Trim, split, ripple, slip, slide, move, snap, grouping, markers
- Clip properties inspector, project properties, undo/redo
- Generators, text overlays, OFX/VST/AU plug-in scanning
- Audio FX rack, scopes, FFmpeg/VideoToolbox/HEVC/MOV export
- Property keyframes for generator params and titles

## Visual parity (mixed Kdenlive + Shotcut)
- [partial] Mixed palette applied (Kdenlive blue + Shotcut gray + amber playhead)
- [missing] Kdenlive-style monitor tabs (Clip / Project) with transform handles
- [missing] Shotcut-style compact filter list and per-filter keyframe rows
- [missing] Kdenlive-style project bin thumbnails and folders
- [missing] Audio mixer panel with track meters and pan
- [missing] Unified "Properties" panel matching Kdenlive/Shotcut terminology

## Feature parity gaps
- [missing] Proxy clip generation and toggle
- [missing] Title editor with rich text, shapes, and animation presets
- [missing] Built-in transitions library beyond current crossfades
- [missing] Stabilization, motion tracking, and audio normalization
- [missing] Render presets/profiles and batch render queue
- [missing] Nested sequences / sub-projects
- [missing] Advanced snapping targets (markers, playhead, zone in/out)
- [missing] Shotcut-style filters on individual clips with reorderable stack
- [missing] Kdenlive-style effect keyframe curves and bezier handles
- [missing] Multi-camera editing and angle switching

## Next implementation batch
1. Project bin folders + clip metadata panel
2. Monitor tab split (Clip / Program) and source loading
3. Filter stack UI with enable/bypass/reorder and per-filter keyframes
4. Audio mixer with meters and mute/solo already wired to track state
5. Render profiles and proxy toggle
