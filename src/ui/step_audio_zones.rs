//! Step 2: Audio Zones & Two-Zone DSP Restoration view for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-019` & `TC-KRX-038`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::services::{AudioPreviewPlayer, Step2AudioWorkerUpdate};
use crate::ui::apple_typography::{render_screen_header, render_section_header};
use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacLevelIndicator, MacLevelIndicatorStyle, MacProgressControlSize,
    MacProgressIndicator, MacTheme,
};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{mpsc, Arc, Mutex};

/// Pending user action requested from the Step 2 UI canvas and dispatched by [`StudioShell`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step2RequestedAction {
    /// Run live `ffmpeg astats` loudness scan over `[in_point_sec, out_point_sec]`.
    ScanZones,
    /// Extract 10s A/B audio preview (`.wav`) around `zone_split_sec`.
    GenerateAbPreview,
    /// Run full two-zone sermon MP4 + podcast MP3 restoration (requires `gate1_approved`).
    RenderFullRestoration,
}

/// Step 2 State and Controller: Audio zone inspection, LUFS metering, 10s A/B preview, and Controle 1 approval.
#[derive(Clone)]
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
    /// Whether an active background audio DSP job is in progress.
    pub is_processing: bool,
    /// Human approval flag for Controle 1 (Audio Zone & In/Out boundaries).
    pub gate1_approved: bool,
    /// Path to the generated 10s raw audio preview (`_preview_a_raw.wav`), if generated.
    pub preview_a_wav_path: Option<String>,
    /// Path to the generated 10s restored audio preview (`_preview_b_restored.wav`), if generated.
    pub preview_b_wav_path: Option<String>,
    /// Finalized path of `<id>_sermon.mp4` after Controle 1 approved restoration.
    pub restored_sermon_mp4_path: Option<String>,
    /// Finalized path of `<id>_podcast.mp3` after Controle 1 approved restoration.
    pub restored_podcast_mp3_path: Option<String>,
    /// Clear Dutch status or error message for Step 2 audio scanning, preview, and rendering.
    pub status_nl: String,
    /// Pending user action requested on the current UI frame.
    pub pending_action: Option<Step2RequestedAction>,
    pub(crate) worker_rx: Option<Arc<Mutex<mpsc::Receiver<Step2AudioWorkerUpdate>>>>,
    pub(crate) preview_player: Rc<RefCell<AudioPreviewPlayer>>,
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
            preview_a_wav_path: None,
            preview_b_wav_path: None,
            restored_sermon_mp4_path: None,
            restored_podcast_mp3_path: None,
            status_nl: "Gereed voor twee-zone audio-analyse en 10s A/B preview".to_string(),
            pending_action: None,
            worker_rx: None,
            preview_player: Rc::new(RefCell::new(AudioPreviewPlayer::new())),
        }
    }

    /// Sets human approval for Controle 1 (`gate1_approved`).
    pub fn approve_gate1(&mut self) {
        self.gate1_approved = true;
    }

    /// Updates `zone_split_sec` and deterministically revokes Controle 1 approval and any stale render (`REQ-KRX-038-05`).
    pub fn set_zone_split_sec(&mut self, split_sec: f32) {
        self.zone_split_sec = split_sec.max(0.0);
        self.invalidate_gate1_and_renders();
    }

    /// Revokes Controle 1 approval and clears any previously rendered sermon MP4 / podcast MP3 paths (`REQ-KRX-038-05`).
    pub fn invalidate_gate1_and_renders(&mut self) {
        self.gate1_approved = false;
        self.restored_sermon_mp4_path = None;
        self.restored_podcast_mp3_path = None;
    }

    /// Updates processing progress and busy state.
    pub fn set_progress(&mut self, progress: f32, is_processing: bool) {
        self.progress = progress.clamp(0.0, 1.0);
        self.is_processing = is_processing;
    }

    /// Plays the 10-second raw audio preview (`_preview_a_raw.wav`) in-app via `rodio`.
    pub fn play_preview_a(&mut self) {
        if let Some(ref p) = self.preview_a_wav_path.clone() {
            if let Ok(mut player) = self.preview_player.try_borrow_mut() {
                self.status_nl = player.play_wav(Path::new(p), "Preview A: Origineel (10s)");
            }
        }
    }

    /// Plays the 10-second restored audio preview (`_preview_b_restored.wav`) in-app via `rodio`.
    pub fn play_preview_b(&mut self) {
        if let Some(ref p) = self.preview_b_wav_path.clone() {
            if let Ok(mut player) = self.preview_player.try_borrow_mut() {
                self.status_nl =
                    player.play_wav(Path::new(p), "Preview B: Twee-Zone Hersteld (10s)");
            }
        }
    }

    /// Stops any active in-app `rodio` audio preview playback.
    pub fn stop_preview_playback(&mut self) {
        if let Ok(mut player) = self.preview_player.try_borrow_mut() {
            player.stop();
            self.status_nl = "Audio-preview afspelen gestopt".to_string();
        }
    }

    /// Validates internal state invariants of Step 2 (`GL-1015 Regel 12`, `REQ-KRX-GRD-03`, `REQ-KRX-038-06`).
    pub fn validate_invariants(&self) -> Result<(), String> {
        if !self.zone_split_sec.is_finite()
            || !self.closed_mic_lufs.is_finite()
            || !self.open_mic_lufs.is_finite()
            || !self.restored_lufs.is_finite()
            || !self.true_peak_db.is_finite()
            || !(0.0..=1.0).contains(&self.progress)
        {
            return Err("StepAudioZones non-finite meter or out-of-range progress".to_string());
        }
        if !self.gate1_approved
            && (self.restored_sermon_mp4_path.is_some()
                || self.restored_podcast_mp3_path.is_some())
        {
            return Err(
                "StepAudioZones has restored media paths while gate1_approved is false".to_string(),
            );
        }
        Ok(())
    }

    /// Renders the Audio Zones and Loudness Restoration monitoring interface.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        render_screen_header(
            ui,
            theme,
            tokens,
            "STAP 2",
            "Twee-Zone Audio-Analyse & EBU R128 Restauratie",
            "Vergelijk het ruwe kerkzaalgeluid (A) met de herstelde twee-zone preekmix (B) zonder pompend dynaudnorm-effect.",
        );
        tokens.row_gap(ui);

        let split_badge = format!("Zone-Split op {:.1}s", self.zone_split_sec);
        render_section_header(
            ui,
            theme,
            tokens,
            "Automatische Microfoon-Overgang & 10s A/B Vergelijking",
            Some((&split_badge, theme.control_accent())),
        );
        ui.label(
            egui::RichText::new(&self.status_nl)
                .size(tokens.font_size_caption_pt)
                .color(theme.secondary_label()),
        );
        tokens.row_gap(ui);

        ui.horizontal(|act_ui| {
            let scan_btn = MacButtonCell::new("Scan Audio-Zones (ffmpeg astats)")
                .enabled(!self.is_processing)
                .theme(theme);
            if act_ui.add(scan_btn).clicked() {
                self.pending_action = Some(Step2RequestedAction::ScanZones);
            }
            let prev_btn = MacButtonCell::new("Genereer 10s A/B Audio-Preview")
                .enabled(!self.is_processing)
                .theme(theme);
            if act_ui.add(prev_btn).clicked() {
                self.pending_action = Some(Step2RequestedAction::GenerateAbPreview);
            }
            let has_ab = self.preview_a_wav_path.is_some() && self.preview_b_wav_path.is_some();
            if act_ui
                .add(
                    MacButtonCell::new("Beluister A: Origineel")
                        .enabled(has_ab)
                        .theme(theme),
                )
                .clicked()
            {
                self.play_preview_a();
            }
            if act_ui
                .add(
                    MacButtonCell::new("Beluister B: Hersteld")
                        .enabled(has_ab)
                        .theme(theme),
                )
                .clicked()
            {
                self.play_preview_b();
            }
            if act_ui
                .add(MacButtonCell::new("Stop").enabled(has_ab).theme(theme))
                .clicked()
            {
                self.stop_preview_playback();
            }
        });

        tokens.panel_gap(ui);
        self.render_lufs_meters_card(ui, theme, tokens);
        tokens.panel_gap(ui);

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
            tokens.row_gap(ui);
            let time_val = ui.input(|i| i.time);
            MacProgressIndicator::spinning(time_val)
                .control_size(MacProgressControlSize::Small)
                .theme(theme)
                .show(ui);
            tokens.panel_gap(ui);
        }

        ui.horizontal(|gate_ui| {
            let gate1_label = if self.gate1_approved {
                "Controle 1: Goedgekeurd (Audio & Redactie)"
            } else {
                "Keur Controle 1 Goed (Bevestig Audio & Redactie)"
            };
            if gate_ui
                .add(
                    MacButtonCell::new(gate1_label)
                        .selected(self.gate1_approved)
                        .theme(theme),
                )
                .clicked()
            {
                self.approve_gate1();
            }
            let render_btn = MacButtonCell::new("Start Twee-Zone Restauratie (Preek MP4 + Podcast MP3)")
                .enabled(self.gate1_approved && !self.is_processing)
                .selected(self.restored_sermon_mp4_path.is_some())
                .theme(theme);
            if gate_ui.add(render_btn).clicked() {
                self.pending_action = Some(Step2RequestedAction::RenderFullRestoration);
            }
        });
    }

    fn render_lufs_meters_card(&self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        ui.label(
            egui::RichText::new("Luidheidsmonitoring (LUFS & True Peak):")
                .strong()
                .color(theme.label()),
        );
        let meter_range = tokens.lufs_meter_min..=tokens.lufs_meter_max;

        MacCard::new()
            .theme(theme)
            .show_content(ui, |card_ui, _style| {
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
                tokens.row_gap(card_ui);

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
                tokens.row_gap(card_ui);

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
    }
}
