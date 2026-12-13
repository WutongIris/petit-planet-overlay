use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;

pub struct WinOcr {
    engine: OcrEngine,
}

unsafe impl Send for WinOcr {}
unsafe impl Sync for WinOcr {}

/// Fast bilinear resize + solid border padding on BGRA buffers (<0.3ms for 2K title crops).
pub fn resize_and_pad_bgra(
    src: &[u8],
    sw: u32,
    sh: u32,
    scale: f32,
    pad: u32,
    bg_bgra: [u8; 4],
    binarize_dark: bool,
) -> (Vec<u8>, u32, u32) {
    let dw = ((sw as f32) * scale).round().max(16.0) as u32;
    let dh = ((sh as f32) * scale).round().max(16.0) as u32;
    let ow = dw + pad * 2;
    let oh = dh + pad * 2;

    let mut out = vec![0u8; (ow as usize) * (oh as usize) * 4];
    for p in out.as_chunks_mut::<4>().0 {
        *p = bg_bgra;
    }

    let x_ratio = (sw as f32) / (dw as f32);
    let y_ratio = (sh as f32) / (dh as f32);

    for dy in 0..dh {
        let sy_f = (dy as f32 + 0.5) * y_ratio - 0.5;
        let sy0 = (sy_f.floor().max(0.0) as u32).min(sh - 1);
        let sy1 = (sy0 + 1).min(sh - 1);
        let fy = (sy_f - (sy0 as f32)).clamp(0.0, 1.0);

        for dx in 0..dw {
            let sx_f = (dx as f32 + 0.5) * x_ratio - 0.5;
            let sx0 = (sx_f.floor().max(0.0) as u32).min(sw - 1);
            let sx1 = (sx0 + 1).min(sw - 1);
            let fx = (sx_f - (sx0 as f32)).clamp(0.0, 1.0);

            let idx00 = ((sy0 * sw + sx0) as usize) * 4;
            let idx10 = ((sy0 * sw + sx1) as usize) * 4;
            let idx01 = ((sy1 * sw + sx0) as usize) * 4;
            let idx11 = ((sy1 * sw + sx1) as usize) * 4;

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let b = (src[idx00] as f32) * w00
                + (src[idx10] as f32) * w10
                + (src[idx01] as f32) * w01
                + (src[idx11] as f32) * w11;
            let g = (src[idx00 + 1] as f32) * w00
                + (src[idx10 + 1] as f32) * w10
                + (src[idx01 + 1] as f32) * w01
                + (src[idx11 + 1] as f32) * w11;
            let r = (src[idx00 + 2] as f32) * w00
                + (src[idx10 + 2] as f32) * w10
                + (src[idx01 + 2] as f32) * w01
                + (src[idx11 + 2] as f32) * w11;

            let oi = (((dy + pad) * ow + (dx + pad)) as usize) * 4;
            if binarize_dark {
                if (r + g + b) < 420.0 {
                    out[oi..oi + 4].copy_from_slice(&[0, 0, 0, 255]);
                } else {
                    out[oi..oi + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            } else {
                out[oi] = b.round().clamp(0.0, 255.0) as u8;
                out[oi + 1] = g.round().clamp(0.0, 255.0) as u8;
                out[oi + 2] = r.round().clamp(0.0, 255.0) as u8;
                out[oi + 3] = 255;
            }
        }
    }

    (out, ow, oh)
}

/// Extract light-colored HUD glyphs onto black ink over a pure white padded canvas for WinOcr.
pub fn binarize_light_glyphs_bgra<F>(
    src: &[u8],
    w: u32,
    h: u32,
    scale: f32,
    pad: u32,
    is_glyph_rgb: F,
) -> (Vec<u8>, u32, u32)
where
    F: Fn(u8, u8, u8) -> bool,
{
    let sw = ((w as f32) * scale).round().max(1.0) as u32;
    let sh = ((h as f32) * scale).round().max(1.0) as u32;
    let dw = sw + pad * 2;
    let dh = sh + pad * 2;
    let mut out = vec![255u8; (dw as usize) * (dh as usize) * 4];
    for dy in 0..sh {
        let sy = (((dy as f32) / scale).floor() as u32).min(h - 1);
        for dx in 0..sw {
            let sx = (((dx as f32) / scale).floor() as u32).min(w - 1);
            let sidx = ((sy * w + sx) as usize) * 4;
            let b = src[sidx];
            let g = src[sidx + 1];
            let r = src[sidx + 2];
            let ink = if is_glyph_rgb(r, g, b) { 0u8 } else { 255u8 };
            let didx = (((dy + pad) * dw + (dx + pad)) as usize) * 4;
            out[didx] = ink;
            out[didx + 1] = ink;
            out[didx + 2] = ink;
            out[didx + 3] = 255;
        }
    }
    (out, dw, dh)
}

impl WinOcr {
    pub fn new() -> Result<Self, String> {
        let lang = Language::CreateLanguage(&HSTRING::from("zh-Hans-CN"))
            .map_err(|e| format!("CreateLanguage failed: {e}"))?;
        let engine = OcrEngine::TryCreateFromLanguage(&lang)
            .map_err(|e| format!("TryCreateFromLanguage(zh-Hans-CN) failed: {e}"))?;
        Ok(Self { engine })
    }

    pub fn recognize_bgra(
        &self,
        bgra: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Vec<String>, String> {
        let buf = CryptographicBuffer::CreateFromByteArray(bgra)
            .map_err(|e| format!("CryptographicBuffer failed: {e}"))?;
        let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buf,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
            BitmapAlphaMode::Ignore,
        )
        .map_err(|e| format!("SoftwareBitmap failed: {e}"))?;

        let op = self
            .engine
            .RecognizeAsync(&bmp)
            .map_err(|e| format!("RecognizeAsync start failed: {e}"))?;
        let res = op
            .get()
            .map_err(|e| format!("RecognizeAsync wait failed: {e}"))?;

        let lines = res.Lines().map_err(|e| format!("OcrResult::Lines failed: {e}"))?;
        let count = lines.Size().unwrap_or(0);
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            if let Ok(line) = lines.GetAt(i) {
                if let Ok(txt) = line.Text() {
                    let s = txt.to_string_lossy().trim().to_string();
                    if !s.is_empty() {
                        out.push(s);
                    }
                }
            }
        }
        Ok(out)
    }
}
