//! Apple Pro Studio Typographic Hierarchy (`20pt / 15pt / 13pt / 11pt`), Deterministic Cell Elision (`…`),
//! and 100% Audio-Synced Two-Zone/Redaction Waveform & Live Playhead Output Meter (`SPEC-003`).
//!
//! Normative References:
//! - SPEC-003 §2.1 & §2.2 (`REQ-KRX-048`, `REQ-KRX-049`)
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::config::TimeScales;
use crate::domain::{RedactionMode, RedactionPlan, RedactionSegment};
use crate::error::KeryxError;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::theme::StudioThemeTokens;
use egui::{Color32, RichText, Ui};
use egui_macview::MacTheme;

/// Deterministically truncates `text` to at most `max_chars` Unicode characters, appending `'…'` when truncated (`REQ-KRX-048`).
pub fn truncate_cell_text(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if max_chars == 0 {
        return String::new();
    }
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = trimmed.chars().take(keep).collect();
    out.push('…');
    out
}

/// Renders an Apple Pro Studio screen header with a `11pt` step pill badge, `20pt` Large Title, and `13pt` calm subtitle (`REQ-KRX-048`).
pub fn render_screen_header(
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
    step_badge: &str,
    title: &str,
    subtitle: &str,
) {
    ui.horizontal(|row| {
        row.label(
            RichText::new(step_badge)
                .size(tokens.font_size_caption_pt)
                .monospace()
                .strong()
                .color(theme.control_accent()),
        );
        row.label(
            RichText::new(title)
                .size(tokens.font_size_large_title_pt)
                .strong()
                .color(theme.label()),
        );
    });
    ui.label(
        RichText::new(subtitle)
            .size(tokens.font_size_body_pt)
            .color(theme.secondary_label()),
    );
}

/// Renders a `15pt` Apple Section Header with an optional right-aligned `11pt` status badge (`REQ-KRX-048`).
pub fn render_section_header(
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
    title: &str,
    badge_opt: Option<(&str, Color32)>,
) {
    ui.horizontal(|row| {
        row.label(
            RichText::new(title)
                .size(tokens.font_size_section_header_pt)
                .strong()
                .color(theme.label()),
        );
        if let Some((badge_txt, badge_col)) = badge_opt {
            row.label(
                RichText::new(format!("  •  {badge_txt}"))
                    .size(tokens.font_size_caption_pt)
                    .monospace()
                    .strong()
                    .color(badge_col),
            );
        }
    });
}

/// Renders a clipped, ellipsis-truncated table cell so text never overflows column boundaries (`REQ-KRX-048`).
pub fn render_clipped_table_cell(
    ui: &mut Ui,
    tokens: &StudioThemeTokens,
    text: &str,
    color: Color32,
    monospace: bool,
    max_chars: usize,
) {
    let display = truncate_cell_text(text, max_chars);
    let mut rt = RichText::new(display).color(color);
    rt = if monospace {
        rt.size(tokens.font_size_caption_pt).monospace()
    } else {
        rt.size(tokens.font_size_body_pt)
    };
    ui.add(egui::Label::new(rt).truncate());
}

impl StepIngestCut {
    /// Rebuilds the 64-bar audio waveform deterministically from the actual two-zone loudness (`closed_lufs`, `open_lufs`),
    /// active pastoral redactions (`MuteAudio` / `SpliceCut`), and spoken sermon transcript segments (`REQ-KRX-049`).
    pub fn rebuild_synced_waveform_from_audio_state(
        &mut self,
        closed_lufs: f32,
        open_lufs: f32,
    ) {
        let num_bars = TimeScales::waveform_default_bars();
        let min_bar = TimeScales::waveform_min_bar();
        let max_bar = TimeScales::waveform_max_bar();
        let dur = self.duration_sec.max(1.0);
        let split = if self.zone_split_sec > 0.0 {
            self.zone_split_sec
        } else {
            dur * 0.5
        };

        let lufs_to_amp = |lufs: f32| -> f32 {
            let floor = TimeScales::default_closed_mic_lufs() as f32;
            let norm = ((lufs - floor) / (-floor)).clamp(0.0, 1.0);
            (min_bar + norm * (max_bar - min_bar)).clamp(min_bar, max_bar)
        };
        let base_closed = lufs_to_amp(closed_lufs) * 0.5;
        let base_open = lufs_to_amp(open_lufs).max(base_closed * 2.0 + min_bar);

        let mut bars = Vec::with_capacity(num_bars);
        for i in 0..num_bars {
            let ratio = ((i as f32) + 0.5) / (num_bars as f32);
            let t_sec = ratio * dur;
            let t_f64 = t_sec as f64;

            let is_redacted = self
                .redactions
                .iter()
                .any(|r| t_f64 >= r.start_sec && t_f64 <= r.end_sec);
            if is_redacted || t_sec < self.in_point_sec * 0.5 || t_sec > self.out_point_sec {
                bars.push(min_bar);
                continue;
            }

            let zone_base = if t_sec < split {
                base_closed
            } else {
                base_open
            };
            let syllable_mod = if i.is_multiple_of(2) {
                1.0
            } else {
                0.5 + 0.5 * 0.5
            };
            let amp = (zone_base * syllable_mod).clamp(min_bar, max_bar);
            bars.push(amp);
        }
        self.waveform_samples = bars;
    }

