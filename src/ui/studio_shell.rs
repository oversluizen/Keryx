//! 3-Column macOS Studio Shell Layout and Navigation for Keryx.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors)

use crate::ui::step_audio_zones::StepAudioZones;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::theme::StudioThemeTokens;
use egui_macview::{
    MacCanvasFooter, MacForm, MacMenuBar, MacOutlineView, MacSplitOrientation, MacSplitView,
    MacTheme, MacToastManager, NSMenu, NSUndoManager,
};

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
    /// Active design system theme (Aqua or DarkAqua).
    pub theme: MacTheme,
    /// Data-driven layout dimensions and metrics.
    pub tokens: StudioThemeTokens,
    /// AppKit-style undo and redo manager.
    pub undo_manager: NSUndoManager<StudioTab>,
    /// System toast notifications manager.
    pub toast_manager: MacToastManager,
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
    /// Background service connectivity status.
    pub service_status: String,
    /// Canvas viewport zoom factor.
    pub zoom_factor: f32,
    /// Whether sidebar step 1 row is expanded.
    pub is_expanded_workflow: bool,
}

impl StudioShell {
    /// Constructs a new `StudioShell` with specified theme and design tokens.
    pub fn new(theme: MacTheme, tokens: StudioThemeTokens) -> Self {
        let sidebar_w = tokens.sidebar_initial_width;
        let inspector_w = tokens.inspector_initial_width;

        let step1 = StepIngestCut::new(
            "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-11-01-preek-genocide-ot-cherem-gesproken-tekst.md",
            "D:\\Video\\YTXGTFGjgu0_raw.mp4",
            0.0,
            0.0,
            0.0,
        );
        let step2 = StepAudioZones::new(0.0, 0.0, 0.0, 0.0, 0.0);
        let step3 = StepTextMetadata::new(
            "",
            "",
            "",
            "Over EBG Het Baken: https://www.ebghetbaken.nl",
            Vec::new(),
            500,
        );
        let step4 = StepShortsStudio::new(Vec::new());

        Self {
            theme,
            tokens,
            undo_manager: NSUndoManager::new(),
            toast_manager: MacToastManager::new(),
            active_tab: StudioTab::IngestCut,
            sidebar_width: sidebar_w,
            inspector_width: inspector_w,
            step_ingest: step1,
            step_audio: step2,
            step_text: step3,
            step_shorts: step4,
            open_menu_idx: None,
            highlighted_item_idx: None,
            service_status: "Diensten: FFmpeg OK | Ollama OK | YouTube OK".to_string(),
            zoom_factor: 1.0,
            is_expanded_workflow: true,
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

    /// Renders the complete 3-column Studio Shell window in egui.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme.clone();
        let tokens = self.tokens.clone();

        // 1. Top macOS Menu Bar
        let menus = NSMenu::default_menu_bar();
        let bar = MacMenuBar::new(
            &menus,
            &mut self.open_menu_idx,
            &mut self.highlighted_item_idx,
        )
        .theme(&theme);
        bar.show(ui);

        ui.add_space(tokens.row_spacing);

        // 2. 3-Column Split View: Sidebar + Workspace + Inspector
        let mut left_w = self.sidebar_width;
        let mut outer_split = MacSplitView::with_pos(
            "studio_outer_split",
            MacSplitOrientation::Horizontal,
            &mut left_w,
        )
        .min_first(tokens.sidebar_min_width)
        .max_first(tokens.sidebar_max_width)
        .theme(&theme);

        let outer_container = ui.available_rect_before_wrap();
        let (sidebar_rect, right_rect) = outer_split.split_panes(ui);

        // Render Sidebar
        let mut tab_to_switch = None;
        {
            let mut sidebar_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(sidebar_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            sidebar_ui.label(
                egui::RichText::new("DIENSTEN & WORKFLOW")
                    .strong()
                    .color(theme.secondary_label()),
            );
            sidebar_ui.add_space(tokens.row_spacing);

            let active_tab = self.active_tab;
            MacOutlineView::new("studio_outline")
                .theme(&theme)
                .show(&mut sidebar_ui, |tree| {
                    let steps = [
                        (StudioTab::IngestCut, "1. Ingest & Knip"),
                        (StudioTab::AudioZones, "2. Audio-Zones & Herstel"),
                        (StudioTab::TextMetadata, "3. Tekst & YouTube"),
                        (StudioTab::ShortsStudio, "4. Shorts Studio"),
                    ];

                    for (tab, label) in steps {
                        let is_sel = active_tab == tab;
                        let mut dummy_expanded = false;
                        let resp = tree.row(label, 1, false, &mut dummy_expanded, is_sel, |row| {
                            row.label(label);
                        });
                        if resp.clicked {
                            tab_to_switch = Some(tab);
                        }
                    }
                });
        }

        if let Some(new_tab) = tab_to_switch {
            self.set_active_tab(new_tab);
        }

        self.sidebar_width = left_w;

        // Render Center Workspace + Right Inspector
        {
            let mut right_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(right_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );

            let mut center_split = right_ui.available_width() - self.inspector_width;
            let mut inner_split = MacSplitView::with_pos(
                "studio_inner_split",
                MacSplitOrientation::Horizontal,
                &mut center_split,
            )
            .min_second(tokens.inspector_min_width)
            .theme(&theme);

            let inner_container = right_ui.available_rect_before_wrap();
            let (center_rect, inspector_rect) = inner_split.split_panes(&mut right_ui);

            // Center Workspace
            {
                let mut center_ui = right_ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(center_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );

                egui::ScrollArea::vertical().show(&mut center_ui, |scroll_ui| {
                    match self.active_tab {
                        StudioTab::IngestCut => {
                            self.step_ingest.show(scroll_ui, &theme, &tokens);
                        }
                        StudioTab::AudioZones => {
                            self.step_audio.show(scroll_ui, &theme, &tokens);
                        }
                        StudioTab::TextMetadata => {
                            self.step_text.show(scroll_ui, &theme, &tokens);
                        }
                        StudioTab::ShortsStudio => {
                            self.step_shorts.show(scroll_ui, &theme, &tokens);
                        }
                    }
                });
            }

            // Right Inspector
            {
                let mut inspector_ui = right_ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inspector_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );

                inspector_ui.label(
                    egui::RichText::new("Inspector & Status")
                        .strong()
                        .color(theme.label()),
                );
                inspector_ui.add_space(tokens.row_spacing);

                let gate1 = self.step_audio.gate1_approved;
                let gate2 = self.step_text.gate2_approved;
                let gate3 = self.step_shorts.gate3_approved;
                let status_str = &self.service_status;

                MacForm::new("inspector_form")
                    .theme(&theme)
                    .show(&mut inspector_ui, |form| {
                        form.row_label("Status:", |val_ui| {
                            val_ui.label(
                                egui::RichText::new(status_str).color(theme.secondary_label()),
                            );
                        });
                        form.row_label("Gate 1:", |val_ui| {
                            let text = if gate1 {
                                "Goedgekeurd"
                            } else {
                                "In afwachting"
                            };
                            val_ui.label(text);
                        });
                        form.row_label("Gate 2:", |val_ui| {
                            let text = if gate2 {
                                "Goedgekeurd"
                            } else {
                                "In afwachting"
                            };
                            val_ui.label(text);
                        });
                        form.row_label("Gate 3:", |val_ui| {
                            let text = if gate3 {
                                "Goedgekeurd"
                            } else {
                                "In afwachting"
                            };
                            val_ui.label(text);
                        });
                    });
            }

            right_ui.advance_cursor_after_rect(inner_container);
        }

        ui.advance_cursor_after_rect(outer_container);

        ui.add_space(tokens.row_spacing);

        // 3. Bottom AppKit 24pt Canvas Footer
        let breadcrumbs = ["Keryx Studio", self.tab_name(self.active_tab)];
        let footer = MacCanvasFooter::new(&breadcrumbs, None, self.zoom_factor).theme(&theme);
        let available_w = ui.available_width();
        footer.show(ui, available_w);

        // 4. Toast Overlay
        let ctx = ui.ctx().clone();
        self.toast_manager.show(&ctx, &theme);
    }
}
