//! Inspector panel for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::studio_ux_controls::render_step4_schedule_controls;
use crate::ui::theme::StudioThemeTokens;
use egui::{CornerRadius, Ui};
use egui_macview::{
    MacButtonCell, MacCard, MacForm, MacInputCell, MacScrollView, MacSegmentedControl,
    MacStackView, MacTheme, MacToggle,
};

/// Parameters passed to the inspector panel renderer.
pub struct InspectorParams {
    /// Approval state of Gate 1 (Audio zones and trim boundaries).
    pub gate1_approved: bool,
    /// Approval state of Gate 2 (Text transcript and metadata).
    pub gate2_approved: bool,
    /// Approval state of Gate 3 (Shorts preview and render).
    pub gate3_approved: bool,
    /// Whether an undo operation is available.
    pub can_undo: bool,
    /// Whether a redo operation is available.
    pub can_redo: bool,
    /// Formatted summary of the currently active sermon video.
    pub sermon_details: String,
}

/// Renders the right inspector pane with workflow gates, sermon details, and history controls.
pub fn render_inspector_panel(
    ui: &mut egui::Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
    params: InspectorParams,
    do_undo: &mut bool,
    do_redo: &mut bool,
) {
    let avail_rect = ui.available_rect_before_wrap();
    ui.painter_at(avail_rect).rect_filled(
        avail_rect,
        CornerRadius::ZERO,
        theme.window_background(),
    );

    MacScrollView::new("studio_inspector_scroll")
        .theme(theme)
        .vertical(true)
        .horizontal(false)
        .max_height(avail_rect.height())
        .max_width(avail_rect.width())
        .show(ui, |scroll_ui| {
            tokens.panel_gap(scroll_ui);
            MacStackView::vertical()
                .theme(theme)
                .show_separators(true)
                .show(scroll_ui, |stack| {
                    stack.add(|s_ui| {
                        s_ui.label(
                            egui::RichText::new("PUBLICATIE CONTROLES")
                                .strong()
                                .color(theme.label()),
                        );
                        tokens.row_gap(s_ui);

                        MacForm::new("inspector_gates_form")
                            .theme(theme)
                            .show(s_ui, |form| {
                                form.row_label("Controle 1 (Audio & Redactie):", |v_ui| {
                                    let txt = if params.gate1_approved {
                                        "Goedgekeurd"
                                    } else {
                                        "In afwachting"
                                    };
                                    v_ui.label(txt);
                                });
                                form.row_label("Controle 2 (Tekst & Podcast):", |v_ui| {
                                    let txt = if params.gate2_approved {
                                        "Goedgekeurd"
                                    } else {
                                        "In afwachting"
                                    };
                                    v_ui.label(txt);
                                });
                                form.row_label("Controle 3 (Shorts & Socials):", |v_ui| {
                                    let txt = if params.gate3_approved {
                                        "Goedgekeurd"
                                    } else {
                                        "Vergrendeld"
                                    };
                                    v_ui.label(txt);
                                });
                            });
                    });

                    stack.add(|s_ui| {
                        s_ui.label(
                            egui::RichText::new("PREEK DETAILS")
                                .strong()
                                .color(theme.label()),
                        );
                        tokens.row_gap(s_ui);

                        MacCard::new().theme(theme).show_content(s_ui, |c_ui, _st| {
                            c_ui.label(
                                egui::RichText::new(&params.sermon_details)
                                    .color(theme.secondary_label()),
                            );
                        });
                    });

                    stack.add(|s_ui| {
                        s_ui.label(
                            egui::RichText::new("HISTORIE & ACTIES")
                                .strong()
                                .color(theme.label()),
                        );
                        tokens.row_gap(s_ui);

                        let undo_btn = MacButtonCell::new("Herstel vorige stap (Undo)")
                            .enabled(params.can_undo)
                            .theme(theme);
                        if s_ui.add(undo_btn).clicked() {
                            *do_undo = true;
                        }

                        tokens.row_gap(s_ui);

                        let redo_btn = MacButtonCell::new("Opnieuw uitvoeren (Redo)")
                            .enabled(params.can_redo)
                            .theme(theme);
                        if s_ui.add(redo_btn).clicked() {
                            *do_redo = true;
                        }
                    });
                });
            tokens.panel_gap(scroll_ui);
        });
}

