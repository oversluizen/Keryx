//! Step 1: Ingest, Cut & Pastoral Redaction (Censuur) view for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-019` & `TC-KRX-027`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::{RedactionMode, RedactionPlan, RedactionSegment};
use crate::error::KeryxError;
use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacInputCell, MacPathComponent, MacPathControl, MacPopUpButton,
    MacTableColumn, MacTableView, MacTheme, MacTimelineZone, MacTrimScrubber,
};
use std::collections::BTreeSet;

/// Step 1 State and Controller: Source media ingest, temporal trim boundaries, and pastoral redaction intervals.
#[derive(Debug, Clone)]
pub struct StepIngestCut {
    /// Relative or absolute path to the sermon transcript markdown file.
    pub script_path: String,
    /// Path to the raw full-length video file.
    pub video_path: String,
    /// Start boundary in seconds for the trimmed sermon segment.
    pub in_point_sec: f32,
    /// End boundary in seconds for the trimmed sermon segment.
    pub out_point_sec: f32,
    /// Current temporal playhead cursor position in seconds.
    pub playhead_sec: f32,
    /// Total duration of the raw ingested media in seconds.
    pub duration_sec: f32,
    /// Temporal boundary where audio shifts from ClosedMic to OpenMic.
    pub zone_split_sec: f32,
    /// Intermediate pastoral censorship / privacy redaction intervals.
    pub redactions: Vec<RedactionSegment>,
    /// Selected row indices in the redaction table.
    pub selected_redaction_row: BTreeSet<usize>,
    /// Draft start timestamp input string for adding a redaction interval.
    pub draft_redact_start_sec: String,
    /// Draft end timestamp input string for adding a redaction interval.
    pub draft_redact_end_sec: String,
    /// Draft redaction mode index (`0 = Wegknippen (Cut)`, `1 = Dempen (Mute)`).
    pub draft_redact_mode_idx: usize,
    /// Draft pastoral/privacy reason string for adding a redaction interval.
    pub draft_redact_reason: String,
}

impl StepIngestCut {
    /// Constructs a new `StepIngestCut` state with specified paths and time boundaries.
    pub fn new(
        script_path: impl Into<String>,
        video_path: impl Into<String>,
        in_point_sec: f32,
        out_point_sec: f32,
        duration_sec: f32,
    ) -> Self {
        Self {
            script_path: script_path.into(),
            video_path: video_path.into(),
            in_point_sec,
            out_point_sec,
            playhead_sec: in_point_sec,
            duration_sec,
            zone_split_sec: 0.0,
            redactions: Vec::new(),
            selected_redaction_row: BTreeSet::new(),
            draft_redact_start_sec: String::new(),
            draft_redact_end_sec: String::new(),
            draft_redact_mode_idx: 0,
            draft_redact_reason: String::new(),
        }
    }

    /// Updates the in-point boundary in seconds.
    pub fn set_in_point(&mut self, val: f32) {
        self.in_point_sec = val;
    }

    /// Updates the out-point boundary in seconds.
    pub fn set_out_point(&mut self, val: f32) {
        self.out_point_sec = val;
    }

    /// Validates and adds an intermediate pastoral redaction / censorship interval.
    pub fn add_redaction(
        &mut self,
        start_sec: f32,
        end_sec: f32,
        mode: RedactionMode,
        reason: impl Into<String>,
    ) -> Result<(), KeryxError> {
        let mut candidate = self.redactions.clone();
        candidate.push(RedactionSegment {
            start_sec: start_sec as f64,
            end_sec: end_sec as f64,
            mode,
            reason: reason.into(),
        });
        let plan = RedactionPlan::new(
            self.in_point_sec as f64,
            self.out_point_sec as f64,
            candidate,
        )?;
        self.redactions = plan.segments;
        Ok(())
    }

    /// Removes a redaction segment by index if within bounds.
    pub fn remove_redaction(&mut self, index: usize) {
        if index < self.redactions.len() {
            self.redactions.remove(index);
        }
    }

    /// Builds a validated [`RedactionPlan`] from current outer boundaries and redaction intervals.
    pub fn build_redaction_plan(&self) -> Result<RedactionPlan, KeryxError> {
        RedactionPlan::new(
            self.in_point_sec as f64,
            self.out_point_sec as f64,
            self.redactions.clone(),
        )
    }

