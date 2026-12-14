mod assets;
mod capture;
mod env_check;
mod hotkey;
mod matcher;
mod ocr;
mod recognize;
mod updater;

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindowBuilder};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, SetForegroundWindow, SetWindowPos, ASFW_ANY,
    HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNORMAL,
};

use crate::assets::{find_matcher_data_dir, hot_update_data_dir};
use crate::env_check::{
    ensure_webview2_before_tauri, install_chinese_ocr, install_webview2_runtime,
    run_environment_checks, EnvCheckReport, EnvRepairResult,
};
use crate::hotkey::{
    app_data_dir, load_saved_hotkey_from_path, save_hotkey_to_path, settings_file_path,
    spawn_hotkey_thread, HotkeyConfig, HotkeyLoopState, HotkeyStatus, HotkeyThreadCmd,
};
use crate::matcher::{LookupOutcome, MatchCandidate, WikiMatcher};
use crate::ocr::WinOcr;
use crate::recognize::recognize_frame_multi_mode;
use crate::updater::{
    check_app_release_update, sync_overlay_data, AppUpdateStatus, DataSyncStatus,
};

const PUBLIC_WIKI_BASE_URL: &str = "https://petit-planet-wiki.wuiris.com";

pub fn log_line(msg: &str) {
    let log_path = app_data_dir().join("overlay.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "{msg}");
    }
    eprintln!("[overlay] {msg}");
}

struct AppState {
    visible: Arc<AtomicBool>,
    matcher: Arc<RwLock<Arc<WikiMatcher>>>,
    active_data_dir: Arc<Mutex<PathBuf>>,
    asset_base: String,
    sync_status: Arc<Mutex<DataSyncStatus>>,
    app_update_status: Arc<Mutex<AppUpdateStatus>>,
    env_report: Arc<Mutex<EnvCheckReport>>,
    recording_hotkey: Arc<AtomicBool>,
    modal_open: Arc<AtomicBool>,
    hotkey_status: Arc<Mutex<HotkeyStatus>>,
    hotkey_cmd_tx: Mutex<Option<mpsc::Sender<HotkeyThreadCmd>>>,
    tray_scan_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    tray_icon: Mutex<Option<TrayIcon<tauri::Wry>>>,
}

fn snapshot_matcher(matcher: &RwLock<Arc<WikiMatcher>>) -> Arc<WikiMatcher> {
    match matcher.read() {
        Ok(guard) => Arc::clone(&*guard),
        Err(poisoned) => Arc::clone(&*poisoned.into_inner()),
    }
}

fn push_data_sync_status(app: &AppHandle, status: &DataSyncStatus) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(json_str) = serde_json::to_string(status) {
            let js = format!(
                "if (window.__handleDataSyncStatus) {{ window.__handleDataSyncStatus({json_str}); }} else {{ window.__PENDING_DATA_SYNC__ = {json_str}; }}"
            );
            let _ = win.eval(&js);
        }
    }
}

fn run_data_sync_once(
    app: &AppHandle,
    asset_base: &str,
    matcher: &Arc<RwLock<Arc<WikiMatcher>>>,
    active_data_dir: &Arc<Mutex<PathBuf>>,
    sync_status: &Arc<Mutex<DataSyncStatus>>,
) -> DataSyncStatus {
    let cur_dir = active_data_dir
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| crate::assets::hot_update_data_dir());

    if let Ok(mut guard) = sync_status.lock() {
        guard.state = "checking".to_string();
        guard.message = "正在检查识别索引更新…".to_string();
        guard.error = None;
        push_data_sync_status(app, &guard);
    }

    let (status, maybe_new_matcher, next_dir) = sync_overlay_data(asset_base, &cur_dir);
    if let Some(new_matcher) = maybe_new_matcher {
        if let Ok(mut write_guard) = matcher.write() {
            *write_guard = Arc::new(new_matcher);
        }
        if let Ok(mut dir_guard) = active_data_dir.lock() {
            *dir_guard = next_dir;
        }
        log_line(&format!(
            "Hot-updated matcher data: {} (files={:?})",
            status.message, status.updated_files
        ));
    } else if let Some(err) = &status.error {
        log_line(&format!("Data hot-update check note: {err}"));
    } else {
        log_line(&format!("Data hot-update check: {}", status.message));
    }

    if let Ok(mut guard) = sync_status.lock() {
        *guard = status.clone();
    }
    push_data_sync_status(app, &status);
    status
}

