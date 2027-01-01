use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    RegSetValueExW,
};
use windows::core::PCWSTR;

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "soundcorebuds";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PillPosition {
    Left,
    Right,
}

impl Default for PillPosition {
    fn default() -> Self {
        PillPosition::Right
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackdropMode {
    #[default]
    Auto,
    Solid,
    Blur,
    Glass,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub pill_position: PillPosition,
    pub pill_offset_x: i32,
    pub pill_offset_y: i32,
    pub hide_when_disconnected: bool,
    pub show_case_battery: bool,
    pub follow_rustyfiles_look: bool,
    pub backdrop_mode: BackdropMode,
    pub device_mac: String,
    pub poll_interval_sec: u64,
    pub autostart: bool,
    pub anc_hotkey_enabled: bool,
    pub anc_hotkey: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            pill_position: PillPosition::default(),
            pill_offset_x: 8,
            pill_offset_y: 0,
            hide_when_disconnected: false,
            show_case_battery: true,
            follow_rustyfiles_look: true,
            backdrop_mode: BackdropMode::Auto,
            device_mac: "auto".to_string(),
            poll_interval_sec: 30,
            autostart: false,
            anc_hotkey_enabled: false,
            anc_hotkey: "Ctrl+Alt+A".to_string(),
        }
    }
}

impl AppSettings {
    pub fn data_dir() -> PathBuf {
        let base = env::var_os("RUSTYFILES_CONFIG_DIR")
            .or_else(|| env::var_os("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("soundcorebuds")
    }

    pub fn config_path() -> PathBuf {
        Self::data_dir().join("settings.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = Self::data_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(serialized) = toml::to_string_pretty(self) {
            let tmp = dir.join("settings.toml.tmp");
            let dst = Self::config_path();
            if fs::write(&tmp, serialized).is_ok() {
                let _ = fs::rename(&tmp, &dst);
            }
        }
    }
}

/// Resolves the best executable path for autostart.
/// When installed by RustyFiles (`...\soundcorebuds\<ver>\soundcorebuds.exe`), prefers the
/// update-safe `...\soundcorebuds\current\soundcorebuds.exe` junction if present.
fn autostart_exe_path() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    if let (Some(name), Some(addon_dir)) = (exe.file_name(), exe.parent().and_then(|p| p.parent())) {
        let current = addon_dir.join("current").join(name);
        if current.is_file() {
            return Some(current);
        }
    }
    Some(exe)
}

pub fn set_autostart(enabled: bool) {
    let subkey: Vec<u16> = format!("{RUN_SUBKEY}\0").encode_utf16().collect();
    let val_name: Vec<u16> = format!("{RUN_VALUE_NAME}\0").encode_utf16().collect();

    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    } != ERROR_SUCCESS
    {
        return;
    }

    if enabled {
        if let Some(exe) = autostart_exe_path() {
            let cmd = format!("\"{}\"", exe.display());
            let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = unsafe {
                std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
            };
            unsafe {
                let _ = RegSetValueExW(
                    hkey,
                    PCWSTR(val_name.as_ptr()),
                    0,
                    REG_SZ,
                    Some(bytes),
                );
            }
        }
    } else {
        unsafe {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
        }
    }

    unsafe {
        let _ = RegCloseKey(hkey);
    }
}

/// Called on `--uninstall` per docs/addons.md: removes sign-in entries cleanly
/// while preserving user settings in %APPDATA%\soundcorebuds.
pub fn cleanup_on_uninstall() {
    set_autostart(false);
}

/// Parses a human-readable hotkey string such as `"Ctrl+Alt+A"` into Win32
/// `(MOD_* bitflags, VK_* code)` suitable for `RegisterHotKey`.
pub fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    let mut mods = MOD_NOREPEAT;
    let mut vk: Option<u32> = None;

    for raw in spec.split('+') {
        let tok = raw.trim().to_ascii_uppercase();
        if tok.is_empty() {
            continue;
        }
        match tok.as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "SHIFT" => mods |= MOD_SHIFT,
            "WIN" | "SUPER" => mods |= MOD_WIN,
            s if s.len() == 1 => {
                let b = s.as_bytes()[0];
                if b.is_ascii_uppercase() || b.is_ascii_digit() {
                    vk = Some(b as u32);
                } else {
                    return None;
                }
            }
            s if s.starts_with('F') => {
                let n: u32 = s[1..].parse().ok()?;
                if (1..=12).contains(&n) {
                    vk = Some(0x70 + (n - 1));
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }

    let key = vk?;
    if (mods & !MOD_NOREPEAT) == 0 {
        return None;
    }
    Some((mods, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_hotkeys() {
        let (mods, vk) = parse_hotkey("Ctrl+Alt+A").unwrap();
        assert_eq!(mods, 0x4000 | 0x0002 | 0x0001);
        assert_eq!(vk, b'A' as u32);

        let (mods2, vk2) = parse_hotkey("Shift+Win+F8").unwrap();
        assert_eq!(mods2, 0x4000 | 0x0004 | 0x0008);
        assert_eq!(vk2, 0x77);
    }

    #[test]
    fn rejects_invalid_hotkeys() {
        assert_eq!(parse_hotkey("A"), None); // no modifier
        assert_eq!(parse_hotkey("Ctrl+"), None);
        assert_eq!(parse_hotkey(""), None);
    }

    #[test]
    fn backward_compatible_toml_deserialize() {
        let old = r#"
pill_position = "right"
autostart = true
"#;
        let parsed: AppSettings = toml::from_str(old).unwrap();
        assert_eq!(parsed.pill_position, PillPosition::Right);
        assert!(parsed.autostart);
        assert!(!parsed.anc_hotkey_enabled);
        assert_eq!(parsed.anc_hotkey, "Ctrl+Alt+A");
    }
}
