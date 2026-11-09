//! Step 3: Spoken Sermon Markdown, YouTube Metadata & Podcast RSS view for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-020` & `TC-KRX-027`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacInputCell, MacSegmentedControl, MacTableColumn, MacTableView,
    MacTheme, MacToggle, MacTokenField,
};
use std::collections::BTreeSet;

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

    /// Sets human approval for Controle 2 (`gate2_approved`).
    pub fn approve_gate2(&mut self) {
        self.gate2_approved = true;
    }

    /// Marks the metadata as synchronized to YouTube.
    pub fn mark_youtube_updated(&mut self) {
        self.youtube_updated = true;
    }

    /// Marks the podcast MP3 and `podcast.xml` feed as published to R2/S3.
    pub fn mark_podcast_published(&mut self) {
        self.podcast_published = true;
    }

    /// Renders the Step 3 Text, YouTube Metadata, and Podcast RSS interface.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        ui.label(
            egui::RichText::new("Stap 3: Uitgeschreven Preektekst, YouTube & Podcast RSS")
                .strong()
                .color(theme.label()),
        );

        ui.add_space(tokens.row_spacing);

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

        ui.add_space(tokens.panel_padding);

        match self.selected_tab {
            0 => {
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
            }
            1 => self.render_youtube_metadata_tab(ui, theme, tokens),
            _ => self.render_podcast_rss_tab(ui, theme, tokens),
        }

        ui.add_space(tokens.panel_padding);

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

        ui.add_space(tokens.row_spacing);

        ui.label(
            egui::RichText::new("YouTube Beschrijving (Samenvatting):")
                .strong()
                .color(theme.label()),
        );
        MacCard::new()
            .theme(theme)
            .show_content(ui, |card_ui, _style| {
                card_ui.label(egui::RichText::new(&self.youtube_description).color(theme.label()));
            });

        ui.add_space(tokens.row_spacing);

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

    fn render_podcast_rss_tab(
        &mut self,
        ui: &mut Ui,
        theme: &MacTheme,
        tokens: &StudioThemeTokens,
    ) {
        ui.label(
            egui::RichText::new("Podcast RSS 2.0 Feed & Syndicatie-kanalen (Optie 1):")
                .strong()
                .color(theme.label()),
        );
        ui.add_space(tokens.row_spacing);

        ui.label(
            egui::RichText::new("Publieke RSS 2.0 Feed URL (podcast.xml):")
                .color(theme.secondary_label()),
        );
        MacInputCell::new("podcast_rss_url_input", &mut self.podcast_rss_url)
            .placeholder("https://media.ebghetbaken.nl/podcast.xml")
            .width(tokens.short_preview_width * 2.0)
            .theme(theme)
            .show(ui);

        ui.add_space(tokens.row_spacing);

        ui.label(
            egui::RichText::new("Cloudflare R2 / S3 Opslag Bucket:").color(theme.secondary_label()),
        );
        MacInputCell::new("podcast_r2_bucket_input", &mut self.podcast_r2_bucket)
            .placeholder("keryx-baken-podcast")
            .width(tokens.short_preview_width * 2.0)
            .theme(theme)
            .show(ui);

        ui.add_space(tokens.panel_padding);

        MacCard::new()
            .theme(theme)
            .show_content(ui, |card_ui, _style| {
                card_ui.horizontal(|row| {
                    row.add(MacToggle::new(&mut self.podcast_spotify_enabled).theme(theme));
                    row.label(
                        egui::RichText::new("Spotify for Podcasters (via RSS)")
                            .color(theme.label()),
                    );
                });
                card_ui.add_space(tokens.row_spacing);
                card_ui.horizontal(|row| {
                    row.add(MacToggle::new(&mut self.podcast_apple_enabled).theme(theme));
                    row.label(
                        egui::RichText::new("Apple Podcasts Connect (via RSS)")
                            .color(theme.label()),
                    );
                });
                card_ui.add_space(tokens.row_spacing);
                card_ui.horizontal(|row| {
                    row.add(MacToggle::new(&mut self.podcast_youtube_music_enabled).theme(theme));
                    row.label(
                        egui::RichText::new("YouTube Music & ebghetbaken.nl").color(theme.label()),
                    );
                });
            });

        ui.add_space(tokens.panel_padding);

        let pod_label = if self.podcast_published {
            "Podcast MP3 & RSS Feed Gepubliceerd"
        } else {
            "Genereer & Publiceer Podcast RSS (podcast.xml)"
        };
        let pod_btn = MacButtonCell::new(pod_label)
            .selected(self.podcast_published)
            .theme(theme);
        if ui.add(pod_btn).clicked() {
            self.mark_podcast_published();
        }
    }
}
