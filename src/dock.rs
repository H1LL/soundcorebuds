use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_NCRENDERING_ENABLED, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, GetWindowRgnBox, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, EnumChildWindows,
    EnumWindows, FindWindowW, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetDesktopWindow,
    GetForegroundWindow, GetShellWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsChild, IsIconic, IsWindow, IsWindowVisible, OBJID_WINDOW,
    PostMessageW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};
use windows::core::{PCWSTR, PWSTR};

use crate::settings::PillPosition;

pub const WM_APP_DOCK_CHANGED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 103;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockEdge {
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct DockPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
    pub edge: DockEdge,
    pub is_rustyfiles_dock: bool,
    pub has_backdrop: bool,
    pub dock_pid: u32,
    pub visible: bool,
    pub work_rect: RECT,
}

#[derive(Clone, Copy)]
struct RfIsland {
    hwnd: HWND,
    glass: RECT,
    is_backdrop: bool,
    visible: bool,
    dpi: u32,
}

pub fn compute_placement(
    pill_logical_w: i32,
    pill_logical_h: i32,
    position: PillPosition,
    offset_x: i32,
    offset_y: i32,
    own_hwnds: &[HWND],
) -> Option<DockPlacement> {
    let primary_mon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { !GetMonitorInfoW(primary_mon, &mut mi).as_bool() } {
        return None;
    }

    // 1. Prefer RustyFiles Dock if present on primary monitor
    if let Some(placement) = compute_rustyfiles_dock_placement(
        primary_mon,
        &mi,
        pill_logical_w,
        pill_logical_h,
        position,
        offset_x,
        offset_y,
        own_hwnds,
    ) {
        return Some(placement);
    }

    // 2. Fallback to Windows Shell_TrayWnd taskbar
    compute_explorer_taskbar_placement(
        &mi,
        pill_logical_w,
        pill_logical_h,
        position,
        offset_x,
        offset_y,
        own_hwnds,
    )
}

fn scale_px(logical: i32, dpi: u32) -> i32 {
    ((logical as f32) * (dpi as f32) / 96.0).round() as i32
}

fn visible_window_rect(hwnd: HWND, win_rc: &RECT) -> RECT {
    let mut rgn_rc = RECT::default();
    let kind = unsafe { GetWindowRgnBox(hwnd, &mut rgn_rc) };
    if kind.0 >= 2 && (rgn_rc.right - rgn_rc.left) > 4 && (rgn_rc.bottom - rgn_rc.top) > 4 {
        RECT {
            left: win_rc.left + rgn_rc.left,
            top: win_rc.top + rgn_rc.top,
            right: win_rc.left + rgn_rc.right,
            bottom: win_rc.top + rgn_rc.bottom,
        }
    } else {
        *win_rc
    }
}

fn is_off_monitor(rc: &RECT, mon: &RECT) -> bool {
    rc.top >= mon.bottom - 4
        || rc.bottom <= mon.top + 4
        || rc.left >= mon.right - 4
        || rc.right <= mon.left + 4
}

fn window_exe_name(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .is_ok()
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    full.rsplit(['\\', '/']).next().map(|s| s.to_ascii_lowercase())
}

fn rects_overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