/// Renders the Podcast RSS 2.0 Feed & Channels tab for [`StepTextMetadata`].
pub(crate) fn render_podcast_rss_section(
    step: &mut StepTextMetadata,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    ui.label(
        egui::RichText::new("Podcast RSS 2.0 Feed & Syndicatie-kanalen (Optie 1):")
            .strong()
            .color(theme.label()),
    );
    tokens.row_gap(ui);
    ui.label(
        egui::RichText::new("Publieke RSS 2.0 Feed URL (podcast.xml):")
            .color(theme.secondary_label()),
    );
    MacInputCell::new("podcast_rss_url_input", &mut step.podcast_rss_url)
        .placeholder("https://media.ebghetbaken.nl/podcast.xml")
        .width(tokens.short_preview_width * 2.0)
        .theme(theme)
        .show(ui);

    tokens.row_gap(ui);
    ui.label(
        egui::RichText::new("Cloudflare R2 / S3 Opslag Bucket:").color(theme.secondary_label()),
    );
    MacInputCell::new("podcast_r2_bucket_input", &mut step.podcast_r2_bucket)
        .placeholder("keryx-baken-podcast")
        .width(tokens.short_preview_width * 2.0)
        .theme(theme)
        .show(ui);

    tokens.panel_gap(ui);
    MacCard::new().theme(theme).show_content(ui, |card_ui, _| {
        let items = [
            (
                &mut step.podcast_spotify_enabled,
                "Spotify for Podcasters (via RSS)",
            ),
            (
                &mut step.podcast_apple_enabled,
                "Apple Podcasts Connect (via RSS)",
            ),
            (
                &mut step.podcast_youtube_music_enabled,
                "YouTube Music & ebghetbaken.nl",
            ),
        ];
        for (idx, (flag, text)) in items.into_iter().enumerate() {
            if idx > 0 {
                tokens.row_gap(card_ui);
            }
            card_ui.horizontal(|row| {
                row.add(MacToggle::new(flag).theme(theme));
                row.label(egui::RichText::new(text).color(theme.label()));
            });
        }
    });

    tokens.panel_gap(ui);
    let pod_label = if step.podcast_published {
        "Podcast MP3 & RSS Feed Gepubliceerd"
    } else {
        "Genereer & Publiceer Podcast RSS (podcast.xml)"
    };
    if ui
        .add(
            MacButtonCell::new(pod_label)
                .selected(step.podcast_published)
                .theme(theme),
        )
        .clicked()
    {
        step.mark_podcast_published();
    }
}

/// Renders the 4-Platform Socials, Schedule Selector, WhatsApp Share, and Controle 3 section for [`StepShortsStudio`].
pub(crate) fn render_socials_and_schedule_section(
    step: &mut StepShortsStudio,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    ui.label(
        egui::RichText::new("Doelplatformen & Publicatie-inplanning:")
            .strong()
            .color(theme.label()),
    );
    tokens.row_gap(ui);

    MacCard::new().theme(theme).show_content(ui, |card_ui, _| {
        card_ui.horizontal(|row| {
            row.add(MacToggle::new(&mut step.publish_yt_shorts).theme(theme));
            row.label(egui::RichText::new("YouTube Shorts").color(theme.label()));
            tokens.panel_gap(row);
            row.add(MacToggle::new(&mut step.publish_ig_reels).theme(theme));
            row.label(egui::RichText::new("Instagram Reels").color(theme.label()));
        });
        tokens.row_gap(card_ui);
        card_ui.horizontal(|row| {
            row.add(MacToggle::new(&mut step.publish_fb_reels).theme(theme));
            row.label(egui::RichText::new("Facebook Reels").color(theme.label()));
            tokens.panel_gap(row);
            row.add(MacToggle::new(&mut step.publish_tiktok).theme(theme));
            row.label(egui::RichText::new("TikTok").color(theme.label()));
        });
    });

    tokens.row_gap(ui);
    let sched_modes = ["Direct publiceren", "Inplannen", "Concept / Verborgen"];
    let mut cur_sched = step.schedule_mode_idx;
    MacSegmentedControl::new(&sched_modes, cur_sched)
        .theme(theme)
        .show(ui, |idx| {
            cur_sched = idx;
        });
    step.schedule_mode_idx = cur_sched;

    if step.schedule_mode_idx == 1 {
        tokens.row_gap(ui);
        render_step4_schedule_controls(step, ui, theme, tokens);
    }

    tokens.row_gap(ui);
    let wa_label = if step.whatsapp_share_copied {
        "WhatsApp / Gemeente-app Deeltekst Gekopieerd"
    } else {
        "Kopieer WhatsApp / Gemeente-app Deeltekst"
    };
    if ui
        .add(
            MacButtonCell::new(wa_label)
                .selected(step.whatsapp_share_copied)
                .theme(theme),
        )
        .clicked()
    {
        let _ = step.copy_whatsapp_share_text_to_ctx(ui.ctx());
    }

    tokens.panel_gap(ui);
    ui.horizontal(|gate_row| {
        let gate3_label = if step.gate3_approved {
            "Controle 3: 9:16 Preview & Metadata Goedgekeurd"
        } else if step.can_approve_gate3() {
            "Keur Controle 3 Goed (Bevestig 9:16 Preview & Metadata)"
        } else {
            "Controle 3 Vergrendeld (Vereist 9:16 Preview-frame & Duur 30-90s)"
        };
        if gate_row
            .add(
                MacButtonCell::new(gate3_label)
                    .enabled(step.can_approve_gate3())
                    .selected(step.gate3_approved)
                    .theme(theme),
            )
            .clicked()
        {
            let _ = step.approve_gate3();
        }
        let render_btn = MacButtonCell::new("Render 9:16 Short (.mp4 + .srt)")
            .enabled(step.gate3_approved && !step.is_rendering_short)
            .selected(step.rendered_short_mp4_path.is_some())
            .theme(theme);
        if gate_row.add(render_btn).clicked() {
            step.pending_render_short = true;
        }
    });
}
