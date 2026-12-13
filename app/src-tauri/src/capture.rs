use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    GetDC, GetDIBits, GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HDC, HBITMAP, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS, PW_CLIENTONLY};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible,
};

const PW_RENDERFULLCONTENT_FLAG: u32 = 2;

#[derive(Debug, Clone, Copy)]
pub struct RectPx {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionAnchor {
    TopLeft,
    MiddleLeft,
    MiddleRight,
    BottomLeft,
    BottomCenter,
}

pub fn map_norm_rect_for_size(w: u32, h: u32, anchor: RegionAnchor, rect: [f32; 4]) -> [f32; 4] {
    if w == 0 || h == 0 {
        return rect;
    }
    const REF_ASPECT: f32 = 16.0 / 9.0;
    let aspect = (w as f32) / (h as f32);
    let [mut nx0, mut ny0, mut nx1, mut ny1] = rect;

    if aspect < 1.72 {
        let v_scale = (REF_ASPECT / aspect).clamp(1.0, 1.6);
        let map_y = |y: f32| match anchor {
            RegionAnchor::TopLeft => y / v_scale,
            RegionAnchor::MiddleLeft | RegionAnchor::MiddleRight => 0.5 + (y - 0.5) / v_scale,
            RegionAnchor::BottomLeft | RegionAnchor::BottomCenter => 1.0 - (1.0 - y) / v_scale,
        };
        ny0 = map_y(ny0).clamp(0.0, 1.0);
        ny1 = map_y(ny1).clamp(0.0, 1.0);
    } else if aspect > 1.83 {
        let h_scale = (aspect / REF_ASPECT).clamp(1.0, 2.2);
        let map_x = |x: f32| match anchor {
            RegionAnchor::TopLeft | RegionAnchor::MiddleLeft | RegionAnchor::BottomLeft => {
                x / h_scale
            }
            RegionAnchor::BottomCenter => 0.5 + (x - 0.5) / h_scale,
            RegionAnchor::MiddleRight => 1.0 - (1.0 - x) / h_scale,
        };
        nx0 = map_x(nx0).clamp(0.0, 1.0);
        nx1 = map_x(nx1).clamp(0.0, 1.0);
    }

    [nx0, ny0, nx1, ny1]
}

#[derive(Debug, Clone)]
pub struct CaptureFrame {
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub client_rect: RectPx,
    pub monitor: RectPx,
    /// Client-normalized bounds `[nx0, ny0, nx1, ny1]` covered by `bgra`.
    pub origin_norm: [f32; 4],
}

fn is_cream_px(r: u8, g: u8, b: u8) -> bool {
    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;
    ri > 208 && gi > 200 && bi > 178 && (ri - gi).abs() <= 22 && (ri - bi) >= 8
}

fn is_teal_banner_px(r: u8, g: u8, b: u8) -> bool {
    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;
    ri < 118 && gi > 152 && bi > 138 && (gi - ri) >= 48
}

fn is_orange_header_px(r: u8, g: u8, b: u8) -> bool {
    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;
    ri > 155 && (95..=185).contains(&gi) && bi < 90 && (ri - bi) >= 85
}

fn is_yellow_circle_px(r: u8, g: u8, b: u8) -> bool {
    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;
    ri > 185 && gi > 140 && bi < 95 && (ri - bi) > 100
}

fn is_slot_dark_charcoal_px(r: u8, g: u8, b: u8) -> bool {
    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;
    (40..=82).contains(&ri) && (38..=78).contains(&gi) && (38..=78).contains(&bi) && (ri - bi).abs() <= 14
}

fn is_slot_flame_px(r: u8, g: u8, b: u8) -> bool {
    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;
    ri >= 135 && gi >= 125 && (ri - bi) >= 6
}

fn is_slot_bright_rim_px(r: u8, g: u8, b: u8) -> bool {
    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;
    ri >= 195 && gi >= 188 && bi >= 165 && (ri - bi).abs() <= 45
}

impl CaptureFrame {
    /// Crop a sub-region expressed in full-client normalized coordinates `[0..1]`.
    pub fn sub_crop_norm(&self, nx0: f32, ny0: f32, nx1: f32, ny1: f32) -> (Vec<u8>, u32, u32) {
        let [ox0, oy0, ox1, oy1] = self.origin_norm;
        let ow = (ox1 - ox0).max(0.001);
        let oh = (oy1 - oy0).max(0.001);
        let rx0 = ((nx0 - ox0) / ow).clamp(0.0, 1.0);
        let rx1 = ((nx1 - ox0) / ow).clamp(0.0, 1.0);
        let ry0 = ((ny0 - oy0) / oh).clamp(0.0, 1.0);
        let ry1 = ((ny1 - oy0) / oh).clamp(0.0, 1.0);

        let x0 = ((self.width as f32) * rx0).floor() as u32;
        let x1 = (((self.width as f32) * rx1).ceil() as u32).min(self.width);
        let y0 = ((self.height as f32) * ry0).floor() as u32;
        let y1 = (((self.height as f32) * ry1).ceil() as u32).min(self.height);

        let cw = x1.saturating_sub(x0).max(1);
        let ch = y1.saturating_sub(y0).max(1);
        let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
        for row in 0..ch {
            let src_off = (((y0 + row) * self.width + x0) as usize) * 4;
            let dst_off = (row * cw) as usize * 4;
            let len = (cw as usize) * 4;
            if src_off + len <= self.bgra.len() {
                out[dst_off..dst_off + len].copy_from_slice(&self.bgra[src_off..src_off + len]);
            }
        }
        (out, cw, ch)
    }

