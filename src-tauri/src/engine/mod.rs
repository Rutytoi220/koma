pub mod color;
pub mod document;
pub mod renderer;
pub mod types;

pub use color::EngineError;
pub use document::DocumentState;
pub use renderer::ApertureEngine;
pub use types::*;

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::fs;

    #[test]
    fn headless_wgpu_shader_histogram_and_full_res_export() {
        let mut engine = ApertureEngine::new_headless().expect("Headless wgpu engine init failed");

        let tmp = std::env::temp_dir();
        let src_path = tmp.join("aperture_test_input.png");
        let out_png = tmp.join("aperture_test_output.png");
        let out_jpg = tmp.join("aperture_test_output.jpg");

        // Create a 128x96 gradient test image
        let width = 128u32;
        let height = 96u32;
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(width, height, |x, y| {
            let r = ((x as f32 / width as f32) * 220.0 + 20.0) as u8;
            let g = ((y as f32 / height as f32) * 200.0 + 30.0) as u8;
            let b = 110u8;
            Rgba([r, g, b, 255])
        });
        img.save(&src_path).expect("Failed to save test input PNG");

        let meta = engine.load_image(&src_path).expect("Failed to load image to GPU");
        assert_eq!(meta.width, width);
        assert_eq!(meta.height, height);

        // Render neutral & compute histogram
        let neutral = Adjustments::default();
        let (_, _, neutral_pixels) = engine
            .render_full_res_rgba8(&neutral)
            .expect("Neutral full-res render failed");
        assert_eq!(neutral_pixels.len(), (width * height * 4) as usize);

        // Apply rich non-destructive adjustments across Light, Color, Detail, Effects
        let edited = Adjustments {
            exposure: 0.75,
            brilliance: 25.0,
            highlights: -20.0,
            shadows: 30.0,
            contrast: 18.0,
            brightness: 10.0,
            black_point: 8.0,
            saturation: 15.0,
            vibrance: 22.0,
            warmth: 18.0,
            tint: -6.0,
            sharpness: 35.0,
            vignette_intensity: 25.0,
            vignette_radius: 55.0,
        };

        let hist = engine
            .compute_histogram(&edited)
            .expect("GPU histogram compute failed");
        assert_eq!(hist.r.len(), 256);
        assert_eq!(hist.g.len(), 256);
        assert_eq!(hist.b.len(), 256);
        assert_eq!(hist.luma.len(), 256);
        let total_luma: u32 = hist.luma.iter().sum();
        assert_eq!(total_luma, 256 * 256);

        let (_, _, edited_pixels) = engine
            .render_full_res_rgba8(&edited)
            .expect("Edited full-res render failed");
        assert_ne!(neutral_pixels, edited_pixels, "Adjustments should alter pixel output");

        // Export PNG and JPEG at full native resolution
        engine
            .export_full_res(
                &edited,
                &ExportOptions {
                    path: out_png.to_string_lossy().into_owned(),
                    format: ExportFormat::Png,
                    quality: 95,
                },
            )
            .expect("PNG export failed");

        engine
            .export_full_res(
                &edited,
                &ExportOptions {
                    path: out_jpg.to_string_lossy().into_owned(),
                    format: ExportFormat::Jpeg,
                    quality: 90,
                },
            )
            .expect("JPEG export failed");

        let png_bytes = fs::metadata(&out_png).expect("PNG file missing").len();
        let jpg_bytes = fs::metadata(&out_jpg).expect("JPEG file missing").len();
        assert!(png_bytes > 100, "Exported PNG is unexpectedly small");
        assert!(jpg_bytes > 100, "Exported JPEG is unexpectedly small");

        let decoded = image::open(&out_png).expect("Failed to decode exported PNG");
        assert_eq!(decoded.width(), width);
        assert_eq!(decoded.height(), height);

        let _ = fs::remove_file(&src_path);
        let _ = fs::remove_file(&out_png);
        let _ = fs::remove_file(&out_jpg);
    }

    #[test]
    fn document_history_undo_redo_and_group_resets() {
        let mut doc = DocumentState::new();
        let a0 = Adjustments::default();
        let mut a1 = a0;
        a1.exposure = 1.25;
        let mut a2 = a1;
        a2.warmth = 24.0;

        let h1 = doc.commit_adjustments(a0, a1);
        assert!(h1.can_undo);
        assert!(!h1.can_redo);
        assert_eq!(h1.adjustments.exposure, 1.25);

        let h2 = doc.commit_adjustments(a1, a2);
        assert_eq!(h2.undo_count, 2);

        let hu = doc.undo();
        assert_eq!(hu.adjustments.warmth, 0.0);
        assert_eq!(hu.adjustments.exposure, 1.25);
        assert!(hu.can_redo);

        let hr = doc.redo();
        assert_eq!(hr.adjustments.warmth, 24.0);

        let h_reset = doc.reset_group(AdjustmentGroup::Color);
        assert_eq!(h_reset.adjustments.warmth, 0.0);
        assert_eq!(h_reset.adjustments.exposure, 1.25);
    }
}
