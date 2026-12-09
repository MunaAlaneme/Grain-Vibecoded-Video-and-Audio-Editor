//! Cursor changing. Policy implemented in **C++** (`cpp/grain_cursor.cpp`),
//! called from Rust over C ABI; mapped to `egui::CursorIcon`. No fake cursor.

use std::os::raw::c_int;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorCode {
    Default = 0,
    PointingHand = 1,
    Grab = 2,
    Grabbing = 3,
    Move = 4,
    TrimLeft = 5,
    TrimRight = 6,
    Slip = 7,
    Crosshair = 8,
    ZoomIn = 9,
    ZoomOut = 10,
    NotAllowed = 11,
    Text = 12,
    ResizeVertical = 13,
}

extern "C" {
    fn grain_cursor_for_mode(drag_mode: c_int, tool: c_int, locked: c_int) -> c_int;
    fn grain_cursor_for_hit(hit_mode: c_int, tool: c_int, locked: c_int) -> c_int;
}

/// `timeline::DragMode` as int. Keep in sync with `cpp/grain_cursor.h`.
pub fn drag_mode_code(mode: crate::timeline::DragMode) -> c_int {
    match mode {
        crate::timeline::DragMode::Move => 0,
        crate::timeline::DragMode::TrimIn => 1,
        crate::timeline::DragMode::TrimOut => 2,
        crate::timeline::DragMode::Slip => 3,
        crate::timeline::DragMode::Slide => 4,
    }
}

pub fn timeline_tool_code(tool: crate::timeline::TimelineTool) -> c_int {
    match tool {
        crate::timeline::TimelineTool::Select => 0,
        crate::timeline::TimelineTool::Razor => 1,
        crate::timeline::TimelineTool::Slip => 2,
        crate::timeline::TimelineTool::Slide => 3,
        crate::timeline::TimelineTool::Zoom => 4,
        crate::timeline::TimelineTool::Hand => 5,
    }
}

fn code_from_c(v: c_int) -> CursorCode {
    match v {
        1 => CursorCode::PointingHand,
        2 => CursorCode::Grab,
        3 => CursorCode::Grabbing,
        4 => CursorCode::Move,
        5 => CursorCode::TrimLeft,
        6 => CursorCode::TrimRight,
        7 => CursorCode::Slip,
        8 => CursorCode::Crosshair,
        9 => CursorCode::ZoomIn,
        10 => CursorCode::ZoomOut,
        11 => CursorCode::NotAllowed,
        12 => CursorCode::Text,
        13 => CursorCode::ResizeVertical,
        _ => CursorCode::Default,
    }
}

pub fn to_egui(code: CursorCode) -> egui::CursorIcon {
    match code {
        CursorCode::Default => egui::CursorIcon::Default,
        CursorCode::PointingHand => egui::CursorIcon::PointingHand,
        CursorCode::Grab => egui::CursorIcon::Grab,
        CursorCode::Grabbing => egui::CursorIcon::Grabbing,
        CursorCode::Move => egui::CursorIcon::Move,
        CursorCode::TrimLeft => egui::CursorIcon::ResizeHorizontal,
        CursorCode::TrimRight => egui::CursorIcon::ResizeHorizontal,
        CursorCode::Slip => egui::CursorIcon::Move,
        CursorCode::Crosshair => egui::CursorIcon::Crosshair,
        CursorCode::ZoomIn => egui::CursorIcon::ZoomIn,
        CursorCode::ZoomOut => egui::CursorIcon::ZoomOut,
        CursorCode::NotAllowed => egui::CursorIcon::NotAllowed,
        CursorCode::Text => egui::CursorIcon::Text,
        CursorCode::ResizeVertical => egui::CursorIcon::ResizeVertical,
    }
}

/// Cursor for an active clip drag. `drag_mode` int + `tool` int from `timeline`.
pub fn cursor_for_mode(drag_mode: c_int, tool: c_int, locked: bool) -> egui::CursorIcon {
    unsafe { to_egui(code_from_c(grain_cursor_for_mode(drag_mode, tool, locked as c_int))) }
}

/// Cursor for hovering a clip/trim edge.
pub fn cursor_for_hit(hit_mode: c_int, tool: c_int, locked: bool) -> egui::CursorIcon {
    unsafe { to_egui(code_from_c(grain_cursor_for_hit(hit_mode, tool, locked as c_int))) }
}

/// Cursor for current `TimelineTool`.
pub fn cursor_for_tool(tool: crate::timeline::TimelineTool, dragging: bool) -> egui::CursorIcon {
    let t = timeline_tool_code(tool);
    unsafe {
        let code = if dragging { grain_cursor_for_mode(0, t, 0) } else { grain_cursor_for_hit(0, t, 0) };
        to_egui(code_from_c(code))
    }
}