fn enumerate_rustyfiles_islands(target_mon: HMONITOR, mon_rc: &RECT) -> (Vec<RfIsland>, Vec<RECT>, u32) {
    struct Ctx {
        target_mon: HMONITOR,
        mon_rc: RECT,
        pid_cache: HashMap<u32, bool>,
        islands: Vec<RfIsland>,
        popups: Vec<RECT>,
        dock_pid: u32,
    }

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
        let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if (ex & (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0)) != (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0) {
            return BOOL(1);
        }

        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return BOOL(1);
        }
        let is_rf = *ctx
            .pid_cache
            .entry(pid)
            .or_insert_with(|| window_exe_name(pid).as_deref() == Some("rustyfiles.exe"));
        if !is_rf {
            return BOOL(1);
        }

        let mut cloaked = 0u32;
        let cloaked_ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut c_void,
                std::mem::size_of::<u32>() as u32,
            )
            .is_ok()
        };
        if cloaked_ok && cloaked != 0 {
            return BOOL(1);
        }

        let mut cls_buf = [0u16; 64];
        let clen = unsafe { GetClassNameW(hwnd, &mut cls_buf) } as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..clen]);
        if matches!(
            cls.as_str(),
            "rustyfiles.DockGap"
                | "rustyfiles.DockCorner"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
        ) {
            return BOOL(1);
        }

        let is_backdrop = matches!(
            cls.as_str(),
            "rustyfiles.DockBackdropGlass" | "rustyfiles.DockBackdropLayered"
        );

        if !is_backdrop {
            let mut rgn = RECT::default();
            let mut nc_enabled = 1u32;
            let has_rgn = unsafe { GetWindowRgnBox(hwnd, &mut rgn) }.0 > 1;
            let nc_ok = unsafe {
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_NCRENDERING_ENABLED,
                    &mut nc_enabled as *mut u32 as *mut c_void,
                    std::mem::size_of::<u32>() as u32,
                )
                .is_ok()
            };
            let owner = unsafe { GetWindow(hwnd, GW_OWNER).unwrap_or_default() };
            let is_island = (ex & WS_EX_NOACTIVATE.0) != 0 && owner.0.is_null() && has_rgn && nc_ok && nc_enabled == 0;
            if !is_island {
                // Track visible topmost rustyfiles popups (Start menu, Search, Control Centre, etc.)
                if unsafe { IsWindowVisible(hwnd).as_bool() } {
                    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                    if hmon == ctx.target_mon {
                        let mut prc = RECT::default();
                        if unsafe { GetWindowRect(hwnd, &mut prc).is_ok() } {
                            let pw = prc.right - prc.left;
                            let ph = prc.bottom - prc.top;
                            if pw > 120 && ph > 180 {
                                ctx.popups.push(prc);
                            }
                        }
                    }
                }
                return BOOL(1);
            }
        }

        let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if hmon != ctx.target_mon {
            return BOOL(1);
        }

        let mut win_rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut win_rc).is_err() } {
            return BOOL(1);
        }
        let glass = visible_window_rect(hwnd, &win_rc);
        let gw = glass.right - glass.left;
        let gh = glass.bottom - glass.top;
        if gw < 20 || gh < 16 {
            return BOOL(1);
        }

        // Keep only dock-band-sized windows near screen edges
        let mon = &ctx.mon_rc;
        let near_bottom = glass.top >= mon.bottom - 220 && gh <= 180;
        let near_top = glass.bottom <= mon.top + 220 && gh <= 180;
        let near_left = glass.right <= mon.left + 220 && gw <= 180;
        let near_right = glass.left >= mon.right - 220 && gw <= 180;
        if !(near_bottom || near_top || near_left || near_right) {
            if unsafe { IsWindowVisible(hwnd).as_bool() } && gw > 120 && gh > 180 {
                ctx.popups.push(glass);
            }
            return BOOL(1);
        }

        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() } && !is_off_monitor(&glass, mon);

        ctx.dock_pid = pid;
        ctx.islands.push(RfIsland {
            hwnd,
            glass,
            is_backdrop,
            visible,
            dpi,
        });
        BOOL(1)
    }

    let mut ctx = Ctx {
        target_mon,
        mon_rc: *mon_rc,
        pid_cache: HashMap::new(),
        islands: Vec::new(),
        popups: Vec::new(),
        dock_pid: 0,
    };

    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }

    (ctx.islands, ctx.popups, ctx.dock_pid)
}

