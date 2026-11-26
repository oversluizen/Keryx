//! `egui-macview v0.8.1` Studio UX Controls (`MacDatePicker`, `MacPlayerView`, `MacDisclosureGroup`)
//! and Content-Aware [`StudioSnapshot`] Undo/Redo (`WP-2.1 / TC-KRX-041`).
//!
//! Normative References:
//! - SPEC-001 §10 (`REQ-KRX-041-01` .. `REQ-KRX-041-06`)
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::TextVideoLinker;
use crate::error::KeryxError;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacControlSize, MacDate, MacDatePicker, MacDatePickerElementFlags, MacDatePickerStyle,
    MacDisclosureGroup, MacPlayerControlsStyle, MacPlayerView, MacTheme,
};

/// Returns the default scheduled [`MacDate`] (`2026-11-02 19:00:00`).
pub fn default_scheduled_mac_date() -> MacDate {
    MacDate {
        year: 2026,
        month: 11,
        day: 2,
        hour: 19,
        minute: 0,
        second: 0,
    }
}

/// Validates calendar and clock bounds of a [`MacDate`] (`REQ-KRX-041-01`, `REQ-KRX-041-04`).
pub fn is_valid_mac_date(date: MacDate) -> bool {
    (1970..=2100).contains(&date.year)
        && (1..=12).contains(&date.month)
        && date.day >= 1
        && date.day <= date.days_in_month()
        && date.hour < 24
        && date.minute < 60
        && date.second < 60
}

/// Formats a [`MacDate`] deterministically as an RFC-3339 / ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_mac_date_iso8601(date: MacDate) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        date.year, date.month, date.day, date.hour, date.minute, date.second
    )
}

/// Parses an RFC-3339 / ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`) into a validated [`MacDate`].
pub fn parse_iso8601_to_mac_date(iso: &str) -> Result<MacDate, KeryxError> {
    let trimmed = iso.trim().trim_end_matches('Z');
    let Some((date_part, time_part)) = trimmed.split_once('T') else {
        return Err(KeryxError::Validation(format!(
            "Ongeldig ISO-8601 datumformaat (verwacht YYYY-MM-DDTHH:MM:SSZ): '{iso}'"
        )));
    };
    let d_fields: Vec<&str> = date_part.split('-').collect();
    let t_fields: Vec<&str> = time_part.split(':').collect();
    if d_fields.len() != 3 || t_fields.len() != 3 {
        return Err(KeryxError::Validation(format!(
            "Ongeldige ISO-8601 datum/tijd-componenten: '{iso}'"
        )));
    }
    let parse_u32 = |s: &str| {
        s.parse::<u32>().map_err(|_| {
            KeryxError::Validation(format!("Ongeldig getal in ISO-8601 datum '{iso}': '{s}'"))
        })
    };
    let year = d_fields[0].parse::<i32>().map_err(|_| {
        KeryxError::Validation(format!("Ongeldig jaartal in ISO-8601 datum '{iso}'"))
    })?;
    let date = MacDate {
        year,
        month: parse_u32(d_fields[1])?,
        day: parse_u32(d_fields[2])?,
        hour: parse_u32(t_fields[0])?,
        minute: parse_u32(t_fields[1])?,
        second: parse_u32(t_fields[2])?,
    };
    if !is_valid_mac_date(date) {
        return Err(KeryxError::Validation(format!(
            "Kalenderdatum bestaat niet: '{iso}'"
        )));
    }
    Ok(date)
}

