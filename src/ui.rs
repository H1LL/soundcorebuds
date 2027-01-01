use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{BOOL, COLORREF, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_POINT_2F, D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Device,
    ID2D1DeviceContext, ID2D1Factory1, ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GetDC,
    HBITMAP, HDC, PAINTSTRUCT, ReleaseDC, ScreenToClient, SelectObject,
};
use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, HOT_KEY_MODIFIERS, RegisterHotKey, ReleaseCapture, SetCapture, TME_LEAVE,
    TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU,
    VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetClientRect, GetCursorPos, GetMessageW, GetWindowRect, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    InsertMenuW, IsWindow, IsWindowVisible, KillTimer, LoadCursorW, MF_BYPOSITION, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetCursor, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, ULW_ALPHA,
    UnregisterClassW, UpdateLayeredWindow, WA_INACTIVE, WINDOWPOS, WM_ACTIVATE, WM_APP,
    WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WM_WINDOWPOSCHANGING,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_OVERLAPPED, WS_POPUP,
};

use crate::bluetooth::{
    AncLevel, AncMode, BluetoothController, BtConfig, PairedDevice, Scene, WM_APP_DATA_UPDATED,
    list_paired_buds,
};
use crate::dock::{DockEdge, DockHook, DockPlacement, WM_APP_DOCK_CHANGED, compute_placement};
use crate::i18n::strings_for;
use crate::look::{
    LookSnapshot, LookWatcher, MaterialKind, Rgba, ThemeKind, WM_APP_LOOK_UPDATED, glass_washes,
};
use crate::settings::{AppSettings, BackdropMode, PillPosition, parse_hotkey, set_autostart};

pub const CONTROLLER_CLASS_NAME: &str = "SoundcoreBudsAddonControllerWnd";
pub const WM_APP_SHOW_FLYOUT: u32 = WM_APP + 104;
pub const WM_APP_QUIT: u32 = WM_APP + 105;
pub const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 106;

const IDT_TICK_TIMER: usize = 1001;
const ID_HOTKEY_ANC: i32 = 1;

// Menu command IDs
const CMD_SYNC: u32 = 201;
const CMD_OPEN_FLYOUT: u32 = 202;
const CMD_OPEN_SETTINGS: u32 = 210;
const CMD_POS_LEFT: u32 = 203;
const CMD_POS_RIGHT: u32 = 204;
const CMD_TOGGLE_CASE: u32 = 205;
const CMD_TOGGLE_HIDE_OFFLINE: u32 = 206;
const CMD_TOGGLE_FOLLOW_LOOK: u32 = 207;
const CMD_TOGGLE_AUTOSTART: u32 = 208;
const CMD_QUIT: u32 = 209;

// Flyout hit-test IDs
const BTN_NONE: u8 = 0;
const BTN_ANC: u8 = 1;
const BTN_TRANS: u8 = 2;
const BTN_OFF: u8 = 3;
const BTN_SYNC: u8 = 4;
const BTN_TAB_TOGGLE: u8 = 5;
const BTN_ANC_HIGH: u8 = 10;
const BTN_ANC_MID: u8 = 11;
const BTN_ANC_LOW: u8 = 12;
const BTN_ANC_ADAPT: u8 = 13;
const BTN_GAME: u8 = 14;
const BTN_MOVIE: u8 = 15;
const BTN_TOUCH_TONE: u8 = 16;
const BTN_SET_DEVICE: u8 = 20;
const BTN_SET_DOCK_LEFT: u8 = 21;
const BTN_SET_DOCK_RIGHT: u8 = 22;
const BTN_SET_CASE: u8 = 23;
const BTN_SET_HIDE_OFFLINE: u8 = 24;
const BTN_SET_FOLLOW_LOOK: u8 = 25;
const BTN_SET_AUTOSTART: u8 = 26;
const BTN_SET_HOTKEY: u8 = 27;
const BTN_SET_QUIT: u8 = 28;
const BTN_SET_HOTKEY_KEY: u8 = 29;
const BTN_SET_BG_SOLID: u8 = 30;
const BTN_SET_BG_BLUR: u8 = 31;
const BTN_SET_BG_GLASS: u8 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlyoutTab {
    Controls,
    Settings,
}

thread_local! {
    static APP: RefCell<Option<UiApp>> = const { RefCell::new(None) };
}

struct UiApp {
    bt: BluetoothController,
    look_watcher: LookWatcher,
    settings: AppSettings,
    dock_hook: Option<DockHook>,

    ctrl_hwnd: HWND,
    pill_hwnd: HWND,
    flyout_hwnd: HWND,
    taskbar_created_msg: u32,

    d2d_factory: ID2D1Factory1,
    dwrite_factory: IDWriteFactory,

    pill_rt: Option<ID2D1DCRenderTarget>,
    pill_dc: HDC,
    pill_dib: HBITMAP,
    pill_bits: *mut u32,
    pill_dib_w: i32,
    pill_dib_h: i32,

    flyout_d2d_device: Option<ID2D1Device>,
    flyout_d2d_ctx: Option<ID2D1DeviceContext>,
    flyout_swapchain: Option<IDXGISwapChain1>,
    flyout_dcomp_dev: Option<IDCompositionDevice>,
    flyout_dcomp_target: Option<IDCompositionTarget>,
    flyout_dcomp_visual: Option<IDCompositionVisual>,
    flyout_sc_w: u32,
    flyout_sc_h: u32,

    last_placement: Option<DockPlacement>,
    pill_hovered: bool,
    flyout_tab: FlyoutTab,
    flyout_hovered_btn: u8,
    flyout_pressed_btn: u8,
    flyout_last_hidden: Option<Instant>,
    recording_hotkey: bool,
    paired_devices: Vec<PairedDevice>,
}

impl UiApp {
    fn sync_hotkey(&self) {
        unsafe {
            let _ = UnregisterHotKey(self.ctrl_hwnd, ID_HOTKEY_ANC);
        }
        if !self.recording_hotkey && self.settings.anc_hotkey_enabled {
            if let Some((mods, vk)) = parse_hotkey(&self.settings.anc_hotkey) {
                unsafe {
                    let _ = RegisterHotKey(
                        self.ctrl_hwnd,
                        ID_HOTKEY_ANC,
                        HOT_KEY_MODIFIERS(mods),
                        vk,
                    );
                }
            }
        }
    }

    fn flyout_logical_height(&self) -> f32 {
        468.0
    }

    fn resize_and_position_flyout(&mut self, show: bool) {
        let dpi = self.effective_dpi();
        let s = dpi as f32 / 96.0;
        let fw = (368.0 * s).round() as i32;
        let fh = (self.flyout_logical_height() * s).round() as i32;
        let gap = (10.0 * s).round() as i32;

        let (mut fx, mut fy, work) = if let Some(pl) = self.last_placement {
            match pl.edge {
                DockEdge::Top => (pl.x + (pl.width - fw) / 2, pl.y + pl.height + gap, pl.work_rect),
                DockEdge::Bottom => (pl.x + (pl.width - fw) / 2, pl.y - fh - gap, pl.work_rect),
                DockEdge::Left => (pl.x + pl.width + gap, pl.y + (pl.height - fh) / 2, pl.work_rect),
                DockEdge::Right => (pl.x - fw - gap, pl.y + (pl.height - fh) / 2, pl.work_rect),
            }
        } else {
            (100, 100, RECT { left: 0, top: 0, right: 1920, bottom: 1040 })
        };

        let margin = (8.0 * s).round() as i32;
        fx = fx.clamp(work.left + margin, (work.right - fw - margin).max(work.left + margin));
        fy = fy.clamp(work.top + margin, (work.bottom - fh - margin).max(work.top + margin));

        unsafe {
            let flags = if show { SWP_SHOWWINDOW } else { SWP_NOACTIVATE };
            let _ = SetWindowPos(self.flyout_hwnd, HWND_TOPMOST, fx, fy, fw, fh, flags);
            if show {
                let _ = SetForegroundWindow(self.flyout_hwnd);
            }
        }
    }
    fn active_look(&self) -> LookSnapshot {
        if self.settings.follow_rustyfiles_look {
            self.look_watcher.snapshot()
        } else {
            LookSnapshot::default_for(ThemeKind::Dark)
        }
    }

    fn effective_dpi(&self) -> u32 {
        self.last_placement.map(|p| p.dpi).unwrap_or(96)
    }

    fn pill_logical_size(&self) -> (i32, i32) {
        let st = self.bt.snapshot();
        let show_case = self.settings.show_case_battery && st.battery_case.is_some();
        let w = if show_case { 206 } else { 142 };
        (w, 34)
    }