    pub fn region_ratio<F>(&self, nx0: f32, ny0: f32, nx1: f32, ny1: f32, pred: F) -> f32
    where
        F: Fn(u8, u8, u8) -> bool,
    {
        let [ox0, oy0, ox1, oy1] = self.origin_norm;
        let ow = (ox1 - ox0).max(0.001);
        let oh = (oy1 - oy0).max(0.001);
        let rx0 = ((nx0 - ox0) / ow).clamp(0.0, 1.0);
        let rx1 = ((nx1 - ox0) / ow).clamp(0.0, 1.0);
        let ry0 = ((ny0 - oy0) / oh).clamp(0.0, 1.0);
        let ry1 = ((ny1 - oy0) / oh).clamp(0.0, 1.0);

        let x0 = ((self.width as f32) * rx0).floor() as u32;
        let x1 = (((self.width as f32) * rx1).ceil() as u32).min(self.width);
        let y0 = ((self.height as f32) * ry0).floor() as u32;
        let y1 = (((self.height as f32) * ry1).ceil() as u32).min(self.height);
        if x1 <= x0 || y1 <= y0 {
            return 0.0;
        }
        let step_x = ((x1 - x0) / 20).max(1);
        let step_y = ((y1 - y0) / 16).max(1);
        let mut total = 0u32;
        let mut hit = 0u32;
        let mut y = y0;
        while y < y1 {
            let mut x = x0;
            while x < x1 {
                let idx = ((y * self.width + x) as usize) * 4;
                if idx + 3 < self.bgra.len() {
                    total += 1;
                    if pred(self.bgra[idx + 2], self.bgra[idx + 1], self.bgra[idx]) {
                        hit += 1;
                    }
                }
                x += step_x;
            }
            y += step_y;
        }
        if total == 0 {
            0.0
        } else {
            (hit as f32) / (total as f32)
        }
    }

    pub fn sub_crop_anchored(&self, anchor: RegionAnchor, rect: [f32; 4]) -> (Vec<u8>, u32, u32) {
        let [nx0, ny0, nx1, ny1] = map_norm_rect_for_size(self.width, self.height, anchor, rect);
        self.sub_crop_norm(nx0, ny0, nx1, ny1)
    }

