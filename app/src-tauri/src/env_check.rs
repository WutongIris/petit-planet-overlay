use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MB_ERR_INVALID_CHARS};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::IsUserAnAdmin;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_TOPMOST, MB_YESNO,
};

use crate::assets::REQUIRED_INDEX_FILES;
use crate::log_line;
use crate::ocr::WinOcr;
use crate::updater::http_get_bytes;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WEBVIEW2_CLIENT_GUID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const WEBVIEW2_BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
const OCR_CAPABILITY_NAME: &str = "Language.OCR~~~zh-CN~0.0.1.0";

#[derive(Debug, Clone, Serialize)]
pub struct EnvCheckItem {
    pub id: String,
    pub name: String,
    pub ok: bool,
    pub status: String,
    pub detail: String,
    pub can_repair: bool,
    pub repair_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvCheckReport {
    pub all_ok: bool,
    pub missing_count: usize,
    pub checked_at_ms: u64,
    pub items: Vec<EnvCheckItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvRepairResult {
    pub id: String,
    pub ok: bool,
    pub message: String,
    pub report: EnvCheckReport,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn decode_console_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.trim().to_string();
    }
    unsafe {
        let needed = MultiByteToWideChar(
            CP_ACP,
            MB_ERR_INVALID_CHARS,
            bytes,
            None,
        );
        if needed > 0 {
            let mut wbuf = vec![0u16; needed as usize];
            let written = MultiByteToWideChar(
                CP_ACP,
                MB_ERR_INVALID_CHARS,
                bytes,
                Some(&mut wbuf),
            );
            if written > 0 {
                return String::from_utf16_lossy(&wbuf[..written as usize])
                    .trim()
                    .to_string();
            }
        }
        // Retry without strict invalid-char flag so partial ANSI sequences still render cleanly
        let needed_lenient = MultiByteToWideChar(CP_ACP, Default::default(), bytes, None);
        if needed_lenient > 0 {
            let mut wbuf = vec![0u16; needed_lenient as usize];
            let written = MultiByteToWideChar(
                CP_ACP,
                Default::default(),
                bytes,
                Some(&mut wbuf),
            );
            if written > 0 {
                return String::from_utf16_lossy(&wbuf[..written as usize])
                    .trim()
                    .to_string();
            }
        }
    }
    String::from_utf8_lossy(bytes).trim().to_string()
}

fn read_registry_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = to_wide_null(subkey);
    let val_w = to_wide_null(value_name);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root, PCWSTR(subkey_w.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut reg_type = REG_VALUE_TYPE(0);
        let mut size_bytes: u32 = 0;
        let query_len = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut reg_type),
            None,
            Some(&mut size_bytes),
        );
        if query_len.is_err() || size_bytes < 2 || reg_type != REG_SZ {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; size_bytes as usize];
        let query_data = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr()),
            Some(&mut size_bytes),
        );
        let _ = RegCloseKey(hkey);
        if query_data.is_err() {
            return None;
        }
        let u16_slice: Vec<u16> = buf[..size_bytes as usize]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&ch| ch != 0)
            .collect();
        let text = String::from_utf16_lossy(&u16_slice).trim().to_string();
        if text.is_empty() || text == "0.0.0.0" {
            None
        } else {
            Some(text)
        }
    }
}

pub fn detect_webview2_version() -> Option<String> {
    let wow64_path = format!(r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_CLIENT_GUID}");
    let native_path = format!(r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_CLIENT_GUID}");
    let user_path = format!(r"Software\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_CLIENT_GUID}");

    read_registry_string(HKEY_LOCAL_MACHINE, &wow64_path, "pv")
        .or_else(|| read_registry_string(HKEY_LOCAL_MACHINE, &native_path, "pv"))
        .or_else(|| read_registry_string(HKEY_CURRENT_USER, &user_path, "pv"))
}

