//! Step 3: Spoken Sermon Markdown & YouTube Metadata view for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-020`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors)

use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacInputCell, MacSegmentedControl, MacTableColumn, MacTableView,
    MacTheme, MacTokenField,
};
use std::collections::BTreeSet;

/// Step 3 State and Controller: Sermon text editor, chapters, Q&A, and YouTube publication metadata.
#[derive(Debug, Clone)]
pub struct StepTextMetadata {
    /// Active tab in the segmented view: 0 = Markdown text, 1 = YouTube metadata.
    pub selected_tab: usize,
    /// Full spoken sermon transcript formatted in clean Markdown.
    pub markdown_text: String,
    /// Public title for the YouTube video.
    pub youtube_title: String,
    /// Description for the YouTube video (excluding locked footer).
    pub youtube_description: String,
    /// Immutable locked church footer template from `ChurchProfile`.
    pub locked_church_footer: String,
    /// YouTube tag strings.
    pub tags: Vec<String>,
    /// Draft buffer for YouTube tags token field input.
    pub tag_draft: String,
    /// Maximum character budget for tags (typically 500 characters).
    pub max_tags_budget: usize,
    /// Chapter markers: list of (timecode, title) tuples.
    pub chapters: Vec<(String, String)>,
    /// Q&A question-and-answer pairs: list of (question, answer) tuples.
    pub qa_pairs: Vec<(String, String)>,
    /// Selection set for chapters table.
    pub selected_chapter: BTreeSet<usize>,
    /// Selection set for Q&A table.
    pub selected_qa: BTreeSet<usize>,
    /// Human approval flag for Gate 2 (Text & YouTube Metadata).
    pub gate2_approved: bool,
    /// Whether YouTube publication/update metadata has been synchronized.
    pub youtube_updated: bool,
}

impl StepTextMetadata {
    /// Constructs a new `StepTextMetadata` state.
    pub fn new(
        markdown_text: impl Into<String>,
        youtube_title: impl Into<String>,
        youtube_description: impl Into<String>,
        locked_church_footer: impl Into<String>,
        tags: Vec<String>,
        max_tags_budget: usize,
    ) -> Self {
        Self {
            selected_tab: 0,
            markdown_text: markdown_text.into(),
            youtube_title: youtube_title.into(),
            youtube_description: youtube_description.into(),
            locked_church_footer: locked_church_footer.into(),
            tags,
            tag_draft: String::new(),
            max_tags_budget,
            chapters: Vec::new(),
            qa_pairs: Vec::new(),
            selected_chapter: BTreeSet::new(),
            selected_qa: BTreeSet::new(),
            gate2_approved: false,
            youtube_updated: false,
        }
    }

    /// Adds a chapter marker (timecode in HH:MM:SS or MM:SS and descriptive title).
    pub fn add_chapter(&mut self, timecode: impl Into<String>, title: impl Into<String>) {
        self.chapters.push((timecode.into(), title.into()));
    }

    /// Adds a Q&A question-and-answer pair.
    pub fn add_qa(&mut self, question: impl Into<String>, answer: impl Into<String>) {
        self.qa_pairs.push((question.into(), answer.into()));
    }

    /// Calculates total tag character count according to YouTube's counting scheme.
    pub fn tags_char_count(&self) -> usize {
        if self.tags.is_empty() {
            return 0;
        }
        let total_chars: usize = self.tags.iter().map(|t| t.len()).sum();
        total_chars + self.tags.len()
    }

    /// Checks if the current tag list exceeds the configured character budget.
    pub fn is_over_tag_budget(&self) -> bool {
        self.tags_char_count() > self.max_tags_budget
    }

    /// Switches the active segmented view tab.
    pub fn set_selected_tab(&mut self, tab: usize) {
        self.selected_tab = tab;
    }

    /// Sets human approval for Gate 2.
    pub fn approve_gate2(&mut self) {
        self.gate2_approved = true;
    }

    /// Marks the metadata as synchronized to YouTube.
    pub fn mark_youtube_updated(&mut self) {
        self.youtube_updated = true;
    }

