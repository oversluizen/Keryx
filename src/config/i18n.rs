//! Data-Driven `i18n` Localization Catalog (`NL / EN / DE / ES`) for Keryx Studio (`WP-3.2 / TC-KRX-044`).
//!
//! Normative References:
//! - SPEC-001 §13 (`REQ-KRX-044-01` .. `REQ-KRX-044-04`)
//! - GL-1015 (Zero Magic Numbers, eSLOC < 300)

use crate::error::KeryxError;
use serde::{Deserialize, Serialize};

/// Supported UI and LLM alignment locales for multi-church deployment (`REQ-KRX-044-01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StudioLocale {
    /// Nederlands (standaard — EBG Het Baken).
    #[default]
    Nl,
    /// English (UK / US / International churches).
    En,
    /// Deutsch (German-speaking churches).
    De,
    /// Español (Spanish-speaking churches).
    Es,
}

impl StudioLocale {
    /// Returns the ISO-639-1 language code (`"nl"`, `"en"`, `"de"`, `"es"`).
    pub fn code(self) -> &'static str {
        match self {
            Self::Nl => "nl",
            Self::En => "en",
            Self::De => "de",
            Self::Es => "es",
        }
    }
}

/// Complete localized UI string and LLM prompt catalog for a [`StudioLocale`] (`REQ-KRX-044-01`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct I18nCatalog {
    /// Target locale of this catalog.
    pub locale: StudioLocale,
    /// Step 1 navigation title.
    pub step1_title: String,
    /// Step 2 navigation title.
    pub step2_title: String,
    /// Step 3 navigation title.
    pub step3_title: String,
    /// Step 4 navigation title.
    pub step4_title: String,
    /// Gate 1 approval label.
    pub gate1_label: String,
    /// Gate 2 approval label.
    pub gate2_label: String,
    /// Gate 3 approval label.
    pub gate3_label: String,
    /// Undo action label.
    pub undo_label: String,
    /// Redo action label.
    pub redo_label: String,
    /// Render 9:16 Short action label.
    pub render_short_label: String,
    /// Preflight summary when all tools are ready.
    pub preflight_ok_label: String,
    /// Preflight summary prefix when tools are missing.
    pub preflight_missing_label: String,
    /// Language directive injected into local Ollama sermon alignment prompts.
    pub ollama_directive: String,
}

impl Default for I18nCatalog {
    fn default() -> Self {
        Self::for_locale(StudioLocale::Nl)
    }
}