    fn update_pill_position_and_render(&mut self) {
        let st = self.bt.snapshot();
        if self.settings.hide_when_disconnected && !st.connected {
            unsafe {
                if IsWindowVisible(self.pill_hwnd).as_bool() {
                    let _ = ShowWindow(self.pill_hwnd, SW_HIDE);
                }
            }
            return;
        }

        let (lw, lh) = self.pill_logical_size();
        let own = [self.ctrl_hwnd, self.pill_hwnd, self.flyout_hwnd];
        let placement = compute_placement(
            lw,
            lh,
            self.settings.pill_position,
            self.settings.pill_offset_x,
            self.settings.pill_offset_y,
            &own,
        );

        let Some(pl) = placement else {
            unsafe {
                if IsWindowVisible(self.pill_hwnd).as_bool() {
                    let _ = ShowWindow(self.pill_hwnd, SW_HIDE);
                }
            }
            return;
        };

        DockHook::sync(&mut self.dock_hook, self.ctrl_hwnd, pl.dock_pid);

        if !pl.visible {
            self.last_placement = Some(pl);
            unsafe {
                if IsWindowVisible(self.pill_hwnd).as_bool() {
                    let _ = ShowWindow(self.pill_hwnd, SW_HIDE);
                }
                if IsWindowVisible(self.flyout_hwnd).as_bool() {
                    let _ = ShowWindow(self.flyout_hwnd, SW_HIDE);
                }
            }
            return;
        }

        let changed = self.last_placement.is_none_or(|prev| {
            prev.x != pl.x
                || prev.y != pl.y
                || prev.width != pl.width
                || prev.height != pl.height
                || prev.has_backdrop != pl.has_backdrop
                || !prev.visible
        });
        self.last_placement = Some(pl);

        unsafe {
            let is_vis = IsWindowVisible(self.pill_hwnd).as_bool();
            if changed || !is_vis {
                let _ = SetWindowPos(
                    self.pill_hwnd,
                    HWND_TOPMOST,
                    pl.x,
                    pl.y,
                    pl.width,
                    pl.height,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
            } else {
                let _ = SetWindowPos(
                    self.pill_hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        self.render_pill();
    }

    fn ensure_pill_resources(&mut self) -> bool {
        if self.pill_rt.is_some() {
            return true;
        }
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let Ok(rt) = (unsafe { self.d2d_factory.CreateDCRenderTarget(&props) }) else {
            return false;
        };
        self.pill_rt = Some(rt);
        true
    }

    fn render_pill(&mut self) {
        if !self.ensure_pill_resources() {
            return;
        }
        let mut rc = RECT::default();
        if unsafe { GetWindowRect(self.pill_hwnd, &mut rc).is_err() } {
            return;
        }
        let width = rc.right - rc.left;
        let height = rc.bottom - rc.top;
        if width <= 0 || height <= 0 {
            return;
        }

        if self.pill_dc.0.is_null() {
            self.pill_dc = unsafe { CreateCompatibleDC(HDC::default()) };
        }
        if self.pill_dib.0.is_null() || self.pill_dib_w != width || self.pill_dib_h != height {
            if !self.pill_dib.0.is_null() {
                unsafe {
                    let _ = DeleteObject(self.pill_dib);
                }
                self.pill_dib = HBITMAP::default();
                self.pill_bits = null_mut();
            }
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = null_mut();
            let dib = unsafe { CreateDIBSection(self.pill_dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0) };
            if let Ok(dib) = dib {
                unsafe {
                    SelectObject(self.pill_dc, dib);
                }
                self.pill_dib = dib;
                self.pill_bits = bits as *mut u32;
                self.pill_dib_w = width;
                self.pill_dib_h = height;
            } else {
                return;
            }
        }

        let Some(rt) = self.pill_rt.clone() else {
            return;
        };
        let state = self.bt.snapshot();
        let look = self.active_look();
        let dpi_scale = self.effective_dpi() as f32 / 96.0;
        let standalone_island = self
            .last_placement
            .is_some_and(|p| p.is_rustyfiles_dock && !p.has_backdrop);

        let target_rc = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        if unsafe { rt.BindDC(self.pill_dc, &target_rc).is_err() } {
            return;
        }

        unsafe {
            rt.BeginDraw();
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let w_f = width as f32;
            let h_f = height as f32;

            // In 3-island RustyFiles Dock mode, draw a subtle matching glass-like pill plate
            if standalone_island {
                let plate_col = if look.theme.is_dark() {
                    look.window.with_alpha(0.58)
                } else {
                    look.window.with_alpha(0.76)
                };
                if let Ok(bg_brush) = rt.CreateSolidColorBrush(&to_d2d(plate_col), None) {
                    let r = 10.0 * dpi_scale;
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: 0.5,
                            top: 0.5,
                            right: w_f - 0.5,
                            bottom: h_f - 0.5,
                        },
                        radiusX: r,
                        radiusY: r,
                    };
                    rt.FillRoundedRectangle(&rr, &bg_brush);
                    if let Ok(border_brush) = rt.CreateSolidColorBrush(&to_d2d(look.border), None) {
                        rt.DrawRoundedRectangle(&rr, &border_brush, 1.0, None);
                    }
                }
            }

            if self.pill_hovered {
                if let Ok(hover_brush) = rt.CreateSolidColorBrush(&to_d2d(look.hover), None) {
                    let r = if standalone_island { 10.0 } else { 6.0 } * dpi_scale;
                    let pad = if standalone_island { 0.5 } else { 2.0 * dpi_scale };
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: pad,
                            top: pad,
                            right: w_f - pad,
                            bottom: h_f - pad,
                        },
                        radiusX: r,
                        radiusY: r,
                    };
                    rt.FillRoundedRectangle(&rr, &hover_brush);
                }
            }

            let text_col = if state.connected {
                look.text
            } else {
                look.text_secondary
            };
            let detail_col = if look.theme.is_dark() {
                Rgba::new(0.10, 0.10, 0.12, 0.90)
            } else {
                Rgba::new(0.94, 0.94, 0.96, 0.92)
            };
            if let (Ok(text_brush), Ok(detail_brush), Ok(accent_brush), Ok(danger_brush)) = (
                rt.CreateSolidColorBrush(&to_d2d(text_col), None),
                rt.CreateSolidColorBrush(&to_d2d(detail_col), None),
                rt.CreateSolidColorBrush(&to_d2d(look.accent), None),
                rt.CreateSolidColorBrush(&to_d2d(look.danger), None),
            ) {
                let font_size = 12.5 * dpi_scale * look.text_scale();
                let fmt = create_text_format(&self.dwrite_factory, &look.font, font_size, true);

                let mut cur_x = 8.0 * dpi_scale;
                let icon_sz = 18.0 * dpi_scale;
                let icon_y = (h_f - icon_sz) / 2.0;

                let draw_item = |kind: u8, pct: Option<u8>, chg: bool, x: &mut f32| {
                    let is_low = pct.is_some_and(|p| p <= 20) && !chg;
                    let item_brush = if is_low { &danger_brush } else { &text_brush };
                    match kind {
                        0 => draw_earbud_icon(&self.d2d_factory, &rt, *x, icon_y, icon_sz, icon_sz, false, item_brush, &detail_brush),
                        1 => draw_earbud_icon(&self.d2d_factory, &rt, *x, icon_y, icon_sz, icon_sz, true, item_brush, &detail_brush),
                        _ => draw_case_icon(&rt, *x, icon_y, icon_sz, icon_sz, item_brush, &detail_brush, if is_low { &danger_brush } else { &accent_brush }),
                    }
                    *x += icon_sz + 4.0 * dpi_scale;
                    let label = match pct {
                        Some(p) if chg => format!("{p}%⚡"),
                        Some(p) => format!("{p}%"),
                        None => "--%".to_string(),
                    };
                    if let Some(ref f) = fmt {
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let wide: Vec<u16> = label.encode_utf16().collect();
                        let txt_rc = D2D_RECT_F {
                            left: *x,
                            top: 0.0,
                            right: *x + 44.0 * dpi_scale,
                            bottom: h_f,
                        };
                        rt.DrawText(
                            &wide,
                            f,
                            &txt_rc,
                            item_brush,
                            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
                            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                    *x += 42.0 * dpi_scale;
                };

                draw_item(0, state.battery_left, state.charging_left, &mut cur_x);
                draw_item(1, state.battery_right, state.charging_right, &mut cur_x);
                if self.settings.show_case_battery && state.battery_case.is_some() {
                    draw_item(2, state.battery_case, false, &mut cur_x);
                }
            }

            let _ = rt.EndDraw(None, None);
        }

        // Alpha=1 on transparent pixels so the entire pill catches clicks cleanly
        if !self.pill_bits.is_null() {
            let total = (width * height) as usize;
            let slice = unsafe { std::slice::from_raw_parts_mut(self.pill_bits, total) };
            for px in slice {
                if (*px & 0xFF00_0000) == 0 {
                    *px = 0x0100_0000;
                }
            }
        }

        unsafe {
            let screen_dc = GetDC(HWND::default());
            let pt_dst = POINT { x: rc.left, y: rc.top };
            let pt_src = POINT { x: 0, y: 0 };
            let sz = SIZE {
                cx: width,
                cy: height,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.pill_hwnd,
                screen_dc,
                Some(&pt_dst),
                Some(&sz),
                self.pill_dc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = ReleaseDC(HWND::default(), screen_dc);
        }
    }

    fn effective_backdrop(&self, look: &LookSnapshot) -> BackdropMode {
        match self.settings.backdrop_mode {
            BackdropMode::Auto => {
                if look.theme == ThemeKind::Black || look.material == MaterialKind::Solid {
                    BackdropMode::Solid
                } else if look.material == MaterialKind::Glass {
                    BackdropMode::Glass
                } else {
                    BackdropMode::Blur
                }
            }
            explicit => explicit,
        }
    }

    fn apply_flyout_backdrop(&self) {
        let look = self.active_look();
        let dark = BOOL::from(look.theme.is_dark());
        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let hwnd_raw = self.flyout_hwnd.0 as isize;
        let mode = self.effective_backdrop(&look);

        match mode {
            BackdropMode::Glass => {
                rf_glass::set_look(rf_glass::LookParams {
                    frost: look.glass_frost,
                    tint: look.glass_tint,
                    refraction: look.glass_refraction,
                    saturation: look.glass_saturation,
                });
                let _ = rf_glass::attach(hwnd_raw, look.theme.is_dark());
            }
            BackdropMode::Blur => {
                // Pure GPU frosted blur via rf-glass with zero edge refraction
                rf_glass::set_look(rf_glass::LookParams {
                    frost: 68.0,
                    tint: 48.0,
                    refraction: 0.0,
                    saturation: 38.0,
                });
                let _ = rf_glass::attach(hwnd_raw, look.theme.is_dark());
            }
            BackdropMode::Solid | BackdropMode::Auto => {
                rf_glass::detach(hwnd_raw);
            }
        }

        let backdrop = DWM_SYSTEMBACKDROP_TYPE(1); // DWMSBT_NONE
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        unsafe {
            let _ = DwmExtendFrameIntoClientArea(self.flyout_hwnd, &margins);
            let _ = DwmSetWindowAttribute(
                self.flyout_hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const BOOL as *const c_void,
                size_of::<BOOL>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                self.flyout_hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const DWM_WINDOW_CORNER_PREFERENCE as *const c_void,
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                self.flyout_hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const DWM_SYSTEMBACKDROP_TYPE as *const c_void,
                size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
            );
        }
    }

    fn ensure_flyout_resources(&mut self, w_px: u32, h_px: u32) -> bool {
        if self.flyout_d2d_ctx.is_none() || self.flyout_swapchain.is_none() {
            let mut d3d_dev = None;
            let hr = unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_dev),
                    None,
                    None,
                )
            };
            if hr.is_err() {
                return false;
            }
            let Some(d3d_dev) = d3d_dev else {
                return false;
            };
            let Ok(dxgi_dev) = d3d_dev.cast::<IDXGIDevice>() else {
                return false;
            };
            let Ok(adapter) = (unsafe { dxgi_dev.GetAdapter() }) else {
                return false;
            };
            let Ok(dxgi_factory) = (unsafe { adapter.GetParent::<IDXGIFactory2>() }) else {
                return false;
            };
            let Ok(d2d_dev) = (unsafe { self.d2d_factory.CreateDevice(&dxgi_dev) }) else {
                return false;
            };
            let Ok(d2d_ctx) = (unsafe { d2d_dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }) else {
                return false;
            };

            let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w_px,
                Height: h_px,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: BOOL(0),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let Ok(swapchain) = (unsafe { dxgi_factory.CreateSwapChainForComposition(&dxgi_dev, &sc_desc, None) }) else {
                return false;
            };

            let Ok(dcomp_dev): Result<IDCompositionDevice, _> = (unsafe { DCompositionCreateDevice(&dxgi_dev) }) else {
                return false;
            };
            let Ok(dcomp_target) = (unsafe { dcomp_dev.CreateTargetForHwnd(self.flyout_hwnd, true) }) else {
                return false;
            };
            let Ok(dcomp_visual) = (unsafe { dcomp_dev.CreateVisual() }) else {
                return false;
            };
            unsafe {
                if dcomp_visual.SetContent(&swapchain).is_err()
                    || dcomp_target.SetRoot(&dcomp_visual).is_err()
                    || dcomp_dev.Commit().is_err()
                {
                    return false;
                }
            }

            self.flyout_d2d_device = Some(d2d_dev);
            self.flyout_d2d_ctx = Some(d2d_ctx);
            self.flyout_swapchain = Some(swapchain);
            self.flyout_dcomp_dev = Some(dcomp_dev);
            self.flyout_dcomp_target = Some(dcomp_target);
            self.flyout_dcomp_visual = Some(dcomp_visual);
            self.flyout_sc_w = w_px;
            self.flyout_sc_h = h_px;
        } else if self.flyout_sc_w != w_px || self.flyout_sc_h != h_px {
            if let (Some(ctx), Some(sc)) = (&self.flyout_d2d_ctx, &self.flyout_swapchain) {
                unsafe {
                    ctx.SetTarget(None);
                    if sc.ResizeBuffers(2, w_px, h_px, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0)).is_ok() {
                        self.flyout_sc_w = w_px;
                        self.flyout_sc_h = h_px;
                    }
                }
            }
        }
        true
    }

    fn render_flyout(&mut self) {
        let mut rc = RECT::default();
        if unsafe { GetClientRect(self.flyout_hwnd, &mut rc).is_err() } {
            return;
        }
        let w_px = (rc.right - rc.left) as u32;
        let h_px = (rc.bottom - rc.top) as u32;
        if w_px == 0 || h_px == 0 {
            return;
        }
        if !self.ensure_flyout_resources(w_px, h_px) {
            return;
        }
        let (Some(ctx), Some(sc)) = (self.flyout_d2d_ctx.clone(), self.flyout_swapchain.clone()) else {
            return;
        };
        let Ok(surface) = (unsafe { sc.GetBuffer::<IDXGISurface>(0) }) else {
            return;
        };
        let bmp_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let Ok(target_bmp) = (unsafe { ctx.CreateBitmapFromDxgiSurface(&surface, Some(&bmp_props)) }) else {
            return;
        };
        unsafe {
            ctx.SetTarget(&target_bmp);
        }
        let rt: &ID2D1RenderTarget = &ctx;

        let width = w_px as f32;
        let height = h_px as f32;
        let s = self.effective_dpi() as f32 / 96.0;

        let state = self.bt.snapshot();
        let look = self.active_look();
        let txt_scale = look.text_scale();
        let anc_active = state.anc_mode == AncMode::Anc;
        let layout = flyout_layout(width, height, s);
        let tr = strings_for(&look.language);
        let eff_backdrop = self.effective_backdrop(&look);

        unsafe {
            rt.BeginDraw();
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

            // RustyFiles surface wash over Solid / GPU Blur / HyperGlass backdrop
            let rf_live = eff_backdrop != BackdropMode::Solid
                && matches!(
                    rf_glass::state(self.flyout_hwnd.0 as isize),
                    rf_glass::GlassState::Starting | rf_glass::GlassState::Running
                );
            let is_solid = !rf_live;
            let panel_bg = if is_solid {
                look.window.with_alpha(1.0)
            } else if eff_backdrop == BackdropMode::Glass {
                let (w_alpha, _) = glass_washes(look.glass_surface, look.theme.is_dark());
                look.window.with_alpha(w_alpha)
            } else {
                // Smooth Blur mode: balanced translucent wash over pure GPU blur
                let alpha = if look.theme.is_dark() { 0.34 } else { 0.42 };
                look.window.with_alpha(alpha)
            };
            if let Ok(bg_brush) = rt.CreateSolidColorBrush(&to_d2d(panel_bg), None) {
                rt.FillRectangle(
                    &D2D_RECT_F { left: 0.0, top: 0.0, right: width, bottom: height },
                    &bg_brush,
                );
            }

            let card_alpha = if is_solid {
                1.0
            } else if eff_backdrop == BackdropMode::Glass {
                let (_, c_alpha) = glass_washes(look.glass_surface, look.theme.is_dark());
                c_alpha.clamp(0.10, 0.45)
            } else if look.theme.is_dark() {
                0.28
            } else {
                0.48
            };
            let track_alpha = if is_solid {
                0.85
            } else if look.theme.is_dark() {
                0.28
            } else {
                0.24
            };

            let Ok(text_brush) = rt.CreateSolidColorBrush(&to_d2d(look.text), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(muted_brush) = rt.CreateSolidColorBrush(&to_d2d(look.text_secondary), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(dim_brush) = rt.CreateSolidColorBrush(&to_d2d(look.text_tertiary), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(card_brush) = rt.CreateSolidColorBrush(&to_d2d(look.card.with_alpha(card_alpha)), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(border_brush) = rt.CreateSolidColorBrush(&to_d2d(look.border), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(divider_brush) = rt.CreateSolidColorBrush(&to_d2d(look.divider), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(accent_brush) = rt.CreateSolidColorBrush(&to_d2d(look.accent), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(accent_text_brush) = rt.CreateSolidColorBrush(&to_d2d(look.accent_text), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(danger_brush) = rt.CreateSolidColorBrush(&to_d2d(look.danger), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(hover_brush) = rt.CreateSolidColorBrush(&to_d2d(look.hover), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(pressed_brush) = rt.CreateSolidColorBrush(&to_d2d(look.pressed), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };
            let Ok(track_brush) = rt.CreateSolidColorBrush(&to_d2d(look.content.with_alpha(track_alpha)), None) else {
                let _ = rt.EndDraw(None, None);
                ctx.SetTarget(None);
                return;
            };

            let ui_font = look.font.as_str();
            let fmt_title = create_text_format(&self.dwrite_factory, ui_font, 15.0 * s * txt_scale, true);
            let fmt_badge = create_text_format(&self.dwrite_factory, ui_font, 11.5 * s * txt_scale, false);
            let fmt_label = create_text_format(&self.dwrite_factory, ui_font, 12.0 * s * txt_scale, false);
            let fmt_small = create_text_format(&self.dwrite_factory, ui_font, 11.0 * s * txt_scale, true);
            let fmt_pct = create_text_format(&self.dwrite_factory, ui_font, 15.0 * s * txt_scale, true);
            let fmt_btn = create_text_format(&self.dwrite_factory, ui_font, 12.0 * s * txt_scale, true);

            let pad = 16.0 * s;
            let card_r = 8.0 * s;

            // --- 1. Header bar ---
            let header_title = if self.flyout_tab == FlyoutTab::Settings {
                tr.settings_title
            } else {
                state.device_name.as_str()
            };
            if let Some(ref f) = fmt_title {
                let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                draw_text(
                    &rt,
                    header_title,
                    f,
                    D2D_RECT_F { left: pad, top: 12.0 * s, right: width - 166.0 * s, bottom: 42.0 * s },
                    &text_brush,
                );
            }

            // Settings / Back icon button on far right of header
            let tab_rr = D2D1_ROUNDED_RECT { rect: layout.tab_toggle_btn, radiusX: 6.0 * s, radiusY: 6.0 * s };
            if self.flyout_pressed_btn == BTN_TAB_TOGGLE {
                rt.FillRoundedRectangle(&tab_rr, &pressed_brush);
            } else if self.flyout_hovered_btn == BTN_TAB_TOGGLE {
                rt.FillRoundedRectangle(&tab_rr, &hover_brush);
            } else {
                rt.FillRoundedRectangle(&tab_rr, &card_brush);
            }
            rt.DrawRoundedRectangle(&tab_rr, &border_brush, 1.0, None);
            let tab_icon_brush = if self.flyout_hovered_btn == BTN_TAB_TOGGLE || self.flyout_tab == FlyoutTab::Settings {
                &text_brush
            } else {
                &muted_brush
            };
            if self.flyout_tab == FlyoutTab::Settings {
                draw_back_icon(&rt, layout.tab_toggle_btn, tab_icon_brush, s);
            } else {
                draw_gear_icon(&rt, layout.tab_toggle_btn, tab_icon_brush, s);
            }

            // Status pill badge to the left of the settings button (Controls tab)
            if self.flyout_tab == FlyoutTab::Controls {
                let status_txt = if state.connected { tr.connected } else { tr.offline };
                let badge_w = ((status_txt.chars().count() as f32 * 6.5 + 28.0).clamp(84.0, 128.0)) * s;
                let badge_h = 24.0 * s;
                let badge_right = layout.tab_toggle_btn.left - 8.0 * s;
                let badge_rc = D2D_RECT_F {
                    left: badge_right - badge_w,
                    top: 15.0 * s,
                    right: badge_right,
                    bottom: 15.0 * s + badge_h,
                };
                let badge_rr = D2D1_ROUNDED_RECT { rect: badge_rc, radiusX: badge_h / 2.0, radiusY: badge_h / 2.0 };
                rt.FillRoundedRectangle(&badge_rr, &card_brush);
                rt.DrawRoundedRectangle(&badge_rr, &border_brush, 1.0, None);
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: badge_rc.left + 10.0 * s, y: (badge_rc.top + badge_rc.bottom) / 2.0 },
                        radiusX: 3.0 * s,
                        radiusY: 3.0 * s,
                    },
                    if state.connected { &accent_brush } else { &muted_brush },
                );
                if let Some(ref f) = fmt_badge {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(
                        &rt,
                        status_txt,
                        f,
                        D2D_RECT_F { left: badge_rc.left + 18.0 * s, top: badge_rc.top, right: badge_rc.right - 6.0 * s, bottom: badge_rc.bottom },
                        if state.connected { &text_brush } else { &muted_brush },
                    );
                }
            }

            // Header divider
            rt.FillRectangle(
                &D2D_RECT_F { left: pad, top: 48.0 * s, right: width - pad, bottom: 49.0 * s },
                &divider_brush,
            );

            if self.flyout_tab == FlyoutTab::Controls {
                // --- 2. Battery Cards ---
                let card_gap = 8.0 * s;
                let card_w = (width - pad * 2.0 - card_gap * 2.0) / 3.0;
                let card_y = 58.0 * s;
                let card_h = 114.0 * s;

                let detail_col = if look.theme.is_dark() {
                    Rgba::new(0.11, 0.11, 0.13, 0.92)
                } else {
                    Rgba::new(0.95, 0.95, 0.97, 0.95)
                };
                let Ok(detail_brush) = rt.CreateSolidColorBrush(&to_d2d(detail_col), None) else {
                    let _ = rt.EndDraw(None, None);
                    ctx.SetTarget(None);
                    return;
                };

                let cols = [
                    (0u8, tr.left, state.battery_left, state.charging_left),
                    (1u8, tr.right, state.battery_right, state.charging_right),
                    (2u8, tr.case, state.battery_case, false),
                ];

                for (idx, (kind, lbl, pct, chg)) in cols.iter().enumerate() {
                    let x = pad + (card_w + card_gap) * (idx as f32);
                    let c_rc = D2D_RECT_F { left: x, top: card_y, right: x + card_w, bottom: card_y + card_h };
                    let c_rr = D2D1_ROUNDED_RECT { rect: c_rc, radiusX: card_r, radiusY: card_r };
                    rt.FillRoundedRectangle(&c_rr, &card_brush);
                    rt.DrawRoundedRectangle(&c_rr, &border_brush, 1.0, None);

                    let is_low = pct.is_some_and(|p| p <= 20) && !*chg;
                    let icon_brush = if is_low {
                        &danger_brush
                    } else if pct.is_some() {
                        &text_brush
                    } else {
                        &muted_brush
                    };
                    match kind {
                        0 => draw_earbud_icon(&self.d2d_factory, &rt, x + (card_w - 40.0 * s) / 2.0, card_y + 10.0 * s, 40.0 * s, 44.0 * s, false, icon_brush, &detail_brush),
                        1 => draw_earbud_icon(&self.d2d_factory, &rt, x + (card_w - 40.0 * s) / 2.0, card_y + 10.0 * s, 40.0 * s, 44.0 * s, true, icon_brush, &detail_brush),
                        _ => draw_case_icon(&rt, x + (card_w - 40.0 * s) / 2.0, card_y + 10.0 * s, 40.0 * s, 44.0 * s, icon_brush, &detail_brush, if is_low { &danger_brush } else { &accent_brush }),
                    }

                    if let Some(ref f) = fmt_label {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        draw_text(
                            &rt,
                            lbl,
                            f,
                            D2D_RECT_F { left: x, top: card_y + 60.0 * s, right: x + card_w, bottom: card_y + 76.0 * s },
                            &muted_brush,
                        );
                    }

                    let pct_str = match pct {
                        Some(p) if *chg => format!("{p}%⚡"),
                        Some(p) => format!("{p}%"),
                        None => "--%".to_string(),
                    };
                    if let Some(ref f) = fmt_pct {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let pct_brush = if is_low {
                            &danger_brush
                        } else if pct.is_some() {
                            &text_brush
                        } else {
                            &muted_brush
                        };
                        draw_text(
                            &rt,
                            &pct_str,
                            f,
                            D2D_RECT_F { left: x, top: card_y + 76.0 * s, right: x + card_w, bottom: card_y + 98.0 * s },
                            pct_brush,
                        );
                    }

                    // Rounded 4px battery progress bar
                    let bar_pad = 14.0 * s;
                    let bar_w = card_w - bar_pad * 2.0;
                    let bar_y = card_y + card_h - 11.0 * s;
                    let bar_h = 4.0 * s;
                    let track_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: x + bar_pad, top: bar_y, right: x + bar_pad + bar_w, bottom: bar_y + bar_h },
                        radiusX: bar_h / 2.0,
                        radiusY: bar_h / 2.0,
                    };
                    rt.FillRoundedRectangle(&track_rr, &hover_brush);
                    if let Some(p) = pct {
                        if *p > 0 {
                            let fill_w = (bar_w * (*p as f32) / 100.0).clamp(bar_h, bar_w);
                            let fill_rr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: x + bar_pad, top: bar_y, right: x + bar_pad + fill_w, bottom: bar_y + bar_h },
                                radiusX: bar_h / 2.0,
                                radiusY: bar_h / 2.0,
                            };
                            let fill_brush = if is_low { &danger_brush } else { &accent_brush };
                            rt.FillRoundedRectangle(&fill_rr, fill_brush);
                        }
                    }
                }

                // --- 3. Noise Control Card ---
                let nc_rr = D2D1_ROUNDED_RECT { rect: layout.nc_card, radiusX: card_r, radiusY: card_r };
                rt.FillRoundedRectangle(&nc_rr, &card_brush);
                rt.DrawRoundedRectangle(&nc_rr, &border_brush, 1.0, None);

                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(
                        &rt,
                        tr.noise_control,
                        f,
                        D2D_RECT_F { left: layout.nc_card.left + 12.0 * s, top: layout.nc_card.top + 6.0 * s, right: layout.nc_card.right - 12.0 * s, bottom: layout.nc_card.top + 24.0 * s },
                        &muted_brush,
                    );
                }

                let seg_track = D2D_RECT_F {
                    left: layout.nc_card.left + 8.0 * s,
                    top: layout.anc_btn.top - 2.0 * s,
                    right: layout.nc_card.right - 8.0 * s,
                    bottom: layout.anc_btn.bottom + 2.0 * s,
                };
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: seg_track, radiusX: 6.0 * s, radiusY: 6.0 * s }, &track_brush);

                let buttons = [
                    (BTN_ANC, AncMode::Anc, tr.anc, layout.anc_btn),
                    (BTN_TRANS, AncMode::Transparency, tr.transparent, layout.trans_btn),
                    (BTN_OFF, AncMode::Off, tr.off, layout.off_btn),
                ];
                for (idx, mode, label, rect) in buttons {
                    let active = state.anc_mode == mode;
                    let hovered = self.flyout_hovered_btn == idx;
                    let pressed = self.flyout_pressed_btn == idx;
                    let rr = D2D1_ROUNDED_RECT { rect, radiusX: 5.0 * s, radiusY: 5.0 * s };

                    if active {
                        rt.FillRoundedRectangle(&rr, &accent_brush);
                    } else if pressed {
                        rt.FillRoundedRectangle(&rr, &pressed_brush);
                    } else if hovered {
                        rt.FillRoundedRectangle(&rr, &hover_brush);
                    }

                    if let Some(ref f) = fmt_btn {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let ink = if active { &accent_text_brush } else if hovered { &text_brush } else { &muted_brush };
                        draw_text(&rt, label, f, rect, ink);
                    }
                }

                // ANC Level sub-row (always visible inside Noise Control card so height never jumps)
                let lvl_track = D2D_RECT_F {
                    left: layout.nc_card.left + 8.0 * s,
                    top: layout.anc_lvl_btns[0].top - 2.0 * s,
                    right: layout.nc_card.right - 8.0 * s,
                    bottom: layout.anc_lvl_btns[0].bottom + 2.0 * s,
                };
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: lvl_track, radiusX: 5.0 * s, radiusY: 5.0 * s }, &track_brush);

                let lvls = [
                    (BTN_ANC_HIGH, AncLevel::High, tr.anc_high, layout.anc_lvl_btns[0]),
                    (BTN_ANC_MID, AncLevel::Mid, tr.anc_mid, layout.anc_lvl_btns[1]),
                    (BTN_ANC_LOW, AncLevel::Low, tr.anc_low, layout.anc_lvl_btns[2]),
                    (BTN_ANC_ADAPT, AncLevel::Adaptive, tr.anc_adaptive, layout.anc_lvl_btns[3]),
                ];
                for (idx, lvl, label, rect) in lvls {
                    let active = anc_active && state.anc_level == lvl;
                    let hovered = self.flyout_hovered_btn == idx;
                    let pressed = self.flyout_pressed_btn == idx;
                    let rr = D2D1_ROUNDED_RECT { rect, radiusX: 4.5 * s, radiusY: 4.5 * s };
                    if active {
                        rt.FillRoundedRectangle(&rr, &accent_brush);
                    } else if pressed {
                        rt.FillRoundedRectangle(&rr, &pressed_brush);
                    } else if hovered {
                        rt.FillRoundedRectangle(&rr, &hover_brush);
                    }
                    if let Some(ref f) = fmt_small {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let ink = if active {
                            &accent_text_brush
                        } else if hovered {
                            &text_brush
                        } else if anc_active {
                            &muted_brush
                        } else {
                            &dim_brush
                        };
                        draw_text(&rt, label, f, rect, ink);
                    }
                }

                // --- 4. Extra Modes Card (Game Mode, Movie Mode, Touch Tone) ---
                let modes_rr = D2D1_ROUNDED_RECT { rect: layout.modes_card, radiusX: card_r, radiusY: card_r };
                rt.FillRoundedRectangle(&modes_rr, &card_brush);
                rt.DrawRoundedRectangle(&modes_rr, &border_brush, 1.0, None);

                let draw_mode_row = |row_rc: D2D_RECT_F, btn_id: u8, label: &str, on: bool, has_div: bool| {
                    if self.flyout_pressed_btn == btn_id {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &pressed_brush);
                    } else if self.flyout_hovered_btn == btn_id {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &hover_brush);
                    }
                    if let Some(ref f) = fmt_label {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        draw_text(
                            &rt,
                            label,
                            f,
                            D2D_RECT_F { left: row_rc.left + 10.0 * s, top: row_rc.top, right: row_rc.right - 56.0 * s, bottom: row_rc.bottom },
                            &text_brush,
                        );
                    }
                    draw_toggle_switch(
                        &rt,
                        row_rc.right - 44.0 * s,
                        (row_rc.top + row_rc.bottom) / 2.0,
                        on,
                        s,
                        &accent_brush,
                        &accent_text_brush,
                        &track_brush,
                        &border_brush,
                        &muted_brush,
                    );
                    if has_div {
                        rt.FillRectangle(
                            &D2D_RECT_F { left: row_rc.left + 8.0 * s, top: row_rc.bottom, right: row_rc.right - 8.0 * s, bottom: row_rc.bottom + 1.0 },
                            &divider_brush,
                        );
                    }
                };

                draw_mode_row(layout.row_game, BTN_GAME, tr.game_mode, state.scene == Scene::Game, true);
                draw_mode_row(layout.row_movie, BTN_MOVIE, tr.movie_mode, state.scene == Scene::Movie, true);

                draw_mode_row(layout.row_touch, BTN_TOUCH_TONE, tr.touch_tone, state.touch_tone, true);

                // --- 5. Footer Sync Button ---
                let sync_hovered = self.flyout_hovered_btn == BTN_SYNC;
                let sync_pressed = self.flyout_pressed_btn == BTN_SYNC;
                let sync_rr = D2D1_ROUNDED_RECT { rect: layout.footer_btn, radiusX: 6.0 * s, radiusY: 6.0 * s };
                if sync_pressed {
                    rt.FillRoundedRectangle(&sync_rr, &pressed_brush);
                } else if sync_hovered {
                    rt.FillRoundedRectangle(&sync_rr, &hover_brush);
                } else {
                    rt.FillRoundedRectangle(&sync_rr, &card_brush);
                }
                rt.DrawRoundedRectangle(&sync_rr, &border_brush, 1.0, None);
                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(
                        &rt,
                        tr.reconnect_sync,
                        f,
                        layout.footer_btn,
                        if sync_hovered || sync_pressed { &text_brush } else { &muted_brush },
                    );
                }
            } else {
                // --- SETTINGS TAB ---
                let card_rr = D2D1_ROUNDED_RECT { rect: layout.settings_card, radiusX: card_r, radiusY: card_r };
                rt.FillRoundedRectangle(&card_rr, &card_brush);
                rt.DrawRoundedRectangle(&card_rr, &border_brush, 1.0, None);

                // Row 0: Device selector
                let dev_rc = layout.set_rows[0];
                if self.flyout_pressed_btn == BTN_SET_DEVICE {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: dev_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &pressed_brush);
                } else if self.flyout_hovered_btn == BTN_SET_DEVICE {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: dev_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &hover_brush);
                }
                let dev_label = if self.settings.device_mac.eq_ignore_ascii_case("auto") || self.settings.device_mac.is_empty() {
                    tr.setting_auto.to_string()
                } else {
                    self.paired_devices
                        .iter()
                        .find(|d| d.mac.eq_ignore_ascii_case(&self.settings.device_mac))
                        .map(|d| d.name.clone())
                        .unwrap_or_else(|| self.settings.device_mac.clone())
                };
                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(&rt, tr.setting_device, f, D2D_RECT_F { left: dev_rc.left + 10.0 * s, top: dev_rc.top, right: dev_rc.left + 120.0 * s, bottom: dev_rc.bottom }, &text_brush);
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                    draw_text(&rt, &dev_label, f, D2D_RECT_F { left: dev_rc.left + 120.0 * s, top: dev_rc.top, right: dev_rc.right - 12.0 * s, bottom: dev_rc.bottom }, &muted_brush);
                }
                rt.FillRectangle(&D2D_RECT_F { left: dev_rc.left + 8.0 * s, top: dev_rc.bottom, right: dev_rc.right - 8.0 * s, bottom: dev_rc.bottom + 1.0 }, &divider_brush);

                // Row 1: Dock Side (Left | Right)
                let dock_rc = layout.set_rows[1];
                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(&rt, tr.setting_dock_side, f, D2D_RECT_F { left: dock_rc.left + 10.0 * s, top: dock_rc.top, right: layout.set_dock_left.left - 8.0 * s, bottom: dock_rc.bottom }, &text_brush);
                }
                let side_track = D2D_RECT_F {
                    left: layout.set_dock_left.left - 2.0 * s,
                    top: layout.set_dock_left.top - 2.0 * s,
                    right: layout.set_dock_right.right + 2.0 * s,
                    bottom: layout.set_dock_left.bottom + 2.0 * s,
                };
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: side_track, radiusX: 5.0 * s, radiusY: 5.0 * s }, &track_brush);
                for (btn_id, pos, lbl, rc_b) in [
                    (BTN_SET_DOCK_LEFT, PillPosition::Left, tr.left, layout.set_dock_left),
                    (BTN_SET_DOCK_RIGHT, PillPosition::Right, tr.right, layout.set_dock_right),
                ] {
                    let active = self.settings.pill_position == pos;
                    let rr = D2D1_ROUNDED_RECT { rect: rc_b, radiusX: 4.0 * s, radiusY: 4.0 * s };
                    if active {
                        rt.FillRoundedRectangle(&rr, &accent_brush);
                    } else if self.flyout_hovered_btn == btn_id {
                        rt.FillRoundedRectangle(&rr, &hover_brush);
                    }
                    if let Some(ref f) = fmt_small {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        draw_text(&rt, lbl, f, rc_b, if active { &accent_text_brush } else { &muted_brush });
                    }
                }
                rt.FillRectangle(&D2D_RECT_F { left: dock_rc.left + 8.0 * s, top: dock_rc.bottom, right: dock_rc.right - 8.0 * s, bottom: dock_rc.bottom + 1.0 }, &divider_brush);

                // Rows 2..4 & 6: Toggle switches; Row 5: Backdrop 3-way segmented control (Solid | Blur | Glass)
                let toggle_rows_top = [
                    (layout.set_rows[2], BTN_SET_CASE, tr.menu_show_case, self.settings.show_case_battery),
                    (layout.set_rows[3], BTN_SET_HIDE_OFFLINE, tr.menu_hide_offline, self.settings.hide_when_disconnected),
                    (layout.set_rows[4], BTN_SET_FOLLOW_LOOK, tr.menu_follow_look, self.settings.follow_rustyfiles_look),
                ];
                for (row_rc, btn_id, label, on) in toggle_rows_top {
                    if self.flyout_pressed_btn == btn_id {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &pressed_brush);
                    } else if self.flyout_hovered_btn == btn_id {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &hover_brush);
                    }
                    if let Some(ref f) = fmt_label {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        draw_text(
                            &rt,
                            label,
                            f,
                            D2D_RECT_F { left: row_rc.left + 10.0 * s, top: row_rc.top, right: row_rc.right - 56.0 * s, bottom: row_rc.bottom },
                            &text_brush,
                        );
                    }
                    draw_toggle_switch(
                        &rt,
                        row_rc.right - 44.0 * s,
                        (row_rc.top + row_rc.bottom) / 2.0,
                        on,
                        s,
                        &accent_brush,
                        &accent_text_brush,
                        &track_brush,
                        &border_brush,
                        &muted_brush,
                    );
                    rt.FillRectangle(
                        &D2D_RECT_F { left: row_rc.left + 8.0 * s, top: row_rc.bottom, right: row_rc.right - 8.0 * s, bottom: row_rc.bottom + 1.0 },
                        &divider_brush,
                    );
                }

                // Row 5: Backdrop selector (Solid | Blur | Glass)
                let bg_rc = layout.set_rows[5];
                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(
                        &rt,
                        tr.setting_backdrop,
                        f,
                        D2D_RECT_F { left: bg_rc.left + 10.0 * s, top: bg_rc.top, right: layout.set_bg_btns[0].left - 6.0 * s, bottom: bg_rc.bottom },
                        &text_brush,
                    );
                }
                let bg_track = D2D_RECT_F {
                    left: layout.set_bg_btns[0].left - 2.0 * s,
                    top: layout.set_bg_btns[0].top - 2.0 * s,
                    right: layout.set_bg_btns[2].right + 2.0 * s,
                    bottom: layout.set_bg_btns[0].bottom + 2.0 * s,
                };
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bg_track, radiusX: 5.0 * s, radiusY: 5.0 * s }, &track_brush);
                for (btn_id, mode_val, lbl, rc_b) in [
                    (BTN_SET_BG_SOLID, BackdropMode::Solid, tr.backdrop_solid, layout.set_bg_btns[0]),
                    (BTN_SET_BG_BLUR, BackdropMode::Blur, tr.backdrop_blur, layout.set_bg_btns[1]),
                    (BTN_SET_BG_GLASS, BackdropMode::Glass, tr.backdrop_glass, layout.set_bg_btns[2]),
                ] {
                    let active = eff_backdrop == mode_val;
                    let rr = D2D1_ROUNDED_RECT { rect: rc_b, radiusX: 4.0 * s, radiusY: 4.0 * s };
                    if active {
                        rt.FillRoundedRectangle(&rr, &accent_brush);
                    } else if self.flyout_pressed_btn == btn_id {
                        rt.FillRoundedRectangle(&rr, &pressed_brush);
                    } else if self.flyout_hovered_btn == btn_id {
                        rt.FillRoundedRectangle(&rr, &hover_brush);
                    }
                    if let Some(ref f) = fmt_small {
                        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        draw_text(&rt, lbl, f, rc_b, if active { &accent_text_brush } else { &muted_brush });
                    }
                }
                rt.FillRectangle(
                    &D2D_RECT_F { left: bg_rc.left + 8.0 * s, top: bg_rc.bottom, right: bg_rc.right - 8.0 * s, bottom: bg_rc.bottom + 1.0 },
                    &divider_brush,
                );

                // Row 6: Start with Windows
                let auto_rc = layout.set_rows[6];
                if self.flyout_pressed_btn == BTN_SET_AUTOSTART {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: auto_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &pressed_brush);
                } else if self.flyout_hovered_btn == BTN_SET_AUTOSTART {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: auto_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &hover_brush);
                }
                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(
                        &rt,
                        tr.menu_autostart,
                        f,
                        D2D_RECT_F { left: auto_rc.left + 10.0 * s, top: auto_rc.top, right: auto_rc.right - 56.0 * s, bottom: auto_rc.bottom },
                        &text_brush,
                    );
                }
                draw_toggle_switch(
                    &rt,
                    auto_rc.right - 44.0 * s,
                    (auto_rc.top + auto_rc.bottom) / 2.0,
                    self.settings.autostart,
                    s,
                    &accent_brush,
                    &accent_text_brush,
                    &track_brush,
                    &border_brush,
                    &muted_brush,
                );
                rt.FillRectangle(
                    &D2D_RECT_F { left: auto_rc.left + 8.0 * s, top: auto_rc.bottom, right: auto_rc.right - 8.0 * s, bottom: auto_rc.bottom + 1.0 },
                    &divider_brush,
                );

                // Row 7: ANC Hotkey (label + clickable keycap recorder + toggle switch)
                let hk_rc = layout.set_rows[7];
                if self.flyout_pressed_btn == BTN_SET_HOTKEY {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: hk_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &pressed_brush);
                } else if self.flyout_hovered_btn == BTN_SET_HOTKEY {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: hk_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &hover_brush);
                }
                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(
                        &rt,
                        tr.setting_hotkey,
                        f,
                        D2D_RECT_F { left: hk_rc.left + 10.0 * s, top: hk_rc.top, right: layout.set_hotkey_key.left - 6.0 * s, bottom: hk_rc.bottom },
                        &text_brush,
                    );
                }
                let key_rr = D2D1_ROUNDED_RECT { rect: layout.set_hotkey_key, radiusX: 5.0 * s, radiusY: 5.0 * s };
                if self.recording_hotkey {
                    rt.FillRoundedRectangle(&key_rr, &accent_brush);
                } else if self.flyout_pressed_btn == BTN_SET_HOTKEY_KEY {
                    rt.FillRoundedRectangle(&key_rr, &pressed_brush);
                } else if self.flyout_hovered_btn == BTN_SET_HOTKEY_KEY {
                    rt.FillRoundedRectangle(&key_rr, &hover_brush);
                } else {
                    rt.FillRoundedRectangle(&key_rr, &track_brush);
                }
                rt.DrawRoundedRectangle(&key_rr, if self.recording_hotkey { &accent_brush } else { &border_brush }, 1.0, None);
                if let Some(ref f) = fmt_small {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let key_txt = if self.recording_hotkey {
                        tr.setting_press_keys
                    } else {
                        self.settings.anc_hotkey.as_str()
                    };
                    let key_ink = if self.recording_hotkey {
                        &accent_text_brush
                    } else if self.flyout_hovered_btn == BTN_SET_HOTKEY_KEY {
                        &text_brush
                    } else {
                        &muted_brush
                    };
                    draw_text(&rt, key_txt, f, layout.set_hotkey_key, key_ink);
                }
                draw_toggle_switch(
                    &rt,
                    hk_rc.right - 44.0 * s,
                    (hk_rc.top + hk_rc.bottom) / 2.0,
                    self.settings.anc_hotkey_enabled,
                    s,
                    &accent_brush,
                    &accent_text_brush,
                    &track_brush,
                    &border_brush,
                    &muted_brush,
                );

                // Footer Quit Button
                let quit_hovered = self.flyout_hovered_btn == BTN_SET_QUIT;
                let quit_pressed = self.flyout_pressed_btn == BTN_SET_QUIT;
                let quit_rr = D2D1_ROUNDED_RECT { rect: layout.footer_btn, radiusX: 6.0 * s, radiusY: 6.0 * s };
                if quit_pressed {
                    rt.FillRoundedRectangle(&quit_rr, &pressed_brush);
                } else if quit_hovered {
                    rt.FillRoundedRectangle(&quit_rr, &hover_brush);
                } else {
                    rt.FillRoundedRectangle(&quit_rr, &card_brush);
                }
                rt.DrawRoundedRectangle(&quit_rr, &border_brush, 1.0, None);
                if let Some(ref f) = fmt_label {
                    let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    draw_text(&rt, tr.menu_quit, f, layout.footer_btn, &danger_brush);
                }
            }

            let _ = rt.EndDraw(None, None);
            ctx.SetTarget(None);
            let _ = sc.Present(1, DXGI_PRESENT(0));
        }
    }

    fn toggle_flyout(&mut self, force_show: bool, tab: Option<FlyoutTab>) {
        if let Some(t) = tab {
            self.flyout_tab = t;
        }
        unsafe {
            if !force_show && IsWindowVisible(self.flyout_hwnd).as_bool() {
                let _ = ShowWindow(self.flyout_hwnd, SW_HIDE);
                return;
            }
        }
        // If clicking the pill itself just dismissed the flyout via WM_ACTIVATE(WA_INACTIVE),
        // treat this click as a close instead of immediately reopening it.
        if !force_show {
            if let Some(t) = self.flyout_last_hidden.take() {
                if t.elapsed() < Duration::from_millis(260) {
                    return;
                }
            }
        } else {
            self.flyout_last_hidden = None;
        }
        if self.flyout_tab == FlyoutTab::Settings {
            self.paired_devices = list_paired_buds();
        }
        self.bt.trigger_sync();
        self.apply_flyout_backdrop();
        self.resize_and_position_flyout(true);
        self.render_flyout();
    }

    fn show_context_menu(&mut self) {
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };

        let add_item = |pos: u32, id: usize, text: &str, checked: Option<bool>| {
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let mut flags = MF_BYPOSITION | MF_STRING;
            if let Some(c) = checked {
                flags |= if c { MF_CHECKED } else { MF_UNCHECKED };
            }
            unsafe {
                let _ = InsertMenuW(hmenu, pos, flags, id, PCWSTR(wide.as_ptr()));
            }
        };
        let add_sep = |pos: u32| unsafe {
            let _ = InsertMenuW(hmenu, pos, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
        };

        let tr = strings_for(&self.active_look().language);
        add_item(0, CMD_OPEN_FLYOUT as usize, tr.menu_open_flyout, None);
        add_item(1, CMD_OPEN_SETTINGS as usize, tr.menu_settings, None);
        add_item(2, CMD_SYNC as usize, tr.menu_sync, None);
        add_sep(3);
        add_item(4, CMD_POS_LEFT as usize, tr.menu_pos_left, Some(self.settings.pill_position == PillPosition::Left));
        add_item(5, CMD_POS_RIGHT as usize, tr.menu_pos_right, Some(self.settings.pill_position == PillPosition::Right));
        add_sep(6);
        add_item(7, CMD_TOGGLE_CASE as usize, tr.menu_show_case, Some(self.settings.show_case_battery));
        add_item(8, CMD_TOGGLE_HIDE_OFFLINE as usize, tr.menu_hide_offline, Some(self.settings.hide_when_disconnected));
        add_item(9, CMD_TOGGLE_FOLLOW_LOOK as usize, tr.menu_follow_look, Some(self.settings.follow_rustyfiles_look));
        add_item(10, CMD_TOGGLE_AUTOSTART as usize, tr.menu_autostart, Some(self.settings.autostart));
        add_sep(11);
        add_item(12, CMD_QUIT as usize, tr.menu_quit, None);

        unsafe {
            let _ = SetForegroundWindow(self.pill_hwnd);
        }
        let cmd = unsafe {
            TrackPopupMenu(
                hmenu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.pill_hwnd,
                None,
            )
            .0 as u32
        };
        unsafe {
            let _ = DestroyMenu(hmenu);
        }

        match cmd {
            CMD_OPEN_FLYOUT => self.toggle_flyout(false, Some(FlyoutTab::Controls)),
            CMD_OPEN_SETTINGS => self.toggle_flyout(true, Some(FlyoutTab::Settings)),
            CMD_SYNC => self.bt.trigger_reconnect(),
            CMD_POS_LEFT => {
                self.settings.pill_position = PillPosition::Left;
                self.settings.save();
                self.update_pill_position_and_render();
            }
            CMD_POS_RIGHT => {
                self.settings.pill_position = PillPosition::Right;
                self.settings.save();
                self.update_pill_position_and_render();
            }
            CMD_TOGGLE_CASE => {
                self.settings.show_case_battery = !self.settings.show_case_battery;
                self.settings.save();
                self.update_pill_position_and_render();
            }
            CMD_TOGGLE_HIDE_OFFLINE => {
                self.settings.hide_when_disconnected = !self.settings.hide_when_disconnected;
                self.settings.save();
                self.update_pill_position_and_render();
            }
            CMD_TOGGLE_FOLLOW_LOOK => {
                self.settings.follow_rustyfiles_look = !self.settings.follow_rustyfiles_look;
                self.settings.save();
                self.apply_flyout_backdrop();
                self.render_pill();
                if unsafe { IsWindowVisible(self.flyout_hwnd).as_bool() } {
                    self.render_flyout();
                }
            }
            CMD_TOGGLE_AUTOSTART => {
                self.settings.autostart = !self.settings.autostart;
                set_autostart(self.settings.autostart);
                self.settings.save();
            }
            CMD_QUIT => unsafe {
                PostQuitMessage(0);
            },
            _ => {}
        }
    }

    fn cycle_device(&mut self) {
        self.paired_devices = list_paired_buds();
        if self.paired_devices.is_empty() {
            self.settings.device_mac = "auto".to_string();
        } else if self.settings.device_mac.eq_ignore_ascii_case("auto") || self.settings.device_mac.is_empty() {
            self.settings.device_mac = self.paired_devices[0].mac.clone();
        } else if let Some(idx) = self
            .paired_devices
            .iter()
            .position(|d| d.mac.eq_ignore_ascii_case(&self.settings.device_mac))
        {
            if idx + 1 < self.paired_devices.len() {
                self.settings.device_mac = self.paired_devices[idx + 1].mac.clone();
            } else {
                self.settings.device_mac = "auto".to_string();
            }
        } else {
            self.settings.device_mac = "auto".to_string();
        }
        self.settings.save();
        self.bt.update_device_mac(self.settings.device_mac.clone());
    }

    fn handle_flyout_click(&mut self, btn: u8) {
        if self.recording_hotkey && btn != BTN_SET_HOTKEY_KEY {
            self.recording_hotkey = false;
            self.sync_hotkey();
        }
        match btn {
            BTN_TAB_TOGGLE => {
                self.flyout_tab = match self.flyout_tab {
                    FlyoutTab::Controls => {
                        self.paired_devices = list_paired_buds();
                        FlyoutTab::Settings
                    }
                    FlyoutTab::Settings => FlyoutTab::Controls,
                };
                self.flyout_hovered_btn = BTN_NONE;
            }
            BTN_ANC => self.bt.request_anc(AncMode::Anc),
            BTN_TRANS => self.bt.request_anc(AncMode::Transparency),
            BTN_OFF => self.bt.request_anc(AncMode::Off),
            BTN_ANC_HIGH | BTN_ANC_MID | BTN_ANC_LOW | BTN_ANC_ADAPT => {
                let lvl = match btn {
                    BTN_ANC_MID => AncLevel::Mid,
                    BTN_ANC_LOW => AncLevel::Low,
                    BTN_ANC_ADAPT => AncLevel::Adaptive,
                    _ => AncLevel::High,
                };
                self.bt.request_anc_level(lvl);
            }
            BTN_GAME => self.bt.toggle_scene(Scene::Game),
            BTN_MOVIE => self.bt.toggle_scene(Scene::Movie),
            BTN_TOUCH_TONE => self.bt.toggle_touch_tone(),
            BTN_SYNC => self.bt.trigger_reconnect(),
            BTN_SET_DEVICE => self.cycle_device(),
            BTN_SET_DOCK_LEFT => {
                self.settings.pill_position = PillPosition::Left;
                self.settings.save();
                self.update_pill_position_and_render();
                self.resize_and_position_flyout(false);
            }
            BTN_SET_DOCK_RIGHT => {
                self.settings.pill_position = PillPosition::Right;
                self.settings.save();
                self.update_pill_position_and_render();
                self.resize_and_position_flyout(false);
            }
            BTN_SET_CASE => {
                self.settings.show_case_battery = !self.settings.show_case_battery;
                self.settings.save();
                self.update_pill_position_and_render();
            }
            BTN_SET_HIDE_OFFLINE => {
                self.settings.hide_when_disconnected = !self.settings.hide_when_disconnected;
                self.settings.save();
                self.update_pill_position_and_render();
            }
            BTN_SET_FOLLOW_LOOK => {
                self.settings.follow_rustyfiles_look = !self.settings.follow_rustyfiles_look;
                if self.settings.follow_rustyfiles_look {
                    self.settings.backdrop_mode = BackdropMode::Auto;
                }
                self.settings.save();
                self.apply_flyout_backdrop();
                self.render_pill();
            }
            BTN_SET_BG_SOLID | BTN_SET_BG_BLUR | BTN_SET_BG_GLASS => {
                self.settings.backdrop_mode = match btn {
                    BTN_SET_BG_SOLID => BackdropMode::Solid,
                    BTN_SET_BG_BLUR => BackdropMode::Blur,
                    _ => BackdropMode::Glass,
                };
                self.settings.save();
                self.apply_flyout_backdrop();
            }
            BTN_SET_AUTOSTART => {
                self.settings.autostart = !self.settings.autostart;
                set_autostart(self.settings.autostart);
                self.settings.save();
            }
            BTN_SET_HOTKEY_KEY => {
                self.recording_hotkey = !self.recording_hotkey;
                self.sync_hotkey();
            }
            BTN_SET_HOTKEY => {
                self.settings.anc_hotkey_enabled = !self.settings.anc_hotkey_enabled;
                self.sync_hotkey();
                self.settings.save();
            }
            BTN_SET_QUIT => unsafe {
                PostQuitMessage(0);
            },
            _ => {}
        }
    }

    fn capture_hotkey_vk(&mut self, vk: u16) -> bool {
        if vk == VK_ESCAPE.0 {
            self.recording_hotkey = false;
            self.sync_hotkey();
            return true;
        }
        // Ignore pure modifier presses while the user is holding them
        if matches!(
            vk,
            x if x == VK_CONTROL.0
                || x == VK_MENU.0
                || x == VK_SHIFT.0
                || x == VK_LWIN.0
                || x == VK_RWIN.0
                || x == 0xA0 // LSHIFT
                || x == 0xA1 // RSHIFT
                || x == 0xA2 // LCONTROL
                || x == 0xA3 // RCONTROL
                || x == 0xA4 // LMENU
                || x == 0xA5 // RMENU
        ) {
            return true;
        }

        let key_name = match vk as u8 {
            b'A'..=b'Z' | b'0'..=b'9' => (vk as u8 as char).to_string(),
            0x70..=0x7B => format!("F{}", (vk as u8) - 0x70 + 1),
            _ => return true,
        };

        let mut parts: Vec<&str> = Vec::new();
        unsafe {
            if (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
                parts.push("Ctrl");
            }
            if (GetKeyState(VK_ALT_VK) as u16 & 0x8000) != 0 {
                parts.push("Alt");
            }
            if (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
                parts.push("Shift");
            }
            if (GetKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
                || (GetKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0
            {
                parts.push("Win");
            }
        }
        // Require at least one modifier so normal typing keys aren't hijacked
        if parts.is_empty() {
            return true;
        }

        let spec = format!("{}+{}", parts.join("+"), key_name);
        if parse_hotkey(&spec).is_some() {
            self.settings.anc_hotkey = spec;
            self.settings.anc_hotkey_enabled = true;
            self.settings.save();
            self.recording_hotkey = false;
            self.sync_hotkey();
        }
        true
    }

    fn cleanup(&mut self) {
        rf_glass::detach(self.flyout_hwnd.0 as isize);
        unsafe {
            let _ = UnregisterHotKey(self.ctrl_hwnd, ID_HOTKEY_ANC);
        }
        self.dock_hook = None;
        self.bt.stop();
        self.look_watcher.stop();

        self.pill_rt = None;
        self.flyout_dcomp_visual = None;
        self.flyout_dcomp_target = None;
        self.flyout_dcomp_dev = None;
        self.flyout_swapchain = None;
        self.flyout_d2d_ctx = None;
        self.flyout_d2d_device = None;

        if !self.pill_dib.0.is_null() {
            unsafe {
                let _ = DeleteObject(self.pill_dib);
            }
            self.pill_dib = HBITMAP::default();
            self.pill_bits = null_mut();
        }
        if !self.pill_dc.0.is_null() {
            unsafe {
                let _ = DeleteDC(self.pill_dc);
            }
            self.pill_dc = HDC::default();
        }
    }
}

struct FlyoutLayout {
    tab_toggle_btn: D2D_RECT_F,
    nc_card: D2D_RECT_F,
    anc_btn: D2D_RECT_F,
    trans_btn: D2D_RECT_F,
    off_btn: D2D_RECT_F,
    anc_lvl_btns: [D2D_RECT_F; 4],
    modes_card: D2D_RECT_F,
    row_game: D2D_RECT_F,
    row_movie: D2D_RECT_F,
    row_touch: D2D_RECT_F,
    settings_card: D2D_RECT_F,
    set_rows: [D2D_RECT_F; 8],
    set_dock_left: D2D_RECT_F,
    set_dock_right: D2D_RECT_F,
    set_bg_btns: [D2D_RECT_F; 3],
    set_hotkey_key: D2D_RECT_F,
    footer_btn: D2D_RECT_F,
}

const VK_ALT_VK: i32 = VK_MENU.0 as i32;

fn flyout_layout(width: f32, height: f32, s: f32) -> FlyoutLayout {
    let pad = 16.0 * s;
    let tab_btn_sz = 26.0 * s;
    let tab_toggle_btn = D2D_RECT_F {
        left: width - pad - tab_btn_sz,
        top: 14.0 * s,
        right: width - pad,
        bottom: 14.0 * s + tab_btn_sz,
    };

    let inner_left = pad + 10.0 * s;
    let inner_right = width - pad - 10.0 * s;
    let btn_gap = 4.0 * s;
    let btn_w = (inner_right - inner_left - btn_gap * 2.0) / 3.0;

    // Noise Control card (always fixed height 102px: 184..286, 12px gap below battery cards 58..172)
    let nc_top = 184.0 * s;
    let btn_y = nc_top + 28.0 * s;
    let btn_h = 30.0 * s;

    let lvl_y = btn_y + btn_h + 8.0 * s;
    let lvl_h = 26.0 * s;
    let lvl_w = (inner_right - inner_left - btn_gap * 3.0) / 4.0;
    let anc_lvl_btns = [
        D2D_RECT_F { left: inner_left, top: lvl_y, right: inner_left + lvl_w, bottom: lvl_y + lvl_h },
        D2D_RECT_F { left: inner_left + (lvl_w + btn_gap), top: lvl_y, right: inner_left + lvl_w * 2.0 + btn_gap, bottom: lvl_y + lvl_h },
        D2D_RECT_F { left: inner_left + (lvl_w + btn_gap) * 2.0, top: lvl_y, right: inner_left + lvl_w * 3.0 + btn_gap * 2.0, bottom: lvl_y + lvl_h },
        D2D_RECT_F { left: inner_left + (lvl_w + btn_gap) * 3.0, top: lvl_y, right: inner_right, bottom: lvl_y + lvl_h },
    ];

    let nc_bottom = lvl_y + lvl_h + 8.0 * s;
    let nc_card = D2D_RECT_F { left: pad, top: nc_top, right: width - pad, bottom: nc_bottom };

    // Extra modes card (12px gap below Noise Control: 296..404, 3 rows x 34px + 6px pad)
    let modes_top = nc_bottom + 12.0 * s;
    let row_h = 34.0 * s;
    let modes_card = D2D_RECT_F { left: pad, top: modes_top, right: width - pad, bottom: modes_top + row_h * 3.0 + 4.0 * s };
    let row_game = D2D_RECT_F { left: pad + 2.0 * s, top: modes_top + 2.0 * s, right: width - pad - 2.0 * s, bottom: modes_top + 2.0 * s + row_h };
    let row_movie = D2D_RECT_F { left: pad + 2.0 * s, top: row_game.bottom, right: width - pad - 2.0 * s, bottom: row_game.bottom + row_h };
    let row_touch = D2D_RECT_F { left: pad + 2.0 * s, top: row_movie.bottom, right: width - pad - 2.0 * s, bottom: row_movie.bottom + row_h };

    // Settings card (8 rows x 42px = 336px + 4px pad -> 58..398, leaving 18px gap above footer)
    let set_top = 58.0 * s;
    let set_row_h = 42.0 * s;
    let settings_card = D2D_RECT_F { left: pad, top: set_top, right: width - pad, bottom: set_top + set_row_h * 8.0 + 4.0 * s };
    let mut set_rows = [D2D_RECT_F::default(); 8];
    for (i, slot) in set_rows.iter_mut().enumerate() {
        let rt = set_top + 2.0 * s + set_row_h * (i as f32);
        *slot = D2D_RECT_F { left: pad + 2.0 * s, top: rt, right: width - pad - 2.0 * s, bottom: rt + set_row_h };
    }
    let dock_seg_w = 62.0 * s;
    let dock_seg_h = 26.0 * s;
    let dock_seg_y = (set_rows[1].top + set_rows[1].bottom - dock_seg_h) / 2.0;
    let set_dock_right = D2D_RECT_F {
        left: set_rows[1].right - 10.0 * s - dock_seg_w,
        top: dock_seg_y,
        right: set_rows[1].right - 10.0 * s,
        bottom: dock_seg_y + dock_seg_h,
    };
    let set_dock_left = D2D_RECT_F {
        left: set_dock_right.left - 4.0 * s - dock_seg_w,
        top: dock_seg_y,
        right: set_dock_right.left - 4.0 * s,
        bottom: dock_seg_y + dock_seg_h,
    };

    let bg_seg_h = 26.0 * s;
    let bg_seg_y = (set_rows[5].top + set_rows[5].bottom - bg_seg_h) / 2.0;
    let bg_gap = 3.0 * s;
    let bg_w = 64.0 * s;
    let bg_right = set_rows[5].right - 10.0 * s;
    let set_bg_btns = [
        D2D_RECT_F { left: bg_right - bg_w * 3.0 - bg_gap * 2.0, top: bg_seg_y, right: bg_right - bg_w * 2.0 - bg_gap * 2.0, bottom: bg_seg_y + bg_seg_h },
        D2D_RECT_F { left: bg_right - bg_w * 2.0 - bg_gap, top: bg_seg_y, right: bg_right - bg_w - bg_gap, bottom: bg_seg_y + bg_seg_h },
        D2D_RECT_F { left: bg_right - bg_w, top: bg_seg_y, right: bg_right, bottom: bg_seg_y + bg_seg_h },
    ];

    let hk_key_w = 96.0 * s;
    let hk_key_h = 26.0 * s;
    let hk_key_y = (set_rows[7].top + set_rows[7].bottom - hk_key_h) / 2.0;
    let set_hotkey_key = D2D_RECT_F {
        left: set_rows[7].right - 52.0 * s - hk_key_w,
        top: hk_key_y,
        right: set_rows[7].right - 52.0 * s,
        bottom: hk_key_y + hk_key_h,
    };

    let footer_h = 34.0 * s;
    let footer_y = height - pad - footer_h;

    FlyoutLayout {
        tab_toggle_btn,
        nc_card,
        anc_btn: D2D_RECT_F { left: inner_left, top: btn_y, right: inner_left + btn_w, bottom: btn_y + btn_h },
        trans_btn: D2D_RECT_F { left: inner_left + btn_w + btn_gap, top: btn_y, right: inner_left + btn_w * 2.0 + btn_gap, bottom: btn_y + btn_h },
        off_btn: D2D_RECT_F { left: inner_left + (btn_w + btn_gap) * 2.0, top: btn_y, right: inner_right, bottom: btn_y + btn_h },
        anc_lvl_btns,
        modes_card,
        row_game,
        row_movie,
        row_touch,
        settings_card,
        set_rows,
        set_dock_left,
        set_dock_right,
        set_bg_btns,
        set_hotkey_key,
        footer_btn: D2D_RECT_F { left: pad, top: footer_y, right: width - pad, bottom: footer_y + footer_h },
    }
}

fn hit_test_flyout(
    hwnd: HWND,
    dpi: u32,
    tab: FlyoutTab,
    x: f32,
    y: f32,
) -> u8 {
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc).is_err() } {
        return BTN_NONE;
    }
    let width = (rc.right - rc.left) as f32;
    let height = (rc.bottom - rc.top) as f32;
    let s = dpi as f32 / 96.0;
    let l = flyout_layout(width, height, s);
    let inside = |r: D2D_RECT_F| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;

    if inside(l.tab_toggle_btn) {
        return BTN_TAB_TOGGLE;
    }
    match tab {
        FlyoutTab::Controls => {
            if inside(l.anc_btn) {
                BTN_ANC
            } else if inside(l.trans_btn) {
                BTN_TRANS
            } else if inside(l.off_btn) {
                BTN_OFF
            } else if inside(l.anc_lvl_btns[0]) {
                BTN_ANC_HIGH
            } else if inside(l.anc_lvl_btns[1]) {
                BTN_ANC_MID
            } else if inside(l.anc_lvl_btns[2]) {
                BTN_ANC_LOW
            } else if inside(l.anc_lvl_btns[3]) {
                BTN_ANC_ADAPT
            } else if inside(l.row_game) {
                BTN_GAME
            } else if inside(l.row_movie) {
                BTN_MOVIE
            } else if inside(l.row_touch) {
                BTN_TOUCH_TONE
            } else if inside(l.footer_btn) {
                BTN_SYNC
            } else {
                BTN_NONE
            }
        }
        FlyoutTab::Settings => {
            if inside(l.set_rows[0]) {
                BTN_SET_DEVICE
            } else if inside(l.set_dock_left) {
                BTN_SET_DOCK_LEFT
            } else if inside(l.set_dock_right) {
                BTN_SET_DOCK_RIGHT
            } else if inside(l.set_rows[2]) {
                BTN_SET_CASE
            } else if inside(l.set_rows[3]) {
                BTN_SET_HIDE_OFFLINE
            } else if inside(l.set_rows[4]) {
                BTN_SET_FOLLOW_LOOK
            } else if inside(l.set_bg_btns[0]) {
                BTN_SET_BG_SOLID
            } else if inside(l.set_bg_btns[1]) {
                BTN_SET_BG_BLUR
            } else if inside(l.set_bg_btns[2]) {
                BTN_SET_BG_GLASS
            } else if inside(l.set_rows[6]) {
                BTN_SET_AUTOSTART
            } else if inside(l.set_hotkey_key) {
                BTN_SET_HOTKEY_KEY
            } else if inside(l.set_rows[7]) {
                BTN_SET_HOTKEY
            } else if inside(l.footer_btn) {
                BTN_SET_QUIT
            } else {
                BTN_NONE
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_toggle_switch(
    rt: &ID2D1RenderTarget,
    left: f32,
    cy: f32,
    on: bool,
    s: f32,
    accent_brush: &ID2D1SolidColorBrush,
    accent_text_brush: &ID2D1SolidColorBrush,
    track_brush: &ID2D1SolidColorBrush,
    border_brush: &ID2D1SolidColorBrush,
    muted_brush: &ID2D1SolidColorBrush,
) {
    let w = 34.0 * s;
    let h = 18.0 * s;
    let top = cy - h / 2.0;
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left, top, right: left + w, bottom: top + h },
        radiusX: h / 2.0,
        radiusY: h / 2.0,
    };
    unsafe {
        if on {
            rt.FillRoundedRectangle(&rr, accent_brush);
        } else {
            rt.FillRoundedRectangle(&rr, track_brush);
            rt.DrawRoundedRectangle(&rr, border_brush, 1.0, None);
        }
        let knob_r = 6.0 * s;
        let knob_cx = if on { left + w - 9.0 * s } else { left + 9.0 * s };
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: knob_cx, y: cy },
                radiusX: knob_r,
                radiusY: knob_r,
            },
            if on { accent_text_brush } else { muted_brush },
        );
    }
}

