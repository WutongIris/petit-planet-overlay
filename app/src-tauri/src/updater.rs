use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

use crate::assets::{hot_update_data_dir, REQUIRED_INDEX_FILES};
use crate::matcher::WikiMatcher;

const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;
static SYNC_GUARD: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ManifestFileEntry {
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OverlayDataManifest {
    pub schema_version: u32,
    pub version: String,
    #[serde(default)]
    pub generated_at: String,
    pub files: HashMap<String, ManifestFileEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DataSyncStatus {
    pub state: String,
    pub message: String,
    pub local_version: Option<String>,
    pub remote_version: Option<String>,
    pub updated_files: Vec<String>,
    pub data_dir: String,
    pub error: Option<String>,
}

impl DataSyncStatus {
    pub fn initial(data_dir: &Path) -> Self {
        let local_version = read_local_manifest_version(data_dir);
        let message = match &local_version {
            Some(v) => format!("当前索引版本 v{v}"),
            None => "使用随包基础识别索引".to_string(),
        };
        Self {
            state: "idle".to_string(),
            message,
            local_version,
            remote_version: None,
            updated_files: Vec::new(),
            data_dir: data_dir.display().to_string(),
            error: None,
        }
    }
}

pub fn read_local_manifest_version(dir: &Path) -> Option<String> {
    let manifest_path = dir.join("manifest.json");
    let raw = fs::read_to_string(manifest_path).ok()?;
    let parsed: OverlayDataManifest = serde_json::from_str(&raw).ok()?;
    if parsed.version.trim().is_empty() {
        None
    } else {
        Some(parsed.version)
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn file_sha256_matches(path: &Path, expected_hex: &str, expected_size: u64) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() != expected_size {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    sha256_hex(&bytes).eq_ignore_ascii_case(expected_hex.trim())
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedHttpUrl {
    https: bool,
    host: String,
    port: u16,
    path: String,
}

fn parse_http_url(url: &str) -> Result<ParsedHttpUrl, String> {
    let trimmed = url.trim();
    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!("Unsupported URL scheme: {trimmed}"));
    };

    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };

    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let parsed_port = p
            .parse::<u16>()
            .map_err(|_| format!("Invalid port in URL: {authority}"))?;
        (h.to_string(), parsed_port)
    } else {
        (authority.to_string(), if https { 443 } else { 80 })
    };

    if host.is_empty() {
        return Err("Empty host in URL".to_string());
    }

    Ok(ParsedHttpUrl {
        https,
        host,
        port,
        path: path.to_string(),
    })
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct HInternetGuard(*mut c_void);

impl Drop for HInternetGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub fn http_get_bytes(url: &str, timeout_ms: i32) -> Result<Vec<u8>, String> {
    let parsed = parse_http_url(url)?;
    let ua_w = to_wide_null("PetitPlanetWikiOverlay/0.3");
    let host_w = to_wide_null(&parsed.host);
    let verb_w = to_wide_null("GET");
    let path_w = to_wide_null(&parsed.path);

    unsafe {
        let session_raw = WinHttpOpen(
            PCWSTR(ua_w.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session_raw.is_null() {
            return Err("WinHttpOpen failed".to_string());
        }
        let _session = HInternetGuard(session_raw);
        let _ = WinHttpSetTimeouts(session_raw, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let conn_raw = WinHttpConnect(session_raw, PCWSTR(host_w.as_ptr()), parsed.port, 0);
        if conn_raw.is_null() {
            return Err(format!("WinHttpConnect failed for {}", parsed.host));
        }
        let _conn = HInternetGuard(conn_raw);

        let flags = if parsed.https {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req_raw = WinHttpOpenRequest(
            conn_raw,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if req_raw.is_null() {
            return Err("WinHttpOpenRequest failed".to_string());
        }
        let _req = HInternetGuard(req_raw);

        WinHttpSendRequest(req_raw, None, None, 0, 0, 0)
            .map_err(|e| format!("WinHttpSendRequest failed: {e}"))?;
        WinHttpReceiveResponse(req_raw, std::ptr::null_mut())
            .map_err(|e| format!("WinHttpReceiveResponse failed: {e}"))?;

        let mut status_code: u32 = 0;
        let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req_raw,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast::<c_void>()),
            &mut status_size,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("WinHttpQueryHeaders failed: {e}"))?;

        if status_code != 200 {
            return Err(format!("HTTP {status_code} for {}", parsed.path));
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(req_raw, &mut avail)
                .map_err(|e| format!("WinHttpQueryDataAvailable failed: {e}"))?;
            if avail == 0 {
                break;
            }
            if body.len().saturating_add(avail as usize) > MAX_DOWNLOAD_BYTES {
                return Err("Response exceeded maximum download size".to_string());
            }

            let mut buf = vec![0u8; avail as usize];
            let mut read_len: u32 = 0;
            WinHttpReadData(req_raw, buf.as_mut_ptr().cast::<c_void>(), avail, &mut read_len)
                .map_err(|e| format!("WinHttpReadData failed: {e}"))?;
            if read_len == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read_len as usize]);
        }

        Ok(body)
    }
}

pub type SyncPlanAction<'a> = (&'static str, &'a ManifestFileEntry, Option<PathBuf>);

/// Evaluate which files from `manifest` need downloading into `hot_dir`,
/// checking `hot_dir` and `fallback_dir` for matching SHA-256 digests.
pub fn plan_sync_actions<'a>(
    manifest: &'a OverlayDataManifest,
    hot_dir: &Path,
    fallback_dir: &Path,
) -> Result<Vec<SyncPlanAction<'a>>, String> {
    let mut actions = Vec::new();
    for &fname in REQUIRED_INDEX_FILES {
        let entry = manifest
            .files
            .get(fname)
            .ok_or_else(|| format!("Manifest missing required entry: {fname}"))?;
        let hot_path = hot_dir.join(fname);
        if file_sha256_matches(&hot_path, &entry.sha256, entry.size) {
            actions.push((fname, entry, Some(hot_path)));
            continue;
        }
        let fb_path = fallback_dir.join(fname);
        if fb_path != hot_path && file_sha256_matches(&fb_path, &entry.sha256, entry.size) {
            actions.push((fname, entry, Some(fb_path)));
            continue;
        }
        actions.push((fname, entry, None));
    }
    Ok(actions)
}

/// Check `${asset_base}/overlay-data/manifest.json` and hot-update any changed index files into
/// `%LOCALAPPDATA%\PetitPlanetWiki\data`, validating by constructing a fresh `WikiMatcher`.
pub fn sync_overlay_data(
    asset_base: &str,
    active_data_dir: &Path,
) -> (DataSyncStatus, Option<WikiMatcher>, PathBuf) {
    let _lock = SYNC_GUARD.lock().ok();
    let hot_dir = hot_update_data_dir();
    let local_version = read_local_manifest_version(&hot_dir)
        .or_else(|| read_local_manifest_version(active_data_dir));

    let make_err = |msg: String| {
        (
            DataSyncStatus {
                state: "error".to_string(),
                message: "检查索引热更失败，继续使用本地索引".to_string(),
                local_version: local_version.clone(),
                remote_version: None,
                updated_files: Vec::new(),
                data_dir: active_data_dir.display().to_string(),
                error: Some(msg),
            },
            None,
            active_data_dir.to_path_buf(),
        )
    };

    if std::env::var("PETIT_WIKI_DISABLE_DATA_UPDATE").ok().as_deref() == Some("1") {
        return (
            DataSyncStatus {
                state: "up_to_date".to_string(),
                message: "已禁用在线索引热更".to_string(),
                local_version,
                remote_version: None,
                updated_files: Vec::new(),
                data_dir: active_data_dir.display().to_string(),
                error: None,
            },
            None,
            active_data_dir.to_path_buf(),
        );
    }

    let base = asset_base.trim().trim_end_matches('/');
    if base.is_empty() {
        return make_err("Empty asset_base URL".to_string());
    }

    let manifest_url = format!("{base}/overlay-data/manifest.json");
    let manifest_bytes = match http_get_bytes(&manifest_url, 10_000) {
        Ok(b) => b,
        Err(e) => return make_err(e),
    };
    let manifest: OverlayDataManifest = match serde_json::from_slice(&manifest_bytes) {
        Ok(m) => m,
        Err(e) => return make_err(format!("Invalid manifest.json: {e}")),
    };

    let actions = match plan_sync_actions(&manifest, &hot_dir, active_data_dir) {
        Ok(a) => a,
        Err(e) => return make_err(e),
    };

    let all_in_hot_dir = actions
        .iter()
        .all(|(fname, _, src)| matches!(src, Some(p) if p == &hot_dir.join(fname)));
    if all_in_hot_dir {
        let _ = fs::write(hot_dir.join("manifest.json"), &manifest_bytes);
        return (
            DataSyncStatus {
                state: "up_to_date".to_string(),
                message: format!("识别索引已是最新 (v{})", manifest.version),
                local_version: Some(manifest.version.clone()),
                remote_version: Some(manifest.version),
                updated_files: Vec::new(),
                data_dir: hot_dir.display().to_string(),
                error: None,
            },
            None,
            hot_dir,
        );
    }

    let staging_dir = hot_dir.join(".staging");
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    if let Err(e) = fs::create_dir_all(&staging_dir) {
        return make_err(format!("Failed creating staging dir: {e}"));
    }

    let mut downloaded_names = Vec::new();
    for (fname, entry, local_src) in &actions {
        let staged_path = staging_dir.join(fname);
        if let Some(src_path) = local_src {
            if let Err(e) = fs::copy(src_path, &staged_path) {
                let _ = fs::remove_dir_all(&staging_dir);
                return make_err(format!("Copy {fname} to staging failed: {e}"));
            }
        } else {
            let file_url = format!("{base}/overlay-data/{fname}");
            let bytes = match http_get_bytes(&file_url, 30_000) {
                Ok(b) => b,
                Err(e) => {
                    let _ = fs::remove_dir_all(&staging_dir);
                    return make_err(format!("Download {fname} failed: {e}"));
                }
            };
            if bytes.len() as u64 != entry.size {
                let _ = fs::remove_dir_all(&staging_dir);
                return make_err(format!(
                    "Size mismatch for {fname}: expected {}, got {}",
                    entry.size,
                    bytes.len()
                ));
            }
            let got_sha = sha256_hex(&bytes);
            if !got_sha.eq_ignore_ascii_case(entry.sha256.trim()) {
                let _ = fs::remove_dir_all(&staging_dir);
                return make_err(format!(
                    "SHA-256 mismatch for {fname}: expected {}, got {got_sha}",
                    entry.sha256
                ));
            }
            if let Err(e) = fs::write(&staged_path, &bytes) {
                let _ = fs::remove_dir_all(&staging_dir);
                return make_err(format!("Write staged {fname} failed: {e}"));
            }
            downloaded_names.push((*fname).to_string());
        }
    }

    let new_matcher = match WikiMatcher::load_from_dir(&staging_dir) {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return make_err(format!("Staged index failed validation: {e}"));
        }
    };

    if let Err(e) = fs::create_dir_all(&hot_dir) {
        let _ = fs::remove_dir_all(&staging_dir);
        return make_err(format!("Failed creating hot data dir: {e}"));
    }
    for (fname, _, _) in &actions {
        let staged_path = staging_dir.join(fname);
        let dst_path = hot_dir.join(fname);
        if let Err(e) = fs::copy(&staged_path, &dst_path) {
            let _ = fs::remove_dir_all(&staging_dir);
            return make_err(format!("Promote {fname} failed: {e}"));
        }
    }
    let _ = fs::write(hot_dir.join("manifest.json"), &manifest_bytes);
    let _ = fs::remove_dir_all(&staging_dir);

    let msg = if downloaded_names.is_empty() {
        format!("已切换至本地热更目录 (v{})", manifest.version)
    } else {
        format!(
            "已热更 {} 项索引 (v{})",
            downloaded_names.len(),
            manifest.version
        )
    };

    (
        DataSyncStatus {
            state: "updated".to_string(),
            message: msg,
            local_version: Some(manifest.version.clone()),
            remote_version: Some(manifest.version),
            updated_files: downloaded_names,
            data_dir: hot_dir.display().to_string(),
            error: None,
        },
        Some(new_matcher),
        hot_dir,
    )
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OverlayReleaseManifest {
    pub schema_version: u32,
    pub version: String,
    #[serde(default)]
    pub asset_name: String,
    pub download_url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppUpdateStatus {
    pub state: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub size: Option<u64>,
    pub notes: Option<String>,
    pub message: String,
    pub error: Option<String>,
}

impl AppUpdateStatus {
    pub fn initial(current_version: &str) -> Self {
        Self {
            state: "idle".to_string(),
            current_version: current_version.to_string(),
            latest_version: None,
            has_update: false,
            download_url: None,
            asset_name: None,
            size: None,
            notes: None,
            message: format!("当前程序版本 v{current_version}"),
            error: None,
        }
    }
}

pub fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let main_part = clean.split(['-', '+']).next()?.trim();
    if main_part.is_empty() {
        return None;
    }
    let mut parts = main_part.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver_tuple(remote), parse_semver_tuple(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

/// Check `${asset_base}/overlay-release/latest.json` for a newer overlay binary release.
pub fn check_app_release_update(asset_base: &str, current_version: &str) -> AppUpdateStatus {
    if std::env::var("PETIT_WIKI_DISABLE_DATA_UPDATE").ok().as_deref() == Some("1") {
        return AppUpdateStatus {
            state: "up_to_date".to_string(),
            current_version: current_version.to_string(),
            latest_version: None,
            has_update: false,
            download_url: None,
            asset_name: None,
            size: None,
            notes: None,
            message: format!("当前程序版本 v{current_version}（已禁用联网检查）"),
            error: None,
        };
    }

    let base = asset_base.trim().trim_end_matches('/');
    if base.is_empty() {
        return AppUpdateStatus {
            state: "error".to_string(),
            current_version: current_version.to_string(),
            latest_version: None,
            has_update: false,
            download_url: None,
            asset_name: None,
            size: None,
            notes: None,
            message: format!("当前程序版本 v{current_version}"),
            error: Some("Empty asset_base URL".to_string()),
        };
    }

    let url = format!("{base}/overlay-release/latest.json");
    let raw = match http_get_bytes(&url, 8_000) {
        Ok(b) => b,
        Err(e) => {
            return AppUpdateStatus {
                state: "error".to_string(),
                current_version: current_version.to_string(),
                latest_version: None,
                has_update: false,
                download_url: None,
                asset_name: None,
                size: None,
                notes: None,
                message: format!("当前程序版本 v{current_version}（版本检查暂不可用）"),
                error: Some(e),
            };
        }
    };

    let manifest: OverlayReleaseManifest = match serde_json::from_slice(&raw) {
        Ok(m) => m,
        Err(e) => {
            return AppUpdateStatus {
                state: "error".to_string(),
                current_version: current_version.to_string(),
                latest_version: None,
                has_update: false,
                download_url: None,
                asset_name: None,
                size: None,
                notes: None,
                message: format!("当前程序版本 v{current_version}"),
                error: Some(format!("Invalid latest.json: {e}")),
            };
        }
    };

    let remote_ver = manifest.version.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_version(&remote_ver, current_version);
    let safe_url = if manifest.download_url.starts_with("https://")
        || manifest.download_url.starts_with("http://")
    {
        Some(manifest.download_url)
    } else {
        None
    };

    let message = if has_update {
        format!("发现新版本 v{remote_ver}（当前 v{current_version}）")
    } else {
        format!("当前已是最新程序版本 v{current_version}")
    };

    AppUpdateStatus {
        state: if has_update { "available" } else { "up_to_date" }.to_string(),
        current_version: current_version.to_string(),
        latest_version: Some(remote_ver),
        has_update,
        download_url: if has_update { safe_url } else { None },
        asset_name: if has_update && !manifest.asset_name.is_empty() {
            Some(manifest.asset_name)
        } else {
            None
        },
        size: if has_update && manifest.size > 0 {
            Some(manifest.size)
        } else {
            None
        },
        notes: if has_update && !manifest.notes.trim().is_empty() {
            Some(manifest.notes)
        } else {
            None
        },
        message,
        error: None,
    }
}
