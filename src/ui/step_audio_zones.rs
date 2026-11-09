//! Step 2: Audio Zones & Two-Zone DSP Restoration view for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-019`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors)

use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacLevelIndicator, MacLevelIndicatorStyle, MacProgressControlSize,
    MacProgressIndicator, MacTheme,
};

/// Step 2 State and Controller: Audio zone inspection, LUFS metering and Gate 1 approval.
#[derive(Debug, Clone)]
pub struct StepAudioZones {
    /// Timestamp where audio characteristics shift from ClosedMic to OpenMic.
    pub zone_split_sec: f32,
    /// Measured integrated LUFS of the ClosedMic region (Zone A).
    pub closed_mic_lufs: f32,
    /// Measured integrated LUFS of the OpenMic region (Zone B).
    pub open_mic_lufs: f32,
    /// Target integrated LUFS after fixed-gain and DSP restoration.
    pub restored_lufs: f32,
    /// Peak decibel measurement after restoration.
    pub true_peak_db: f32,
    /// Processing progress ratio between 0.0 and 1.0.
    pub progress: f32,
    /// Whether an active background audio DSP restoration is in progress.
    pub is_processing: bool,
    /// Human approval flag for Gate 1 (Audio Zone & In/Out boundaries).
    pub gate1_approved: bool,
}

impl StepAudioZones {
    /// Constructs a new `StepAudioZones` state with loudness and boundary parameters.
    pub fn new(
        zone_split_sec: f32,
        closed_mic_lufs: f32,
        open_mic_lufs: f32,
        restored_lufs: f32,
        true_peak_db: f32,
    ) -> Self {
        Self {
            zone_split_sec,
            closed_mic_lufs,
            open_mic_lufs,
            restored_lufs,
            true_peak_db,
            progress: 0.0,
            is_processing: false,
            gate1_approved: false,
        }
    }

    /// Sets human approval for Gate 1.
    pub fn approve_gate1(&mut self) {
        self.gate1_approved = true;
    }

    /// Updates processing progress and busy state.
    pub fn set_progress(&mut self, progress: f32, is_processing: bool) {
        self.progress = progress;
        self.is_processing = is_processing;
    }

    /// Renders the Audio Zones and Loudness Restoration monitoring interface.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        ui.label(
            egui::RichText::new("Stap 2: Twee-Zone Audio-Analyse & DSP Restauratie")
                .strong()
                .color(theme.label()),
        );

        ui.add_space(tokens.row_spacing);

        let zone_info = format!(
            "Gedetecteerde Zone-overgang: {:.1}s (Zone A: ClosedMic -> Zone B: OpenMic)",
            self.zone_split_sec
        );
        ui.label(egui::RichText::new(zone_info).color(theme.secondary_label()));

        ui.add_space(tokens.panel_padding);

        // Metering section inside MacCard
        ui.label(
            egui::RichText::new("Luidheidsmonitoring (LUFS & True Peak):")
                .strong()
                .color(theme.label()),
        );

        let meter_range = tokens.lufs_meter_min..=tokens.lufs_meter_max;

        MacCard::new()
            .theme(theme)
            .show_content(ui, |card_ui, _style| {
                // Zone A: Raw ClosedMic Level
                card_ui.label(
                    egui::RichText::new(format!(
                        "Zone A (Gesloten Microfoon): {:.1} LUFS",
                        self.closed_mic_lufs
                    ))
                    .color(theme.secondary_label()),
                );
                MacLevelIndicator::new(self.closed_mic_lufs, meter_range.clone())
                    .warning_value(tokens.lufs_warning_thresh)
                    .critical_value(tokens.lufs_critical_thresh)
                    .length(tokens.level_meter_width)
                    .thickness(tokens.level_meter_height)
                    .style(MacLevelIndicatorStyle::Continuous)
                    .theme(theme)
                    .show(card_ui);

                card_ui.add_space(tokens.row_spacing);

                // Zone B: Raw OpenMic Level
                card_ui.label(
                    egui::RichText::new(format!(
                        "Zone B (Open Zaalmike): {:.1} LUFS",
                        self.open_mic_lufs
                    ))
                    .color(theme.secondary_label()),
                );
                MacLevelIndicator::new(self.open_mic_lufs, meter_range.clone())
                    .warning_value(tokens.lufs_warning_thresh)
                    .critical_value(tokens.lufs_critical_thresh)
                    .length(tokens.level_meter_width)
                    .thickness(tokens.level_meter_height)
                    .style(MacLevelIndicatorStyle::Continuous)
                    .theme(theme)
                    .show(card_ui);

                card_ui.add_space(tokens.row_spacing);

                // Restored Target Level
                card_ui.label(
                    egui::RichText::new(format!(
                        "Gerestaureerd Eindresultaat: {:.1} LUFS (True Peak: {:.1} dB)",
                        self.restored_lufs, self.true_peak_db
                    ))
                    .color(theme.label()),
                );
                MacLevelIndicator::new(self.restored_lufs, meter_range)
                    .warning_value(tokens.lufs_warning_thresh)
                    .critical_value(tokens.lufs_critical_thresh)
                    .peak_hold(self.true_peak_db)
                    .length(tokens.level_meter_width)
                    .thickness(tokens.level_meter_height)
                    .style(MacLevelIndicatorStyle::Continuous)
                    .theme(theme)
                    .show(card_ui);
            });

        ui.add_space(tokens.panel_padding);

        // Progress Section
        if self.is_processing {
            ui.label(
                egui::RichText::new("Restauratie DSP-Filterketen actief...")
                    .color(theme.control_accent()),
            );
            MacProgressIndicator::bar(self.progress)
                .control_size(MacProgressControlSize::Regular)
                .show_percentage(true)
                .theme(theme)
                .show(ui);
            ui.add_space(tokens.row_spacing);
            let time_val = ui.input(|i| i.time);
            MacProgressIndicator::spinning(time_val)
                .control_size(MacProgressControlSize::Small)
                .theme(theme)
                .show(ui);
        }

        ui.add_space(tokens.panel_padding);

        // Controle 1 Approval Button
        let gate1_label = if self.gate1_approved {
            "Controle 1: Goedgekeurd (Audio & Redactie)"
        } else {
            "Keur Controle 1 Goed (Bevestig Audio & Redactie)"
        };

        let btn = MacButtonCell::new(gate1_label)
            .selected(self.gate1_approved)
            .theme(theme);

        if ui.add(btn).clicked() {
            self.approve_gate1();
        }
    }
}