unsafe fn draw_gear_icon(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
    s: f32,
) {
    let cx = (rc.left + rc.right) / 2.0;
    let cy = (rc.top + rc.bottom) / 2.0;
    let r_outer = 5.4 * s;
    let r_inner = 2.5 * s;
    let stroke = 1.6 * s;
    unsafe {
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r_inner, radiusY: r_inner },
            brush,
            stroke,
            None,
        );
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r_outer, radiusY: r_outer },
            brush,
            stroke * 0.85,
            None,
        );
        for i in 0..8 {
            let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (sin_a, cos_a) = ang.sin_cos();
            let p1 = D2D_POINT_2F { x: cx + cos_a * (r_outer - 0.3 * s), y: cy + sin_a * (r_outer - 0.3 * s) };
            let p2 = D2D_POINT_2F { x: cx + cos_a * (r_outer + 2.1 * s), y: cy + sin_a * (r_outer + 2.1 * s) };
            rt.DrawLine(p1, p2, brush, stroke, None);
        }
    }
}

unsafe fn draw_back_icon(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
    s: f32,
) {
    let cx = (rc.left + rc.right) / 2.0;
    let cy = (rc.top + rc.bottom) / 2.0;
    let stroke = 1.7 * s;
    let left_pt = D2D_POINT_2F { x: cx - 4.8 * s, y: cy };
    let right_pt = D2D_POINT_2F { x: cx + 5.0 * s, y: cy };
    let top_pt = D2D_POINT_2F { x: cx - 0.5 * s, y: cy - 4.2 * s };
    let bot_pt = D2D_POINT_2F { x: cx - 0.5 * s, y: cy + 4.2 * s };
    unsafe {
        rt.DrawLine(left_pt, right_pt, brush, stroke, None);
        rt.DrawLine(left_pt, top_pt, brush, stroke, None);
        rt.DrawLine(left_pt, bot_pt, brush, stroke, None);
    }
}