#[allow(clippy::too_many_arguments)]
fn compute_rustyfiles_dock_placement(
    mon: HMONITOR,
    mi: &MONITORINFO,
    pill_logical_w: i32,
    pill_logical_h: i32,
    position: PillPosition,
    offset_x: i32,
    offset_y: i32,
    own_hwnds: &[HWND],
) -> Option<DockPlacement> {
    let mon_rc = mi.rcMonitor;
    let (islands, popups, dock_pid) = enumerate_rustyfiles_islands(mon, &mon_rc);
    if islands.is_empty() || dock_pid == 0 {
        return None;
    }

    let visible_islands: Vec<RfIsland> = islands.iter().copied().filter(|i| i.visible).collect();
    if visible_islands.is_empty() || is_fullscreen_blocking(mon, None, own_hwnds, Some(dock_pid)) {
        let dpi = islands[0].dpi;
        return Some(DockPlacement {
            x: 0,
            y: 0,
            width: scale_px(pill_logical_w, dpi),
            height: scale_px(pill_logical_h, dpi),
            dpi,
            edge: DockEdge::Bottom,
            is_rustyfiles_dock: true,
            has_backdrop: false,
            dock_pid,
            visible: false,
            work_rect: mi.rcWork,
        });
    }

    let dpi = visible_islands[0].dpi;
    let pill_w = scale_px(pill_logical_w, dpi);
    let pill_h = scale_px(pill_logical_h, dpi);
    let gap = scale_px(8, dpi);
    let off_x = scale_px(offset_x, dpi);
    let off_y = scale_px(offset_y, dpi);

    let has_backdrop = visible_islands.iter().any(|i| i.is_backdrop);
    let non_backdrop: Vec<RfIsland> = visible_islands
        .iter()
        .copied()
        .filter(|i| !i.is_backdrop)
        .collect();
    let active_list = if non_backdrop.is_empty() {
        &visible_islands
    } else {
        &non_backdrop
    };

    // Determine dominant edge using bounding box of all active islands
    let (u_l, u_t, u_r, u_b) = active_list
        .iter()
        .map(|w| (w.glass.left, w.glass.top, w.glass.right, w.glass.bottom))
        .reduce(|(l1, t1, r1, b1), (l2, t2, r2, b2)| (l1.min(l2), t1.min(t2), r1.max(r2), b1.max(b2)))
        .unwrap_or((mon_rc.left, mon_rc.bottom - 48, mon_rc.right, mon_rc.bottom));

    let edge = if (u_r - u_l) >= (u_b - u_t) {
        if u_b <= mon_rc.top + scale_px(220, dpi) {
            DockEdge::Top
        } else {
            DockEdge::Bottom
        }
    } else if u_r <= mon_rc.left + scale_px(220, dpi) {
        DockEdge::Left
    } else {
        DockEdge::Right
    };

    let mon_w = mon_rc.right - mon_rc.left;

    // Identify left island, right island, and middle island(s)
    let left_island = active_list
        .iter()
        .copied()
        .filter(|w| w.glass.left <= mon_rc.left + scale_px(80, dpi) && (w.glass.right - w.glass.left) < (mon_w * 60) / 100)
        .min_by_key(|w| w.glass.left);

    let right_island = active_list
        .iter()
        .copied()
        .filter(|w| w.glass.right >= mon_rc.right - scale_px(80, dpi) && (w.glass.right - w.glass.left) < (mon_w * 60) / 100)
        .max_by_key(|w| w.glass.right);

    // Bounding span of ALL interior islands (handles centered Start + centered apps cleanly)
    let interior_span: Option<(i32, i32)> = active_list
        .iter()
        .filter(|w| {
            left_island.is_none_or(|l| l.hwnd != w.hwnd)
                && right_island.is_none_or(|r| r.hwnd != w.hwnd)
        })
        .map(|w| (w.glass.left, w.glass.right))
        .reduce(|(lo, hi), (l, r)| (lo.min(l), hi.max(r)));

    // Vertical band aligns with side islands (48px) if present, else any island
    let band_ref = left_island
        .or(right_island)
        .or_else(|| active_list.first().copied())
        .unwrap_or(active_list[0])
        .glass;

    let (x, y) = match edge {
        DockEdge::Bottom | DockEdge::Top => {
            let band_h = (band_ref.bottom - band_ref.top).max(pill_h);
            let y = band_ref.top + (band_h - pill_h) / 2 + off_y;

            let x = match position {
                PillPosition::Left => {
                    let base = if let Some(left) = left_island {
                        left.glass.right + gap + off_x
                    } else {
                        // Centered Start layout: left edge of Dock is free (like Win11 Widgets)
                        mon_rc.left + scale_px(12, dpi) + off_x
                    };
                    if let Some((mid_l, mid_r)) = interior_span {
                        if base + pill_w <= mid_l - gap {
                            base
                        } else if let Some(right) = right_island {
                            (right.glass.left - pill_w - gap).max(mid_r + gap)
                        } else {
                            base
                        }
                    } else {
                        base
                    }
                }
                PillPosition::Right => {
                    let base = if let Some(right) = right_island {
                        right.glass.left - pill_w - gap - off_x
                    } else {
                        mon_rc.right - pill_w - scale_px(12, dpi) - off_x
                    };
                    if let Some((_mid_l, mid_r)) = interior_span {
                        if base >= mid_r + gap {
                            base
                        } else if let Some(left) = left_island {
                            left.glass.right + gap
                        } else {
                            mon_rc.left + scale_px(12, dpi)
                        }
                    } else {
                        base
                    }
                }
            };

            (
                x.clamp(mon_rc.left + 4, mon_rc.right - pill_w - 4),
                y.clamp(mon_rc.top + 4, mon_rc.bottom - pill_h - 4),
            )
        }
        DockEdge::Left => {
            let x = (u_r + gap + off_x).clamp(mon_rc.left + 4, mon_rc.right - pill_w - 4);
            let y = match position {
                PillPosition::Left => mon_rc.top + scale_px(12, dpi) + off_y,
                PillPosition::Right => mon_rc.bottom - pill_h - scale_px(12, dpi) + off_y,
            }
            .clamp(mon_rc.top + 4, mon_rc.bottom - pill_h - 4);
            (x, y)
        }
        DockEdge::Right => {
            let x = (u_l - pill_w - gap - off_x).clamp(mon_rc.left + 4, mon_rc.right - pill_w - 4);
            let y = match position {
                PillPosition::Left => mon_rc.top + scale_px(12, dpi) + off_y,
                PillPosition::Right => mon_rc.bottom - pill_h - scale_px(12, dpi) + off_y,
            }
            .clamp(mon_rc.top + 4, mon_rc.bottom - pill_h - 4);
            (x, y)
        }
    };

    let pill_rc = RECT {
        left: x,
        top: y,
        right: x + pill_w,
        bottom: y + pill_h,
    };
    let covered_by_popup = popups.iter().any(|p| rects_overlap(&pill_rc, p));

    Some(DockPlacement {
        x,
        y,
        width: pill_w,
        height: pill_h,
        dpi,
        edge,
        is_rustyfiles_dock: true,
        has_backdrop,
        dock_pid,
        visible: !covered_by_popup,
        work_rect: mi.rcWork,
    })
}