impl StepIngestCut {
    /// Snaps `in_point_sec` to the start timestamp of the selected transcript sentence.
    pub fn snap_in_point_to_selected_text(&mut self) -> Result<f32, KeryxError> {
        let (start_sec, _) = TextVideoLinker::snap_in_out_to_selection(
            &self.transcript,
            &self.selected_transcript_segments,
        )
        .inspect_err(|e| self.record_error_nl(e.to_string()))?;
        let candidate_in = start_sec as f32;
        if candidate_in >= self.out_point_sec {
            let msg = format!(
                "In-punt ({candidate_in:.1}s) moet vóór Uit-punt ({:.1}s) liggen",
                self.out_point_sec
            );
            self.record_error_nl(msg.clone());
            return Err(KeryxError::Validation(msg));
        }
        self.in_point_sec = candidate_in;
        self.playhead_sec = self.in_point_sec;
        self.last_action_error_nl = None;
        self.persist_active_step1_edits_to_catalog();
        self.trigger_frame_if_idle();
        Ok(self.in_point_sec)
    }

    /// Snaps `out_point_sec` to the end timestamp of the selected transcript sentence.
    pub fn snap_out_point_to_selected_text(&mut self) -> Result<f32, KeryxError> {
        let (_, end_sec) = TextVideoLinker::snap_in_out_to_selection(
            &self.transcript,
            &self.selected_transcript_segments,
        )
        .inspect_err(|e| self.record_error_nl(e.to_string()))?;
        let candidate_out = end_sec as f32;
        if candidate_out <= self.in_point_sec {
            let msg = format!(
                "Uit-punt ({candidate_out:.1}s) moet ná In-punt ({:.1}s) liggen",
                self.in_point_sec
            );
            self.record_error_nl(msg.clone());
            return Err(KeryxError::Validation(msg));
        }
        self.out_point_sec = candidate_out;
        self.playhead_sec = self.out_point_sec;
        self.last_action_error_nl = None;
        self.persist_active_step1_edits_to_catalog();
        self.trigger_frame_if_idle();
        Ok(self.out_point_sec)
    }

    /// Advances `playhead_sec` by `dt_sec * player_rate` while `is_playing_preview` is active,
    /// syncing `active_playhead_segment` as a live teleprompter and auto-pausing at `out_point_sec` (`REQ-KRX-041-02`).
    pub fn advance_playback(&mut self, dt_sec: f64) {
        if !self.is_playing_preview || dt_sec <= 0.0 || !dt_sec.is_finite() {
            return;
        }
        let step = (dt_sec as f32) * self.player_rate.clamp(0.5, 2.0);
        let next = self.playhead_sec + step;
        if next >= self.out_point_sec {
            self.playhead_sec = self.out_point_sec;
            self.is_playing_preview = false;
        } else {
            self.playhead_sec = next.max(0.0);
        }
        self.sync_transcript_to_playhead();
    }
}

impl StepShortsStudio {
    /// Updates `scheduled_date`, formats `scheduled_iso8601`, and syncs the active highlight slot (`REQ-KRX-041-01`).
    pub fn set_scheduled_mac_date(&mut self, date: MacDate) {
        if is_valid_mac_date(date) {
            self.scheduled_date = date;
            self.sync_iso8601_from_mac_date();
        }
    }

    /// Synchronizes `scheduled_iso8601` from `scheduled_date` and persists to the active highlight slot.
    pub fn sync_iso8601_from_mac_date(&mut self) {
        self.scheduled_iso8601 = format_mac_date_iso8601(self.scheduled_date);
        self.sync_active_slot_from_fields();
    }

    /// Advances the Step 4 Short preview player progress over `short_duration_sec` and auto-pauses at `1.0` (`REQ-KRX-041-02`).
    pub fn advance_short_playback(&mut self, dt_sec: f64) {
        if !self.short_is_playing || dt_sec <= 0.0 || !dt_sec.is_finite() {
            return;
        }
        let dur = self.short_duration_sec.max(1.0);
        let delta = ((dt_sec as f32) * self.short_player_rate.clamp(0.5, 2.0)) / dur;
        let next = self.short_player_progress + delta;
        if next >= 1.0 {
            self.short_player_progress = 1.0;
            self.short_is_playing = false;
        } else {
            self.short_player_progress = next.clamp(0.0, 1.0);
        }
    }
}