fn to_d2d(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn create_text_format(
    dw: &IDWriteFactory,
    family: &str,
    size: f32,
    semi_bold: bool,
) -> Option<IDWriteTextFormat> {
    let wide_fam: Vec<u16> = family.encode_utf16().chain(std::iter::once(0)).collect();
    let locale: Vec<u16> = "en-us\0".encode_utf16().collect();
    let weight = if semi_bold {
        DWRITE_FONT_WEIGHT_SEMI_BOLD
    } else {
        DWRITE_FONT_WEIGHT_NORMAL
    };
    unsafe {
        dw.CreateTextFormat(
            PCWSTR(wide_fam.as_ptr()),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            PCWSTR(locale.as_ptr()),
        )
        .ok()
    }
}

unsafe fn draw_text(
    rt: &ID2D1RenderTarget,
    text: &str,
    fmt: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(
            &wide,
            fmt,
            &rect,
            brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

/// Draws a seamless single-path Fluent-style stem-earbud silhouette (mirrored for Left vs Right).
/// Uses one unified ID2D1PathGeometry so semi-transparent brushes never show overlapping seams.
unsafe fn draw_earbud_icon(
    factory: &ID2D1Factory1,
    rt: &ID2D1RenderTarget,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    is_right: bool,
    body_brush: &ID2D1SolidColorBrush,
    detail_brush: &ID2D1SolidColorBrush,
) {
    let sz = w.min(h);
    let ox = x + (w - sz) / 2.0;
    let oy = y + (h - sz) / 2.0;

    // Map normalized [0..1]x[0..1] coordinates (designed for Left earbud, mirrored for Right)
    let pt = |nx: f32, ny: f32| -> D2D_POINT_2F {
        let mx = if is_right { 1.0 - nx } else { nx };
        D2D_POINT_2F {
            x: ox + mx * sz,
            y: oy + ny * sz,
        }
    };

    let Ok(path) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { path.Open() }) else {
        return;
    };

    unsafe {
        // Single closed ergonomic earbud silhouette:
        // Start at top crown of acoustic head -> outer curve -> stem -> rounded tip -> inner curve -> nozzle -> top crown
        sink.BeginFigure(pt(0.50, 0.10), D2D1_FIGURE_BEGIN_FILLED);
        // Top-right crown down to outer shoulder of stem
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(0.68, 0.10),
            point2: pt(0.75, 0.21),
            point3: pt(0.73, 0.36),
        });
        // Outer edge of stem down to bottom-right of stem
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(0.72, 0.50),
            point2: pt(0.70, 0.72),
            point3: pt(0.69, 0.84),
        });
        // Rounded bottom cap of stem
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(0.685, 0.91),
            point2: pt(0.545, 0.91),
            point3: pt(0.54, 0.84),
        });
        // Inner edge of stem rising to underside of head
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(0.535, 0.72),
            point2: pt(0.53, 0.56),
            point3: pt(0.51, 0.49),
        });
        // Smooth transition under acoustic bulb toward inner ear-tip
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(0.42, 0.50),
            point2: pt(0.30, 0.46),
            point3: pt(0.24, 0.38),
        });
        // Rounded inner ear-tip / nozzle
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(0.18, 0.31),
            point2: pt(0.20, 0.20),
            point3: pt(0.29, 0.16),
        });
        // Upper bridge back to top crown
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(0.36, 0.12),
            point2: pt(0.42, 0.10),
            point3: pt(0.50, 0.10),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();

        rt.FillGeometry(&path, body_brush, None);

        // Single clean acoustic vent pill inside head (no overlap with contour)
        let vent_cx = if is_right { ox + 0.54 * sz } else { ox + 0.46 * sz };
        let vent_cy = oy + 0.29 * sz;
        let vent_rx = (sz * 0.055).max(1.1);
        let vent_ry = (sz * 0.085).max(1.5);
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: vent_cx, y: vent_cy },
                radiusX: vent_rx,
                radiusY: vent_ry,
            },
            detail_brush,
        );
    }
}