impl I18nCatalog {
    /// Returns the canonical translation catalog for `locale`.
    pub fn for_locale(locale: StudioLocale) -> Self {
        match locale {
            StudioLocale::Nl => Self {
                locale,
                step1_title: "1. Ingest & Knip".to_string(),
                step2_title: "2. Audio-Zones & Herstel".to_string(),
                step3_title: "3. Tekst & YouTube Metadata".to_string(),
                step4_title: "4. Shorts Studio & Reels".to_string(),
                gate1_label: "Controle 1 (Audio & Redactie)".to_string(),
                gate2_label: "Controle 2 (Tekst & Podcast)".to_string(),
                gate3_label: "Controle 3 (Shorts & Socials)".to_string(),
                undo_label: "Herstel vorige stap (Undo)".to_string(),
                redo_label: "Opnieuw uitvoeren (Redo)".to_string(),
                render_short_label: "Render 9:16 Short (.mp4 + .srt)".to_string(),
                preflight_ok_label: "Preflight OK: Alle 6 native studio-tools gereed".to_string(),
                preflight_missing_label: "Preflight Waarschuwing: Ontbrekende native tools"
                    .to_string(),
                ollama_directive:
                    "Schrijf alle preektitels, hoofdstukken, samenvattingen en Q&A uitsluitend in verzorgd Nederlands."
                        .to_string(),
            },
            StudioLocale::En => Self {
                locale,
                step1_title: "1. Ingest & Trim".to_string(),
                step2_title: "2. Audio Zones & Restoration".to_string(),
                step3_title: "3. Transcript & YouTube Metadata".to_string(),
                step4_title: "4. Shorts Studio & Reels".to_string(),
                gate1_label: "Review Gate 1 (Audio & Redaction)".to_string(),
                gate2_label: "Review Gate 2 (Text & Podcast)".to_string(),
                gate3_label: "Review Gate 3 (Shorts & Socials)".to_string(),
                undo_label: "Undo previous action".to_string(),
                redo_label: "Redo action".to_string(),
                render_short_label: "Render 9:16 Short (.mp4 + .srt)".to_string(),
                preflight_ok_label: "Preflight OK: All 6 native studio tools ready".to_string(),
                preflight_missing_label: "Preflight Warning: Missing native tools".to_string(),
                ollama_directive:
                    "Write all sermon titles, chapters, summaries, and Q&A strictly in clear English."
                        .to_string(),
            },
            StudioLocale::De => Self {
                locale,
                step1_title: "1. Import & Schnitt".to_string(),
                step2_title: "2. Audio-Zonen & Restaurierung".to_string(),
                step3_title: "3. Predigttext & YouTube-Metadaten".to_string(),
                step4_title: "4. Shorts-Studio & Reels".to_string(),
                gate1_label: "Prüfpunkt 1 (Audio & Zensur)".to_string(),
                gate2_label: "Prüfpunkt 2 (Text & Podcast)".to_string(),
                gate3_label: "Prüfpunkt 3 (Shorts & Socials)".to_string(),
                undo_label: "Rückgängig (Undo)".to_string(),
                redo_label: "Wiederherstellen (Redo)".to_string(),
                render_short_label: "9:16 Short rendern (.mp4 + .srt)".to_string(),
                preflight_ok_label: "Preflight OK: Alle 6 nativen Studio-Tools bereit".to_string(),
                preflight_missing_label: "Preflight-Warnung: Fehlende native Tools".to_string(),
                ollama_directive:
                    "Verfassen Sie alle Predigttitel, Kapitel, Zusammenfassungen und Q&A ausschließlich auf Deutsch."
                        .to_string(),
            },
            StudioLocale::Es => Self {
                locale,
                step1_title: "1. Ingesta y Corte".to_string(),
                step2_title: "2. Zonas de Audio y Restauración".to_string(),
                step3_title: "3. Transcripción y Metadatos YouTube".to_string(),
                step4_title: "4. Estudio de Shorts y Reels".to_string(),
                gate1_label: "Control 1 (Audio y Redacción)".to_string(),
                gate2_label: "Control 2 (Texto y Pódcast)".to_string(),
                gate3_label: "Control 3 (Shorts y Redes)".to_string(),
                undo_label: "Deshacer acción anterior (Undo)".to_string(),
                redo_label: "Rehacer acción (Redo)".to_string(),
                render_short_label: "Renderizar Short 9:16 (.mp4 + .srt)".to_string(),
                preflight_ok_label: "Preflight OK: Las 6 herramientas nativas están listas"
                    .to_string(),
                preflight_missing_label: "Advertencia Preflight: Faltan herramientas nativas"
                    .to_string(),
                ollama_directive:
                    "Escriba todos los títulos del sermón, capítulos, resúmenes y preguntas y respuestas únicamente en español."
                        .to_string(),
            },
        }
    }

    /// Returns the localized Ollama language instruction directive.
    pub fn ollama_language_directive(&self) -> &str {
        &self.ollama_directive
    }

    /// Validates that no required translation entry in the catalog is empty.
    pub fn validate(&self) -> Result<(), KeryxError> {
        for (key, val) in [
            ("step1_title", &self.step1_title),
            ("step2_title", &self.step2_title),
            ("step3_title", &self.step3_title),
            ("step4_title", &self.step4_title),
            ("gate1_label", &self.gate1_label),
            ("gate2_label", &self.gate2_label),
            ("gate3_label", &self.gate3_label),
            ("undo_label", &self.undo_label),
            ("redo_label", &self.redo_label),
            ("render_short_label", &self.render_short_label),
            ("preflight_ok_label", &self.preflight_ok_label),
            ("preflight_missing_label", &self.preflight_missing_label),
            ("ollama_directive", &self.ollama_directive),
        ] {
            if val.trim().is_empty() {
                return Err(KeryxError::Validation(format!(
                    "Empty i18n field '{key}' for locale {:?}",
                    self.locale
                )));
            }
        }
        Ok(())
    }
}
