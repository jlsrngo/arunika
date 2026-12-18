use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat};
use std::io::Cursor;

pub const DEFAULT_MAX_BASE64_BYTES: usize = 5 * 1024 * 1024;
pub const DEFAULT_MAX_WIDTH: u32 = 2000;
pub const DEFAULT_MAX_HEIGHT: u32 = 2000;
const JPEG_QUALITIES: &[u8] = &[80, 85, 70, 55, 40];

#[derive(Debug, Clone)]
pub struct ImageLimits {
    pub auto_resize: bool,
    pub max_width: u32,
    pub max_height: u32,
    pub max_base64_bytes: usize,
}

impl Default for ImageLimits {
    fn default() -> Self {
        Self {
            auto_resize: true,
            max_width: DEFAULT_MAX_WIDTH,
            max_height: DEFAULT_MAX_HEIGHT,
            max_base64_bytes: DEFAULT_MAX_BASE64_BYTES,
        }
    }
}

fn encode_png_b64(img: &DynamicImage) -> Result<String, String> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {}", e))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
}

fn encode_jpeg_b64(img: &DynamicImage, quality: u8) -> Result<String, String> {
    let rgb = img.to_rgb8();
    let mut buf = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
    enc.encode_image(&rgb)
        .map_err(|e| format!("JPEG encode failed: {}", e))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(&buf))
}

pub fn normalize_data_url(data_url: &str, limits: &ImageLimits) -> Result<String, String> {
    let Some(marker_idx) = data_url.find(";base64,") else {
        return Err("Image URL must be a base64 data URL".to_string());
    };
    if !data_url.starts_with("data:") {
        return Err("Image URL must be a base64 data URL".to_string());
    }
    let b64_raw = &data_url[marker_idx + ";base64,".len()..];
    let clean_b64: String = b64_raw.chars().filter(|c| !c.is_whitespace()).collect();
    let b64_bytes = clean_b64.len();
    let raw_bytes = base64::engine::general_purpose::STANDARD
        .decode(&clean_b64)
        .map_err(|_| "Image base64 could not be decoded".to_string())?;
    let decoded = image::load_from_memory(&raw_bytes)
        .map_err(|_| "Image could not be decoded".to_string())?;
    let (w, h) = decoded.dimensions();

    if w <= limits.max_width && h <= limits.max_height && b64_bytes <= limits.max_base64_bytes {
        return Ok(data_url.to_string());
    }
    if !limits.auto_resize {
        return Err(format!(
            "Image {}x{} with base64 size {} exceeds configured limits {}x{}/{} bytes",
            w, h, b64_bytes, limits.max_width, limits.max_height, limits.max_base64_bytes
        ));
    }

    let scale = (limits.max_width as f64 / w as f64)
        .min(limits.max_height as f64 / h as f64)
        .min(1.0);
    let mut cur_w = ((w as f64 * scale).round() as u32).max(1);
    let mut cur_h = ((h as f64 * scale).round() as u32).max(1);

    for _ in 0..32 {
        let resized = decoded.resize_exact(cur_w, cur_h, FilterType::Lanczos3);
        if let Ok(png_b64) = encode_png_b64(&resized) {
            if png_b64.len() <= limits.max_base64_bytes {
                return Ok(format!("data:image/png;base64,{}", png_b64));
            }
        }
        for &q in JPEG_QUALITIES {
            if let Ok(jpg_b64) = encode_jpeg_b64(&resized, q) {
                if jpg_b64.len() <= limits.max_base64_bytes {
                    return Ok(format!("data:image/jpeg;base64,{}", jpg_b64));
                }
            }
        }
        let next_w = if cur_w == 1 {
            1
        } else {
            ((cur_w as f64 * 0.75).floor() as u32).max(1)
        };
        let next_h = if cur_h == 1 {
            1
        } else {
            ((cur_h as f64 * 0.75).floor() as u32).max(1)
        };
        if next_w == cur_w && next_h == cur_h {
            break;
        }
        cur_w = next_w;
        cur_h = next_h;
    }

    Err(format!(
        "Image {}x{} with base64 size {} exceeds configured limits and could not be resized below {}x{}/{} bytes",
        w, h, b64_bytes, limits.max_width, limits.max_height, limits.max_base64_bytes
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn make_test_png_data_url(w: u32, h: u32) -> String {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_fn(w, h, |x, y| Rgba([(x % 255) as u8, (y % 255) as u8, 128, 255]));
        let dyn_img = DynamicImage::ImageRgba8(img);
        let b64 = encode_png_b64(&dyn_img).unwrap();
        format!("data:image/png;base64,{}", b64)
    }

    #[test]
    fn test_image_normalize_passes_small_and_resizes_oversized() {
        let small = make_test_png_data_url(32, 32);
        let res_small = normalize_data_url(&small, &ImageLimits::default()).unwrap();
        assert_eq!(res_small, small);

        let large = make_test_png_data_url(120, 80);
        let limits = ImageLimits {
            auto_resize: true,
            max_width: 40,
            max_height: 40,
            max_base64_bytes: 50_000,
        };
        let resized_url = normalize_data_url(&large, &limits).unwrap();
        assert!(resized_url.starts_with("data:image/"));
        let b64 = resized_url.split_once(";base64,").unwrap().1;
        let raw = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        let img = image::load_from_memory(&raw).unwrap();
        assert!(img.width() <= 40 && img.height() <= 40);

        let strict_limits = ImageLimits {
            auto_resize: false,
            max_width: 40,
            max_height: 40,
            max_base64_bytes: 50_000,
        };
        assert!(normalize_data_url(&large, &strict_limits).is_err());
        assert!(normalize_data_url("https://example.com/a.png", &ImageLimits::default()).is_err());
    }
}