fn compute_explorer_taskbar_placement(
    mi: &MONITORINFO,
    pill_logical_w: i32,
    pill_logical_h: i32,
    position: PillPosition,
    offset_x: i32,
    offset_y: i32,
    own_hwnds: &[HWND],
) -> Option<DockPlacement> {
    let class_name: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let taskbar = unsafe { FindWindowW(PCWSTR(class_name.as_ptr()), PCWSTR::null()).ok()? };
    if taskbar.0.is_null() || unsafe { !IsWindowVisible(taskbar).as_bool() } {
        return None;
    }

    let mon = unsafe { MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST) };
    let dpi = unsafe { GetDpiForWindow(taskbar) }.max(96);
    let pill_w = scale_px(pill_logical_w, dpi);
    let pill_h = scale_px(pill_logical_h, dpi);

    if is_fullscreen_blocking(mon, Some(taskbar), own_hwnds, None) {
        return Some(DockPlacement {
            x: 0,
            y: 0,
            width: pill_w,
            height: pill_h,
            dpi,
            edge: DockEdge::Bottom,
            is_rustyfiles_dock: false,
            has_backdrop: true,
            dock_pid: 0,
            visible: false,
            work_rect: mi.rcWork,
        });
    }

    let mut tb_rc = RECT::default();
    if unsafe { GetWindowRect(taskbar, &mut tb_rc).is_err() } {
        return None;
    }

    // Detect Windows 11 Widgets island on the far left
    struct WidgetScan {
        tb_left: i32,
        widgets_right: i32,
    }
    unsafe extern "system" fn child_cb(child: HWND, lparam: LPARAM) -> BOOL {
        if unsafe { !IsWindowVisible(child).as_bool() } {
            return BOOL(1);
        }
        let scan = unsafe { &mut *(lparam.0 as *mut WidgetScan) };
        let mut r = RECT::default();
        if unsafe { GetWindowRect(child, &mut r).is_ok() } {
            if r.left >= scan.tb_left - 5 && r.left <= scan.tb_left + 30 {
                let w = r.right - r.left;
                if w > 60 && w < 320 && r.right > scan.widgets_right {
                    scan.widgets_right = r.right;
                }
            }
        }
        BOOL(1)
    }

    let mut scan = WidgetScan {
        tb_left: tb_rc.left,
        widgets_right: tb_rc.left,
    };
    unsafe {
        let _ = EnumChildWindows(taskbar, Some(child_cb), LPARAM(&mut scan as *mut WidgetScan as isize));
    }

    let tb_w = tb_rc.right - tb_rc.left;
    let tb_h = (tb_rc.bottom - tb_rc.top).max(scale_px(48, dpi));
    let off_x = scale_px(offset_x, dpi);
    let off_y = scale_px(offset_y, dpi);

    let edge = if tb_w >= tb_h {
        if tb_rc.bottom <= mi.rcMonitor.top + scale_px(200, dpi) {
            DockEdge::Top
        } else {
            DockEdge::Bottom
        }
    } else if tb_rc.right <= mi.rcMonitor.left + scale_px(200, dpi) {
        DockEdge::Left
    } else {
        DockEdge::Right
    };

    let (x, y) = match edge {
        DockEdge::Bottom | DockEdge::Top => {
            let x = match position {
                PillPosition::Left => {
                    if scan.widgets_right > tb_rc.left + scale_px(50, dpi) {
                        scan.widgets_right + scale_px(8, dpi) + off_x
                    } else {
                        tb_rc.left + scale_px(16, dpi) + off_x
                    }
                }
                PillPosition::Right => tb_rc.right - pill_w - scale_px(240, dpi) - off_x,
            }
            .clamp(tb_rc.left + 4, tb_rc.right - pill_w - 4);
            let y = tb_rc.top + (tb_h - pill_h) / 2 + off_y;
            (x, y)
        }
        DockEdge::Left => (
            (tb_rc.right + scale_px(8, dpi) + off_x).clamp(mi.rcMonitor.left + 4, mi.rcMonitor.right - pill_w - 4),
            (mi.rcMonitor.bottom - pill_h - scale_px(12, dpi) + off_y).clamp(mi.rcMonitor.top + 4, mi.rcMonitor.bottom - pill_h - 4),
        ),
        DockEdge::Right => (
            (tb_rc.left - pill_w - scale_px(8, dpi) - off_x).clamp(mi.rcMonitor.left + 4, mi.rcMonitor.right - pill_w - 4),
            (mi.rcMonitor.bottom - pill_h - scale_px(12, dpi) + off_y).clamp(mi.rcMonitor.top + 4, mi.rcMonitor.bottom - pill_h - 4),
        ),
    };

    Some(DockPlacement {
        x,
        y,
        width: pill_w,
        height: pill_h,
        dpi,
        edge,
        is_rustyfiles_dock: false,
        has_backdrop: true,
        dock_pid: 0,
        visible: true,
        work_rect: mi.rcWork,
    })
}

