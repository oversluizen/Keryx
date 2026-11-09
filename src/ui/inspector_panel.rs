//! Inspector panel for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::ui::theme::StudioThemeTokens;
use egui::CornerRadius;
use egui_macview::{MacButtonCell, MacCard, MacForm, MacScrollView, MacStackView, MacTheme};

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
            scroll_ui.add_space(tokens.panel_padding);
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
                        s_ui.add_space(tokens.row_spacing);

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
                        s_ui.add_space(tokens.row_spacing);

                        MacCard::new().theme(theme).show_content(s_ui, |c_ui, _st| {
                            c_ui.label(
                                egui::RichText::new(
                                    "Datum: 1 Nov 2026\n\
                                     Spreker: Ds. J. Oversluizen\n\
                                     Tekst: Jozua 6 (Cherem)\n\
                                     Bron: YTXGTFGjgu0",
                                )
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
                        s_ui.add_space(tokens.row_spacing);

                        let undo_btn = MacButtonCell::new("Herstel vorige stap (Undo)")
                            .enabled(params.can_undo)
                            .theme(theme);
                        if s_ui.add(undo_btn).clicked() {
                            *do_undo = true;
                        }

                        s_ui.add_space(tokens.row_spacing);

                        let redo_btn = MacButtonCell::new("Opnieuw uitvoeren (Redo)")
                            .enabled(params.can_redo)
                            .theme(theme);
                        if s_ui.add(redo_btn).clicked() {
                            *do_redo = true;
                        }
                    });
                });
            scroll_ui.add_space(tokens.panel_padding);
        });
}
