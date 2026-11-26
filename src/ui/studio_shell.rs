//! 3-Column macOS Studio Shell Layout and Navigation for Keryx.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018` .. `TC-KRX-022`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, AppKit Invariants)

use crate::config::{I18nCatalog, PathsConfig, StudioLocale};
use crate::services::ServiceStatusReport;
use crate::ui::inspector_panel::{render_inspector_panel, InspectorParams};
pub use crate::ui::sidebar_panel::format_tracked_small_caps;
use crate::ui::sidebar_panel::{
    render_center_canvas_and_footer, render_sidebar_panel, render_top_chrome,
};
use crate::ui::step_audio_zones::StepAudioZones;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::studio_shell_state::StudioSnapshot;
use crate::ui::theme::StudioThemeTokens;
use crate::ui::youtube_hub::YouTubeHub;
use crate::ui::youtube_publish::{PublishAction, PublishRequest};
use egui::{Align, Layout};
use egui_macview::{
    theme::{MacAppearance, MacTheme, WindowControlsStyle},
    MacCommandPalette, MacSplitOrientation, MacSplitView, MacToastManager, NSMenu, NSUndoManager,
};

/// Repaint interval while YouTube/DB/download worker jobs are running.
const HUB_POLL_INTERVAL_MS: u64 = 200;

/// Active workflow step or studio view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    /// Step 1: Ingest media and set temporal cut boundaries.
    IngestCut,
    /// Step 2: Audio zone analysis and DSP loudness restoration.
    AudioZones,
    /// Step 3: Clean sermon transcript and YouTube metadata.
    TextMetadata,
    /// Step 4: 9:16 vertical shorts preview and publication.
    ShortsStudio,
}

/// The top-level macOS 3-column Studio Shell.
pub struct StudioShell {
    /// Active design system theme (Aqua, Anthracite, or DarkAqua).
    pub theme: MacTheme,
    /// Data-driven layout dimensions and metrics.
    pub tokens: StudioThemeTokens,
    /// Selected index of the appearance segmented control: 0 = Aqua, 1 = Anthracite, 2 = DarkAqua.
    pub appearance_idx: usize,
    /// Window controls style (traffic lights or caption buttons).
    pub window_controls_style: WindowControlsStyle,
    /// Maximized state flag for the window chrome.
    pub is_maximized: bool,
    /// AppKit-style content-aware undo and redo manager (`REQ-KRX-041-06`).
    pub undo_manager: NSUndoManager<StudioSnapshot>,
    /// System toast notifications manager.
    pub toast_manager: MacToastManager,
    /// Command palette for quick shortcut access (Cmd+K).
    pub palette: MacCommandPalette,
    /// Active workflow tab.
    pub active_tab: StudioTab,
    /// Current width of the left navigation pane.
    pub sidebar_width: f32,
    /// Current width of the right inspector pane.
    pub inspector_width: f32,
    /// Step 1 component.
    pub step_ingest: StepIngestCut,
    /// Step 2 component.
    pub step_audio: StepAudioZones,
    /// Step 3 component.
    pub step_text: StepTextMetadata,
    /// Step 4 component.
    pub step_shorts: StepShortsStudio,
    /// Index of open top-level menu bar menu.
    pub open_menu_idx: Option<usize>,
    /// Index of highlighted menu item.
    pub highlighted_item_idx: Option<usize>,
    /// Menus list for the menu bar.
    pub menus: Vec<NSMenu>,
    /// Background service connectivity status.
    pub service_status: String,
    /// Live YouTube connection, service probes and background YouTube/DB jobs.
    pub youtube: YouTubeHub,
    /// Canvas viewport zoom factor.
    pub zoom_factor: f32,
    /// Active UI & LLM localization language (`NL / EN / DE / ES`) (`REQ-KRX-044-03`).
    pub locale: StudioLocale,
    /// Active localized UI string and prompt catalog (`REQ-KRX-044-03`).
    pub i18n: I18nCatalog,
    /// Configured Home-Laptop Live Bridge URL (`http://127.0.0.1:8090` or Cloudflare Tunnel) (`REQ-KRX-051`).
    pub bridge_url: String,
    /// Whether the WebAssembly studio is synchronized with a Home-Laptop Live Bridge bundle (`REQ-KRX-051`).
    pub bridge_connected: bool,
    /// Dutch status line for the Home-Laptop Live Bridge (`REQ-KRX-051`).
    pub bridge_status_nl: String,
}