    pub fn region_ratio_anchored<F>(&self, anchor: RegionAnchor, rect: [f32; 4], pred: F) -> f32
    where
        F: Fn(u8, u8, u8) -> bool,
    {
        let [nx0, ny0, nx1, ny1] = map_norm_rect_for_size(self.width, self.height, anchor, rect);
        self.region_ratio(nx0, ny0, nx1, ny1, pred)
    }

    pub fn is_right_drawer_open(&self) -> bool {
        self.region_ratio_anchored(RegionAnchor::MiddleRight, [0.68, 0.12, 0.92, 0.50], is_cream_px)
            >= 0.40
    }

    pub fn is_backpack_card_visible(&self) -> bool {
        let right_cream = self.region_ratio_anchored(
            RegionAnchor::MiddleRight,
            [0.56, 0.28, 0.665, 0.50],
            is_cream_px,
        );
        let mid_cream = self.region_ratio_anchored(
            RegionAnchor::MiddleRight,
            [0.46, 0.28, 0.56, 0.50],
            is_cream_px,
        );
        right_cream >= 0.48 && mid_cream >= 0.45
    }

    pub fn is_explore_banner(&self) -> bool {
        self.region_ratio_anchored(
            RegionAnchor::TopLeft,
            [0.09, 0.025, 0.30, 0.100],
            is_teal_banner_px,
        ) >= 0.45
    }

    pub fn is_explore_item_card_visible(&self) -> bool {
        self.region_ratio_anchored(
            RegionAnchor::MiddleLeft,
            [0.35, 0.31, 0.50, 0.56],
            is_cream_px,
        ) >= 0.45
    }

    pub fn is_cooking_card_visible(&self) -> bool {
        let card_cream = self.region_ratio_anchored(
            RegionAnchor::MiddleLeft,
            [0.34, 0.23, 0.52, 0.54],
            is_cream_px,
        );
        let right_cream = self.region_ratio_anchored(
            RegionAnchor::MiddleRight,
            [0.57, 0.28, 0.68, 0.50],
            is_cream_px,
        );
        card_cream >= 0.45 && right_cream < 0.40
    }

    pub fn is_cooking_list_header(&self) -> bool {
        self.region_ratio_anchored(
            RegionAnchor::TopLeft,
            [0.06, 0.055, 0.28, 0.11],
            is_orange_header_px,
        ) >= 0.20
    }

    /// Detects bottom-left yellow circular return button ("退出自由烹饪").
    pub fn is_free_explore_cooking(&self) -> bool {
        self.region_ratio_anchored(
            RegionAnchor::BottomLeft,
            [0.015, 0.91, 0.065, 0.98],
            is_yellow_circle_px,
        ) >= 0.05
    }