fn push_app_update_status(app: &AppHandle, status: &AppUpdateStatus) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(json_str) = serde_json::to_string(status) {
            let js = format!(
                "if (window.__handleAppUpdateStatus) {{ window.__handleAppUpdateStatus({json_str}); }} else {{ window.__PENDING_APP_UPDATE__ = {json_str}; }}"
            );
            let _ = win.eval(&js);
        }
    }
}

fn run_app_update_check_once(
    app: &AppHandle,
    asset_base: &str,
    app_update_status: &Arc<Mutex<AppUpdateStatus>>,
) -> AppUpdateStatus {
    if let Ok(mut guard) = app_update_status.lock() {
        guard.state = "checking".to_string();
        guard.message = format!("正在检查程序新版本（当前 v{}）…", env!("CARGO_PKG_VERSION"));
        guard.error = None;
        push_app_update_status(app, &guard);
    }

    let status = check_app_release_update(asset_base, env!("CARGO_PKG_VERSION"));
    if status.has_update {
        log_line(&format!(
            "App update available: {:?} -> {:?}",
            status.latest_version, status.download_url
        ));
    } else if let Some(err) = &status.error {
        log_line(&format!("App update check note: {err}"));
    } else {
        log_line(&format!("App update check: {}", status.message));
    }

    if let Ok(mut guard) = app_update_status.lock() {
        *guard = status.clone();
    }
    push_app_update_status(app, &status);
    status
}

fn push_env_report(app: &AppHandle, report: &EnvCheckReport) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(json_str) = serde_json::to_string(report) {
            let js = format!(
                "if (window.__handleEnvReport) {{ window.__handleEnvReport({json_str}); }} else {{ window.__PENDING_ENV_REPORT__ = {json_str}; }}"
            );
            let _ = win.eval(&js);
        }
    }
}

fn run_env_check_once(
    app: &AppHandle,
    asset_base: &str,
    matcher: &Arc<RwLock<Arc<WikiMatcher>>>,
    active_data_dir: &Arc<Mutex<PathBuf>>,
    env_report: &Arc<Mutex<EnvCheckReport>>,
) -> EnvCheckReport {
    let cur_dir = active_data_dir
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| hot_update_data_dir());
    let matcher_ready = !snapshot_matcher(matcher).is_empty();
    let report = run_environment_checks(asset_base, &cur_dir, matcher_ready, true);
    if let Ok(mut guard) = env_report.lock() {
        *guard = report.clone();
    }
    push_env_report(app, &report);
    report
}

