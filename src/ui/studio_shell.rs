//! 3-Column macOS Studio Shell Layout and Navigation for Keryx.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018` .. `TC-KRX-022`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, AppKit Invariants)

use crate::ui::inspector_panel::{render_inspector_panel, InspectorParams};
use crate::ui::sidebar_panel::render_sidebar_panel;
use crate::ui::step_audio_zones::StepAudioZones;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::theme::StudioThemeTokens;
use egui::{pos2, vec2, Align, CornerRadius, Layout, Rect, Stroke, StrokeKind};
use egui_macview::{
    theme::{MacAppearance, MacTheme, WindowControlsStyle},
    MacCanvasFooter, MacCommandPalette, MacMenuBar, MacScrollView, MacSegmentedControl,
    MacSplitOrientation, MacSplitView, MacToastManager, MacToolbar, NSMenu, NSUndoManager,
};

/// Formats uppercase section headers with optical tracking without intermediate allocations.
pub fn format_tracked_small_caps(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for (wi, word) in text.split_whitespace().enumerate() {
        if wi > 0 {
            out.push_str("   ");
        }
        for (ci, ch) in word.chars().enumerate() {
            if ci > 0 {
                out.push('\u{2009}');
            }
            out.extend(ch.to_uppercase());
        }
    }
    out
}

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
    /// AppKit-style undo and redo manager.
    pub undo_manager: NSUndoManager<StudioTab>,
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
    /// Canvas viewport zoom factor.
    pub zoom_factor: f32,
}

impl StudioShell {
    /// Constructs a new `StudioShell` with specified theme and design tokens, seeded with realistic sermon data.
    pub fn new(theme: MacTheme, tokens: StudioThemeTokens) -> Self {
        let theme = theme.with_window_controls_style(WindowControlsStyle::NativeHost);
        let sidebar_w = tokens.sidebar_initial_width;
        let inspector_w = tokens.inspector_initial_width;

        let (step1, step2, step3, step4) = crate::ui::studio_seeder::seed_workflow_steps(&tokens);

        let appearance_idx = match theme.appearance {
            MacAppearance::Aqua => 0,
            MacAppearance::Anthracite => 1,
            MacAppearance::DarkAqua => 2,
        };

        let palette_items = crate::ui::studio_seeder::seed_command_palette_items();

        Self {
            theme,
            tokens,
            appearance_idx,
            window_controls_style: WindowControlsStyle::NativeHost,
            is_maximized: false,
            undo_manager: NSUndoManager::new(),
            toast_manager: MacToastManager::new(),
            palette: MacCommandPalette::new(palette_items),
            active_tab: StudioTab::IngestCut,
            sidebar_width: sidebar_w,
            inspector_width: inspector_w,
            step_ingest: step1,
            step_audio: step2,
            step_text: step3,
            step_shorts: step4,
            open_menu_idx: None,
            highlighted_item_idx: None,
            menus: NSMenu::default_menu_bar(),
            service_status: "Diensten: FFmpeg OK | Ollama OK | YouTube OK".to_string(),
            zoom_factor: 1.0,
        }
    }

    /// Switches the studio appearance mode dynamically and synchronizes egui visuals.
    pub fn set_appearance(&mut self, appearance: MacAppearance, ctx: Option<&egui::Context>) {
        self.theme =
            MacTheme::new(appearance).with_window_controls_style(self.window_controls_style);
        self.appearance_idx = match appearance {
            MacAppearance::Aqua => 0,
            MacAppearance::Anthracite => 1,
            MacAppearance::DarkAqua => 2,
        };
        if let Some(ctx) = ctx {
            self.theme.apply_to_egui(ctx);
        }
    }

    /// Sets the active tab, recording the previous state in the undo stack.
    pub fn set_active_tab(&mut self, tab: StudioTab) {
        if self.active_tab != tab {
            self.undo_manager.push_snapshot(self.active_tab);
            self.active_tab = tab;
        }
    }

    /// Reverts to the previous tab state via the undo manager.
    pub fn undo(&mut self) {
        self.undo_manager.undo(&mut self.active_tab);
    }