    /// Counts circular ingredient slots on the right column (`x: 0.915..0.965, y: 0.22..0.78`).
    pub fn count_free_explore_slots(&self) -> Option<usize> {
        let mut peaks: Vec<(f32, f32)> = Vec::new();
        let mut cy = 0.24f32;
        while cy <= 0.76f32 {
            let dark = self.region_ratio_anchored(
                RegionAnchor::MiddleRight,
                [0.920, cy - 0.042, 0.958, cy + 0.042],
                is_slot_dark_charcoal_px,
            );
            let flame = self.region_ratio_anchored(
                RegionAnchor::MiddleRight,
                [0.930, cy - 0.025, 0.950, cy + 0.025],
                is_slot_flame_px,
            );
            let rim = self.region_ratio_anchored(
                RegionAnchor::MiddleRight,
                [0.922, cy - 0.048, 0.958, cy + 0.048],
                is_slot_bright_rim_px,
            );

            let empty_score = if dark >= 0.32 && flame >= 0.08 {
                dark + flame
            } else {
                0.0
            };
            let filled_score = if rim >= 0.10 && dark < 0.20 {
                rim * 1.4
            } else {
                0.0
            };
            let score = empty_score.max(filled_score);
            if score >= 0.14 {
                peaks.push((cy, score));
            }
            cy += 0.015;
        }

        if peaks.is_empty() {
            return None;
        }

        // Greedy 1D non-maximum suppression with 10.5% vertical slot spacing
        peaks.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut kept: Vec<f32> = Vec::new();
        for (y, _) in peaks {
            if kept.iter().all(|&ky| (ky - y).abs() >= 0.105) {
                kept.push(y);
            }
        }
        let count = kept.len();
        if (2..=4).contains(&count) {
            Some(count)
        } else if count == 1 {
            Some(2)
        } else {
            None
        }
    }
}

fn window_monitor_rect(hwnd: HWND) -> RectPx {
    unsafe {
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let r = mi.rcMonitor;
            RectPx {
                x: r.left,
                y: r.top,
                w: (r.right - r.left).max(1),
                h: (r.bottom - r.top).max(1),
            }
        } else {
            RectPx {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            }
        }
    }
}

fn window_client_rect_px(hwnd: HWND) -> Option<RectPx> {
    unsafe {
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut cr = RECT::default();
        if GetClientRect(hwnd, &mut cr).is_err() {
            return None;
        }
        let cw = cr.right - cr.left;
        let ch = cr.bottom - cr.top;
        if cw < 640 || ch < 360 {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return None;
        }
        Some(RectPx {
            x: origin.x,
            y: origin.y,
            w: cw,
            h: ch,
        })
    }
}

fn window_pid(hwnd: HWND) -> u32 {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid
    }
}

fn process_exe_basename(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let base = full
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full)
            .to_ascii_lowercase();
        Some(base)
    }
}

fn window_title_text(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut buf);
        if n <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }
}

fn window_class_text(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut buf);
        if n <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }
}

fn is_petit_planet_window(hwnd: HWND) -> bool {
    let pid = window_pid(hwnd);
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    if let Some(exe) = process_exe_basename(pid) {
        if exe.starts_with("petitplanet") {
            return true;
        }
    }
    let cls = window_class_text(hwnd);
    if cls == "UnityWndClass" {
        let title = window_title_text(hwnd);
        let low = title.to_ascii_lowercase();
        if title.contains("星布谷地")
            || title.contains("星绘友晴天")
            || low.contains("petit planet")
            || low.contains("petitplanet")
        {
            return true;
        }
    }
    false
}

fn is_shell_or_self_window(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return true;
    }
    if window_pid(hwnd) == std::process::id() {
        return true;
    }
    let cls = window_class_text(hwnd);
    matches!(cls.as_str(), "Shell_TrayWnd" | "Progman" | "WorkerW")
}