fn bring_window_to_front(win: &tauri::WebviewWindow) {
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_always_on_top(true);
    let _ = win.set_focus();

    if let Ok(hwnd_raw) = win.hwnd() {
        unsafe {
            let hwnd = HWND(hwnd_raw.0);
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[derive(Clone, Copy, serde::Serialize)]
struct OverlayViewport {
    width: u32,
    height: u32,
    offset_x: i32,
    offset_y: i32,
}

fn compute_overlay_viewport(
    client: Option<capture::RectPx>,
    monitor: capture::RectPx,
    scale_factor: f64,
) -> OverlayViewport {
    let dpi = if scale_factor.is_finite() && scale_factor > 0.5 {
        scale_factor
    } else {
        1.0
    };
    let mon_w = (monitor.w as f64 / dpi).max(320.0);
    let mon_h = (monitor.h as f64 / dpi).max(240.0);

    let active = client.unwrap_or(monitor);
    let game_w = (active.w as f64 / dpi).clamp(320.0, mon_w);
    let game_h = (active.h as f64 / dpi).clamp(240.0, mon_h);

    let min_h = 460.0_f64.min(mon_h * 0.90);
    let max_h = (mon_h * 0.88).min(1040.0).max(min_h);
    let target_h = (game_h * 0.82).clamp(min_h, max_h);

    let min_w = 640.0_f64.min(mon_w * 0.92);
    let max_w = (mon_w * 0.88).min(1680.0).min(target_h * 1.65).max(min_w);
    let target_w = (game_w * 0.78).clamp(min_w, max_w);

    let mon_cx = (monitor.x as f64) + (monitor.w as f64) * 0.5;
    let mon_cy = (monitor.y as f64) + (monitor.h as f64) * 0.5;
    let game_cx = (active.x as f64) + (active.w as f64) * 0.5;
    let game_cy = (active.y as f64) + (active.h as f64) * 0.5;

    let max_ox = ((mon_w - target_w) * 0.5 - 12.0).max(0.0);
    let max_oy = ((mon_h - target_h) * 0.5 - 12.0).max(0.0);
    let offset_x = ((game_cx - mon_cx) / dpi).clamp(-max_ox, max_ox).round() as i32;
    let offset_y = ((game_cy - mon_cy) / dpi).clamp(-max_oy, max_oy).round() as i32;

    OverlayViewport {
        width: target_w.round() as u32,
        height: target_h.round() as u32,
        offset_x,
        offset_y,
    }
}

fn apply_window_viewport(
    win: &tauri::WebviewWindow,
    client: Option<capture::RectPx>,
    monitor: Option<capture::RectPx>,
) {
    if let Some(mon) = monitor {
        let _ = win.set_position(PhysicalPosition::new(mon.x, mon.y));
        let scale = win.scale_factor().unwrap_or(1.0);
        let dpi = if scale.is_finite() && scale > 0.5 {
            scale
        } else {
            1.0
        };
        let vp = compute_overlay_viewport(client, mon, dpi);
        let win_w = ((vp.width as f64) * dpi)
            .round()
            .clamp(320.0, mon.w.max(320) as f64) as u32;
        let win_h = ((vp.height as f64) * dpi)
            .round()
            .clamp(240.0, mon.h.max(240) as f64) as u32;
        let active = client.unwrap_or(mon);
        let desired_x = active.x + (active.w - (win_w as i32)) / 2;
        let desired_y = active.y + (active.h - (win_h as i32)) / 2;
        let max_x = mon.x + (mon.w - (win_w as i32)).max(0);
        let max_y = mon.y + (mon.h - (win_h as i32)).max(0);
        let win_x = desired_x.clamp(mon.x, max_x);
        let win_y = desired_y.clamp(mon.y, max_y);
        let _ = win.set_size(PhysicalSize::new(win_w, win_h));
        let _ = win.set_position(PhysicalPosition::new(win_x, win_y));
        if let Ok(vp_json) = serde_json::to_string(&vp) {
            let js = format!(
                "if (window.__setOverlayViewport) {{ window.__setOverlayViewport({vp_json}); }} else {{ window.__PENDING_OVERLAY_VIEWPORT__ = {vp_json}; }}"
            );
            let _ = win.eval(&js);
        }
    }
}

fn open_preferences_window(
    app: &AppHandle,
    visible: &AtomicBool,
    client: Option<capture::RectPx>,
    monitor: Option<capture::RectPx>,
) {
    if let Some(win) = app.get_webview_window("main") {
        apply_window_viewport(&win, client, monitor);
        let _ = win.eval(
            "if (window.__openWikiPreferences) { window.__openWikiPreferences(); } else { window.__PENDING_OPEN_PREFERENCES__ = true; }",
        );
        bring_window_to_front(&win);
        visible.store(true, Ordering::SeqCst);
    }
}

fn update_tray_hotkey_labels(state: &AppState, label: &str) {
    if let Ok(guard) = state.tray_scan_item.lock() {
        if let Some(item) = guard.as_ref() {
            let _ = item.set_text(format!("识别当前画面 ({label})"));
        }
    }
    if let Ok(guard) = state.tray_icon.lock() {
        if let Some(tray) = guard.as_ref() {
            let _ = tray.set_tooltip(Some(format!(
                "星布谷地wiki · 按 {label} 识别物品、烹饪与送礼界面（右键打开首选项）"
            )));
        }
    }
}

fn push_lookup_and_show(
    app: &AppHandle,
    visible: &AtomicBool,
    outcome: &LookupOutcome,
    client: Option<capture::RectPx>,
    monitor: Option<capture::RectPx>,
) {
    if let Some(win) = app.get_webview_window("main") {
        apply_window_viewport(&win, client, monitor);
        if let Ok(json_str) = serde_json::to_string(outcome) {
            let js = format!(
                "if (window.__handleWikiLookup) {{ window.__handleWikiLookup({json_str}); }} else {{ window.__PENDING_WIKI_LOOKUP__ = {json_str}; }}"
            );
            let _ = win.eval(&js);
        }
        bring_window_to_front(&win);
        visible.store(true, Ordering::SeqCst);
    }
}

fn hide_main_window(app: &AppHandle, visible: &AtomicBool) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
    visible.store(false, Ordering::SeqCst);
}

fn perform_capture_and_show(
    app: &AppHandle,
    visible: &AtomicBool,
    matcher: &WikiMatcher,
    maybe_ocr: Option<&WinOcr>,
) {
    let t0 = std::time::Instant::now();
    let lazy_ocr: Option<WinOcr>;
    let ocr = match maybe_ocr {
        Some(existing) => existing,
        None => match WinOcr::new() {
            Ok(created) => {
                lazy_ocr = Some(created);
                lazy_ocr.as_ref().expect("just constructed")
            }
            Err(err) => {
                let (client, mon) = capture::foreground_client_and_monitor();
                let outcome = LookupOutcome {
                    matched: false,
                    name: String::new(),
                    id: None,
                    kind: String::new(),
                    route: Some("/".into()),
                    ocr_text: String::new(),
                    elapsed_ms: t0.elapsed().as_millis() as u64,
                    candidates: Vec::new(),
                    error: Some(format!(
                        "未检测到系统简体中文 OCR 组件，请点击右上角「首选项」一键自动安装（{err}）"
                    )),
                    cooking_context: None,
                    free_explore_context: None,
                    gift_context: None,
                };
                push_lookup_and_show(app, visible, &outcome, Some(client), Some(mon));
                return;
            }
        },
    };
    if matcher.is_empty() {
        let (client, mon) = capture::foreground_client_and_monitor();
        let outcome = LookupOutcome {
            matched: false,
            name: String::new(),
            id: None,
            kind: String::new(),
            route: Some("/".into()),
            ocr_text: String::new(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            candidates: Vec::new(),
            error: Some(
                "本地缺少 data 识别索引，正在后台自动下载（请确保联网，稍候几秒再试或打开首选项检查热更状态）"
                    .to_string(),
            ),
            cooking_context: None,
            free_explore_context: None,
            gift_context: None,
        };
        push_lookup_and_show(app, visible, &outcome, Some(client), Some(mon));
        return;
    }
    match capture::capture_overlay_scan_region() {
        Ok(frame) => {
            let monitor = frame.monitor;
            let client = frame.client_rect;
            let outcome = recognize_frame_multi_mode(&frame, matcher, ocr, t0);
            log_line(&format!(
                "Hotkey lookup: {}ms | frame={}x{} | matched={} ({:?}) | cook_mode={:?} | gift_mode={:?} | ocr={:?}",
                outcome.elapsed_ms,
                frame.width,
                frame.height,
                outcome.matched,
                outcome.name,
                outcome.cooking_context.as_ref().map(|c| c.mode.as_str()),
                outcome.gift_context.as_ref().map(|c| c.mode.as_str()),
                outcome.ocr_text
            ));
            push_lookup_and_show(app, visible, &outcome, Some(client), Some(monitor));
        }
        Err(err) => {
            let elapsed = t0.elapsed().as_millis() as u64;
            log_line(&format!("Hotkey capture error: {err}"));
            let outcome = LookupOutcome {
                matched: false,
                name: String::new(),
                id: None,
                kind: String::new(),
                route: None,
                ocr_text: String::new(),
                elapsed_ms: elapsed,
                candidates: Vec::new(),
                error: Some(format!("截图失败: {err}")),
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            };
            push_lookup_and_show(app, visible, &outcome, None, None);
        }
    }
}

#[tauri::command]
fn hide_overlay(app: AppHandle, state: State<'_, AppState>) {
    log_line("IPC hide_overlay invoked");
    hide_main_window(&app, &state.visible);
}

#[tauri::command]
fn rescan_active_window(app: AppHandle, state: State<'_, AppState>) {
    let app_clone = app.clone();
    let vis = Arc::clone(&state.visible);
    let mat = snapshot_matcher(&state.matcher);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let ocr_opt = WinOcr::new().ok();
        perform_capture_and_show(&app_clone, &vis, &mat, ocr_opt.as_ref());
    });
}

#[tauri::command]
fn get_preferences(state: State<'_, AppState>) -> Result<HotkeyStatus, String> {
    state
        .hotkey_status
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "读取快捷键状态失败".to_string())
}