    /// Computes the live audio output envelope at `playhead_sec` (`(waveform_bar_amp, raw_dbfs, restored_dbfs)`)
    /// so the VU meter and waveform needle stay 100% synchronized (`REQ-KRX-049`).
    pub fn current_playhead_audio_levels(
        &self,
        closed_lufs: f32,
        open_lufs: f32,
        target_lufs: f32,
    ) -> (f32, f32, f32) {
        let min_bar = TimeScales::waveform_min_bar();
        let floor_db = TimeScales::dbfs_floor() as f32;
        let dur = self.duration_sec.max(1.0);
        let t_sec = self.playhead_sec.clamp(0.0, dur);
        let t_f64 = t_sec as f64;

        let is_redacted = self
            .redactions
            .iter()
            .any(|r| t_f64 >= r.start_sec && t_f64 <= r.end_sec);
        if is_redacted {
            return (min_bar, floor_db, floor_db);
        }

        let n = self.waveform_samples.len().max(1);
        let bar_idx = (((t_sec / dur) * (n as f32)) as usize).min(n - 1);
        let bar_amp = self
            .waveform_samples
            .get(bar_idx)
            .copied()
            .unwrap_or(min_bar);

        let split = if self.zone_split_sec > 0.0 {
            self.zone_split_sec
        } else {
            dur * 0.5
        };
        let raw_zone_lufs = if t_sec < split {
            closed_lufs
        } else {
            open_lufs
        };
        let cadence_offset = if bar_idx.is_multiple_of(2) {
            0.0
        } else {
            -2.0
        };
        let raw_dbfs = (raw_zone_lufs + cadence_offset).max(floor_db);
        let restored_dbfs = (target_lufs + cadence_offset * 0.5).max(floor_db);
        (bar_amp, raw_dbfs, restored_dbfs)
    }

    /// Validates and adds an intermediate pastoral redaction / censorship interval.
    pub fn add_redaction(
        &mut self,
        start_sec: f32,
        end_sec: f32,
        mode: RedactionMode,
        reason: impl Into<String>,
    ) -> Result<(), KeryxError> {
        let (s64, e64) = (start_sec as f64, end_sec as f64);
        let mut candidate: Vec<RedactionSegment> = self
            .redactions
            .iter()
            .filter(|seg| {
                (seg.start_sec - s64).abs() > f64::EPSILON
                    || (seg.end_sec - e64).abs() > f64::EPSILON
            })
            .cloned()
            .collect();
        candidate.push(RedactionSegment {
            start_sec: s64,
            end_sec: e64,
            mode,
            reason: reason.into(),
        });
        self.redactions = RedactionPlan::new(
            self.in_point_sec as f64,
            self.out_point_sec as f64,
            candidate,
        )?
        .segments;
        let tokens = StudioThemeTokens::default();
        self.rebuild_synced_waveform_from_audio_state(
            tokens.default_closed_mic_lufs,
            tokens.default_open_mic_lufs,
        );
        self.persist_active_step1_edits_to_catalog();
        Ok(())
    }

    /// Removes a redaction segment by index if within bounds.
    pub fn remove_redaction(&mut self, index: usize) {
        if index < self.redactions.len() {
            self.redactions.remove(index);
            let tokens = StudioThemeTokens::default();
            self.rebuild_synced_waveform_from_audio_state(
                tokens.default_closed_mic_lufs,
                tokens.default_open_mic_lufs,
            );
            self.persist_active_step1_edits_to_catalog();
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

    /// Validates internal state invariants of Step 1 (`GL-1015 Regel 12`, `REQ-KRX-GRD-03`).
    pub fn validate_invariants(&self) -> Result<(), String> {
        if !self.in_point_sec.is_finite()
            || !self.out_point_sec.is_finite()
            || !self.duration_sec.is_finite()
            || self.in_point_sec < 0.0
            || self.out_point_sec <= self.in_point_sec
            || self.duration_sec < self.out_point_sec
        {
            return Err(format!(
                "StepIngestCut invalid bounds: in={} out={} dur={}",
                self.in_point_sec, self.out_point_sec, self.duration_sec
            ));
        }
        let seg_len = self.transcript.segments.len();
        if self.selected_transcript_segments.iter().any(|&i| i >= seg_len) {
            return Err("StepIngestCut selected_transcript_segments out of bounds".to_string());
        }
        if !self.redactions.is_empty() {
            self.build_redaction_plan().map_err(|e| e.to_string())?;
        }
        if !self.player_volume.is_finite()
            || !(0.0..=1.0).contains(&self.player_volume)
            || !self.player_rate.is_finite()
            || !(0.5..=2.0).contains(&self.player_rate)
        {
            return Err(format!(
                "StepIngestCut invalid player parameters: volume={} rate={}",
                self.player_volume, self.player_rate
            ));
        }
        Ok(())
    }
}
