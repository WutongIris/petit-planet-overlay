use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{GetLastError, HWND};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_ESCAPE, VK_F4, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsChild, PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY,
};

use crate::log_line;
use crate::ocr::WinOcr;

const HOTKEY_ID_PRIMARY: i32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HotkeyConfig {
    #[serde(default)]
    pub modifiers: Vec<String>,
    pub key: String,
    pub vk: u32,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            modifiers: Vec::new(),
            key: "F4".to_string(),
            vk: VK_F4.0 as u32,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct WindowLayoutPrefs {
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub bounds: Option<WindowBounds>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedSettings {
    #[serde(default)]
    pub hotkey: HotkeyConfig,
    #[serde(default)]
    pub window: WindowLayoutPrefs,
}

#[derive(Debug, Clone, Serialize)]
pub struct HotkeyStatus {
    pub modifiers: Vec<String>,
    pub key: String,
    pub vk: u32,
    pub label: String,
    pub registered: bool,
    pub fallback_polling: bool,
    pub error: Option<String>,
}

pub enum HotkeyThreadCmd {
    Update(HotkeyConfig, mpsc::Sender<HotkeyStatus>),
}

pub fn app_data_dir() -> PathBuf {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("PetitPlanetWiki");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn settings_file_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

fn normalize_modifiers(raw: &[String]) -> Vec<String> {
    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut has_win = false;
    for m in raw {
        match m.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => has_ctrl = true,
            "alt" | "option" => has_alt = true,
            "shift" => has_shift = true,
            "win" | "meta" | "super" | "cmd" => has_win = true,
            _ => {}
        }
    }
    let mut out = Vec::new();
    if has_ctrl {
        out.push("Ctrl".to_string());
    }
    if has_alt {
        out.push("Alt".to_string());
    }
    if has_shift {
        out.push("Shift".to_string());
    }
    if has_win {
        out.push("Win".to_string());
    }
    out
}

fn is_disallowed_main_vk(vk: u32) -> bool {
    if vk == 0 || vk >= 255 || vk == VK_ESCAPE.0 as u32 {
        return true;
    }
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

impl HotkeyConfig {
    pub fn normalized(mut self) -> Result<Self, String> {
        if is_disallowed_main_vk(self.vk) {
            return Err("请按下有效的非修饰键作为主按键（不支持单独修饰键或 Esc）".to_string());
        }
        self.modifiers = normalize_modifiers(&self.modifiers);
        let key_trimmed = self.key.trim();
        if key_trimmed.is_empty() {
            self.key = format!("VK_{:#X}", self.vk);
        } else {
            self.key = key_trimmed.to_string();
        }
        Ok(self)
    }

    pub fn display_label(&self) -> String {
        if self.modifiers.is_empty() {
            self.key.clone()
        } else {
            format!("{} + {}", self.modifiers.join(" + "), self.key)
        }
    }

    pub fn win32_modifier_mask(&self) -> u32 {
        let mut mask = 0u32;
        for m in &self.modifiers {
            match m.as_str() {
                "Ctrl" => mask |= MOD_CONTROL.0,
                "Alt" => mask |= MOD_ALT.0,
                "Shift" => mask |= MOD_SHIFT.0,
                "Win" => mask |= MOD_WIN.0,
                _ => {}
            }
        }
        mask
    }
}

pub fn load_settings_from_path(path: &Path) -> PersistedSettings {
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(parsed) = serde_json::from_str::<PersistedSettings>(&raw) {
            return parsed;
        }
    }
    PersistedSettings::default()
}

pub fn save_settings_to_path(path: &Path, settings: &PersistedSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(settings).map_err(|e| format!("序列化设置失败: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("写入设置文件失败: {e}"))
}

pub fn load_saved_hotkey_from_path(path: &Path) -> HotkeyConfig {
    let settings = load_settings_from_path(path);
    if let Ok(norm) = settings.hotkey.normalized() {
        return norm;
    }
    HotkeyConfig::default()
}

pub fn save_hotkey_to_path(path: &Path, cfg: &HotkeyConfig) -> Result<(), String> {
    let mut settings = load_settings_from_path(path);
    settings.hotkey = cfg.clone();
    save_settings_to_path(path, &settings)
}

pub fn load_saved_window_prefs_from_path(path: &Path) -> WindowLayoutPrefs {
    load_settings_from_path(path).window
}

pub fn save_window_prefs_to_path(path: &Path, prefs: &WindowLayoutPrefs) -> Result<(), String> {
    let mut settings = load_settings_from_path(path);
    settings.window = prefs.clone();
    save_settings_to_path(path, &settings)
}

unsafe fn register_primary_hotkey(cfg: &HotkeyConfig) -> HotkeyStatus {
    let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID_PRIMARY);
    let mods_mask = cfg.win32_modifier_mask() | MOD_NOREPEAT.0;
    let label = cfg.display_label();
    let ok = RegisterHotKey(
        HWND::default(),
        HOTKEY_ID_PRIMARY,
        HOT_KEY_MODIFIERS(mods_mask),
        cfg.vk,
    )
    .is_ok();
    let err_msg = if ok {
        log_line(&format!("RegisterHotKey({label}) succeeded"));
        None
    } else {
        let code = GetLastError().0;
        log_line(&format!(
            "RegisterHotKey({label}) failed (win32={code}), falling back to GetAsyncKeyState polling"
        ));
        Some(format!("系统热键被占用 (Win32 错误 {code})，已切换兼容轮询模式"))
    };
    HotkeyStatus {
        modifiers: cfg.modifiers.clone(),
        key: cfg.key.clone(),
        vk: cfg.vk,
        label,
        registered: ok,
        fallback_polling: !ok,
        error: err_msg,
    }
}

unsafe fn is_key_down(vk: i32) -> bool {
    (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
}

unsafe fn exact_modifiers_down(mods: &[String]) -> bool {
    let want_ctrl = mods.iter().any(|m| m == "Ctrl");
    let want_alt = mods.iter().any(|m| m == "Alt");
    let want_shift = mods.iter().any(|m| m == "Shift");
    let want_win = mods.iter().any(|m| m == "Win");

    let ctrl = is_key_down(VK_CONTROL.0 as i32);
    let alt = is_key_down(VK_MENU.0 as i32);
    let shift = is_key_down(VK_SHIFT.0 as i32);
    let win = is_key_down(VK_LWIN.0 as i32) || is_key_down(VK_RWIN.0 as i32);

    ctrl == want_ctrl && alt == want_alt && shift == want_shift && win == want_win
}

pub struct HotkeyLoopState {
    pub visible: Arc<AtomicBool>,
    pub recording_hotkey: Arc<AtomicBool>,
    pub modal_open: Arc<AtomicBool>,
    pub overlay_hwnd: Arc<AtomicIsize>,
    pub hotkey_status: Arc<Mutex<HotkeyStatus>>,
}

unsafe fn is_overlay_foreground(overlay_hwnd: isize) -> bool {
    if overlay_hwnd == 0 {
        return false;
    }
    let fg = GetForegroundWindow();
    if fg.0.is_null() {
        return false;
    }
    fg.0 as isize == overlay_hwnd || IsChild(HWND(overlay_hwnd as *mut _), fg).as_bool()
}

pub fn spawn_hotkey_thread<F, E>(
    initial_cfg: HotkeyConfig,
    hooks: HotkeyLoopState,
    cmd_rx: mpsc::Receiver<HotkeyThreadCmd>,
    on_trigger: F,
    on_escape: E,
) where
    F: Fn(Option<&WinOcr>) + Send + 'static,
    E: Fn() + Send + 'static,
{
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut ocr_opt = match WinOcr::new() {
            Ok(o) => {
                log_line("WinOcr(zh-Hans-CN) initialized OK");
                Some(o)
            }
            Err(e) => {
                log_line(&format!("WinOcr init skipped (will allow fallback/repair): {e}"));
                None
            }
        };

        let mut active_cfg = initial_cfg;
        let mut active_status = register_primary_hotkey(&active_cfg);
        if let Ok(mut guard) = hooks.hotkey_status.lock() {
            *guard = active_status.clone();
        }

        let mut msg = MSG::default();
        let mut prev_combo_down = false;
        let mut prev_esc_down = false;
        let mut last_trigger = Instant::now() - Duration::from_secs(5);
        let mut last_escape = Instant::now() - Duration::from_secs(5);

        loop {
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    HotkeyThreadCmd::Update(new_cfg, reply) => {
                        active_cfg = new_cfg;
                        active_status = register_primary_hotkey(&active_cfg);
                        prev_combo_down = false;
                        if let Ok(mut guard) = hooks.hotkey_status.lock() {
                            *guard = active_status.clone();
                        }
                        let _ = reply.send(active_status.clone());
                    }
                }
            }

            let mut triggered = false;
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_ID_PRIMARY {
                    triggered = true;
                }
            }

            if !active_status.registered {
                let is_down = exact_modifiers_down(&active_cfg.modifiers)
                    && is_key_down(active_cfg.vk as i32);
                if is_down && !prev_combo_down {
                    triggered = true;
                }
                prev_combo_down = is_down;
            }

            if hooks.recording_hotkey.load(Ordering::SeqCst) {
                triggered = false;
            }

            if triggered && last_trigger.elapsed() >= Duration::from_millis(220) {
                last_trigger = Instant::now();
                if ocr_opt.is_none() {
                    if let Ok(o) = WinOcr::new() {
                        log_line("WinOcr(zh-Hans-CN) initialized lazily");
                        ocr_opt = Some(o);
                    }
                }
                on_trigger(ocr_opt.as_ref());
            }

            // Close overlay reliably via ESC even when keyboard focus is inside cross-origin iframe
            let esc_down = is_key_down(VK_ESCAPE.0 as i32);
            let esc_allowed = hooks.visible.load(Ordering::SeqCst)
                && !hooks.recording_hotkey.load(Ordering::SeqCst)
                && !hooks.modal_open.load(Ordering::SeqCst)
                && is_overlay_foreground(hooks.overlay_hwnd.load(Ordering::SeqCst));
            if esc_allowed
                && esc_down
                && !prev_esc_down
                && last_escape.elapsed() >= Duration::from_millis(180)
            {
                last_escape = Instant::now();
                on_escape();
            }
            prev_esc_down = esc_down;

            std::thread::sleep(Duration::from_millis(16));
        }
    });
}