/// Draws a clean Fluent-style rounded-square charging case icon with lid seam and status LED.
unsafe fn draw_case_icon(
    rt: &ID2D1RenderTarget,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    body_brush: &ID2D1SolidColorBrush,
    detail_brush: &ID2D1SolidColorBrush,
    accent_brush: &ID2D1SolidColorBrush,
) {
    let sz = w.min(h);
    let pad = sz * 0.13;
    let cw = sz - pad * 2.0;
    let ch = sz - pad * 2.0;
    let cx = x + (w - cw) / 2.0;
    let cy = y + (h - ch) / 2.0;
    let r = cw * 0.26;

    let outer_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx,
            top: cy,
            right: cx + cw,
            bottom: cy + ch,
        },
        radiusX: r,
        radiusY: r,
    };

    let seam_y = cy + ch * 0.36;
    let seam_h = (sz * 0.05).max(1.2);
    let notch_w = cw * 0.28;
    let notch_h = (sz * 0.075).max(1.8);
    let led_r = (sz * 0.06).max(1.3);

    unsafe {
        rt.FillRoundedRectangle(&outer_rr, body_brush);
        // Clean lid seam
        rt.FillRectangle(
            &D2D_RECT_F {
                left: cx,
                top: seam_y,
                right: cx + cw,
                bottom: seam_y + seam_h,
            },
            detail_brush,
        );
        // Subtle center thumb-notch along seam
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx + (cw - notch_w) / 2.0,
                    top: seam_y - (notch_h - seam_h) / 2.0,
                    right: cx + (cw + notch_w) / 2.0,
                    bottom: seam_y + seam_h + (notch_h - seam_h) / 2.0,
                },
                radiusX: notch_h / 2.0,
                radiusY: notch_h / 2.0,
            },
            detail_brush,
        );
        // Status LED indicator
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: cx + cw * 0.5,
                    y: cy + ch * 0.69,
                },
                radiusX: led_r,
                radiusY: led_r,
            },
            accent_brush,
        );
    }
}