/// Renders the `MacPlayerView` (`Inline`) transport bar for Step 1 (`REQ-KRX-041-02`).
pub fn render_step1_player_view(
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    _tokens: &StudioThemeTokens,
) {
    if step.is_playing_preview {
        let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.5) as f64;
        step.advance_playback(dt);
        ui.ctx().request_repaint();
    }
    let dur = step.duration_sec.max(1.0);
    let mut progress = (step.playhead_sec / dur).clamp(0.0, 1.0);
    let prev_progress = progress;
    ui.add(
        MacPlayerView::new()
            .controls_style(MacPlayerControlsStyle::Inline)
            .duration_secs(dur)
            .is_playing_mut(&mut step.is_playing_preview)
            .progress_mut(&mut progress)
            .volume_mut(&mut step.player_volume)
            .muted_mut(&mut step.player_muted)
            .playback_rate_mut(&mut step.player_rate)
            .theme(theme),
    );
    if (progress - prev_progress).abs() > f32::EPSILON {
        step.playhead_sec = (progress * dur).clamp(0.0, dur);
        step.sync_transcript_to_playhead();
        step.trigger_frame_if_idle();
    }
}

/// Renders the `MacPlayerView` (`Inline`) transport bar for Step 4 Shorts (`REQ-KRX-041-02`).
pub fn render_step4_player_view(
    step: &mut StepShortsStudio,
    ui: &mut Ui,
    theme: &MacTheme,
    _tokens: &StudioThemeTokens,
) {
    if step.short_is_playing {
        let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.5) as f64;
        step.advance_short_playback(dt);
        ui.ctx().request_repaint();
    }
    let dur = step.short_duration_sec.max(1.0);
    ui.add(
        MacPlayerView::new()
            .controls_style(MacPlayerControlsStyle::Inline)
            .duration_secs(dur)
            .is_playing_mut(&mut step.short_is_playing)
            .progress_mut(&mut step.short_player_progress)
            .volume_mut(&mut step.short_player_volume)
            .muted_mut(&mut step.short_player_muted)
            .playback_rate_mut(&mut step.short_player_rate)
            .theme(theme),
    );
}

/// Renders the `MacDatePicker` (`TextFieldAndStepper`) and `MacDisclosureGroup` (`ClockAndCalendar`) in Step 4 (`REQ-KRX-041-01`, `REQ-KRX-041-03`).
pub fn render_step4_schedule_controls(
    step: &mut StepShortsStudio,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    let prev_date = step.scheduled_date;
    ui.horizontal(|row| {
        row.label(
            egui::RichText::new("Publicatiedatum & Tijd (UTC):").color(theme.secondary_label()),
        );
        row.add(
            MacDatePicker::new()
                .date(&mut step.scheduled_date)
                .style(MacDatePickerStyle::TextFieldAndStepper)
                .elements(MacDatePickerElementFlags::DateAndTime)
                .control_size(MacControlSize::Regular)
                .theme(theme),
        );
        row.label(egui::RichText::new(&step.scheduled_iso8601).color(theme.control_accent()));
    });
    tokens.row_gap(ui);
    let mut cal_open = step.calendar_disclosure_open;
    MacDisclosureGroup::new(
        "step4_calendar_disclosure",
        "Visuele Kalender & Klok (ClockAndCalendar)",
        &mut cal_open,
    )
    .theme(theme)
    .show(ui, |cal_ui| {
        cal_ui.add(
            MacDatePicker::new()
                .date(&mut step.scheduled_date)
                .style(MacDatePickerStyle::ClockAndCalendar)
                .elements(MacDatePickerElementFlags::DateAndTime)
                .control_size(MacControlSize::Regular)
                .theme(theme),
        );
    });
    step.calendar_disclosure_open = cal_open;
    if step.scheduled_date != prev_date {
        step.sync_iso8601_from_mac_date();
    }
}
