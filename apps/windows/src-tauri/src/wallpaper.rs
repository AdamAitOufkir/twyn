//! The phone's wallpapers, kept for the window background.
//!
//! Each arrives as a small JPEG. We re-encode it (so only a clean image is
//! ever served to the WebView), measure how bright it is, and pick an accent
//! color from it. The window uses `bright` to dim the picture enough that
//! white text keeps at least 4.5:1, and the accent is nudged until dark text
//! on it, and the accent on a dark card, stay readable.

use std::path::{Path, PathBuf};

use image::{DynamicImage, imageops::FilterType};
use serde::{Deserialize, Serialize};
use tandem_core::protocol::WallpaperKind;

/// What the window needs to know about one wallpaper.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WallInfo {
    /// 0 = black, 1 = white: the 80th percentile of perceived lightness.
    pub bright: f32,
    /// Accent picked from the picture, `#rrggbb`, safe for dark text on top.
    pub tint: String,
    /// Changes with each new picture, so the WebView reloads it.
    pub version: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Wallpapers {
    pub home: Option<WallInfo>,
    pub lock: Option<WallInfo>,
}

fn name(kind: WallpaperKind) -> &'static str {
    match kind {
        WallpaperKind::Home => "home",
        WallpaperKind::Lock => "lock",
    }
}

pub fn path(dir: &Path, which: &str) -> Option<PathBuf> {
    matches!(which, "home" | "lock").then(|| dir.join(format!("wallpaper-{which}.jpg")))
}

pub fn load(dir: &Path) -> Wallpapers {
    std::fs::read(dir.join("wallpapers.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Stores (or with empty `data`, forgets) one wallpaper and returns the new set.
pub fn store(dir: &Path, kind: WallpaperKind, data: &[u8], now_ms: u64) -> Wallpapers {
    let mut all = load(dir);
    let file = dir.join(format!("wallpaper-{}.jpg", name(kind)));
    let info = if data.is_empty() {
        let _ = std::fs::remove_file(&file);
        None
    } else {
        match image::load_from_memory(data) {
            Ok(img) => {
                let img = if img.width().max(img.height()) > 960 {
                    img.resize(960, 960, FilterType::Triangle)
                } else {
                    img
                };
                let mut out = Vec::new();
                let ok = img
                    .to_rgb8()
                    .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg)
                    .is_ok();
                if ok && std::fs::write(&file, &out).is_ok() {
                    let (bright, tint) = analyze(&img);
                    Some(WallInfo {
                        bright,
                        tint,
                        version: now_ms,
                    })
                } else {
                    None
                }
            }
            Err(_) => None,
        }
    };
    match kind {
        WallpaperKind::Home => all.home = info,
        WallpaperKind::Lock => all.lock = info,
    }
    if let Ok(b) = serde_json::to_vec_pretty(&all) {
        let _ = std::fs::write(dir.join("wallpapers.json"), b);
    }
    all
}

fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance.
pub fn luminance(r: u8, g: u8, b: u8) -> f32 {
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// Perceived lightness (CIE L*), 0..1.
fn lightness(y: f32) -> f32 {
    let l = if y <= 216.0 / 24389.0 {
        y * 24389.0 / 27.0
    } else {
        116.0 * y.cbrt() - 16.0
    };
    (l / 100.0).clamp(0.0, 1.0)
}

pub fn analyze(img: &DynamicImage) -> (f32, String) {
    let small = img.resize_exact(48, 48, FilterType::Triangle).to_rgb8();
    let mut light: Vec<f32> = Vec::with_capacity(48 * 48);
    // 24 hue buckets, weighted by how colorful each pixel is.
    let mut weight = [0f32; 24];
    let mut sum = [[0f32; 3]; 24];
    for p in small.pixels() {
        let [r, g, b] = p.0;
        light.push(lightness(luminance(r, g, b)));
        let (h, s, v) = hsv(r, g, b);
        if s < 0.18 || v < 0.18 {
            continue;
        }
        let bin = ((h / 15.0) as usize).min(23);
        let w = s * v;
        weight[bin] += w;
        for (i, c) in [r, g, b].into_iter().enumerate() {
            sum[bin][i] += c as f32 * w;
        }
    }
    light.sort_by(|a, b| a.total_cmp(b));
    let bright = light[(light.len() * 8 / 10).min(light.len() - 1)];

    let best = (0..24).max_by(|&a, &b| weight[a].total_cmp(&weight[b])).unwrap_or(0);
    let tint = if weight[best] < 1.5 {
        // Hardly any color (a gray or black-and-white picture): the default accent.
        "#78AEF5".to_string()
    } else {
        let w = weight[best];
        let avg = sum[best].map(|c| (c / w).round().clamp(0.0, 255.0) as u8);
        safe_accent(avg)
    };
    (bright, tint)
}

fn hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Keeps the hue, tames the saturation, and sets the lightness so that the
/// accent's luminance is between 0.25 and 0.6: dark text (#0E1622) on it is
/// then at least 5:1, and it stands out from the dark cards by at least 3:1.
pub fn safe_accent([r, g, b]: [u8; 3]) -> String {
    let (h, _, _) = hsv(r, g, b);
    let (max, min) = (r.max(g).max(b) as f32 / 255.0, r.min(g).min(b) as f32 / 255.0);
    let l0 = (max + min) / 2.0;
    let s0 = if max == min {
        0.0
    } else {
        (max - min) / (1.0 - (2.0 * l0 - 1.0).abs())
    };
    let s = s0.clamp(0.4, 0.75);
    let mut l = l0.clamp(0.35, 0.85);
    let mut rgb = hsl_to_rgb(h, s, l);
    for _ in 0..60 {
        let y = luminance(rgb[0], rgb[1], rgb[2]);
        if y < 0.25 {
            l += 0.01;
        } else if y > 0.6 {
            l -= 0.01;
        } else {
            break;
        }
        rgb = hsl_to_rgb(h, s, l.clamp(0.0, 1.0));
    }
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: f32, b: f32) -> f32 {
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn rgb(hex: &str) -> [u8; 3] {
        let v = u32::from_str_radix(&hex[1..], 16).unwrap();
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    }

    #[test]
    fn accents_stay_readable() {
        let dark_text = luminance(0x0E, 0x16, 0x22);
        let card = luminance(0x24, 0x24, 0x28);
        for c in [
            [255, 255, 255],
            [250, 240, 200],
            [10, 10, 40],
            [200, 30, 30],
            [20, 120, 40],
            [255, 200, 0],
            [0, 0, 255],
        ] {
            let [r, g, b] = rgb(&safe_accent(c));
            let y = luminance(r, g, b);
            assert!(contrast(y, dark_text) >= 4.5, "{c:?} → text on accent");
            assert!(contrast(y, card) >= 3.0, "{c:?} → accent on card");
        }
    }

    #[test]
    fn white_picture_is_bright_and_gray_gets_default_accent() {
        let white = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(64, 64, image::Rgb([250, 250, 250])));
        let (bright, tint) = analyze(&white);
        assert!(bright > 0.95);
        assert_eq!(tint, "#78AEF5");
        let dusk = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(64, 64, image::Rgb([224, 138, 98])));
        let (b2, t2) = analyze(&dusk);
        assert!(b2 < 0.8);
        assert_ne!(t2, "#78AEF5");
    }
}