pub fn run(initial_theme: ThemeKind, initial_lang: Option<String>, open_settings: bool) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let d2d_factory: ID2D1Factory1 =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("D2D1") };
    let dwrite_factory: IDWriteFactory =
        unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWrite") };

    let hinst: HMODULE = unsafe { GetModuleHandleW(None).unwrap_or_default() };

    let ctrl_cls: Vec<u16> = format!("{CONTROLLER_CLASS_NAME}\0").encode_utf16().collect();
    let pill_cls: Vec<u16> = "SoundcoreBudsAddonPillWnd\0".encode_utf16().collect();
    let flyout_cls: Vec<u16> = "SoundcoreBudsAddonFlyoutWnd\0".encode_utf16().collect();

    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(ctrl_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(ctrl_cls.as_ptr()),
            ..Default::default()
        });
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(pill_wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            lpszClassName: PCWSTR(pill_cls.as_ptr()),
            ..Default::default()
        });
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(flyout_wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(flyout_cls.as_ptr()),
            ..Default::default()
        });
    }

    let ctrl_title: Vec<u16> = "SoundcoreBudsController\0".encode_utf16().collect();
    let pill_title: Vec<u16> = "soundcore Buds Widget\0".encode_utf16().collect();
    let flyout_title: Vec<u16> = "soundcore Buds Controls\0".encode_utf16().collect();

    let ctrl_hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(ctrl_cls.as_ptr()),
            PCWSTR(ctrl_title.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )
        .expect("ctrl window")
    };

    let pill_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            PCWSTR(pill_cls.as_ptr()),
            PCWSTR(pill_title.as_ptr()),
            WS_POPUP,
            0,
            0,
            194,
            34,
            None,
            None,
            hinst,
            None,
        )
        .expect("pill window")
    };

    let flyout_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(flyout_cls.as_ptr()),
            PCWSTR(flyout_title.as_ptr()),
            WS_POPUP,
            0,
            0,
            368,
            468,
            None,
            None,
            hinst,
            None,
        )
        .expect("flyout window")
    };

    let tb_msg_name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(PCWSTR(tb_msg_name.as_ptr())) };

    let settings = AppSettings::load();
    let mut bt = BluetoothController::new(BtConfig {
        device_mac: settings.device_mac.clone(),
        poll_interval_sec: settings.poll_interval_sec,
    });
    bt.set_notify_hwnd(ctrl_hwnd);
    bt.start();

    let mut look_watcher = LookWatcher::new(initial_theme, initial_lang);
    look_watcher.set_notify_hwnd(ctrl_hwnd);
    look_watcher.start();

    let mut app = UiApp {
        bt,
        look_watcher,
        settings,
        dock_hook: None,
        ctrl_hwnd,
        pill_hwnd,
        flyout_hwnd,
        taskbar_created_msg,
        d2d_factory,
        dwrite_factory,
        pill_rt: None,
        pill_dc: HDC::default(),
        pill_dib: HBITMAP::default(),
        pill_bits: null_mut(),
        pill_dib_w: 0,
        pill_dib_h: 0,
        flyout_d2d_device: None,
        flyout_d2d_ctx: None,
        flyout_swapchain: None,
        flyout_dcomp_dev: None,
        flyout_dcomp_target: None,
        flyout_dcomp_visual: None,
        flyout_sc_w: 0,
        flyout_sc_h: 0,
        last_placement: None,
        pill_hovered: false,
        flyout_tab: if open_settings { FlyoutTab::Settings } else { FlyoutTab::Controls },
        flyout_hovered_btn: BTN_NONE,
        flyout_pressed_btn: BTN_NONE,
        flyout_last_hidden: None,
        recording_hotkey: false,
        paired_devices: Vec::new(),
    };

    app.sync_hotkey();
    app.apply_flyout_backdrop();
    app.update_pill_position_and_render();
    if open_settings {
        app.toggle_flyout(true, Some(FlyoutTab::Settings));
    }

    APP.with(|cell| {
        *cell.borrow_mut() = Some(app);
    });

    unsafe {
        SetTimer(ctrl_hwnd, IDT_TICK_TIMER, 1000, None);
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0).as_bool() } {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        let _ = KillTimer(ctrl_hwnd, IDT_TICK_TIMER);
        if IsWindow(pill_hwnd).as_bool() {
            let _ = DestroyWindow(pill_hwnd);
        }
        if IsWindow(flyout_hwnd).as_bool() {
            let _ = DestroyWindow(flyout_hwnd);
        }
        if IsWindow(ctrl_hwnd).as_bool() {
            let _ = DestroyWindow(ctrl_hwnd);
        }
        let _ = UnregisterClassW(PCWSTR(pill_cls.as_ptr()), hinst);
        let _ = UnregisterClassW(PCWSTR(flyout_cls.as_ptr()), hinst);
        let _ = UnregisterClassW(PCWSTR(ctrl_cls.as_ptr()), hinst);
    }

    APP.with(|cell| {
        if let Some(mut app) = cell.borrow_mut().take() {
            app.cleanup();
        }
    });

    unsafe {
        CoUninitialize();
    }
}

