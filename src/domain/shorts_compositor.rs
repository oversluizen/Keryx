//! FFmpeg filter complex builder for vertical 9:16 Shorts stack compositions.

use crate::config::{ChurchProfile, ShortsCompositionMode, TimeScales};
use crate::error::KeryxError;
use image::{imageops, Rgba, RgbaImage};

/// Shorts compositor creating 9:16 vertical stack videos from splitscreen livestreams.
pub struct ShortsCompositor;

impl ShortsCompositor {
    /// Builds the complete FFmpeg `-filter_complex` string implementing the 4-layer stack layout.
    ///
    /// The stack layers are ordered vertically:
    /// 1. Top banner: Church logo centered in `logo_zone`.
    /// 2. Upper middle: Presentation slide cropped and scaled in `slide_zone`.
    /// 3. Lower middle: Speaker pulpit camera cropped and 2x scaled in `camera_zone`.
    /// 4. Bottom bar: White margin for dark subtitle text in `subtitle_zone`.
    ///
    /// Enforces the mandatory `,setsar=1:1,setdar=9/16` invariant on the output stream.
    pub fn build_stack_filter_complex(
        profile: &ChurchProfile,
        input_video: &str,
        logo_path: &str,
        output_label: &str,
    ) -> String {
        Self::build_stack_filter_complex_with_focus(
            profile,
            input_video,
            logo_path,
            output_label,
            None,
        )
    }

    /// Builds the complete FFmpeg `-filter_complex` string with an optional horizontal camera focus percentage (`0.0..=100.0`).
    pub fn build_stack_filter_complex_with_focus(
        profile: &ChurchProfile,
        _input_video: &str,
        _logo_path: &str,
        output_label: &str,
        camera_crop_x_pct: Option<f32>,
    ) -> String {
        let layout = &profile.shorts_stack_layout;
        let geo = &profile.source_video_geometry;

        // Base canvas
        let canvas = format!(
            "color=c={}:s={}x{}[bg]",
            layout.background_hex, layout.canvas_width, layout.canvas_height
        );

        // Logo layer: scale to logo zone height, center horizontally
        let logo = format!(
            "[1:v]scale=-1:{}[logo];\
             [bg][logo]overlay=(W-w)/2:{}[bg_logo]",
            layout.logo_zone.height, layout.logo_zone.y
        );

        // Slide layer: crop from 16:9 source and scale to slide zone width/height
        let slide = format!(
            "[0:v]crop={}:{}:{}:{},\
             scale={}:{}[slide];\
             [bg_logo][slide]overlay={}:{}[bg_slide]",
            geo.slide_rect.width,
            geo.slide_rect.height,
            geo.slide_rect.x,
            geo.slide_rect.y,
            layout.slide_zone.width,
            layout.slide_zone.height,
            layout.slide_zone.x,
            layout.slide_zone.y
        );

        let cam_x = match camera_crop_x_pct {
            Some(pct) => {
                let ratio = (pct / TimeScales::percent_divisor()).clamp(0.0, 1.0);
                let focus_x = (geo.source_width as f32) * ratio;
                let half_w = (geo.camera_rect.width as f32) * 0.5;
                let max_x = geo.source_width.saturating_sub(geo.camera_rect.width) as f32;
                (focus_x - half_w).clamp(0.0, max_x).round() as u32
            }
            None => geo.camera_rect.x,
        };

        // Camera layer: crop speaker box and scale into camera zone
        let camera = format!(
            "[0:v]crop={}:{}:{}:{},\
             scale={}:{}[cam];\
             [bg_slide][cam]overlay={}:{}[comp]",
            geo.camera_rect.width,
            geo.camera_rect.height,
            cam_x,
            geo.camera_rect.y,
            layout.camera_zone.width,
            layout.camera_zone.height,
            layout.camera_zone.x,
            layout.camera_zone.y
        );

        // Finalize with SAR 1:1 and DAR 9/16 aspect ratio invariants
        let finalize = format!("[comp]setsar=1:1,setdar=9/16[{}]", output_label);

        format!("{};{};{};{};{}", canvas, logo, slide, camera, finalize)
    }