impl StudioShell {
    fn from_steps(
        theme: MacTheme,
        tokens: StudioThemeTokens,
        steps: (
            StepIngestCut,
            StepAudioZones,
            StepTextMetadata,
            StepShortsStudio,
        ),
    ) -> Self {
        let theme = theme.with_window_controls_style(WindowControlsStyle::NativeHost);
        let appearance_idx = match theme.appearance {
            MacAppearance::Aqua => 0,
            MacAppearance::Anthracite => 1,
            MacAppearance::DarkAqua => 2,
        };
        Self {
            sidebar_width: tokens.sidebar_initial_width,
            inspector_width: tokens.inspector_initial_width,
            theme,
            tokens,
            appearance_idx,
            window_controls_style: WindowControlsStyle::NativeHost,
            is_maximized: false,
            undo_manager: NSUndoManager::new(),
            toast_manager: MacToastManager::new(),
            palette: MacCommandPalette::new(crate::ui::studio_seeder::seed_command_palette_items()),
            active_tab: StudioTab::IngestCut,
            step_ingest: steps.0,
            step_audio: steps.1,
            step_text: steps.2,
            step_shorts: steps.3,
            open_menu_idx: None,
            highlighted_item_idx: None,
            menus: NSMenu::default_menu_bar(),
            service_status: ServiceStatusReport::checking().status_line(),
            youtube: YouTubeHub::new(),
            zoom_factor: 1.0,
            locale: StudioLocale::Nl,
            i18n: I18nCatalog::for_locale(StudioLocale::Nl),
            bridge_url: crate::services::DEFAULT_LAPTOP_BRIDGE_URL.to_string(),
            bridge_connected: false,
            bridge_status_nl: "Laptop-Bridge gereed (lokale modus / zondag-demo)".to_string(),
        }
    }

    /// Constructs a new `StudioShell` with specified theme and design tokens, seeded with realistic sermon data.
    pub fn new(theme: MacTheme, tokens: StudioThemeTokens) -> Self {
        let steps = crate::ui::studio_seeder::seed_workflow_steps(&tokens);
        Self::from_steps(theme, tokens, steps)
    }

    /// Constructs a new `StudioShell` backed by the live production `sermons.db` catalog and configured media directories.
    pub fn new_with_paths(theme: MacTheme, tokens: StudioThemeTokens, paths: &PathsConfig) -> Self {
        let steps = crate::ui::studio_seeder::load_or_seed_workflow_steps(&tokens, paths);
        Self::from_steps(theme, tokens, steps)
    }

    /// Returns the exact AppKit 24pt budget for the canvas footer.
    pub fn canvas_footer_height(&self) -> f32 {
        self.tokens.canvas_footer_height
    }

    /// Renders the complete 3-column Studio Shell window in egui.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.theme.window_controls_style = self.window_controls_style;
        self.theme.apply_to_egui(ui.ctx());

        let full_rect = ui.available_rect_before_wrap();
        let work_rect = render_top_chrome(self, ui, full_rect);

        let theme = self.theme.clone();
        let tokens = self.tokens.clone();