    /// Re-applies the reverted tab state via the undo manager.
    pub fn redo(&mut self) {
        self.undo_manager.redo(&mut self.active_tab);
    }

    /// Returns the exact AppKit 24pt budget for the canvas footer.
    pub fn canvas_footer_height(&self) -> f32 {
        self.tokens.canvas_footer_height
    }

    /// Returns human-readable label for the specified studio tab.
    pub fn tab_name(&self, tab: StudioTab) -> &'static str {
        match tab {
            StudioTab::IngestCut => "1. Ingest & Knip",
            StudioTab::AudioZones => "2. Audio-Zones & Herstel",
            StudioTab::TextMetadata => "3. Tekst & YouTube Metadata",
            StudioTab::ShortsStudio => "4. Shorts Studio & Reels",
        }
    }

    /// Handles actions triggered from the command palette or menu bar.
    fn handle_action(&mut self, action: &str) {
        match action {
            "tab.1" => self.set_active_tab(StudioTab::IngestCut),
            "tab.2" => self.set_active_tab(StudioTab::AudioZones),
            "tab.3" => self.set_active_tab(StudioTab::TextMetadata),
            "tab.4" => self.set_active_tab(StudioTab::ShortsStudio),
            "theme.aqua" => self.set_appearance(MacAppearance::Aqua, None),
            "theme.anthracite" => self.set_appearance(MacAppearance::Anthracite, None),
            "theme.dark" => self.set_appearance(MacAppearance::DarkAqua, None),
            "edit.undo" => self.undo(),
            "edit.redo" => self.redo(),
            _ => {}
        }
    }

    /// Renders the complete 3-column Studio Shell window in egui.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.theme.window_controls_style = self.window_controls_style;
        self.theme.apply_to_egui(ui.ctx());

        let theme = self.theme.clone();
        let tokens = self.tokens.clone();

        let full_rect = ui.available_rect_before_wrap();
        ui.painter_at(full_rect).rect(
            full_rect,
            CornerRadius::ZERO,
            theme.window_background(),
            Stroke::new(1.0, theme.separator()),
            StrokeKind::Inside,
        );

        let toolbar_h = theme.toolbar_metrics().height_compact.points();
        let toolbar_rect = Rect::from_min_size(full_rect.min, vec2(full_rect.width(), toolbar_h));

        let mut appearance_to_switch = None;
        let mut is_max = self.is_maximized;
        let cur_mode = self.appearance_idx;
        let control_h = tokens.toolbar_control_height;

        MacToolbar::new("")
            .id("keryx_main_toolbar")
            .compact(true)
            .theme(&theme)
            .window_controls_style(self.window_controls_style)
            .maximized(&mut is_max)
            .show_in_rect(ui, toolbar_rect, |tb_ui| {
                let right_area = tb_ui.max_rect();
                if right_area.width() > 0.0 {
                    let mut right_ui = tb_ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("toolbar_right_controls")
                            .max_rect(right_area)
                            .layout(Layout::right_to_left(Align::Center)),
                    );

                    let mode_labels = ["Licht", "Antraciet", "Donker"];
                    let mut selected_idx = cur_mode;
                    MacSegmentedControl::new(&mode_labels, selected_idx)
                        .theme(&theme)
                        .height(control_h)
                        .show(&mut right_ui, |idx| {
                            selected_idx = idx;
                        });

                    if selected_idx != cur_mode {
                        appearance_to_switch = Some(match selected_idx {
                            0 => MacAppearance::Aqua,
                            1 => MacAppearance::Anthracite,
                            _ => MacAppearance::DarkAqua,
                        });
                    }
                }
            });

        self.is_maximized = is_max;

        if let Some(new_app) = appearance_to_switch {
            self.set_appearance(new_app, Some(ui.ctx()));
        }

        let menu_bar_h = tokens.menu_bar_height;
        let menu_bar_rect = Rect::from_min_size(
            pos2(full_rect.min.x, full_rect.min.y + toolbar_h),
            vec2(full_rect.width(), menu_bar_h),
        );
        let mp = ui.painter_at(menu_bar_rect);
        mp.rect_filled(menu_bar_rect, CornerRadius::ZERO, theme.window_background());
        mp.line_segment(
            [
                pos2(menu_bar_rect.min.x, menu_bar_rect.max.y),
                pos2(menu_bar_rect.max.x, menu_bar_rect.max.y),
            ],
            Stroke::new(1.0, theme.separator()),
        );

        let mut menu_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("studio_menu_bar")
                .max_rect(menu_bar_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        menu_ui.add_space(tokens.menu_bar_spacing);
        if let Some(action) = MacMenuBar::new(
            &self.menus,
            &mut self.open_menu_idx,
            &mut self.highlighted_item_idx,
        )
        .theme(&theme)
        .show(&mut menu_ui)
        {
            self.handle_action(&action);
        }

        if ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)
                || i.consume_key(egui::Modifiers::CTRL, egui::Key::K)
                || i.consume_key(egui::Modifiers::MAC_CMD, egui::Key::K)
        }) {
            self.palette.toggle();
        }
        if let Some(action) = self.palette.show(ui.ctx(), &theme) {
            self.handle_action(&action);
        }

        let work_rect = Rect::from_min_max(
            pos2(full_rect.min.x, full_rect.min.y + toolbar_h + menu_bar_h),
            full_rect.max,
        );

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
        let tab_name = self.tab_name(active_tab);
        let service_status = self.service_status.clone();
        let zoom_factor = self.zoom_factor;

        let inspector_params = InspectorParams {
            gate1_approved: self.step_audio.gate1_approved,
            gate2_approved: self.step_text.gate2_approved,
            gate3_approved: self.step_shorts.gate3_approved,
            can_undo: self.undo_manager.can_undo(),
            can_redo: self.undo_manager.can_redo(),
        };

        let step_ingest = &mut self.step_ingest;
        let step_audio = &mut self.step_audio;
        let step_text = &mut self.step_text;
        let step_shorts = &mut self.step_shorts;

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
                        let avail_rect = center_ui.available_rect_before_wrap();
                        center_ui.painter_at(avail_rect).rect_filled(
                            avail_rect,
                            CornerRadius::ZERO,
                            theme.control_background(),
                        );

                        let footer_h = tokens.canvas_footer_height;
                        let scroll_h = avail_rect.height() - footer_h;
                        let scroll_rect =
                            Rect::from_min_size(avail_rect.min, vec2(avail_rect.width(), scroll_h));

                        let mut step_ui = center_ui.new_child(
                            egui::UiBuilder::new()
                                .id_salt("studio_step_canvas")
                                .max_rect(scroll_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );

                        MacScrollView::new("studio_center_scroll")
                            .theme(&theme)
                            .vertical(true)
                            .horizontal(false)
                            .max_height(scroll_h)
                            .max_width(avail_rect.width())
                            .show(&mut step_ui, |scroll_ui| {
                                scroll_ui.add_space(tokens.panel_padding);
                                match active_tab {
                                    StudioTab::IngestCut => {
                                        step_ingest.show(scroll_ui, &theme, &tokens);
                                    }
                                    StudioTab::AudioZones => {
                                        step_audio.show(scroll_ui, &theme, &tokens);
                                    }
                                    StudioTab::TextMetadata => {
                                        step_text.show(scroll_ui, &theme, &tokens);
                                    }
                                    StudioTab::ShortsStudio => {
                                        step_shorts.show(scroll_ui, &theme, &tokens);
                                    }
                                }
                                scroll_ui.add_space(tokens.panel_padding);
                            });

                        let footer_rect = Rect::from_min_size(
                            pos2(avail_rect.min.x, avail_rect.max.y - footer_h),
                            vec2(avail_rect.width(), footer_h),
                        );
                        let mut footer_ui = center_ui.new_child(
                            egui::UiBuilder::new()
                                .id_salt("studio_canvas_footer_ui")
                                .max_rect(footer_rect)
                                .layout(Layout::left_to_right(Align::Center)),
                        );

                        let breadcrumbs = ["Keryx Studio", tab_name];
                        MacCanvasFooter::new(&breadcrumbs, None, zoom_factor)
                            .theme(&theme)
                            .show(&mut footer_ui, footer_rect.width());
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
