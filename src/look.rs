use serde::Deserialize;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW};

pub const WM_APP_LOOK_UPDATED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 102;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::new(
                    r as f32 / 255.0,
                    g as f32 / 255.0,
                    b as f32 / 255.0,
                    1.0,
                ))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::new(
                    r as f32 / 255.0,
                    g as f32 / 255.0,
                    b as f32 / 255.0,
                    a as f32 / 255.0,
                ))
            }
            _ => None,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Light,
    Dark,
    Black,
}

impl ThemeKind {
    pub fn is_dark(self) -> bool {
        !matches!(self, ThemeKind::Light)
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" => ThemeKind::Light,
            "black" => ThemeKind::Black,
            _ => ThemeKind::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialKind {
    Mica,
    MicaAlt,
    Acrylic,
    Solid,
    Glass,
}

impl MaterialKind {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "mica" => MaterialKind::Mica,
            "mica_alt" => MaterialKind::MicaAlt,
            "solid" => MaterialKind::Solid,
            "glass" => MaterialKind::Glass,
            _ => MaterialKind::Acrylic,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LookSnapshot {
    pub theme: ThemeKind,
    pub language: String,
    pub font: String,
    pub text_percent: f32,
    pub material: MaterialKind,
    pub glass_frost: f32,
    pub glass_tint: f32,
    pub glass_refraction: f32,
    pub glass_saturation: f32,
    pub glass_surface: f32,
    pub window: Rgba,
    pub content: Rgba,
    pub card: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_tertiary: Rgba,
    pub border: Rgba,
    pub divider: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub hover: Rgba,
    pub pressed: Rgba,
    pub selection: Rgba,
    pub danger: Rgba,
}

impl LookSnapshot {
    pub fn default_for(theme: ThemeKind) -> Self {
        match theme {
            ThemeKind::Light => Self {
                theme,
                language: "en".to_string(),
                font: "Segoe UI Variable Text".to_string(),
                text_percent: 100.0,
                material: MaterialKind::Acrylic,
                glass_frost: 52.0,
                glass_tint: 50.0,
                glass_refraction: 67.0,
                glass_saturation: 62.0,
                glass_surface: 50.0,
                window: Rgba::new(0.96, 0.96, 0.97, 0.72),
                content: Rgba::new(0.98, 0.98, 0.99, 0.78),
                card: Rgba::new(1.0, 1.0, 1.0, 0.85),
                text: Rgba::new(0.08, 0.08, 0.10, 0.95),
                text_secondary: Rgba::new(0.32, 0.32, 0.38, 0.90),
                text_tertiary: Rgba::new(0.48, 0.48, 0.54, 0.80),
                border: Rgba::new(0.0, 0.0, 0.0, 0.10),
                divider: Rgba::new(0.0, 0.0, 0.0, 0.08),
                accent: Rgba::new(0.0, 0.47, 0.84, 1.0),
                accent_text: Rgba::new(1.0, 1.0, 1.0, 0.96),
                hover: Rgba::new(0.0, 0.0, 0.0, 0.06),
                pressed: Rgba::new(0.0, 0.0, 0.0, 0.10),
                selection: Rgba::new(0.0, 0.0, 0.0, 0.08),
                danger: Rgba::new(0.77, 0.17, 0.11, 1.0),
            },
            ThemeKind::Black => Self {
                theme,
                language: "en".to_string(),
                font: "Segoe UI Variable Text".to_string(),
                text_percent: 100.0,
                material: MaterialKind::Solid,
                glass_frost: 52.0,
                glass_tint: 50.0,
                glass_refraction: 67.0,
                glass_saturation: 62.0,
                glass_surface: 50.0,
                window: Rgba::new(0.0, 0.0, 0.0, 1.0),
                content: Rgba::new(0.04, 0.04, 0.05, 1.0),
                card: Rgba::new(0.09, 0.09, 0.11, 1.0),
                text: Rgba::new(1.0, 1.0, 1.0, 0.96),
                text_secondary: Rgba::new(0.62, 0.62, 0.68, 1.0),
                text_tertiary: Rgba::new(0.45, 0.45, 0.52, 1.0),
                border: Rgba::new(1.0, 1.0, 1.0, 0.10),
                divider: Rgba::new(1.0, 1.0, 1.0, 0.08),
                accent: Rgba::new(0.77, 0.76, 0.93, 1.0),
                accent_text: Rgba::new(0.0, 0.0, 0.0, 0.90),
                hover: Rgba::new(1.0, 1.0, 1.0, 0.08),
                pressed: Rgba::new(1.0, 1.0, 1.0, 0.12),
                selection: Rgba::new(1.0, 1.0, 1.0, 0.10),
                danger: Rgba::new(1.0, 0.60, 0.64, 1.0),
            },
            ThemeKind::Dark => Self {
                theme,
                language: "en".to_string(),
                font: "Segoe UI Variable Text".to_string(),
                text_percent: 100.0,
                material: MaterialKind::Acrylic,
                glass_frost: 52.0,
                glass_tint: 50.0,
                glass_refraction: 67.0,
                glass_saturation: 62.0,
                glass_surface: 50.0,
                window: Rgba::new(0.125, 0.125, 0.125, 0.40),
                content: Rgba::new(0.078, 0.078, 0.078, 0.45),
                card: Rgba::new(0.173, 0.173, 0.173, 0.85),
                text: Rgba::new(1.0, 1.0, 1.0, 0.94),
                text_secondary: Rgba::new(1.0, 1.0, 1.0, 0.70),
                text_tertiary: Rgba::new(1.0, 1.0, 1.0, 0.46),
                border: Rgba::new(1.0, 1.0, 1.0, 0.08),
                divider: Rgba::new(1.0, 1.0, 1.0, 0.07),
                accent: Rgba::new(0.77, 0.76, 0.93, 1.0),
                accent_text: Rgba::new(0.0, 0.0, 0.0, 0.90),
                hover: Rgba::new(1.0, 1.0, 1.0, 0.06),
                pressed: Rgba::new(1.0, 1.0, 1.0, 0.10),
                selection: Rgba::new(1.0, 1.0, 1.0, 0.09),
                danger: Rgba::new(1.0, 0.60, 0.64, 1.0),
            },
        }
    }

    pub fn text_scale(&self) -> f32 {
        (self.text_percent / 100.0).clamp(0.80, 1.35)
    }
}

/// Linear interpolation of RustyFiles' glass surface washes (docs/addons/look.md).
pub fn glass_washes(surface: f32, is_dark: bool) -> (f32, f32) {
    let s = surface.clamp(0.0, 100.0);
    let (mid_w, mid_c, hi_w, hi_c) = if is_dark {
        (0.18, 0.22, 0.40, 0.45)
    } else {
        (0.20, 0.35, 0.30, 0.50)
    };
    if s <= 50.0 {
        let t = s / 50.0;
        (mid_w * t, mid_c * t)
    } else {
        let t = (s - 50.0) / 50.0;
        (mid_w + (hi_w - mid_w) * t, mid_c + (hi_c - mid_c) * t)
    }
}

#[derive(Debug, Deserialize)]
struct RawLookFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    accent: Option<String>,
    #[serde(default)]
    font: Option<String>,
    #[serde(default)]
    text_percent: Option<f32>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    glass: Option<RawGlass>,
    #[serde(default)]
    colors: Option<RawColors>,
}

#[derive(Debug, Deserialize)]
struct RawGlass {
    #[serde(default)]
    frost: Option<f32>,
    #[serde(default)]
    tint: Option<f32>,
    #[serde(default)]
    refraction: Option<f32>,
    #[serde(default)]
    saturation: Option<f32>,
    #[serde(default)]
    surface: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct RawColors {
    window: Option<String>,
    content: Option<String>,
    card: Option<String>,
    text: Option<String>,
    text_secondary: Option<String>,
    text_tertiary: Option<String>,
    border: Option<String>,
    divider: Option<String>,
    accent: Option<String>,
    accent_text: Option<String>,
    hover: Option<String>,
    pressed: Option<String>,
    selection: Option<String>,
    danger: Option<String>,
}

pub fn resolve_look_path() -> Option<PathBuf> {
    if let Some(p) = env::var_os("RUSTYFILES_LOOK") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return Some(pb);
        }
    }
    // Direct start fallback: <root>/<id>/<version>/<id>.exe -> <root>/look.json
    if let Ok(exe) = env::current_exe() {
        if let Some(root) = exe.ancestors().nth(3) {
            let candidate = root.join("look.json");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    // Standard installed RustyFiles add-ons root fallback
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let candidate = PathBuf::from(local)
            .join("rustyfiles-addons")
            .join("look.json");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let exe = env::current_exe().ok()?;
    let root = exe.ancestors().nth(3)?;
    Some(root.join("look.json"))
}

pub fn parse_look_json(bytes: &[u8]) -> Option<LookSnapshot> {
    let raw: RawLookFile = serde_json::from_slice(bytes).ok()?;
    if raw.version != 1 {
        return None;
    }
    let theme = raw
        .theme
        .as_deref()
        .map(ThemeKind::parse)
        .unwrap_or(ThemeKind::Dark);
    let mut snap = LookSnapshot::default_for(theme);

    if let Some(lang) = raw.language.filter(|s| !s.trim().is_empty()) {
        snap.language = lang;
    }
    if let Some(font) = raw.font.filter(|s| !s.trim().is_empty()) {
        snap.font = font;
    }
    if let Some(pct) = raw.text_percent {
        if pct.is_finite() && pct >= 50.0 && pct <= 200.0 {
            snap.text_percent = pct;
        }
    }
    if let Some(mat) = raw.material.as_deref() {
        snap.material = MaterialKind::parse(mat);
    }
    if let Some(glass) = raw.glass {
        if let Some(v) = glass.frost {
            snap.glass_frost = v.clamp(0.0, 100.0);
        }
        if let Some(v) = glass.tint {
            snap.glass_tint = v.clamp(0.0, 100.0);
        }
        if let Some(v) = glass.refraction {
            snap.glass_refraction = v.clamp(0.0, 100.0);
        }
        if let Some(v) = glass.saturation {
            snap.glass_saturation = v.clamp(0.0, 100.0);
        }
        if let Some(s) = glass.surface {
            snap.glass_surface = s.clamp(0.0, 100.0);
        }
    }
    if let Some(acc) = raw.accent.as_deref().and_then(Rgba::from_hex) {
        snap.accent = acc;
    }
    if let Some(c) = raw.colors {
        if let Some(v) = c.window.as_deref().and_then(Rgba::from_hex) {
            snap.window = v;
        }
        if let Some(v) = c.content.as_deref().and_then(Rgba::from_hex) {
            snap.content = v;
        }
        if let Some(v) = c.card.as_deref().and_then(Rgba::from_hex) {
            snap.card = v;
        }
        if let Some(v) = c.text.as_deref().and_then(Rgba::from_hex) {
            snap.text = v;
        }
        if let Some(v) = c.text_secondary.as_deref().and_then(Rgba::from_hex) {
            snap.text_secondary = v;
        }
        if let Some(v) = c.text_tertiary.as_deref().and_then(Rgba::from_hex) {
            snap.text_tertiary = v;
        }
        if let Some(v) = c.border.as_deref().and_then(Rgba::from_hex) {
            snap.border = v;
        }
        if let Some(v) = c.divider.as_deref().and_then(Rgba::from_hex) {
            snap.divider = v;
        }
        if let Some(v) = c.accent.as_deref().and_then(Rgba::from_hex) {
            snap.accent = v;
        }
        if let Some(v) = c.accent_text.as_deref().and_then(Rgba::from_hex) {
            snap.accent_text = v;
        }
        if let Some(v) = c.hover.as_deref().and_then(Rgba::from_hex) {
            snap.hover = v;
        }
        if let Some(v) = c.pressed.as_deref().and_then(Rgba::from_hex) {
            snap.pressed = v;
        }
        if let Some(v) = c.selection.as_deref().and_then(Rgba::from_hex) {
            snap.selection = v;
        }
        if let Some(v) = c.danger.as_deref().and_then(Rgba::from_hex) {
            snap.danger = v;
        }
    }
    Some(snap)
}

pub struct LookWatcher {
    current: Arc<RwLock<LookSnapshot>>,
    stop_flag: Arc<AtomicBool>,
    notify_hwnd: Arc<Mutex<isize>>,
    worker: Option<JoinHandle<()>>,
}

impl LookWatcher {
    pub fn new(initial_theme: ThemeKind, initial_lang: Option<String>) -> Self {
        let mut initial = LookSnapshot::default_for(initial_theme);
        if let Some(lang) = initial_lang.filter(|l| !l.eq_ignore_ascii_case("system") && !l.is_empty()) {
            initial.language = lang;
        }
        if let Some(path) = resolve_look_path() {
            if let Ok(bytes) = fs::read(&path) {
                if let Some(parsed) = parse_look_json(&bytes) {
                    initial = parsed;
                }
            }
        }
        Self {
            current: Arc::new(RwLock::new(initial)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            notify_hwnd: Arc::new(Mutex::new(0)),
            worker: None,
        }
    }

    pub fn set_notify_hwnd(&self, hwnd: HWND) {
        if let Ok(mut guard) = self.notify_hwnd.lock() {
            *guard = hwnd.0 as isize;
        }
    }

    pub fn snapshot(&self) -> LookSnapshot {
        self.current
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|_| LookSnapshot::default_for(ThemeKind::Dark))
    }

    pub fn start(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let Some(path) = resolve_look_path() else {
            return;
        };
        let current = Arc::clone(&self.current);
        let stop_flag = Arc::clone(&self.stop_flag);
        let notify_hwnd = Arc::clone(&self.notify_hwnd);

        self.worker = Some(thread::spawn(move || {
            let mut last_sig: Option<(SystemTime, u64)> = None;
            let mut last_bytes: Vec<u8> = Vec::new();

            while !stop_flag.load(Ordering::SeqCst) {
                if let Ok(meta) = fs::metadata(&path) {
                    let sig = (
                        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        meta.len(),
                    );
                    if last_sig != Some(sig) {
                        if let Ok(bytes) = fs::read(&path) {
                            last_sig = Some(sig);
                            if bytes != last_bytes {
                                if let Some(parsed) = parse_look_json(&bytes) {
                                    last_bytes = bytes;
                                    if let Ok(mut guard) = current.write() {
                                        *guard = parsed;
                                    }
                                    if let Ok(hguard) = notify_hwnd.lock() {
                                        let raw = *hguard;
                                        if raw != 0 {
                                            let hwnd = HWND(raw as *mut c_void);
                                            unsafe {
                                                if IsWindow(hwnd).as_bool() {
                                                    let _ = PostMessageW(
                                                        hwnd,
                                                        WM_APP_LOOK_UPDATED,
                                                        WPARAM(0),
                                                        LPARAM(0),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                for _ in 0..10 {
                    if stop_flag.load(Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }));
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for LookWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing() {
        let c = Rgba::from_hex("#29F7FF").unwrap();
        assert!((c.a - 1.0).abs() < 0.001);
        let c2 = Rgba::from_hex("#20202066").unwrap();
        assert!((c2.a - (0x66 as f32 / 255.0)).abs() < 0.005);
    }

    #[test]
    fn parse_v1_look_file() {
        let sample = br##"{
            "version": 1,
            "theme": "light",
            "language": "ru-RU",
            "accent": "#29F7FF",
            "font": "Segoe UI Variable Text",
            "text_percent": 112,
            "material": "glass",
            "glass": { "surface": 50 },
            "colors": {
                "window": "#FFFFFFCC",
                "text": "#111111FF"
            }
        }"##;
        let snap = parse_look_json(sample).unwrap();
        assert_eq!(snap.theme, ThemeKind::Light);
        assert_eq!(snap.language, "ru-RU");
        assert_eq!(snap.material, MaterialKind::Glass);
        assert!((snap.text_percent - 112.0).abs() < 0.01);
    }

    #[test]
    fn glass_wash_matches_docs() {
        assert_eq!(glass_washes(0.0, true), (0.0, 0.0));
        let (w, c) = glass_washes(50.0, true);
        assert!((w - 0.18).abs() < 0.001 && (c - 0.22).abs() < 0.001);
        let (w2, c2) = glass_washes(100.0, false);
        assert!((w2 - 0.30).abs() < 0.001 && (c2 - 0.50).abs() < 0.001);
    }
}