#[tauri::command]
fn set_hotkey_recording(recording: bool, state: State<'_, AppState>) {
    state.recording_hotkey.store(recording, Ordering::SeqCst);
}

#[tauri::command]
fn set_modal_open(open: bool, state: State<'_, AppState>) {
    state.modal_open.store(open, Ordering::SeqCst);
}

#[tauri::command]
fn search_catalog(query: String, limit: Option<usize>, state: State<'_, AppState>) -> Vec<MatchCandidate> {
    snapshot_matcher(&state.matcher).search_catalog(&query, limit.unwrap_or(14))
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
fn get_data_sync_status(state: State<'_, AppState>) -> Result<DataSyncStatus, String> {
    state
        .sync_status
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "读取索引热更状态失败".to_string())
}

#[tauri::command]
async fn check_data_update(app: AppHandle, state: State<'_, AppState>) -> Result<DataSyncStatus, String> {
    let asset_base = state.asset_base.clone();
    let matcher = Arc::clone(&state.matcher);
    let active_data_dir = Arc::clone(&state.active_data_dir);
    let sync_status = Arc::clone(&state.sync_status);
    tauri::async_runtime::spawn_blocking(move || {
        run_data_sync_once(&app, &asset_base, &matcher, &active_data_dir, &sync_status)
    })
    .await
    .map_err(|e| format!("检查索引更新任务异常: {e}"))
}

