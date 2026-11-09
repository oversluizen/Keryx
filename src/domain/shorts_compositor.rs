//! FFmpeg filter complex builder for vertical 9:16 Shorts stack compositions.

use crate::config::{ChurchProfile, TimeScales};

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
}