    /// Builds a single-input (`[0:v]`) 9:16 FFmpeg `-filter_complex` string cropping the burned church logo,
    /// presentation slide, and speaker camera directly from `[0:v]` without requiring a separate `[1:v]` logo file.
    pub fn build_single_input_stack_filter_complex(
        profile: &ChurchProfile,
        output_label: &str,
        camera_crop_x_pct: Option<f32>,
    ) -> String {
        let layout = &profile.shorts_stack_layout;
        let geo = &profile.source_video_geometry;

        if layout.composition_mode == ShortsCompositionMode::SingleCameraCenterCrop {
            let (crop_w, crop_h, crop_x) = Self::compute_single_camera_9x16_crop(
                geo.source_width,
                geo.source_height,
                camera_crop_x_pct,
            );
            return format!(
                "[0:v]crop={crop_w}:{crop_h}:{crop_x}:0,scale={}:{},setsar=1:1,setdar=9/16[{output_label}]",
                layout.canvas_width, layout.canvas_height
            );
        }

        let canvas = format!(
            "color=c={}:s={}x{}:d=1[bg]",
            layout.background_hex, layout.canvas_width, layout.canvas_height
        );

        let logo = format!(
            "[0:v]crop={}:{}:{}:{},\
             scale=-1:{}[logo];\
             [bg][logo]overlay=(W-w)/2:{}[bg_logo]",
            geo.burned_logo_rect.width,
            geo.burned_logo_rect.height,
            geo.burned_logo_rect.x,
            geo.burned_logo_rect.y,
            layout.logo_zone.height,
            layout.logo_zone.y
        );

        let slide = format!(
            "[0:v]crop={}:{}:{}:{},\
             scale={}:{}[slide];\
             [bg_logo][slide]overlay={}:{}[bg_slide]",
            geo.slide_rect.width,
            geo.slide_rect.height,
            geo.slide_rect.x,
            geo.slide_rect.y,
            layout.slide_zone.width,
            layout.slide_zone.height,
            layout.slide_zone.x,
            layout.slide_zone.y
        );

        let cam_x = match camera_crop_x_pct {
            Some(pct) => {
                let ratio = (pct / TimeScales::percent_divisor()).clamp(0.0, 1.0);
                let focus_x = (geo.source_width as f32) * ratio;
                let half_w = (geo.camera_rect.width as f32) * 0.5;
                let max_x = geo.source_width.saturating_sub(geo.camera_rect.width) as f32;
                (focus_x - half_w).clamp(0.0, max_x).round() as u32
            }
            None => geo.camera_rect.x,
        };

        let camera = format!(
            "[0:v]crop={}:{}:{}:{},\
             scale={}:{}[cam];\
             [bg_slide][cam]overlay={}:{}[comp]",
            geo.camera_rect.width,
            geo.camera_rect.height,
            cam_x,
            geo.camera_rect.y,
            layout.camera_zone.width,
            layout.camera_zone.height,
            layout.camera_zone.x,
            layout.camera_zone.y
        );

        let finalize = format!("[comp]setsar=1:1,setdar=9/16[{}]", output_label);
        format!("{};{};{};{};{}", canvas, logo, slide, camera, finalize)
    }

    /// Builds a single-input (`[0:v]`) 9:16 FFmpeg `-filter_complex` string spanning `duration_sec` seconds for full Short MP4 rendering (`REQ-KRX-040-02`).
    pub fn build_single_input_video_filter_complex(
        profile: &ChurchProfile,
        output_label: &str,
        camera_crop_x_pct: Option<f32>,
        duration_sec: f64,
    ) -> String {
        let dur = duration_sec.max(1.0);
        Self::build_single_input_stack_filter_complex(profile, output_label, camera_crop_x_pct)
            .replacen(":d=1[bg]", &format!(":d={dur:.2}[bg]"), 1)
    }

