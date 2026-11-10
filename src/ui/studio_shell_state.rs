//! `StudioShell` state helpers: appearance, tab navigation with undo/redo, inspector summary.
//!
//! Split from `studio_shell.rs` to keep each module under the GL-1015 eSLOC limit.

use crate::ui::studio_shell::{StudioShell, StudioTab};
use egui_macview::theme::{MacAppearance, MacTheme};

impl StudioShell {
    /// Switches the studio appearance mode dynamically and synchronizes egui visuals.
    pub fn set_appearance(&mut self, appearance: MacAppearance, ctx: Option<&egui::Context>) {
        self.theme =
            MacTheme::new(appearance).with_window_controls_style(self.window_controls_style);
        self.appearance_idx = match appearance {
            MacAppearance::Aqua => 0,
            MacAppearance::Anthracite => 1,
            MacAppearance::DarkAqua => 2,
        };
        if let Some(ctx) = ctx {
            self.theme.apply_to_egui(ctx);
        }
    }

    /// Sets the active tab, recording the previous state in the undo stack.
    pub fn set_active_tab(&mut self, tab: StudioTab) {
        if self.active_tab != tab {
            self.undo_manager.push_snapshot(self.active_tab);
            self.active_tab = tab;
        }
    }

    /// Reverts to the previous tab state via the undo manager.
    pub fn undo(&mut self) {
        self.undo_manager.undo(&mut self.active_tab);
    }

    /// Re-applies the reverted tab state via the undo manager.
    pub fn redo(&mut self) {
        self.undo_manager.redo(&mut self.active_tab);
    }

    /// Formats the active sermon metadata summary for the right-hand Inspector pane.
    pub fn active_sermon_details(&self) -> String {
        match self
            .step_ingest
            .catalog
            .iter()
            .find(|e| e.video_id == self.step_ingest.active_video_id)
        {
            Some(e) => format!(
                "Datum: {}\nSpreker: {}\nTekst: {}\nBron: {}",
                e.service_date,
                e.speaker,
                e.title_and_scripture(),
                e.video_id
            ),
            None => format!("Bron: {}", self.step_ingest.active_video_id),
        }
    }
}