#[tauri::command]
fn get_app_update_status(state: State<'_, AppState>) -> Result<AppUpdateStatus, String> {
    state
        .app_update_status
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "读取程序版本状态失败".to_string())
}

#[tauri::command]
async fn check_app_update(app: AppHandle, state: State<'_, AppState>) -> Result<AppUpdateStatus, String> {
    let asset_base = state.asset_base.clone();
    let app_update_status = Arc::clone(&state.app_update_status);
    tauri::async_runtime::spawn_blocking(move || {
        run_app_update_check_once(&app, &asset_base, &app_update_status)
    })
    .await
    .map_err(|e| format!("检查程序版本任务异常: {e}"))
}

#[tauri::command]
fn get_environment_status(state: State<'_, AppState>) -> Result<EnvCheckReport, String> {
    state
        .env_report
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "读取运行环境状态失败".to_string())
}

#[tauri::command]
async fn check_environment(app: AppHandle, state: State<'_, AppState>) -> Result<EnvCheckReport, String> {
    let asset_base = state.asset_base.clone();
    let matcher = Arc::clone(&state.matcher);
    let active_data_dir = Arc::clone(&state.active_data_dir);
    let env_report = Arc::clone(&state.env_report);
    tauri::async_runtime::spawn_blocking(move || {
        run_env_check_once(&app, &asset_base, &matcher, &active_data_dir, &env_report)
    })
    .await
    .map_err(|e| format!("环境检测任务异常: {e}"))
}

#[tauri::command]
async fn repair_environment_item(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EnvRepairResult, String> {
    let asset_base = state.asset_base.clone();
    let matcher = Arc::clone(&state.matcher);
    let active_data_dir = Arc::clone(&state.active_data_dir);
    let sync_status = Arc::clone(&state.sync_status);
    let env_report = Arc::clone(&state.env_report);

    tauri::async_runtime::spawn_blocking(move || {
        let (ok, message) = match id.as_str() {
            "ocr" => match install_chinese_ocr() {
                Ok(msg) => (true, msg),
                Err(err) => (false, err),
            },
            "webview2" => match install_webview2_runtime() {
                Ok(msg) => (true, msg),
                Err(err) => (false, err),
            },
            "data" => {
                let st = run_data_sync_once(&app, &asset_base, &matcher, &active_data_dir, &sync_status);
                let ok = st.error.is_none() && !snapshot_matcher(&matcher).is_empty();
                (ok, st.message)
            }
            _ => (false, format!("不支持自动修复的环境项: {id}")),
        };
        let report = run_env_check_once(&app, &asset_base, &matcher, &active_data_dir, &env_report);
        EnvRepairResult {
            id,
            ok,
            message,
            report,
        }
    })
    .await
    .map_err(|e| format!("环境修复任务异常: {e}"))
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Unsupported URL scheme".to_string());
    }
    let op_w: Vec<u16> = "open\0".encode_utf16().collect();
    let url_w: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            HWND::default(),
            PCWSTR(op_w.as_ptr()),
            PCWSTR(url_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err(format!("打开浏览器失败 (code={})", res.0 as isize));
    }
    Ok(())
}

