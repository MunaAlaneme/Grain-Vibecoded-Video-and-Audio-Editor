// C++ script API for cursor selection. Pure C ABI; no C++ objects cross.
#pragma once
#ifdef __cplusplus
extern "C" {
#endif

// Cursor icon codes (mirror Grain's CursorCode / egui CursorIcon mapping).
enum GrainCursor {
    GRAIN_CURSOR_DEFAULT = 0,
    GRAIN_CURSOR_POINTING_HAND = 1,
    GRAIN_CURSOR_GRAB = 2,
    GRAIN_CURSOR_GRABBING = 3,
    GRAIN_CURSOR_MOVE = 4,
    GRAIN_CURSOR_TRIM_LEFT = 5,   // resize east/west (trim-in)
    GRAIN_CURSOR_TRIM_RIGHT = 6,  // resize east/west (trim-out)
    GRAIN_CURSOR_SLIP = 7,        // move horizontal
    GRAIN_CURSOR_CROSSHAIR = 8,
    GRAIN_CURSOR_ZOOM_IN = 9,
    GRAIN_CURSOR_ZOOM_OUT = 10,
    GRAIN_CURSOR_NOT_ALLOWED = 11,
    GRAIN_CURSOR_TEXT = 12,
    GRAIN_CURSOR_RESIZE_VERTICAL = 13
};

// Drag modes (match timeline::DragMode).
enum GrainDragMode {
    GRAIN_DRAG_MOVE = 0,
    GRAIN_DRAG_TRIM_IN = 1,
    GRAIN_DRAG_TRIM_OUT = 2,
    GRAIN_DRAG_SLIP = 3,
    GRAIN_DRAG_SLIDE = 4
};

// Timeline tools (V/C/U/Y/Z/H/Razor...). Only the ones relevant to cursor.
enum GrainTimelineTool {
    GRAIN_TOOL_SELECT = 0,
    GRAIN_TOOL_RAZOR = 1,
    GRAIN_TOOL_SLIP = 2,
    GRAIN_TOOL_SLIDE = 3,
    GRAIN_TOOL_ZOOM = 4,
    GRAIN_TOOL_HAND = 5
};

// Returns a GrainCursor code for the current drag mode + tool + lock.
int grain_cursor_for_mode(int drag_mode, int tool, int locked);
// Returns a GrainCursor code for hovering a trim edge vs body.
int grain_cursor_for_hit(int hit_mode, int tool, int locked);

#ifdef __cplusplus
}
#endif
