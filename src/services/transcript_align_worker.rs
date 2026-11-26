//! Milestone 1 (`WP-1.2 / TC-KRX-039`): Redaction-Shielded Sermon Alignment Worker,
//! Clean Spoken Sermon Markdown Archiver, and Locked Church Footer Metadata Builder.
//!
//! Grounded in `SPEC-001` §7 (`REQ-KRX-039-01`..`06`) and `GL-1015`.

use crate::config::ChurchProfile;
use crate::domain::{
    ChapterItem, MetadataBuilder, QaExchange, RedactionPlan, RedactionSegment,
    SpokenSermonFormatter, TranscriptSection,
};
use crate::error::KeryxError;
use crate::services::{
    OllamaClient, QaPairDto, SermonSectionDto, WhisperArchiveReport, WhisperTranscript,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

impl From<SermonSectionDto> for TranscriptSection {
    fn from(dto: SermonSectionDto) -> Self {
        TranscriptSection {
            title: dto.title,
            timestamp_str: dto.timestamp_str,
            body: dto.body,
        }
    }
}

impl From<QaPairDto> for QaExchange {
    fn from(dto: QaPairDto) -> Self {
        QaExchange {
            questioner: if dto.questioner.trim().is_empty() {
                "Gemeentelid".to_string()
            } else {
                dto.questioner
            },
            question: dto.question,
            speaker: if dto.speaker.trim().is_empty() {
                "Spreker".to_string()
            } else {
                dto.speaker
            },
            answer: dto.answer,
        }
    }
}

/// Complete alignment report produced by [`TranscriptAlignWorker::align_redacted_transcript`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptAlignReport {
    /// Model that produced the alignment (`qwen3.5:9b` or fallback `gemma4:latest`).
    pub model_used: String,
    /// Aligned sermon title.
    pub youtube_title: String,
    /// Sanitized YouTube description (including chapters and locked church footer).
    pub youtube_description: String,
    /// Clean summary text without hallucinated church footers.
    pub clean_summary: String,
    /// Immutable locked church footer rendered from [`ChurchProfile`].
    pub locked_church_footer: String,
    /// Formatted spoken sermon Markdown document (including Q&A section when present).
    pub spoken_markdown: String,
    /// Finalized atomic path `<archive_dir>/<video_id>_spoken_sermon.md`.
    pub archived_markdown_path: PathBuf,
    /// Timed `(timecode, title)` chapter markers.
    pub chapters: Vec<(String, String)>,
    /// Separated `(question_with_author, answer_with_speaker)` Q&A rows for Step 3 UI.
    pub qa_pairs: Vec<(String, String)>,
    /// Budget-fitted YouTube tags (`<= max_tags_total_chars`).
    pub tags: Vec<String>,
}

/// Asynchronous messages emitted by background Step 1/3 Whisper and Ollama workers.
#[derive(Debug, Clone)]
pub enum Step3TextWorkerUpdate {
    /// `whisper-cli` finished and archived `<video_id>_transcript.json`.
    WhisperDone(WhisperArchiveReport),
    /// Ollama alignment finished and archived `<video_id>_spoken_sermon.md`.
    AlignmentDone(TranscriptAlignReport),
    /// Human-readable Dutch error description.
    Error(String),
}

/// Stateless worker applying the Step 1 redaction shield before Ollama alignment and Markdown/Metadata formatting.
pub struct TranscriptAlignWorker;

