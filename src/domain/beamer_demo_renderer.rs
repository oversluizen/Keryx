//! Pure-Rust Beamerteam 16:9 Source Livestream Monitor (with Crop Overlays)
//! and Instant `1080x1920` 9:16 Splitscreen Visualizer (`SPEC-003` / `REQ-KRX-050`).
//!
//! Renders an authentic 16:9 church broadcast frame with clearly demarcated regions for:
//! - Church Logo Header (`burned_logo_rect`)
//! - Beamer Presentation Slide (`slide_rect`)
//! - Pulpit Speaker Camera (`camera_rect` shifted dynamically by `camera_crop_x_pct`)
//!
//! Composes the exact 9:16 vertical Short frame in real time (< 15 ms) without external FFmpeg.

use crate::config::{ChurchProfile, CropRect, TimeScales};
use crate::domain::ShortsCompositor;
use crate::error::KeryxError;
use image::{imageops, Rgba, RgbaImage};

/// Decoded `(width, height, rgba8)` frame pair: `(source_16x9_monitor_frame, composed_9x16_short_frame)`.
pub type BeamerMonitorFramePair = ((u32, u32, Vec<u8>), (u32, u32, Vec<u8>));

/// Preview width of the 16:9 Beamer source monitor thumbnail (`640` px).
pub const BEAMER_MONITOR_PREVIEW_W: u32 = 640;

/// Preview height of the 16:9 Beamer source monitor thumbnail (`360` px).
pub const BEAMER_MONITOR_PREVIEW_H: u32 = 360;