        let mut work_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("studio_work_area")
                .max_rect(work_rect)
                .layout(Layout::left_to_right(Align::Min)),
        );

        let mut left_split_pos = self.sidebar_width;
        let min_center_w = tokens.min_center_width;
        let available_body_w = work_rect.width() - left_split_pos;
        let mut right_split_pos = (available_body_w - self.inspector_width).max(min_center_w);

        let active_tab = self.active_tab;
        let tab_name = self.tab_name(active_tab).to_string();
        self.youtube.poll();
        if self.youtube.is_busy() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(HUB_POLL_INTERVAL_MS));
        }
        self.service_status = self.youtube.report.status_line();
        let service_status = self.service_status.clone();
        let services_ok = self.youtube.report.all_ok();
        let zoom_factor = self.zoom_factor;

        let prev_video_id = self.step_ingest.active_video_id.clone();
        let prev_in = self.step_ingest.in_point_sec;
        let prev_out = self.step_ingest.out_point_sec;
        let prev_redact_len = self.step_ingest.redactions.len();
        let prev_split = self.step_audio.zone_split_sec;
        self.poll_step2_audio_worker();
        self.poll_step3_text_worker();
        self.poll_step4_render_worker();
        if self.step_audio.is_processing
            || self.step_text.is_aligning
            || self.step_shorts.is_rendering_short
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(HUB_POLL_INTERVAL_MS));
        }
        let inspector_params = InspectorParams {
            gate1_approved: self.step_audio.gate1_approved,
            gate2_approved: self.step_text.gate2_approved,
            gate3_approved: self.step_shorts.gate3_approved,
            can_undo: self.undo_manager.can_undo(),
            can_redo: self.undo_manager.can_redo(),
            sermon_details: self.active_sermon_details(),
        };

        let step_ingest = &mut self.step_ingest;
        let step_audio = &mut self.step_audio;
        let step_text = &mut self.step_text;
        let step_shorts = &mut self.step_shorts;
        let youtube = &mut self.youtube;

        let mut do_undo = false;
        let mut do_redo = false;
        let mut tab_to_switch = None;

        MacSplitView::with_pos(
            "studio_left_split",
            MacSplitOrientation::Horizontal,
            &mut left_split_pos,
        )
        .theme(&theme)
        .min_first(tokens.sidebar_min_width)
        .max_first(tokens.sidebar_max_width)
        .min_second(min_center_w + tokens.inspector_min_width)
        .show(
            &mut work_ui,
            |sidebar_ui| {
                render_sidebar_panel(
                    sidebar_ui,
                    &theme,
                    &tokens,
                    active_tab,
                    &service_status,
                    services_ok,
                    &mut tab_to_switch,
                );
            },
            |body_ui| {
                MacSplitView::with_pos(
                    "studio_right_split",
                    MacSplitOrientation::Horizontal,
                    &mut right_split_pos,
                )
                .theme(&theme)
                .min_first(min_center_w)
                .min_second(tokens.inspector_min_width)
                .show(
                    body_ui,
                    |center_ui| {
                        render_center_canvas_and_footer(
                            center_ui,
                            &theme,
                            &tokens,
                            active_tab,
                            &tab_name,
                            zoom_factor,
                            step_ingest,
                            step_audio,
                            step_text,
                            step_shorts,
                            youtube,
                        );
                    },
                    |inspector_ui| {
                        render_inspector_panel(
                            inspector_ui,
                            &theme,
                            &tokens,
                            inspector_params,
                            &mut do_undo,
                            &mut do_redo,
                        );
                    },
                );
            },
        );

        if self.step_ingest.active_video_id != prev_video_id {
            self.sync_steps_from_active_video();
        } else if (self.step_ingest.in_point_sec - prev_in).abs() > f32::EPSILON
            || (self.step_ingest.out_point_sec - prev_out).abs() > f32::EPSILON
            || self.step_ingest.redactions.len() != prev_redact_len
            || (self.step_audio.zone_split_sec - prev_split).abs() > f32::EPSILON
        {
            self.step_ingest.zone_split_sec = self.step_audio.zone_split_sec;
            self.step_ingest.rebuild_synced_waveform_from_audio_state(
                self.step_audio.closed_mic_lufs,
                self.step_audio.open_mic_lufs,
            );
            if (self.step_ingest.in_point_sec - prev_in).abs() > f32::EPSILON
                || (self.step_ingest.out_point_sec - prev_out).abs() > f32::EPSILON
                || self.step_ingest.redactions.len() != prev_redact_len
            {
                self.step_audio.invalidate_gate1_and_renders();
            }
        }
        self.poll_step2_audio_worker();
        self.poll_step3_text_worker();
        self.poll_step4_render_worker();
        for msg in self.step_ingest.pending_toasts.drain(..) {
            self.toast_manager.error(&msg);
        }
        for msg in self.youtube.pending_toasts.drain(..) {
            self.toast_manager.error(&msg);
        }
        if let Some(fresh) = self.youtube.jobs.refreshed_catalog.take() {
            self.step_ingest.merge_refreshed_catalog(fresh);
        }
        if let Some((video_id, path)) = self.youtube.jobs.finished_download.take() {
            self.step_ingest.apply_finished_download(&video_id, &path);
        }
        if let Some(action) = self.step_text.pending_publish.take() {
            match PublishRequest::from_studio(action, &self.step_ingest, &self.step_text) {
                Ok(req) => self.youtube.publish(req),
                Err(e) => self.toast_manager.error(e.to_string()),
            }
        }
        if self.youtube.jobs.publish_done.take() == Some(PublishAction::UpdateDescription) {
            self.step_text.mark_youtube_updated();
        }
        if let Some(candidate) = self.step_ingest.pending_short_from_text.take() {
            self.step_shorts.source_video_path = self.step_ingest.video_path.clone();
            self.step_shorts.apply_short_candidate(&candidate);
            tab_to_switch = Some(StudioTab::ShortsStudio);
        }
        if let Some(new_tab) = tab_to_switch {
            self.set_active_tab(new_tab);
        }
        if do_undo {
            self.undo();
        }
        if do_redo {
            self.redo();
        }

        self.sidebar_width = left_split_pos;
        self.inspector_width = (available_body_w - right_split_pos)
            .clamp(tokens.inspector_min_width, tokens.inspector_max_width);

        let ctx = ui.ctx().clone();
        self.toast_manager.show(&ctx, &theme);
    }
}