pub fn check_ocr_ready() -> Result<(), String> {
    std::thread::spawn(|| unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res = {
            let engine = WinOcr::new();
            engine.map(|_| ())
        };
        if hr.is_ok() {
            CoUninitialize();
        }
        res
    })
    .join()
    .map_err(|_| "OCR 检测线程异常退出".to_string())?
}

pub fn install_webview2_runtime() -> Result<String, String> {
    if let Some(ver) = detect_webview2_version() {
        return Ok(format!("WebView2 运行时已就绪（v{ver}）"));
    }
    log_line("Downloading MicrosoftEdgeWebview2Setup.exe...");
    let bytes = http_get_bytes(WEBVIEW2_BOOTSTRAPPER_URL, 30_000)
        .map_err(|e| format!("下载 WebView2 安装器失败：{e}"))?;
    if bytes.len() < 100_000 {
        return Err("下载的 WebView2 安装器体积异常，请检查网络或代理".to_string());
    }

    let setup_path = std::env::temp_dir().join("PetitPlanet_MicrosoftEdgeWebview2Setup.exe");
    std::fs::write(&setup_path, &bytes)
        .map_err(|e| format!("写入临时安装器失败：{e}"))?;

    let status = Command::new(&setup_path)
        .args(["/silent", "/install"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = std::fs::remove_file(&setup_path);

    let exit = status.map_err(|e| format!("启动 WebView2 安装器失败：{e}"))?;
    if !exit.success() {
        return Err(format!("WebView2 安装程序返回错误码 {:?}", exit.code()));
    }
    if let Some(ver) = detect_webview2_version() {
        Ok(format!("WebView2 运行时安装成功（v{ver}）"))
    } else {
        Err("安装程序已结束，但仍未检测到 WebView2 注册表项，请手动安装后再试".to_string())
    }
}

/// Check WebView2 before Tauri builds its window so users on stripped Windows 10 get guided setup.
pub fn ensure_webview2_before_tauri() {
    if detect_webview2_version().is_some() {
        return;
    }
    log_line("WebView2 runtime not found before Tauri startup");
    let title_w = to_wide_null("星布谷地博物志 悬浮窗 - 缺少运行环境");
    let body_w = to_wide_null(
        "未检测到 Microsoft Edge WebView2 运行时，界面暂时无法显示。\n\n是否立即自动下载并静默安装微软官方 WebView2 组件（约 2 MB）？",
    );
    let choice = unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(body_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_TOPMOST,
        )
    };
    if choice != IDYES {
        return;
    }
    match install_webview2_runtime() {
        Ok(msg) => {
            log_line(&msg);
            let ok_title = to_wide_null("WebView2 安装完成");
            let ok_body = to_wide_null(&format!("{msg}\n\n即将启动悬浮窗程序。"));
            unsafe {
                let _ = MessageBoxW(
                    HWND::default(),
                    PCWSTR(ok_body.as_ptr()),
                    PCWSTR(ok_title.as_ptr()),
                    MB_ICONINFORMATION | MB_TOPMOST,
                );
            }
        }
        Err(err) => {
            log_line(&format!("Pre-Tauri WebView2 install failed: {err}"));
            let err_title = to_wide_null("WebView2 自动安装失败");
            let err_body = to_wide_null(&format!(
                "{err}\n\n可前往微软官网手动下载「Evergreen Bootstrapper」后再打开本程序。"
            ));
            unsafe {
                let _ = MessageBoxW(
                    HWND::default(),
                    PCWSTR(err_body.as_ptr()),
                    PCWSTR(err_title.as_ptr()),
                    MB_ICONERROR | MB_TOPMOST,
                );
            }
        }
    }
}

fn summarize_ocr_install_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("0x800f0954") || lower.contains("0x800f081f") {
        return "系统无法从微软更新源拉取 OCR 包（错误码 0x800f0954/0x800f081f，常见于 WSUS 组策略拦截或精简版系统移除更新源）".to_string();
    }
    if lower.contains("1058") || lower.contains("0x80070422") {
        return "Windows Update 服务（wuauserv）被禁用，请先在「服务」中启用后重试".to_string();
    }
    if lower.contains("740") || lower.contains("access") || lower.contains("拒绝访问") {
        return "权限不足，请右键以管理员身份运行悬浮窗后再点击自动安装".to_string();
    }
    let trimmed = raw.lines().filter(|l| !l.trim().is_empty()).take(3).collect::<Vec<_>>().join(" | ");
    if trimmed.is_empty() {
        "安装命令执行失败，请检查网络连接与 Windows Update 服务状态".to_string()
    } else {
        trimmed
    }
}