impl ShortsCompositor {
    /// Synthesizes a 16:9 source livestream monitor frame (with visual crop overlays for Logo, Beamer Slide,
    /// and Speaker Camera at `camera_crop_x_pct`) together with its composed `1080x1920` 9:16 Short frame (`REQ-KRX-050`).
    pub fn render_beamer_demo_pair_rgba(
        profile: &ChurchProfile,
        camera_crop_x_pct: f32,
        _slide_title: &str,
        _subtitle_line: &str,
    ) -> Result<BeamerMonitorFramePair, KeryxError> {
        let geo = &profile.source_video_geometry;
        let src_w = geo.source_width.max(BEAMER_MONITOR_PREVIEW_W);
        let src_h = geo.source_height.max(BEAMER_MONITOR_PREVIEW_H);

        // 1. Build clean 16:9 broadcast source image (deep anthracite studio backdrop)
        let mut raw_src = RgbaImage::from_pixel(src_w, src_h, Rgba([22, 26, 34, 255]));

        // Paint burned logo zone (royal navy header + warm gold emblem bar)
        Self::fill_rect(
            &mut raw_src,
            &geo.burned_logo_rect,
            Rgba([28, 54, 94, 255]),
        );
        let inner_logo = CropRect {
            x: geo.burned_logo_rect.x + geo.burned_logo_rect.width / 6,
            y: geo.burned_logo_rect.y + geo.burned_logo_rect.height / 4,
            width: (geo.burned_logo_rect.width * 2) / 3,
            height: geo.burned_logo_rect.height / 2,
        };
        Self::fill_rect(&mut raw_src, &inner_logo, Rgba([232, 185, 74, 255]));

        // Paint Beamer presentation slide zone (crisp parchment slide with scripture header & verse bars)
        Self::fill_rect(&mut raw_src, &geo.slide_rect, Rgba([244, 246, 250, 255]));
        let slide_header = CropRect {
            x: geo.slide_rect.x + 24,
            y: geo.slide_rect.y + 24,
            width: geo.slide_rect.width.saturating_sub(48),
            height: (geo.slide_rect.height / 6).max(12),
        };
        Self::fill_rect(&mut raw_src, &slide_header, Rgba([32, 74, 135, 255]));
        for row_idx in 0..3u32 {
            let line_rect = CropRect {
                x: geo.slide_rect.x + 36,
                y: geo.slide_rect.y + (geo.slide_rect.height / 3) + row_idx * 48,
                width: geo.slide_rect.width.saturating_sub(96 + row_idx * 40),
                height: 18,
            };
            Self::fill_rect(&mut raw_src, &line_rect, Rgba([72, 82, 98, 255]));
        }

        // Paint pulpit camera zone with speaker silhouette positioned at the church's default speaker X
        Self::fill_rect(&mut raw_src, &geo.camera_rect, Rgba([38, 48, 62, 255]));
        let speaker_center_x = geo.camera_rect.x + (geo.camera_rect.width * 3) / 5;
        let podium_rect = CropRect {
            x: speaker_center_x.saturating_sub(90),
            y: geo.camera_rect.y + geo.camera_rect.height / 3,
            width: 180,
            height: (geo.camera_rect.height * 2) / 3,
        };
        Self::fill_rect(&mut raw_src, &podium_rect, Rgba([196, 138, 86, 255]));
        let head_rect = CropRect {
            x: speaker_center_x.saturating_sub(42),
            y: geo.camera_rect.y + geo.camera_rect.height / 6,
            width: 84,
            height: 84,
        };
        Self::fill_rect(&mut raw_src, &head_rect, Rgba([235, 198, 164, 255]));

        // 2. Compose the exact 1080x1920 9:16 Short frame from the clean 16:9 source
        let composed_9x16 = Self::compose_9x16_stack_rgba_frame(
            raw_src.as_raw(),
            src_w,
            src_h,
            profile,
            Some(camera_crop_x_pct),
        )?;

        // 3. Draw Beamerteam colored crop boundary overlays onto the 16:9 monitor copy and downscale to 640x360
        let ratio = (camera_crop_x_pct / TimeScales::percent_divisor()).clamp(0.0, 1.0);
        let focus_x = (src_w as f32) * ratio;
        let half_w = (geo.camera_rect.width as f32) * 0.5;
        let max_x = src_w.saturating_sub(geo.camera_rect.width) as f32;
        let active_cam_x = (focus_x - half_w).clamp(0.0, max_x).round() as u32;
        let active_cam_rect = CropRect {
            x: active_cam_x,
            y: geo.camera_rect.y,
            width: geo.camera_rect.width,
            height: geo.camera_rect.height,
        };

        Self::stroke_rect(&mut raw_src, &geo.burned_logo_rect, 6, Rgba([250, 204, 21, 255]));
        Self::stroke_rect(&mut raw_src, &geo.slide_rect, 6, Rgba([56, 189, 248, 255]));
        Self::stroke_rect(&mut raw_src, &active_cam_rect, 8, Rgba([52, 211, 153, 255]));

        let monitor_16x9 = imageops::resize(
            &raw_src,
            BEAMER_MONITOR_PREVIEW_W,
            BEAMER_MONITOR_PREVIEW_H,
            imageops::FilterType::Triangle,
        );

        Ok((
            (
                BEAMER_MONITOR_PREVIEW_W,
                BEAMER_MONITOR_PREVIEW_H,
                monitor_16x9.into_raw(),
            ),
            composed_9x16,
        ))
    }

    fn fill_rect(img: &mut RgbaImage, rect: &CropRect, color: Rgba<u8>) {
        let (w, h) = img.dimensions();
        let x0 = rect.x.min(w);
        let y0 = rect.y.min(h);
        let x1 = rect.x.saturating_add(rect.width).min(w);
        let y1 = rect.y.saturating_add(rect.height).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                img.put_pixel(x, y, color);
            }
        }
    }

    fn stroke_rect(img: &mut RgbaImage, rect: &CropRect, thickness: u32, color: Rgba<u8>) {
        let top = CropRect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: thickness,
        };
        let bottom = CropRect {
            x: rect.x,
            y: rect.y.saturating_add(rect.height).saturating_sub(thickness),
            width: rect.width,
            height: thickness,
        };
        let left = CropRect {
            x: rect.x,
            y: rect.y,
            width: thickness,
            height: rect.height,
        };
        let right = CropRect {
            x: rect.x.saturating_add(rect.width).saturating_sub(thickness),
            y: rect.y,
            width: thickness,
            height: rect.height,
        };
        for edge in [&top, &bottom, &left, &right] {
            Self::fill_rect(img, edge, color);
        }
    }
}