    /// Composes a `1080x1920` 9:16 Splitscreen Stack RGBA8 frame in pure Rust via `image` (`REQ-KRX-047-03`).
    pub fn compose_9x16_stack_rgba_frame(
        source_rgba: &[u8],
        src_w: u32,
        src_h: u32,
        profile: &ChurchProfile,
        camera_crop_x_pct: Option<f32>,
    ) -> Result<(u32, u32, Vec<u8>), KeryxError> {
        let Some(src_img) = RgbaImage::from_raw(src_w, src_h, source_rgba.to_vec()) else {
            return Err(KeryxError::Validation(format!(
                "Ongeldige RGBA8 bronbuffer voor {}x{} frame",
                src_w, src_h
            )));
        };
        let layout = &profile.shorts_stack_layout;
        let geo = &profile.source_video_geometry;

        if layout.composition_mode == ShortsCompositionMode::SingleCameraCenterCrop {
            let (crop_w, crop_h, crop_x) =
                Self::compute_single_camera_9x16_crop(src_w, src_h, camera_crop_x_pct);
            let single_crop = imageops::crop_imm(
                &src_img,
                crop_x.min(src_w.saturating_sub(1)),
                0,
                crop_w.min(src_w),
                crop_h.min(src_h),
            )
            .to_image();
            let scaled = imageops::resize(
                &single_crop,
                layout.canvas_width,
                layout.canvas_height,
                imageops::FilterType::Triangle,
            );
            return Ok((layout.canvas_width, layout.canvas_height, scaled.into_raw()));
        }

        let mut canvas = RgbaImage::from_pixel(
            layout.canvas_width,
            layout.canvas_height,
            Rgba([u8::MAX, u8::MAX, u8::MAX, u8::MAX]),
        );

        // 1. Burned logo crop -> scale to logo_zone.height -> center horizontally
        let logo_crop = imageops::crop_imm(
            &src_img,
            geo.burned_logo_rect.x.min(src_w.saturating_sub(1)),
            geo.burned_logo_rect.y.min(src_h.saturating_sub(1)),
            geo.burned_logo_rect.width.min(src_w),
            geo.burned_logo_rect.height.min(src_h),
        )
        .to_image();
        let logo_w = ((geo.burned_logo_rect.width as u64 * layout.logo_zone.height as u64)
            / (geo.burned_logo_rect.height.max(1) as u64))
            .max(1) as u32;
        let logo_scaled = imageops::resize(
            &logo_crop,
            logo_w,
            layout.logo_zone.height,
            imageops::FilterType::Triangle,
        );
        let logo_x = (layout.canvas_width.saturating_sub(logo_w) / 2) as i64;
        imageops::overlay(&mut canvas, &logo_scaled, logo_x, layout.logo_zone.y as i64);

        // 2. Slide crop -> scale to slide_zone
        let slide_crop = imageops::crop_imm(
            &src_img,
            geo.slide_rect.x.min(src_w.saturating_sub(1)),
            geo.slide_rect.y.min(src_h.saturating_sub(1)),
            geo.slide_rect.width.min(src_w),
            geo.slide_rect.height.min(src_h),
        )
        .to_image();
        let slide_scaled = imageops::resize(
            &slide_crop,
            layout.slide_zone.width,
            layout.slide_zone.height,
            imageops::FilterType::Triangle,
        );
        imageops::overlay(
            &mut canvas,
            &slide_scaled,
            layout.slide_zone.x as i64,
            layout.slide_zone.y as i64,
        );

        // 3. Speaker camera crop with horizontal focus (%) -> scale to camera_zone
        let cam_x = match camera_crop_x_pct {
            Some(pct) => {
                let ratio = (pct / TimeScales::percent_divisor()).clamp(0.0, 1.0);
                let focus_x = (geo.source_width as f32) * ratio;
                let half_w = (geo.camera_rect.width as f32) * 0.5;
                let max_x = geo.source_width.saturating_sub(geo.camera_rect.width) as f32;
                (focus_x - half_w).clamp(0.0, max_x).round() as u32
            }
            None => geo.camera_rect.x,
        };
        let cam_crop = imageops::crop_imm(
            &src_img,
            cam_x.min(src_w.saturating_sub(1)),
            geo.camera_rect.y.min(src_h.saturating_sub(1)),
            geo.camera_rect.width.min(src_w),
            geo.camera_rect.height.min(src_h),
        )
        .to_image();
        let cam_scaled = imageops::resize(
            &cam_crop,
            layout.camera_zone.width,
            layout.camera_zone.height,
            imageops::FilterType::Triangle,
        );
        imageops::overlay(
            &mut canvas,
            &cam_scaled,
            layout.camera_zone.x as i64,
            layout.camera_zone.y as i64,
        );

        Ok((layout.canvas_width, layout.canvas_height, canvas.into_raw()))
    }

    /// Computes even-pixel `(crop_w, crop_h, crop_x)` for `SingleCameraCenterCrop` 9:16 extraction (`REQ-KRX-043-01`).
    pub fn compute_single_camera_9x16_crop(
        src_w: u32,
        src_h: u32,
        camera_crop_x_pct: Option<f32>,
    ) -> (u32, u32, u32) {
        let crop_h = (src_h & !1).max(2);
        let raw_w = ((crop_h as u64 * 9) / 16) as u32;
        let crop_w = (raw_w & !1).clamp(2, src_w.max(2));
        let pct = camera_crop_x_pct.unwrap_or(TimeScales::percent_divisor() * 0.5);
        let ratio = (pct / TimeScales::percent_divisor()).clamp(0.0, 1.0);
        let focus_x = (src_w as f32) * ratio;
        let half_w = (crop_w as f32) * 0.5;
        let max_x = src_w.saturating_sub(crop_w) as f32;
        let crop_x = (focus_x - half_w).clamp(0.0, max_x).round() as u32;
        (crop_w, crop_h, crop_x)
    }
}