fn apply_new_hotkey(state: &AppState, cfg: HotkeyConfig) -> Result<HotkeyStatus, String> {
    let norm = cfg.normalized()?;
    save_hotkey_to_path(&settings_file_path(), &norm)?;
    let tx_opt = state
        .hotkey_cmd_tx
        .lock()
        .map_err(|_| "热键控制通道锁定失败".to_string())?
        .clone();
    let status = if let Some(tx) = tx_opt {
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(HotkeyThreadCmd::Update(norm.clone(), reply_tx))
            .map_err(|_| "热键后台线程已退出".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "等待热键更新超时".to_string())?
    } else {
        HotkeyStatus {
            modifiers: norm.modifiers.clone(),
            key: norm.key.clone(),
            vk: norm.vk,
            label: norm.display_label(),
            registered: false,
            fallback_polling: true,
            error: Some("热键线程未就绪".to_string()),
        }
    };
    update_tray_hotkey_labels(state, &status.label);
    Ok(status)
}

#[tauri::command]
fn set_hotkey(
    modifiers: Vec<String>,
    key: String,
    vk: u32,
    state: State<'_, AppState>,
) -> Result<HotkeyStatus, String> {
    apply_new_hotkey(&state, HotkeyConfig { modifiers, key, vk })
}

#[tauri::command]
fn reset_hotkey(state: State<'_, AppState>) -> Result<HotkeyStatus, String> {
    apply_new_hotkey(&state, HotkeyConfig::default())
}

fn resolve_asset_base() -> String {
    if let Ok(custom_base) = std::env::var("PETIT_WIKI_ASSET_BASE") {
        let trimmed = custom_base.trim().trim_end_matches('/').to_string();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }
    PUBLIC_WIKI_BASE_URL.to_string()
}