    /// Renders the Ingest, Cut, and Pastoral Redaction control interface.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        ui.label(
            egui::RichText::new("Stap 1: Bronbestanden, Tijdsgrenzen & Pastorale Censuur")
                .strong()
                .color(theme.label()),
        );

        ui.add_space(tokens.row_spacing);

        ui.label(
            egui::RichText::new("Gekoppeld Preekscript (.md):").color(theme.secondary_label()),
        );
        let script_comp = [MacPathComponent::file(&self.script_path)];
        MacPathControl::new("script_path_ctrl", &script_comp)
            .theme(theme)
            .show(ui);

        ui.add_space(tokens.row_spacing);

        ui.label(egui::RichText::new("Bronvideo Bestand (.mp4):").color(theme.secondary_label()));
        let video_comp = [MacPathComponent::file(&self.video_path)];
        MacPathControl::new("video_path_ctrl", &video_comp)
            .theme(theme)
            .show(ui);

        ui.add_space(tokens.panel_padding);

        ui.label(
            egui::RichText::new("Tijdlijn, Audio-Zones & Gecensureerde Tijdvakken:")
                .strong()
                .color(theme.label()),
        );

        let mut in_sec = self.in_point_sec as f64;
        let mut out_sec = self.out_point_sec as f64;
        let mut playhead_sec = self.playhead_sec as f64;
        let total_dur = self.duration_sec as f64;

        let split_sec = if self.zone_split_sec > 0.0 {
            self.zone_split_sec as f64
        } else {
            total_dur * 0.5
        };

        let mut zones = vec![
            MacTimelineZone::new(0.0, split_sec, "Zone A: ClosedMic"),
            MacTimelineZone::new(split_sec, total_dur, "Zone B: OpenMic"),
        ];
        for seg in &self.redactions {
            zones.push(MacTimelineZone::new(
                seg.start_sec,
                seg.end_sec,
                seg.mode.label_nl(),
            ));
        }

        MacTrimScrubber::new(
            "ingest_trim_scrubber",
            total_dur,
            &mut in_sec,
            &mut out_sec,
            &mut playhead_sec,
        )
        .waveform(&tokens.sample_waveform)
        .zones(&zones)
        .height(tokens.scrubber_height)
        .theme(theme)
        .show(ui);

        self.in_point_sec = in_sec as f32;
        self.out_point_sec = out_sec as f32;
        self.playhead_sec = playhead_sec as f32;

        ui.add_space(tokens.row_spacing);

        let summary_text = format!(
            "In: {:.1}s  |  Uit: {:.1}s  |  Geknipte Duur: {:.1}s  |  Censuur-blokken: {}",
            self.in_point_sec,
            self.out_point_sec,
            self.out_point_sec - self.in_point_sec,
            self.redactions.len()
        );
        MacCard::new()
            .theme(theme)
            .show_content(ui, |card_ui, _style| {
                card_ui.label(egui::RichText::new(summary_text).color(theme.label()));
            });

        ui.add_space(tokens.panel_padding);

        self.render_redaction_section(ui, theme, tokens);
    }

    fn render_redaction_section(
        &mut self,
        ui: &mut Ui,
        theme: &MacTheme,
        tokens: &StudioThemeTokens,
    ) {
        ui.label(
            egui::RichText::new(
                "Pastorale Censuur & Privacy-Redactie (Pre-Publicatie Video, Audio & Tekst):",
            )
            .strong()
            .color(theme.label()),
        );
        ui.add_space(tokens.row_spacing);

        let cols = [
            MacTableColumn::new("Start (s)", tokens.inspector_initial_width * 0.5),
            MacTableColumn::new("Eind (s)", tokens.inspector_initial_width * 0.5),
            MacTableColumn::new("Actie", tokens.inspector_initial_width * 0.5),
            MacTableColumn::new("Reden", tokens.inspector_initial_width),
        ];
        let row_count = self.redactions.len();
        MacTableView::new(
            "pastoral_redactions_table",
            &cols,
            row_count,
            &mut self.selected_redaction_row,
        )
        .row_height(tokens.table_row_height)
        .theme(theme)
        .show(ui, |cell_ui, row, col| {
            if let Some(seg) = self.redactions.get(row) {
                let txt = match col {
                    0 => format!("{:.1}s", seg.start_sec),
                    1 => format!("{:.1}s", seg.end_sec),
                    2 => seg.mode.label_nl().to_string(),
                    _ => seg.reason.clone(),
                };
                cell_ui.label(egui::RichText::new(txt).color(theme.label()));
            }
        });

        ui.add_space(tokens.row_spacing);

        ui.horizontal(|row_ui| {
            MacInputCell::new("redact_start_input", &mut self.draft_redact_start_sec)
                .placeholder("Start (s)")
                .width(tokens.short_preview_width * 0.5)
                .theme(theme)
                .show(row_ui);
            MacInputCell::new("redact_end_input", &mut self.draft_redact_end_sec)
                .placeholder("Eind (s)")
                .width(tokens.short_preview_width * 0.5)
                .theme(theme)
                .show(row_ui);

            let modes = ["Wegknippen (Cut)", "Dempen (Mute)"];
            let mut mode_idx = self.draft_redact_mode_idx;
            MacPopUpButton::new(&mut mode_idx, &modes)
                .theme(theme)
                .show(row_ui);
            self.draft_redact_mode_idx = mode_idx;

            MacInputCell::new("redact_reason_input", &mut self.draft_redact_reason)
                .placeholder("Reden (bijv. persoonlijke voorbede / Q&A naam)")
                .width(tokens.short_preview_width)
                .theme(theme)
                .show(row_ui);
        });

        ui.add_space(tokens.row_spacing);

        ui.horizontal(|btn_ui| {
            let add_btn = MacButtonCell::new("Voeg Censuur-interval Toe").theme(theme);
            if btn_ui.add(add_btn).clicked() {
                if let (Ok(s), Ok(e)) = (
                    self.draft_redact_start_sec.trim().parse::<f32>(),
                    self.draft_redact_end_sec.trim().parse::<f32>(),
                ) {
                    let mode = if self.draft_redact_mode_idx == 0 {
                        RedactionMode::SpliceCut
                    } else {
                        RedactionMode::MuteAudio
                    };
                    let _ = self.add_redaction(s, e, mode, self.draft_redact_reason.clone());
                }
            }

            if let Some(&sel_idx) = self.selected_redaction_row.iter().next() {
                let del_btn = MacButtonCell::new("Verwijder Geselecteerd Interval").theme(theme);
                if btn_ui.add(del_btn).clicked() {
                    self.remove_redaction(sel_idx);
                    self.selected_redaction_row.clear();
                }
            }
        });
    }
}
