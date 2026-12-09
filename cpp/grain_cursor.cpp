// C++ script for cursor changing. Real implementation; called from Rust FFI.
// No fake no-op. Keep logic here so cursor policy is a C++ script while
// Grain remains Rust/egui.
#include "grain_cursor.h"

extern "C" int grain_cursor_for_mode(int drag_mode, int tool, int locked) {
    if (locked) return GRAIN_CURSOR_NOT_ALLOWED;

    // Tool-specific overrides.
    if (tool == GRAIN_TOOL_HAND) return GRAIN_CURSOR_GRABBING;
    if (tool == GRAIN_TOOL_RAZOR) return GRAIN_CURSOR_CROSSHAIR;
    if (tool == GRAIN_TOOL_ZOOM) return GRAIN_CURSOR_ZOOM_IN;

    switch (drag_mode) {
        case GRAIN_DRAG_TRIM_IN:
        case GRAIN_DRAG_TRIM_OUT:
            return GRAIN_CURSOR_TRIM_LEFT; // egui resize ew
        case GRAIN_DRAG_SLIP:
        case GRAIN_DRAG_SLIDE:
        case GRAIN_DRAG_MOVE:
        default:
            return GRAIN_CURSOR_MOVE;
    }
}

extern "C" int grain_cursor_for_hit(int hit_mode, int tool, int locked) {
    if (locked) return GRAIN_CURSOR_NOT_ALLOWED;

    if (tool == GRAIN_TOOL_HAND) return GRAIN_CURSOR_GRAB;
    if (tool == GRAIN_TOOL_RAZOR) return GRAIN_CURSOR_CROSSHAIR;
    if (tool == GRAIN_TOOL_ZOOM) return GRAIN_CURSOR_ZOOM_IN;
    if (tool == GRAIN_TOOL_SLIP) return GRAIN_CURSOR_SLIP;
    if (tool == GRAIN_TOOL_SLIDE) return GRAIN_CURSOR_MOVE;

    switch (hit_mode) {
        case GRAIN_DRAG_TRIM_IN:
            return GRAIN_CURSOR_TRIM_LEFT;
        case GRAIN_DRAG_TRIM_OUT:
            return GRAIN_CURSOR_TRIM_RIGHT;
        case GRAIN_DRAG_MOVE:
            return GRAIN_CURSOR_GRAB;
        default:
            return GRAIN_CURSOR_DEFAULT;
    }
}