    /// Renders the Step 3 Text and Metadata interface.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        ui.label(
            egui::RichText::new("Stap 3: Uitgeschreven Preektekst & YouTube Metadata")
                .strong()
                .color(theme.label()),
        );

        ui.add_space(tokens.row_spacing);

        // Segmented Control
        let tab_options = ["Uitgeschreven Preek (.md)", "YouTube Publicatie & Metadata"];
        let mut cur_tab = self.selected_tab;
        MacSegmentedControl::new(&tab_options, cur_tab)
            .theme(theme)
            .show(ui, |idx| {
                cur_tab = idx;
            });
        self.selected_tab = cur_tab;

        ui.add_space(tokens.panel_padding);

        if self.selected_tab == 0 {
            // View 1: Markdown Sermon Transcript Viewer in MacCard
            ui.label(
                egui::RichText::new("Spreektekst Transcript (Schoon Markdown):")
                    .strong()
                    .color(theme.label()),
            );
            ui.add_space(tokens.row_spacing);
            MacCard::new()
                .theme(theme)
                .show_content(ui, |card_ui, _style| {
                    card_ui.label(
                        egui::RichText::new(&self.markdown_text)
                            .monospace()
                            .color(theme.label()),
                    );
                });
        } else {
            // View 2: YouTube Metadata & Publishing
            ui.label(
                egui::RichText::new("YouTube Videotitel:")
                    .strong()
                    .color(theme.label()),
            );
            MacInputCell::new("yt_title_input", &mut self.youtube_title)
                .placeholder("Voer YouTube videotitel in...")
                .width(tokens.short_preview_width * 2.0)
                .theme(theme)
                .show(ui);

            ui.add_space(tokens.row_spacing);

            ui.label(
                egui::RichText::new("YouTube Beschrijving (Samenvatting):")
                    .strong()
                    .color(theme.label()),
            );
            MacCard::new()
                .theme(theme)
                .show_content(ui, |card_ui, _style| {
                    card_ui
                        .label(egui::RichText::new(&self.youtube_description).color(theme.label()));
                });

            ui.add_space(tokens.row_spacing);

            // Locked Church Footer (Read-only in MacCard)
            ui.label(
                egui::RichText::new("Vergrendeld Kerkprofiel & Footer (Onwijzigbaar):")
                    .color(theme.secondary_label()),
            );
            MacCard::new()
                .theme(theme)
                .show_content(ui, |card_ui, _style| {
                    card_ui.label(
                        egui::RichText::new(&self.locked_church_footer)
                            .monospace()
                            .color(theme.secondary_label()),
                    );
                });

            ui.add_space(tokens.panel_padding);

            // Chapters Table
            ui.label(
                egui::RichText::new("Hoofdstukken (Chapters):")
                    .strong()
                    .color(theme.label()),
            );
            let chapter_cols = [
                MacTableColumn::new("Tijdcode", tokens.inspector_initial_width * 0.5),
                MacTableColumn::new("Titel", tokens.inspector_initial_width),
            ];
            let chapter_count = self.chapters.len();
            MacTableView::new(
                "chapters_table",
                &chapter_cols,
                chapter_count,
                &mut self.selected_chapter,
            )
            .row_height(tokens.table_row_height)
            .theme(theme)
            .show(ui, |cell_ui, row, col| {
                if let Some((timecode, title)) = self.chapters.get(row) {
                    let text = if col == 0 { timecode } else { title };
                    cell_ui.label(egui::RichText::new(text).color(theme.label()));
                }
            });

            ui.add_space(tokens.panel_padding);

            // Tags with Budget Indicator
            let tag_chars = self.tags_char_count();
            let tag_label = format!(
                "YouTube Tags (Budget: {}/{} tekens):",
                tag_chars, self.max_tags_budget
            );
            let tag_color = if self.is_over_tag_budget() {
                theme.system_red()
            } else {
                theme.label()
            };
            ui.label(egui::RichText::new(tag_label).strong().color(tag_color));

            MacTokenField::new("yt_tags_field", &mut self.tags, &mut self.tag_draft)
                .placeholder("Voeg tag toe...")
                .theme(theme)
                .show(ui);

            ui.add_space(tokens.panel_padding);

            // YouTube Update Button
            let update_label = if self.youtube_updated {
                "YouTube Beschrijving Bijgewerkt"
            } else {
                "Werk YouTube-beschrijving Bij"
            };
            let update_btn = MacButtonCell::new(update_label)
                .selected(self.youtube_updated)
                .theme(theme);
            if ui.add(update_btn).clicked() {
                self.mark_youtube_updated();
            }
        }

        ui.add_space(tokens.panel_padding);

        // Gate 2 Approval Button
        let gate2_label = if self.gate2_approved {
            "Gate 2: Goedgekeurd (Tekst & YouTube)"
        } else {
            "Keur Gate 2 Goed (Bevestig Tekst & Metadata)"
        };
        let gate2_btn = MacButtonCell::new(gate2_label)
            .selected(self.gate2_approved)
            .theme(theme);
        if ui.add(gate2_btn).clicked() {
            self.approve_gate2();
        }
    }
}