pub fn run() {
    log_line(&format!(
        "--- Starting Petit Planet Wiki Overlay v{} ---",
        env!("CARGO_PKG_VERSION")
    ));
    ensure_webview2_before_tauri();
    let maybe_modules_dir = find_matcher_data_dir();
    let cold_bootstrap = maybe_modules_dir.is_none();
    let modules_dir = maybe_modules_dir.unwrap_or_else(hot_update_data_dir);

    let initial_matcher = if cold_bootstrap {
        log_line(&format!(
            "No local data/ found; starting empty and bootstrapping into {}",
            modules_dir.display()
        ));
        Arc::new(WikiMatcher::empty())
    } else {
        log_line(&format!("Using matcher data={}", modules_dir.display()));
        match WikiMatcher::load_from_dir(&modules_dir) {
            Ok(m) => Arc::new(m),
            Err(err) => {
                log_line(&format!(
                    "Failed loading local data/ ({err}); falling back to online bootstrap"
                ));
                Arc::new(WikiMatcher::empty())
            }
        }
    };
    let need_immediate_sync = initial_matcher.is_empty();
    log_line(&format!("Icon index loaded: {}", initial_matcher.has_icon_index()));
    let matcher = Arc::new(RwLock::new(initial_matcher));
    let active_data_dir = Arc::new(Mutex::new(modules_dir.clone()));
    let mut initial_sync_status = DataSyncStatus::initial(&modules_dir);
    if need_immediate_sync {
        initial_sync_status.state = "checking".to_string();
        initial_sync_status.message = "未检测到本地 data，正在后台自动下载识别索引…".to_string();
    }
    let sync_status = Arc::new(Mutex::new(initial_sync_status));
    let app_update_status = Arc::new(Mutex::new(AppUpdateStatus::initial(env!("CARGO_PKG_VERSION"))));

    let asset_base = resolve_asset_base();
    log_line(&format!("Using Wiki asset base: {asset_base}"));

    let initial_env_report = run_environment_checks(
        &asset_base,
        &modules_dir,
        !need_immediate_sync,
        false,
    );
    log_line(&format!(
        "Initial environment check: all_ok={} missing={}",
        initial_env_report.all_ok, initial_env_report.missing_count
    ));
    let env_report = Arc::new(Mutex::new(initial_env_report));

    let initial_hotkey = load_saved_hotkey_from_path(&settings_file_path());
    let initial_label = initial_hotkey.display_label();
    log_line(&format!("Configured hotkey: {initial_label}"));

    let initial_status = HotkeyStatus {
        modifiers: initial_hotkey.modifiers.clone(),
        key: initial_hotkey.key.clone(),
        vk: initial_hotkey.vk,
        label: initial_label.clone(),
        registered: false,
        fallback_polling: false,
        error: None,
    };

    let visible = Arc::new(AtomicBool::new(false));
    let recording_hotkey = Arc::new(AtomicBool::new(false));
    let modal_open = Arc::new(AtomicBool::new(false));
    let hotkey_status = Arc::new(Mutex::new(initial_status));
    let (cmd_tx, cmd_rx) = mpsc::channel::<HotkeyThreadCmd>();

    let app_state = AppState {
        visible: Arc::clone(&visible),
        matcher: Arc::clone(&matcher),
        active_data_dir: Arc::clone(&active_data_dir),
        asset_base: asset_base.clone(),
        sync_status: Arc::clone(&sync_status),
        app_update_status: Arc::clone(&app_update_status),
        env_report: Arc::clone(&env_report),
        recording_hotkey: Arc::clone(&recording_hotkey),
        modal_open: Arc::clone(&modal_open),
        hotkey_status: Arc::clone(&hotkey_status),
        hotkey_cmd_tx: Mutex::new(Some(cmd_tx)),
        tray_scan_item: Mutex::new(None),
        tray_icon: Mutex::new(None),
    };

    let cmd_rx_cell = Mutex::new(Some(cmd_rx));

    tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            hide_overlay,
            rescan_active_window,
            get_preferences,
            set_hotkey,
            reset_hotkey,
            set_hotkey_recording,
            set_modal_open,
            search_catalog,
            get_app_version,
            get_data_sync_status,
            check_data_update,
            get_app_update_status,
            check_app_update,
            get_environment_status,
            check_environment,
            repair_environment_item,
            open_external_url,
        ])
        .setup(move |app| {
            let app_version = env!("CARGO_PKG_VERSION");
            let init_script = format!(
                "window.__WIKI_ASSET_BASE__ = '{asset_base}'; window.__WIKI_APP_VERSION__ = '{app_version}';"
            );

            let shell_entry = format!("index.html?shell={app_version}");
            let main_win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(shell_entry.into()))
                .title("星布谷地博物志 悬浮窗")
                .inner_size(1280.0, 720.0)
                .visible(false)
                .transparent(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .shadow(true)
                .resizable(false)
                .initialization_script(&init_script)
                .build()?;

            let hwnd_raw = main_win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
            let overlay_hwnd = Arc::new(AtomicIsize::new(hwnd_raw));

            let show_i = MenuItem::with_id(app, "show", "打开博物志悬浮窗", true, None::<&str>)?;
            let scan_i = MenuItem::with_id(
                app,
                "scan",
                format!("识别当前画面 ({initial_label})"),
                true,
                None::<&str>,
            )?;
            let prefs_i = MenuItem::with_id(app, "prefs", "首选项", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "退出程序", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &scan_i, &prefs_i, &quit_i])?;
            let vis_tray = Arc::clone(&visible);
            let mat_tray = Arc::clone(&matcher);

            let tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().unwrap())
                .tooltip(format!(
                    "星布谷地wiki · 按 {initial_label} 识别物品、烹饪与送礼界面（右键打开首选项）"
                ))
                .menu(&menu)
                .on_menu_event(move |app_h, event| match event.id.as_ref() {
                    "show" => {
                        let (client, mon) = capture::foreground_client_and_monitor();
                        let outcome = LookupOutcome {
                            matched: false,
                            name: String::new(),
                            id: None,
                            kind: String::new(),
                            route: Some("/".into()),
                            ocr_text: String::new(),
                            elapsed_ms: 0,
                            candidates: Vec::new(),
                            error: None,
                            cooking_context: None,
                            free_explore_context: None,
                            gift_context: None,
                        };
                        push_lookup_and_show(app_h, &vis_tray, &outcome, Some(client), Some(mon));
                    }
                    "scan" => {
                        let app_clone = app_h.clone();
                        let vis = Arc::clone(&vis_tray);
                        let mat = snapshot_matcher(&mat_tray);
                        std::thread::spawn(move || unsafe {
                            std::thread::sleep(Duration::from_millis(250));
                            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                            let ocr_opt = WinOcr::new().ok();
                            perform_capture_and_show(&app_clone, &vis, &mat, ocr_opt.as_ref());
                        });
                    }
                    "prefs" => {
                        let (client, mon) = capture::foreground_client_and_monitor();
                        open_preferences_window(app_h, &vis_tray, Some(client), Some(mon));
                    }
                    "quit" => {
                        app_h.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            let state = app.state::<AppState>();
            if let Ok(mut g) = state.tray_scan_item.lock() {
                *g = Some(scan_i);
            }
            if let Ok(mut g) = state.tray_icon.lock() {
                *g = Some(tray);
            }

            if let Ok(mut rx_guard) = cmd_rx_cell.lock() {
                if let Some(rx) = rx_guard.take() {
                    let app_hk = app.handle().clone();
                    let vis_hk = Arc::clone(&visible);
                    let mat_hk = Arc::clone(&matcher);
                    let modal_hk = Arc::clone(&modal_open);
                    let app_esc = app.handle().clone();
                    let vis_esc = Arc::clone(&visible);
                    spawn_hotkey_thread(
                        initial_hotkey,
                        HotkeyLoopState {
                            visible: Arc::clone(&visible),
                            recording_hotkey: Arc::clone(&recording_hotkey),
                            modal_open: Arc::clone(&modal_open),
                            overlay_hwnd: Arc::clone(&overlay_hwnd),
                            hotkey_status: Arc::clone(&hotkey_status),
                        },
                        rx,
                        move |ocr| {
                            if vis_hk.load(Ordering::SeqCst) {
                                log_line("Hotkey toggle -> hide overlay");
                                modal_hk.store(false, Ordering::SeqCst);
                                hide_main_window(&app_hk, &vis_hk);
                            } else {
                                log_line("Hotkey toggle -> capture & show overlay");
                                modal_hk.store(false, Ordering::SeqCst);
                                let mat_snap = snapshot_matcher(&mat_hk);
                                perform_capture_and_show(&app_hk, &vis_hk, &mat_snap, ocr);
                            }
                        },
                        move || {
                            if vis_esc.load(Ordering::SeqCst) {
                                log_line("Escape key -> hide overlay");
                                hide_main_window(&app_esc, &vis_esc);
                            }
                        },
                    );
                }
            }

            // Silent background hot-update (data/ index + release version check + env refresh)
            {
                let app_sync = app.handle().clone();
                let base_sync = asset_base;
                let mat_sync = Arc::clone(&matcher);
                let dir_sync = Arc::clone(&active_data_dir);
                let status_sync = Arc::clone(&sync_status);
                let app_upd_sync = Arc::clone(&app_update_status);
                let env_sync = Arc::clone(&env_report);
                std::thread::spawn(move || {
                    if !need_immediate_sync {
                        std::thread::sleep(Duration::from_millis(1500));
                    }
                    run_data_sync_once(&app_sync, &base_sync, &mat_sync, &dir_sync, &status_sync);
                    run_app_update_check_once(&app_sync, &base_sync, &app_upd_sync);
                    let rep = run_env_check_once(&app_sync, &base_sync, &mat_sync, &dir_sync, &env_sync);
                    log_line(&format!(
                        "Background environment check: all_ok={} missing={}",
                        rep.all_ok, rep.missing_count
                    ));
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