unsafe extern "system" fn ctrl_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = APP.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return false;
        };
        let Some(app) = borrow.as_mut() else {
            return false;
        };
        if msg == app.taskbar_created_msg || msg == WM_APP_DOCK_CHANGED {
            app.update_pill_position_and_render();
            return true;
        }
        match msg {
            WM_APP_DATA_UPDATED => {
                app.update_pill_position_and_render();
                if unsafe { IsWindowVisible(app.flyout_hwnd).as_bool() } {
                    app.resize_and_position_flyout(false);
                    app.render_flyout();
                }
                true
            }
            WM_APP_LOOK_UPDATED => {
                app.apply_flyout_backdrop();
                app.render_pill();
                if unsafe { IsWindowVisible(app.flyout_hwnd).as_bool() } {
                    app.render_flyout();
                }
                true
            }
            WM_APP_SHOW_FLYOUT => {
                app.update_pill_position_and_render();
                app.toggle_flyout(true, Some(FlyoutTab::Controls));
                true
            }
            WM_APP_SHOW_SETTINGS => {
                app.update_pill_position_and_render();
                app.toggle_flyout(true, Some(FlyoutTab::Settings));
                true
            }
            WM_HOTKEY if wparam.0 as i32 == ID_HOTKEY_ANC => {
                app.bt.cycle_anc();
                true
            }
            WM_APP_QUIT => {
                unsafe { PostQuitMessage(0) };
                true
            }
            WM_TIMER if wparam.0 == IDT_TICK_TIMER => {
                app.update_pill_position_and_render();
                true
            }
            _ => false,
        }
    });

    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