pub fn install_chinese_ocr() -> Result<String, String> {
    if check_ocr_ready().is_ok() {
        return Ok("系统简体中文 OCR 组件已就绪，无需重复安装".to_string());
    }
    log_line("Starting automated Chinese OCR capability deployment...");

    let dism_out = Command::new("dism.exe")
        .args([
            "/Online",
            "/Add-Capability",
            &format!("/CapabilityName:{OCR_CAPABILITY_NAME}"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let combined_msg = match dism_out {
        Ok(out) => {
            let stdout_s = decode_console_bytes(&out.stdout);
            let stderr_s = decode_console_bytes(&out.stderr);
            if out.status.success() {
                format!("{stdout_s}\n{stderr_s}")
            } else {
                let err_txt = if stderr_s.is_empty() { stdout_s } else { format!("{stdout_s}\n{stderr_s}") };
                return Err(summarize_ocr_install_error(&err_txt));
            }
        }
        Err(dism_err) => {
            log_line(&format!("dism.exe launch failed ({dism_err}), trying PowerShell Add-WindowsCapability..."));
            let ps_out = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &format!("Add-WindowsCapability -Online -Name '{OCR_CAPABILITY_NAME}' | Out-String"),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("无法启动 PowerShell / DISM：{e}"))?;
            let stdout_s = decode_console_bytes(&ps_out.stdout);
            let stderr_s = decode_console_bytes(&ps_out.stderr);
            if !ps_out.status.success() {
                let err_txt = if stderr_s.is_empty() { stdout_s } else { format!("{stdout_s}\n{stderr_s}") };
                return Err(summarize_ocr_install_error(&err_txt));
            }
            stdout_s
        }
    };

    log_line(&format!("OCR deploy output: {}", combined_msg.replace('\n', " | ")));
    if check_ocr_ready().is_ok() {
        Ok("简体中文 OCR 组件安装成功，可直接按下快捷键开始识别".to_string())
    } else {
        Err("安装命令已完成但暂未加载出 zh-Hans-CN 引擎（部分系统需要重启程序或重启电脑生效）".to_string())
    }
}

pub fn run_environment_checks(
    asset_base: &str,
    data_dir: &Path,
    matcher_ready: bool,
    probe_runtime: bool,
) -> EnvCheckReport {
    let mut items = Vec::with_capacity(5);

    // 1. Windows Chinese OCR (zh-Hans-CN)
    if probe_runtime {
        match check_ocr_ready() {
            Ok(()) => items.push(EnvCheckItem {
                id: "ocr".to_string(),
                name: "简体中文 OCR".to_string(),
                ok: true,
                status: "已就绪".to_string(),
                detail: "Windows zh-Hans-CN 光学字符识别引擎可用".to_string(),
                can_repair: false,
                repair_label: String::new(),
            }),
            Err(err) => items.push(EnvCheckItem {
                id: "ocr".to_string(),
                name: "简体中文 OCR".to_string(),
                ok: false,
                status: "未启用".to_string(),
                detail: format!("缺少系统中文 OCR 组件（{err}）"),
                can_repair: true,
                repair_label: "自动安装".to_string(),
            }),
        }
    } else {
        items.push(EnvCheckItem {
            id: "ocr".to_string(),
            name: "简体中文 OCR".to_string(),
            ok: true,
            status: "待检测".to_string(),
            detail: "启动后后台检测 zh-Hans-CN 组件".to_string(),
            can_repair: false,
            repair_label: String::new(),
        });
    }

    // 2. WebView2 Runtime
    match detect_webview2_version() {
        Some(ver) => items.push(EnvCheckItem {
            id: "webview2".to_string(),
            name: "WebView2 运行时".to_string(),
            ok: true,
            status: format!("v{ver}"),
            detail: "桌面浮窗渲染内核正常".to_string(),
            can_repair: false,
            repair_label: String::new(),
        }),
        None => items.push(EnvCheckItem {
            id: "webview2".to_string(),
            name: "WebView2 运行时".to_string(),
            ok: false,
            status: "未检测到".to_string(),
            detail: "未在注册表找到 Evergreen WebView2 运行时".to_string(),
            can_repair: true,
            repair_label: "自动安装".to_string(),
        }),
    }

    // 3. Local Matcher Data Files
    let missing_files: Vec<&str> = REQUIRED_INDEX_FILES
        .iter()
        .copied()
        .filter(|f| !data_dir.join(f).is_file())
        .collect();
    if matcher_ready && missing_files.is_empty() {
        items.push(EnvCheckItem {
            id: "data".to_string(),
            name: "本地识别索引".to_string(),
            ok: true,
            status: "已就绪".to_string(),
            detail: format!("4 项索引完整（{}）", data_dir.display()),
            can_repair: false,
            repair_label: String::new(),
        });
    } else {
        let detail = if missing_files.is_empty() {
            "索引正在初始化或加载失败，可点右侧重试下载".to_string()
        } else {
            format!("缺少索引文件：{}", missing_files.join(", "))
        };
        items.push(EnvCheckItem {
            id: "data".to_string(),
            name: "本地识别索引".to_string(),
            ok: false,
            status: "待同步".to_string(),
            detail,
            can_repair: true,
            repair_label: "自动下载".to_string(),
        });
    }

    // 4. Online Wiki Connectivity
    let base = asset_base.trim().trim_end_matches('/');
    if probe_runtime {
        let probe_url = format!("{base}/overlay-release/latest.json");
        match http_get_bytes(&probe_url, 4_000) {
            Ok(_) => items.push(EnvCheckItem {
                id: "network".to_string(),
                name: "图鉴服务连通性".to_string(),
                ok: true,
                status: "正常".to_string(),
                detail: format!("可正常访问 {base}"),
                can_repair: false,
                repair_label: String::new(),
            }),
            Err(err) => items.push(EnvCheckItem {
                id: "network".to_string(),
                name: "图鉴服务连通性".to_string(),
                ok: false,
                status: "连接异常".to_string(),
                detail: format!("无法访问 {base}（{err}），请检查网络或代理"),
                can_repair: false,
                repair_label: String::new(),
            }),
        }
    } else {
        items.push(EnvCheckItem {
            id: "network".to_string(),
            name: "图鉴服务连通性".to_string(),
            ok: true,
            status: "待探测".to_string(),
            detail: format!("启动后后台检测 {base}"),
            can_repair: false,
            repair_label: String::new(),
        });
    }

    // 5. UAC Elevation Status
    let is_admin = unsafe { IsUserAnAdmin().as_bool() };
    items.push(EnvCheckItem {
        id: "admin".to_string(),
        name: "管理员运行权限".to_string(),
        ok: is_admin,
        status: if is_admin { "已提权".to_string() } else { "标准权限".to_string() },
        detail: if is_admin {
            "支持在高权限游戏窗口上响应热键与置顶".to_string()
        } else {
            "建议右键「以管理员身份运行」，以免被高权限游戏拦截热键".to_string()
        },
        can_repair: false,
        repair_label: String::new(),
    });

    let missing_count = items.iter().filter(|i| !i.ok).count();
    let checked_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    EnvCheckReport {
        all_ok: missing_count == 0,
        missing_count,
        checked_at_ms,
        items,
    }
}