unsafe extern "system" fn enum_find_game_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if window_client_rect_px(hwnd).is_some() && is_petit_planet_window(hwnd) {
        let slot = &mut *(lparam.0 as *mut Option<HWND>);
        *slot = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

fn find_petit_planet_window() -> Option<HWND> {
    unsafe {
        let fg = GetForegroundWindow();
        if window_client_rect_px(fg).is_some() && is_petit_planet_window(fg) {
            return Some(fg);
        }
        let mut found: Option<HWND> = None;
        let _ = EnumWindows(Some(enum_find_game_cb), LPARAM(&mut found as *mut _ as isize));
        found
    }
}

pub fn foreground_client_and_monitor() -> (RectPx, RectPx) {
    unsafe {
        if let Some(game_hwnd) = find_petit_planet_window() {
            let mon = window_monitor_rect(game_hwnd);
            if let Some(client) = window_client_rect_px(game_hwnd) {
                return (client, mon);
            }
            return (mon, mon);
        }
        let fg: HWND = GetForegroundWindow();
        let mon_rect = window_monitor_rect(fg);
        if !is_shell_or_self_window(fg) {
            if let Some(client) = window_client_rect_px(fg) {
                return (client, mon_rect);
            }
        }
        (mon_rect, mon_rect)
    }
}

unsafe fn read_dib_bgra(hdc_mem: HDC, hbm: HBITMAP, w: i32, h: i32) -> Result<Vec<u8>, String> {
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
    let lines = GetDIBits(
        hdc_mem,
        hbm,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut _),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    if lines == 0 {
        return Err("GetDIBits returned 0 lines".into());
    }
    Ok(buf)
}

fn has_visible_content(bgra: &[u8]) -> bool {
    let px_count = bgra.len() / 4;
    if px_count == 0 {
        return false;
    }
    let step = (px_count / 64).max(1);
    for idx in (0..px_count).step_by(step) {
        let off = idx * 4;
        if bgra[off] > 4 || bgra[off + 1] > 4 || bgra[off + 2] > 4 {
            return true;
        }
    }
    false
}

/// Captures a specific window's client area via PrintWindow (works even when covered by another window).
fn try_print_window_client_bgra(hwnd: HWND, w: i32, h: i32) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 || hwnd.is_invalid() {
        return None;
    }
    unsafe {
        let hdc_screen = GetDC(HWND::default());
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            ReleaseDC(HWND::default(), hdc_screen);
            return None;
        }
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(HWND::default(), hdc_screen);
            return None;
        }

        let old = SelectObject(hdc_mem, hbm);
        let ok = PrintWindow(
            hwnd,
            hdc_mem,
            PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT_FLAG),
        )
        .as_bool();
        let data = if ok {
            read_dib_bgra(hdc_mem, hbm, w, h).ok()
        } else {
            None
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(HWND::default(), hdc_screen);

        data.filter(|buf| has_visible_content(buf))
    }
}

/// Captures only a screen sub-rectangle into tightly packed top-down BGRA bytes.
pub fn capture_screen_rect_bgra(rect: RectPx) -> Result<Vec<u8>, String> {
    if rect.w <= 0 || rect.h <= 0 {
        return Err("Invalid capture rect".into());
    }
    let w = rect.w;
    let h = rect.h;
    unsafe {
        let hdc_screen = GetDC(HWND::default());
        if hdc_screen.is_invalid() {
            return Err("GetDC failed".into());
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            ReleaseDC(HWND::default(), hdc_screen);
            return Err("CreateCompatibleDC failed".into());
        }
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(HWND::default(), hdc_screen);
            return Err("CreateCompatibleBitmap failed".into());
        }

        let old = SelectObject(hdc_mem, hbm);
        let blt_res = BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, rect.x, rect.y, SRCCOPY | CAPTUREBLT);
        let read_res = if blt_res.is_ok() {
            read_dib_bgra(hdc_mem, hbm, w, h)
        } else {
            Err("BitBlt failed".into())
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(HWND::default(), hdc_screen);

        read_res
    }
}

fn is_near_black_px(bgra: &[u8], x: u32, y: u32, w: u32) -> bool {
    let off = ((y * w + x) as usize) * 4;
    bgra[off] <= 16 && bgra[off + 1] <= 16 && bgra[off + 2] <= 16
}

fn is_black_bar_row(bgra: &[u8], w: u32, y: u32) -> bool {
    let x_start = (w * 6) / 100;
    let x_end = (w * 94) / 100;
    let span = x_end.saturating_sub(x_start).max(1);
    for i in 0..32u32 {
        let x = x_start + (span * i) / 31;
        if !is_near_black_px(bgra, x.min(w - 1), y, w) {
            return false;
        }
    }
    true
}

fn is_black_bar_col(bgra: &[u8], w: u32, h: u32, x: u32) -> bool {
    let y_start = (h * 6) / 100;
    let y_end = (h * 94) / 100;
    let span = y_end.saturating_sub(y_start).max(1);
    for i in 0..32u32 {
        let y = y_start + (span * i) / 31;
        if !is_near_black_px(bgra, x, y.min(h - 1), w) {
            return false;
        }
    }
    true
}