fn is_fullscreen_blocking(
    mon: HMONITOR,
    taskbar: Option<HWND>,
    own_hwnds: &[HWND],
    dock_pid: Option<u32>,
) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    if fg == unsafe { GetDesktopWindow() } || fg == unsafe { GetShellWindow() } {
        return false;
    }
    if own_hwnds.iter().any(|&h| h == fg) {
        return false;
    }
    if let Some(tb) = taskbar {
        if fg == tb || unsafe { IsChild(tb, fg).as_bool() } {
            return false;
        }
    }
    if let Some(dpid) = dock_pid {
        let mut fg_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        }
        if fg_pid == dpid {
            return false;
        }
    }
    if unsafe { !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() } {
        return false;
    }

    let mut cls_buf = [0u16; 64];
    let clen = unsafe { GetClassNameW(fg, &mut cls_buf) } as usize;
    let cls = String::from_utf16_lossy(&cls_buf[..clen]);
    if matches!(
        cls.as_str(),
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "Progman"
            | "WorkerW"
            | "XamlExplorerHostIslandWindow"
            | "Windows.UI.Composition.DesktopWindowContentBridge"
    ) {
        return false;
    }

    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { !GetMonitorInfoW(mon, &mut mi).as_bool() } {
        return false;
    }
    let mut fg_rc = RECT::default();
    if unsafe { GetWindowRect(fg, &mut fg_rc).is_err() } {
        return false;
    }

    fg_rc.left <= mi.rcMonitor.left
        && fg_rc.top <= mi.rcMonitor.top
        && fg_rc.right >= mi.rcMonitor.right
        && fg_rc.bottom >= mi.rcMonitor.bottom
}

static HOOK_OWNER: AtomicUsize = AtomicUsize::new(0);

/// Scoped WinEventHook watching only rustyfiles.exe so our pill follows dock slides/auto-hide instantly.
pub struct DockHook {
    hook: HWINEVENTHOOK,
    pid: u32,
}

impl DockHook {
    pub fn sync(slot: &mut Option<Self>, owner: HWND, pid: u32) {
        if slot.as_ref().map_or(0, |h| h.pid) == pid {
            return;
        }
        *slot = None;
        if pid == 0 {
            return;
        }
        HOOK_OWNER.store(owner.0 as usize, Ordering::Relaxed);
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(dock_event_proc),
                pid,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if !hook.0.is_null() {
            *slot = Some(Self { hook, pid });
        }
    }
}

impl Drop for DockHook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.hook);
        }
    }
}

unsafe extern "system" fn dock_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let owner = HOOK_OWNER.load(Ordering::Relaxed);
    if owner != 0
        && id_object == OBJID_WINDOW.0
        && matches!(
            event,
            EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_LOCATIONCHANGE
        )
    {
        let hwnd = HWND(owner as *mut c_void);
        unsafe {
            if IsWindow(hwnd).as_bool() {
                let _ = PostMessageW(hwnd, WM_APP_DOCK_CHANGED, WPARAM(0), LPARAM(0));
            }
        }
    }
}
