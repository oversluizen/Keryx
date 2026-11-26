//! Step 3: Spoken Sermon Markdown, YouTube Metadata & Podcast RSS view for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-020`, `TC-KRX-027` & `TC-KRX-039`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::services::Step3TextWorkerUpdate;
use crate::ui::apple_typography::{render_clipped_table_cell, render_screen_header};
use crate::ui::inspector_panel::render_podcast_rss_section;
use crate::ui::theme::StudioThemeTokens;
use crate::ui::youtube_publish::PublishAction;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacInputCell, MacSegmentedControl, MacTableColumn, MacTableView,
    MacTheme, MacTokenField,
};
use std::collections::BTreeSet;
use std::sync::{mpsc, Arc, Mutex};

/// Step 3 State and Controller: Sermon text editor, chapters, Q&A, YouTube metadata, and Podcast RSS.
#[derive(Debug, Clone)]
pub struct StepTextMetadata {
    /// Active tab in the segmented view: 0 = Markdown text, 1 = YouTube metadata, 2 = Podcast RSS & Kanalen.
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
    /// Whether Spotify for Podcasters syndication is enabled.
    pub podcast_spotify_enabled: bool,
    /// Whether Apple Podcasts Connect syndication is enabled.
    pub podcast_apple_enabled: bool,
    /// Whether YouTube Music podcast syndication is enabled.
    pub podcast_youtube_music_enabled: bool,
    /// Public URL of the self-hosted RSS 2.0 feed (`podcast.xml`).
    pub podcast_rss_url: String,
    /// Cloudflare R2 / S3 bucket name for hosting the MP3 and `podcast.xml`.
    pub podcast_r2_bucket: String,
    /// Whether the Podcast RSS feed and MP3 have been published.
    pub podcast_published: bool,
    /// Human approval flag for Controle 2 (Text, YouTube & Podcast Metadata).
    pub gate2_approved: bool,
    /// Whether YouTube publication/update metadata has been synchronized.
    pub youtube_updated: bool,
    /// Controle 2 approved publication waiting for the shell to start it (`TC-KRX-037`).
    pub pending_publish: Option<PublishAction>,
    /// Whether an asynchronous Whisper or Ollama alignment job is running (`TC-KRX-039`).
    pub is_aligning: bool,
    /// Clear Dutch status or error message for Step 3 Whisper/Ollama alignment.
    pub status_nl: String,
    /// Pending user click on the Ollama alignment action button.
    pub pending_align_request: bool,
    pub(crate) worker_rx: Option<Arc<Mutex<mpsc::Receiver<Step3TextWorkerUpdate>>>>,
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
            podcast_spotify_enabled: true,
            podcast_apple_enabled: true,
            podcast_youtube_music_enabled: true,
            podcast_rss_url: "https://media.ebghetbaken.nl/podcast.xml".to_string(),
            podcast_r2_bucket: "keryx-baken-podcast".to_string(),
            podcast_published: false,
            gate2_approved: false,
            youtube_updated: false,
            pending_publish: None,
            is_aligning: false,
            status_nl: "Gereed voor lokale Ollama-uitlijning (qwen3.5:9b / gemma4)".to_string(),
            pending_align_request: false,
            worker_rx: None,
        }
    }

    /// Renders the Step 3 Text, YouTube Metadata, and Podcast RSS interface.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        render_screen_header(
            ui,
            theme,
            tokens,
            "STAP 3",
            "Uitgeschreven Preektekst, YouTube & Podcast Syndicatie",
            "Lokale AI-uitlijning (Ollama qwen3.5:9b / gemma4) zet het gesproken woord om in leesbare Markdown, hoofdstukken en RSS 2.0.",
        );
        tokens.row_gap(ui);

        ui.horizontal(|top_row| {
            let align_btn = MacButtonCell::new("Start AI-Uitlijning (Ollama)")
                .enabled(!self.is_aligning)
                .theme(theme);
            if top_row.add(align_btn).clicked() {
                self.pending_align_request = true;
            }
            top_row.label(
                egui::RichText::new(&self.status_nl)
                    .size(tokens.font_size_caption_pt)
                    .color(theme.secondary_label()),
            );
        });
        tokens.row_gap(ui);

        let tab_options = [
            "Uitgeschreven Preek (.md)",
            "YouTube Publicatie & Metadata",
            "Podcast RSS & Kanalen",
        ];
        let mut cur_tab = self.selected_tab;
        MacSegmentedControl::new(&tab_options, cur_tab)
            .theme(theme)
            .show(ui, |idx| {
                cur_tab = idx;
            });
        self.selected_tab = cur_tab;
        tokens.panel_gap(ui);

        match self.selected_tab {
            0 => self.render_markdown_and_qa_tab(ui, theme, tokens),
            1 => self.render_youtube_metadata_tab(ui, theme, tokens),
            _ => render_podcast_rss_section(self, ui, theme, tokens),
        }

        tokens.panel_gap(ui);
        let gate2_label = if self.gate2_approved {
            "Controle 2: Goedgekeurd (Tekst & Podcast)"
        } else {
            "Keur Controle 2 Goed (Bevestig Tekst & Podcast)"
        };
        let gate2_btn = MacButtonCell::new(gate2_label)
            .selected(self.gate2_approved)
            .theme(theme);
        if ui.add(gate2_btn).clicked() {
            self.approve_gate2();
        }
    }

    fn render_markdown_and_qa_tab(
        &mut self,
        ui: &mut Ui,
        theme: &MacTheme,
        tokens: &StudioThemeTokens,
    ) {
        ui.label(
            egui::RichText::new("Spreektekst Transcript (Schoon Markdown):")
                .strong()
                .color(theme.label()),
        );
        tokens.row_gap(ui);
        MacCard::new().theme(theme).show_content(ui, |c_ui, _| {
            c_ui.label(
                egui::RichText::new(&self.markdown_text)
                    .monospace()
                    .color(theme.label()),
            );
        });

        tokens.panel_gap(ui);
        ui.label(
            egui::RichText::new("Zaalvragen & Verdieping (Q&A):")
                .strong()
                .color(theme.label()),
        );
        let qa_cols = [
            MacTableColumn::new("Vraag", tokens.inspector_initial_width),
            MacTableColumn::new("Antwoord", tokens.inspector_initial_width),
        ];
        MacTableView::new(
            "qa_pairs_table",
            &qa_cols,
            self.qa_pairs.len(),
            &mut self.selected_qa,
        )
        .row_height(tokens.table_row_height)
        .theme(theme)
        .show(ui, |cell_ui, row, col| {
            if let Some((q, a)) = self.qa_pairs.get(row) {
                let txt = if col == 0 { q } else { a };
                render_clipped_table_cell(cell_ui, tokens, txt, theme.label(), false, 44);
            }
        });
    }

    fn render_youtube_metadata_tab(
        &mut self,
        ui: &mut Ui,
        theme: &MacTheme,
        tokens: &StudioThemeTokens,
    ) {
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

        tokens.row_gap(ui);
        ui.label(
            egui::RichText::new("YouTube Beschrijving (Samenvatting):")
                .strong()
                .color(theme.label()),
        );
        MacCard::new().theme(theme).show_content(ui, |c_ui, _| {
            c_ui.label(egui::RichText::new(&self.youtube_description).color(theme.label()));
        });

        tokens.row_gap(ui);
        ui.label(
            egui::RichText::new("Vergrendeld Kerkprofiel & Footer (Onwijzigbaar):")
                .color(theme.secondary_label()),
        );
        MacCard::new().theme(theme).show_content(ui, |c_ui, _| {
            c_ui.label(
                egui::RichText::new(&self.locked_church_footer)
                    .monospace()
                    .color(theme.secondary_label()),
            );
        });

        tokens.panel_gap(ui);
        ui.label(
            egui::RichText::new("Hoofdstukken (Chapters):")
                .strong()
                .color(theme.label()),
        );
        let chapter_cols = [
            MacTableColumn::new("Tijdcode", tokens.inspector_initial_width * 0.5),
            MacTableColumn::new("Titel", tokens.inspector_initial_width),
        ];
        MacTableView::new(
            "chapters_table",
            &chapter_cols,
            self.chapters.len(),
            &mut self.selected_chapter,
        )
        .row_height(tokens.table_row_height)
        .theme(theme)
        .show(ui, |cell_ui, row, col| {
            if let Some((tc, title)) = self.chapters.get(row) {
                let (txt, mono, max_c) = if col == 0 {
                    (tc.as_str(), true, 12)
                } else {
                    (title.as_str(), false, 44)
                };
                render_clipped_table_cell(cell_ui, tokens, txt, theme.label(), mono, max_c);
            }
        });

        tokens.panel_gap(ui);
        let tag_label = format!(
            "YouTube Tags (Budget: {}/{} tekens):",
            self.tags_char_count(),
            self.max_tags_budget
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

        tokens.panel_gap(ui);
        let update_label = if self.youtube_updated {
            "YouTube Beschrijving Bijgewerkt"
        } else {
            "Werk YouTube-beschrijving Bij"
        };
        ui.horizontal(|row| {
            let update = MacButtonCell::new(update_label)
                .selected(self.youtube_updated)
                .enabled(self.gate2_approved)
                .theme(theme);
            if row.add(update).clicked() {
                let _ = self.request_publish(PublishAction::UpdateDescription);
            }
            let upload = MacButtonCell::new("Upload Preek naar YouTube (standaard privé)")
                .enabled(self.gate2_approved)
                .theme(theme);
            if row.add(upload).clicked() {
                let _ = self.request_publish(PublishAction::UploadSermon);
            }
        });
    }
}
