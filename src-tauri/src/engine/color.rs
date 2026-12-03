use std::path::Path;
use std::sync::OnceLock;

use image::GenericImageView;
use thiserror::Error;

use super::types::ImageMetadata;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Failed to open or decode image: {0}")]
    ImageDecode(#[from] image::ImageError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("No image is currently loaded")]
    NoImageLoaded,
    #[error("No compatible GPU adapter found")]
    NoAdapter,
    #[error("GPU device request failed: {0}")]
    DeviceRequest(String),
    #[error("Surface creation failed: {0}")]
    SurfaceCreate(String),
    #[error("GPU buffer mapping failed")]
    BufferMap,
    #[error("Unsupported or invalid export path: {0}")]
    InvalidExportPath(String),
}

/// Convert a single sRGB channel [0.0, 1.0] to linear light [0.0, 1.0].
#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Convert an `f32` to IEEE 754 binary16 (`u16` bit pattern).
#[inline]
pub fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x007f_ffff;

    if exponent == 255 {
        // Inf or NaN
        if mantissa == 0 {
            return sign | 0x7c00;
        }
        return sign | 0x7e00 | ((mantissa >> 13) as u16).max(1);
    }

    let new_exp = exponent - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7c00; // Overflow to Inf
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign; // Underflow to 0
        }
        let m = (mantissa | 0x0080_0000) >> (14 - new_exp);
        return sign | (m as u16);
    }

    sign | ((new_exp as u16) << 10) | ((mantissa >> 13) as u16)
}

fn srgb_u8_to_linear_f16_lut() -> &'static [u16; 256] {
    static LUT: OnceLock<[u16; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0u16; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let linear = srgb_to_linear(i as f32 / 255.0);
            *slot = f32_to_f16(linear);
        }
        table
    })
}

fn linear_u8_to_f16_lut() -> &'static [u16; 256] {
    static LUT: OnceLock<[u16; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0u16; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = f32_to_f16(i as f32 / 255.0);
        }
        table
    })
}

pub struct LoadedImage {
    pub metadata: ImageMetadata,
    /// Packed `Rgba16Float` pixel data in linear color space (4 `u16` values per pixel).
    pub rgba16f: Vec<u16>,
}

/// Load an image from disk (PNG, JPEG, WebP, TIFF) and convert it into linear `Rgba16Float`.
pub fn load_image_to_linear_f16(path: &Path) -> Result<LoadedImage, EngineError> {
    let reader = image::ImageReader::open(path)?;
    let format_name = reader
        .format()
        .map(|f| format!("{:?}", f).to_uppercase())
        .unwrap_or_else(|| "UNKNOWN".to_string());
    let dyn_img = reader.with_guessed_format()?.decode()?;
    let (width, height) = dyn_img.dimensions();

    let rgba = dyn_img.to_rgba8();
    let rgb_lut = srgb_u8_to_linear_f16_lut();
    let alpha_lut = linear_u8_to_f16_lut();

    let pixel_count = (width as usize) * (height as usize);
    let mut rgba16f = Vec::with_capacity(pixel_count * 4);
    for px in rgba.pixels() {
        rgba16f.push(rgb_lut[px[0] as usize]);
        rgba16f.push(rgb_lut[px[1] as usize]);
        rgba16f.push(rgb_lut[px[2] as usize]);
        rgba16f.push(alpha_lut[px[3] as usize]);
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_string();

    Ok(LoadedImage {
        metadata: ImageMetadata {
            path: path.to_string_lossy().into_owned(),
            file_name,
            width,
            height,
            format: format_name,
        },
        rgba16f,
    })
}
