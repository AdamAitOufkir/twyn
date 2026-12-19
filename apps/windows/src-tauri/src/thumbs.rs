//! Small JPEG previews for history and transfers, and the `thumb://` protocol
//! the window loads them from (`http://thumb.localhost/...` in WebView2).
//!
//! Previews are made once and kept tiny (about 160 px, a few KB). History
//! previews live in the history database; file previews for the transfer list
//! are made on demand and kept in a small in-memory cache.

use std::collections::VecDeque;
use std::io::{BufRead, Cursor, Seek};
use std::sync::{Arc, Mutex};

use image::{DynamicImage, ImageReader, Limits};
use tauri::http::{Response, StatusCode, header};

/// Longest side of a preview, in pixels. Shown at 40 to 56 px, so this covers high-DPI screens.
pub const SIZE: u32 = 160;
const CACHE: usize = 64;

pub fn from_bytes(data: &[u8]) -> Option<Vec<u8>> {
    encode(decode(
        ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .ok()?,
    )?)
}

pub fn from_path(path: &str) -> Option<Vec<u8>> {
    encode(decode(
        ImageReader::open(path).ok()?.with_guessed_format().ok()?,
    )?)
}

fn decode<R: BufRead + Seek>(mut r: ImageReader<R>) -> Option<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(512 << 20);
    r.limits(limits);
    r.decode().ok()
}

fn encode(img: DynamicImage) -> Option<Vec<u8>> {
    let small = img.thumbnail(SIZE, SIZE);
    // Flatten transparency onto white so transparent PNGs don't turn black.
    let rgb = if small.color().has_alpha() {
        let rgba = small.to_rgba8();
        let mut out = image::RgbImage::new(rgba.width(), rgba.height());
        for (o, p) in out.pixels_mut().zip(rgba.pixels()) {
            let a = p[3] as u32;
            for c in 0..3 {
                o[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
            }
        }
        out
    } else {
        small.to_rgb8()
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 78)
        .encode_image(&rgb)
        .ok()?;
    Some(out)
}

/// A made preview, or `None` when the file couldn't be read as an image.
type Entry = (String, Option<Arc<Vec<u8>>>);

/// Recently made file previews, keyed by path.
#[derive(Default)]
pub struct FileCache(Mutex<VecDeque<Entry>>);

impl FileCache {
    pub fn get_or_make(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        if let Some((_, v)) = self.0.lock().unwrap().iter().find(|(p, _)| p == path) {
            return v.clone();
        }
        let made = from_path(path).map(Arc::new);
        let mut c = self.0.lock().unwrap();
        c.push_back((path.to_string(), made.clone()));
        while c.len() > CACHE {
            c.pop_front();
        }
        made
    }
}

pub fn jpeg(data: &[u8], max_age_s: u32) -> Response<Vec<u8>> {
    Response::builder()
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(header::CACHE_CONTROL, format!("max-age={max_age_s}"))
        .body(data.to_vec())
        .unwrap()
}

pub fn not_found() -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .body(Vec::new())
        .unwrap()
}

/// Decode `%XX` escapes from one URL path segment.
pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_small_jpegs_from_png_with_transparency() {
        let img = image::RgbaImage::from_fn(1200, 800, |x, _| {
            image::Rgba([200, 30, 30, if x < 600 { 0 } else { 255 }])
        });
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let t = from_bytes(&png).unwrap();
        assert!(t.len() < 16 * 1024, "{} bytes", t.len());
        let back = image::load_from_memory(&t).unwrap();
        assert_eq!((back.width(), back.height()), (160, 107));
        let left = back.to_rgb8().get_pixel(10, 50).0;
        assert!(
            left.iter().all(|&c| c > 230),
            "transparent area is white, got {left:?}"
        );
        assert!(from_bytes(b"not an image").is_none());
    }

    #[test]
    fn decodes_url_segments() {
        assert_eq!(
            percent_decode("C%3A%5CUsers%5Cme%5Cphoto%20(1).jpg").unwrap(),
            r"C:\Users\me\photo (1).jpg"
        );
        assert!(percent_decode("%zz").is_none());
    }
}