impl TranscriptAlignWorker {
    /// Default phonetic Whisper correction dictionary for Dutch homiletic terms (`SPEC-001` §1.1.4).
    pub fn default_phonetic_corrections() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert("de buik".to_string(), "de Bijbel".to_string());
        map.insert("Jozef".to_string(), "Jozua".to_string());
        map.insert("mannenbrieven".to_string(), "Amarnabrieven".to_string());
        map.insert(
            "thuis mij luistert".to_string(),
            "thuis meeluistert".to_string(),
        );
        map
    }

    /// Strips all redacted (`SpliceCut` AND `MuteAudio`) words/segments from `transcript` before building the LLM prompt.
    pub fn build_redacted_prompt_transcript(
        transcript: &WhisperTranscript,
        in_point_sec: f64,
        out_point_sec: f64,
        redactions: &[RedactionSegment],
    ) -> Result<String, KeryxError> {
        let as_cuts: Vec<RedactionSegment> = redactions
            .iter()
            .map(|r| {
                RedactionSegment::new(
                    r.start_sec,
                    r.end_sec,
                    crate::domain::RedactionMode::SpliceCut,
                    r.reason.clone(),
                )
            })
            .collect();
        let plan = RedactionPlan::new(in_point_sec, out_point_sec, as_cuts)?;
        let redacted = plan.redact_and_rebase_transcript(transcript);
        let lines: Vec<String> = redacted
            .segments
            .iter()
            .map(|s| format!("[{:.1}s..{:.1}s] {}", s.start, s.end, s.text.trim()))
            .collect();
        Ok(lines.join("\n"))
    }

    /// Runs redaction-shielded Ollama alignment, formats the Spoken Sermon Markdown + Q&A, enforces the Locked Church Footer & 500-char tag budget, and atomically writes `<video_id>_spoken_sermon.md`.
    pub fn align_redacted_transcript(
        client: &OllamaClient,
        transcript: &WhisperTranscript,
        video_id: &str,
        speaker: &str,
        service_date: &str,
        video_url: &str,
        source_script_text: &str,
        in_point_sec: f64,
        out_point_sec: f64,
        redactions: &[RedactionSegment],
        profile: &ChurchProfile,
        max_tags_budget: usize,
        archive_dir: &Path,
    ) -> Result<TranscriptAlignReport, KeryxError> {
        let redacted_prompt_text = Self::build_redacted_prompt_transcript(
            transcript,
            in_point_sec,
            out_point_sec,
            redactions,
        )?;
        let (model_used, env) =
            client.align_sermon_envelope(&redacted_prompt_text, source_script_text)?;

        let corrections = Self::default_phonetic_corrections();
        let sections: Vec<TranscriptSection> = env
            .sections
            .into_iter()
            .map(TranscriptSection::from)
            .collect();
        let qa_exchanges: Vec<QaExchange> =
            env.qa_pairs.into_iter().map(QaExchange::from).collect();

        let mut spoken_markdown = SpokenSermonFormatter::format_markdown(
            &env.title,
            speaker,
            &profile.church_name,
            service_date,
            video_url,
            &sections,
            &corrections,
        );
        if !qa_exchanges.is_empty() {
            let qa_md = SpokenSermonFormatter::format_qa_exchanges(&qa_exchanges);
            spoken_markdown.push_str("\n\n## Vragen uit de Gemeente (Q&A)\n\n");
            spoken_markdown.push_str(&qa_md);
        }

        let chapter_items: Vec<ChapterItem> =
            env.chapters.into_iter().map(ChapterItem::from).collect();
        let youtube_description = MetadataBuilder::build_youtube_description(
            &env.summary,
            &chapter_items,
            profile,
            speaker,
            service_date,
        );
        let locked_church_footer = profile.render_locked_footer(speaker, service_date);
        let clean_summary = youtube_description
            .split(&locked_church_footer)
            .next()
            .unwrap_or(&env.summary)
            .trim()
            .to_string();

        let tags = MetadataBuilder::fit_tags_to_budget(&env.tags, max_tags_budget);
        let chapters: Vec<(String, String)> = chapter_items
            .into_iter()
            .map(|c| (c.timestamp_str, c.title))
            .collect();
        let qa_pairs: Vec<(String, String)> = qa_exchanges
            .into_iter()
            .map(|q| (format!("{}: {}", q.questioner, q.question), q.answer))
            .collect();

        fs::create_dir_all(archive_dir)?;
        let tmp_md = archive_dir.join(format!("{video_id}_spoken_sermon.tmp.md"));
        let final_md = archive_dir.join(format!("{video_id}_spoken_sermon.md"));
        fs::write(&tmp_md, &spoken_markdown)?;
        fs::rename(&tmp_md, &final_md)?;

        Ok(TranscriptAlignReport {
            model_used,
            youtube_title: env.title,
            youtube_description,
            clean_summary,
            locked_church_footer,
            spoken_markdown,
            archived_markdown_path: final_md,
            chapters,
            qa_pairs,
            tags,
        })
    }
}