unsafe extern "system" fn pill_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            let pwp = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            pwp.hwndInsertAfter = HWND_TOPMOST;
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETCURSOR => {
            unsafe {
                if let Ok(cur) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(cur);
                }
            }
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        if !app.pill_hovered {
                            app.pill_hovered = true;
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            unsafe {
                                let _ = TrackMouseEvent(&mut tme);
                            }
                            app.render_pill();
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        if app.pill_hovered {
                            app.pill_hovered = false;
                            app.render_pill();
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.toggle_flyout(false, Some(FlyoutTab::Controls));
                    }
                }
            });
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.show_context_menu();
                    }
                }
            });
            return LRESULT(0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
            }
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.render_pill();
                    }
                }
            });
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
            }
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.render_flyout();
                    }
                }
            });
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam.0 as u16;
            let captured = APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        if app.recording_hotkey {
                            let res = app.capture_hotkey_vk(vk);
                            app.render_flyout();
                            return res;
                        }
                    }
                }
                false
            });
            if captured {
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return LRESULT(0);
            }
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            app.flyout_last_hidden = Some(Instant::now());
                            if app.recording_hotkey {
                                app.recording_hotkey = false;
                                app.sync_hotkey();
                            }
                        }
                    }
                });
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            return LRESULT(0);
        }
        WM_SETCURSOR => {
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let (dpi, tab) = APP.with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().map(|a| {
                            (a.effective_dpi(), a.flyout_tab)
                        })
                    })
                    .unwrap_or((96, FlyoutTab::Controls))
            });
            let hit = hit_test_flyout(hwnd, dpi, tab, pt.x as f32, pt.y as f32);
            let cur_id = if hit != BTN_NONE { IDC_HAND } else { IDC_ARROW };
            unsafe {
                if let Ok(cur) = LoadCursorW(None, cur_id) {
                    SetCursor(cur);
                }
            }
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 as i16) as f32;
            let y = ((lparam.0 >> 16) as i16) as f32;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        let hit = hit_test_flyout(
                            hwnd,
                            app.effective_dpi(),
                            app.flyout_tab,
                            x,
                            y,
                        );
                        if hit != app.flyout_hovered_btn {
                            app.flyout_hovered_btn = hit;
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            unsafe {
                                let _ = TrackMouseEvent(&mut tme);
                            }
                            app.render_flyout();
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        if app.flyout_hovered_btn != BTN_NONE {
                            app.flyout_hovered_btn = BTN_NONE;
                            app.render_flyout();
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 as i16) as f32;
            let y = ((lparam.0 >> 16) as i16) as f32;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        let hit = hit_test_flyout(
                            hwnd,
                            app.effective_dpi(),
                            app.flyout_tab,
                            x,
                            y,
                        );
                        if hit != BTN_NONE {
                            app.flyout_pressed_btn = hit;
                            unsafe {
                                SetCapture(hwnd);
                            }
                            app.render_flyout();
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 as i16) as f32;
            let y = ((lparam.0 >> 16) as i16) as f32;
            unsafe {
                let _ = ReleaseCapture();
            }
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        let hit = hit_test_flyout(
                            hwnd,
                            app.effective_dpi(),
                            app.flyout_tab,
                            x,
                            y,
                        );
                        if hit != BTN_NONE && hit == app.flyout_pressed_btn {
                            app.handle_flyout_click(hit);
                        }
                        app.flyout_pressed_btn = BTN_NONE;
                        app.render_flyout();
                    }
                }
            });
            return LRESULT(0);
        }
        WM_SIZE => {
            return LRESULT(0);
        }
        WM_DESTROY => {
            rf_glass::detach(hwnd.0 as isize);
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.flyout_dcomp_visual = None;
                        app.flyout_dcomp_target = None;
                        app.flyout_dcomp_dev = None;
                        app.flyout_swapchain = None;
                        app.flyout_d2d_ctx = None;
                        app.flyout_d2d_device = None;
                    }
                }
            });
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