/// Automatically trims pure/near-black letterbox or pillarbox bars produced by resolution mismatch.
pub fn trim_black_bars_bgra(bgra: Vec<u8>, w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    if w < 320 || h < 240 || bgra.len() < (w as usize) * (h as usize) * 4 {
        return (bgra, w, h);
    }

    let max_trim_y = (h * 35) / 100;
    let max_trim_x = (w * 35) / 100;

    let mut top = 0u32;
    while top < max_trim_y && is_black_bar_row(&bgra, w, top) {
        top += 1;
    }
    let mut bottom = 0u32;
    while bottom < max_trim_y && is_black_bar_row(&bgra, w, h - 1 - bottom) {
        bottom += 1;
    }
    let mut left = 0u32;
    while left < max_trim_x && is_black_bar_col(&bgra, w, h, left) {
        left += 1;
    }
    let mut right = 0u32;
    while right < max_trim_x && is_black_bar_col(&bgra, w, h, w - 1 - right) {
        right += 1;
    }

    // Require meaningful bar thickness (>= 8px) to avoid accidental 1px border crops
    if top < 8 {
        top = 0;
    }
    if bottom < 8 {
        bottom = 0;
    }
    if left < 8 {
        left = 0;
    }
    if right < 8 {
        right = 0;
    }

    let new_w = w.saturating_sub(left + right);
    let new_h = h.saturating_sub(top + bottom);
    if (top == 0 && bottom == 0 && left == 0 && right == 0) || new_w < 320 || new_h < 240 {
        return (bgra, w, h);
    }

    let mut cropped = vec![0u8; (new_w as usize) * (new_h as usize) * 4];
    for row in 0..new_h {
        let src_off = (((top + row) * w + left) as usize) * 4;
        let dst_off = (row * new_w) as usize * 4;
        let len = (new_w as usize) * 4;
        cropped[dst_off..dst_off + len].copy_from_slice(&bgra[src_off..src_off + len]);
    }
    (cropped, new_w, new_h)
}

/// Captures the Petit Planet game window (or foreground fallback) client frame,
/// automatically removing letterbox/pillarbox black bars so normalized `[0..1]` regions stay aligned.
pub fn capture_overlay_scan_region() -> Result<CaptureFrame, String> {
    let origin_norm = [0.0f32, 0.0f32, 1.0f32, 1.0f32];

    let (target_hwnd, client, monitor, prefer_print_window) = unsafe {
        let fg = GetForegroundWindow();
        if let Some(game_hwnd) = find_petit_planet_window() {
            let mon = window_monitor_rect(game_hwnd);
            let rect = window_client_rect_px(game_hwnd).unwrap_or(mon);
            let is_covered = game_hwnd != fg;
            (Some(game_hwnd), rect, mon, is_covered)
        } else {
            let mon = window_monitor_rect(fg);
            let rect = if !is_shell_or_self_window(fg) {
                window_client_rect_px(fg).unwrap_or(mon)
            } else {
                mon
            };
            (None, rect, mon, false)
        }
    };

    let raw_bgra = if prefer_print_window {
        if let Some(hwnd) = target_hwnd {
            if let Some(pw) = try_print_window_client_bgra(hwnd, client.w, client.h) {
                pw
            } else {
                capture_screen_rect_bgra(client)?
            }
        } else {
            capture_screen_rect_bgra(client)?
        }
    } else {
        capture_screen_rect_bgra(client)?
    };

    let (bgra, width, height) = trim_black_bars_bgra(raw_bgra, client.w as u32, client.h as u32);
    Ok(CaptureFrame {
        bgra,
        width,
        height,
        client_rect: client,
        monitor,
        origin_norm,
    })
}
