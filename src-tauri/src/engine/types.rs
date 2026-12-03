use serde::{Deserialize, Serialize};

/// All non-destructive adjustment parameters for Aperture.
/// Every parameter defaults to `0.0` (neutral / original image),
/// except `vignette_radius` which defaults to `50.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adjustments {
    // Light
    pub exposure: f32,    // -5.0 to +5.0 EV
    pub brilliance: f32,  // -100.0 to +100.0
    pub highlights: f32,  // -100.0 to +100.0
    pub shadows: f32,     // -100.0 to +100.0
    pub contrast: f32,    // -100.0 to +100.0
    pub brightness: f32,  // -100.0 to +100.0
    pub black_point: f32, // -100.0 to +100.0

    // Color
    pub saturation: f32, // -100.0 to +100.0
    pub vibrance: f32,   // -100.0 to +100.0
    pub warmth: f32,     // -100.0 to +100.0
    pub tint: f32,       // -100.0 to +100.0

    // Detail & Effects
    pub sharpness: f32,          // 0.0 to +100.0
    pub vignette_intensity: f32, // -100.0 to +100.0
    pub vignette_radius: f32,    // 0.0 to +100.0 (default 50.0)
}

impl Default for Adjustments {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            brilliance: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            contrast: 0.0,
            brightness: 0.0,
            black_point: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            warmth: 0.0,
            tint: 0.0,
            sharpness: 0.0,
            vignette_intensity: 0.0,
            vignette_radius: 50.0,
        }
    }
}

impl Adjustments {
    pub fn reset_light(&mut self) {
        self.exposure = 0.0;
        self.brilliance = 0.0;
        self.highlights = 0.0;
        self.shadows = 0.0;
        self.contrast = 0.0;
        self.brightness = 0.0;
        self.black_point = 0.0;
    }

    pub fn reset_color(&mut self) {
        self.saturation = 0.0;
        self.vibrance = 0.0;
        self.warmth = 0.0;
        self.tint = 0.0;
    }

    pub fn reset_detail(&mut self) {
        self.sharpness = 0.0;
    }

    pub fn reset_effects(&mut self) {
        self.vignette_intensity = 0.0;
        self.vignette_radius = 50.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AdjustmentGroup {
    Light,
    Color,
    Detail,
    Effects,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompareMode {
    Edited = 0,
    Original = 1,
    Split = 2,
}

impl Default for CompareMode {
    fn default() -> Self {
        Self::Edited
    }
}

/// Viewport cutout bounds in physical pixels (relative to the window's top-left).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewportBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub window_width: u32,
    pub window_height: u32,
    pub scale_factor: f32,
}

impl Default for ViewportBounds {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
            window_width: 1440,
            window_height: 900,
            scale_factor: 1.0,
        }
    }
}

/// Pan & zoom state for the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewTransform {
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub compare_mode: CompareMode,
    pub split_pos: f32, // 0.0 to 1.0
}

impl Default for ViewTransform {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            compare_mode: CompareMode::Edited,
            split_pos: 0.5,
        }
    }
}

/// 256-bin RGB + Luminance histogram sent to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistogramData {
    pub r: Vec<u32>,
    pub g: Vec<u32>,
    pub b: Vec<u32>,
    pub luma: Vec<u32>,
    pub max_count: u32,
}

impl Default for HistogramData {
    fn default() -> Self {
        Self {
            r: vec![0; 256],
            g: vec![0; 256],
            b: vec![0; 256],
            luma: vec![0; 256],
            max_count: 1,
        }
    }
}

/// Lightweight metadata returned when an image is opened.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageMetadata {
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Png,
    Jpeg,
    Webp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub path: String,
    pub format: ExportFormat,
    pub quality: u8, // 1..=100 (used for JPEG)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryState {
    pub adjustments: Adjustments,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: usize,
    pub redo_count: usize,
}
