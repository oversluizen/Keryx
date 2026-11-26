//! Step 3 asynchronous Whisper and Ollama alignment worker coordination on [`StudioShell`] (`WP-1.2 / TC-KRX-039`).
//!
//! Normative References:
//! - SPEC-001 §7 (`REQ-KRX-039-01`..`06`)
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, Zero Disk I/O in `src/ui/`)

use crate::config::{ChurchProfile, KeryxConfig, TimeScales};
use crate::services::{
    HttpTransport, OllamaClient, Step3TextWorkerUpdate, TranscriptAlignWorker, UreqTransport,
};
use crate::ui::{recv_timeout_arc, try_recv_arc, StepTextMetadata, StudioShell};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

impl StepTextMetadata {
    /// Adds a chapter marker (timecode in HH:MM:SS or MM:SS and descriptive title).
    pub fn add_chapter(&mut self, timecode: impl Into<String>, title: impl Into<String>) {
        self.chapters.push((timecode.into(), title.into()));
    }

    /// Adds a Q&A question-and-answer pair.
    pub fn add_qa(&mut self, question: impl Into<String>, answer: impl Into<String>) {
        self.qa_pairs.push((question.into(), answer.into()));
    }

    /// Calculates total tag character count according to YouTube's counting scheme.
    pub fn tags_char_count(&self) -> usize {
        if self.tags.is_empty() {
            return 0;
        }
        let total_chars: usize = self.tags.iter().map(|t| t.len()).sum();
        total_chars + self.tags.len()
    }

    /// Checks if the current tag list exceeds the configured character budget.
    pub fn is_over_tag_budget(&self) -> bool {
        self.tags_char_count() > self.max_tags_budget
    }

    /// Switches the active segmented view tab.
    pub fn set_selected_tab(&mut self, tab: usize) {
        self.selected_tab = tab;
    }

    /// Sets human approval for Controle 2 (`gate2_approved`).
    pub fn approve_gate2(&mut self) {
        self.gate2_approved = true;
    }

    /// Marks the metadata as synchronized to YouTube.
    pub fn mark_youtube_updated(&mut self) {
        self.youtube_updated = true;
    }

    /// Marks the podcast MP3 and `podcast.xml` feed as published to R2/S3.
    pub fn mark_podcast_published(&mut self) {
        self.podcast_published = true;
    }

    /// Validates internal state invariants of Step 3 (`GL-1015 Regel 12`, `REQ-KRX-GRD-03`, `REQ-KRX-039-06`).
    pub fn validate_invariants(&self) -> Result<(), String> {
        if self.selected_tab >= 3 {
            return Err(format!(
                "StepTextMetadata invalid selected_tab: {}",
                self.selected_tab
            ));
        }
        if self.locked_church_footer.trim().is_empty()
            || !self.locked_church_footer.contains("ebghetbaken.nl")
        {
            return Err(
                "StepTextMetadata locked_church_footer missing mandatory ebghetbaken.nl anchor"
                    .to_string(),
            );
        }
        if self.is_over_tag_budget() {
            return Err("StepTextMetadata tags exceed max_tags_budget".to_string());
        }
        if self.selected_chapter.iter().any(|&i| i >= self.chapters.len()) {
            return Err("StepTextMetadata selected_chapter out of bounds".to_string());
        }
        if self.selected_qa.iter().any(|&i| i >= self.qa_pairs.len()) {
            return Err("StepTextMetadata selected_qa out of bounds".to_string());
        }
        Ok(())
    }
}

impl StudioShell {
    /// Spawns a non-blocking Step 3 Ollama alignment job using the configured [`UreqTransport`].
    pub fn spawn_step3_ollama_alignment(&mut self) {
        let timeout = Duration::from_secs(TimeScales::seconds_per_minute());
        let transport: Arc<dyn HttpTransport> = Arc::new(UreqTransport::new(timeout));
        let archive_dir = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
            .map(|c| PathBuf::from(c.paths.archive_transcripts_dir))
            .unwrap_or_else(|_| std::env::temp_dir().join("keryx_archive_transcripts"));
        self.spawn_step3_ollama_alignment_with_transport(transport, &archive_dir);
    }

    /// Spawns a non-blocking Step 3 Ollama alignment job using an injected [`HttpTransport`] and target `archive_dir`.
    pub fn spawn_step3_ollama_alignment_with_transport(
        &mut self,
        transport: Arc<dyn HttpTransport>,
        archive_dir: &Path,
    ) {
        let Ok(config) = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")) else {
            self.step_text.status_nl = "Fout: Kan config/keryx_config.json niet laden".to_string();
            return;
        };
        let Ok(profile) = ChurchProfile::load_from_path(Path::new("config/church_profile.json"))
        else {
            self.step_text.status_nl = "Fout: Kan config/church_profile.json niet laden".to_string();
            return;
        };

        let video_id = self.step_ingest.active_video_id.clone();
        let transcript = self.step_ingest.transcript.clone();
        let in_sec = self.step_ingest.in_point_sec as f64;
        let out_sec = self.step_ingest.out_point_sec as f64;
        let redactions = self.step_ingest.redactions.clone();
        let max_tags_budget = self.step_text.max_tags_budget;
        let archive_out = archive_dir.to_path_buf();

        let (speaker, service_date) = self
            .step_ingest
            .catalog
            .iter()
            .find(|e| e.video_id == video_id)
            .map(|e| (e.speaker.clone(), e.service_date.clone()))
            .unwrap_or_else(|| ("Ds. Jaco Oversluizen".to_string(), "2026-11-01".to_string()));
        let video_url = format!("https://youtu.be/{video_id}");

        let (tx, rx) = mpsc::channel();
        self.step_text.worker_rx = Some(Arc::new(Mutex::new(rx)));
        self.step_text.is_aligning = true;
        self.step_text.status_nl = "Preektekst uitlijnen via lokale Ollama LLM...".to_string();

        thread::spawn(move || {
            let client = OllamaClient::with_transport(config.llm_ollama, transport);
            let upd = match TranscriptAlignWorker::align_redacted_transcript(
                &client,
                &transcript,
                &video_id,
                &speaker,
                &service_date,
                &video_url,
                "",
                in_sec,
                out_sec,
                &redactions,
                &profile,
                max_tags_budget,
                &archive_out,
            ) {
                Ok(rep) => Step3TextWorkerUpdate::AlignmentDone(rep),
                Err(e) => Step3TextWorkerUpdate::Error(e.to_string()),
            };
            let _ = tx.send(upd);
        });
    }

    fn apply_step3_worker_update(&mut self, update: Step3TextWorkerUpdate) {
        self.step_text.is_aligning = false;
        match update {
            Step3TextWorkerUpdate::WhisperDone(rep) => {
                self.step_ingest.transcript = rep.transcript;
                self.step_text.gate2_approved = false;
                self.step_text.youtube_updated = false;
                self.step_text.status_nl = format!(
                    "Whisper-transcript gearchiveerd ({})",
                    rep.archived_json_path.display()
                );
            }
            Step3TextWorkerUpdate::AlignmentDone(rep) => {
                self.step_text.markdown_text = rep.spoken_markdown;
                self.step_text.youtube_title = rep.youtube_title;
                self.step_text.youtube_description = rep.clean_summary;
                self.step_text.locked_church_footer = rep.locked_church_footer;
                self.step_text.chapters = rep.chapters;
                self.step_text.qa_pairs = rep.qa_pairs;
                self.step_text.tags = rep.tags;
                self.step_text.selected_chapter.clear();
                self.step_text.selected_qa.clear();
                self.step_text.gate2_approved = false;
                self.step_text.youtube_updated = false;
                self.step_text.status_nl = format!(
                    "Uitgelijnd met `{}` -> {}",
                    rep.model_used,
                    rep.archived_markdown_path.display()
                );
            }
            Step3TextWorkerUpdate::Error(msg) => {
                self.step_text.status_nl = msg.clone();
                self.toast_manager.error(msg);
            }
        }
    }

    /// Polls non-blocking Step 3 background worker updates and dispatches pending UI alignment requests.
    pub fn poll_step3_text_worker(&mut self) {
        if self.step_text.pending_align_request {
            self.step_text.pending_align_request = false;
            self.spawn_step3_ollama_alignment();
        }
        if let Some(upd) = try_recv_arc(&self.step_text.worker_rx) {
            self.apply_step3_worker_update(upd);
        }
    }

    /// Waits up to `timeout` for the active Step 3 background Whisper/Ollama worker job to complete.
    pub fn wait_for_step3_text_worker(&mut self, timeout: Duration) {
        if let Some(upd) = recv_timeout_arc(&self.step_text.worker_rx, timeout) {
            self.apply_step3_worker_update(upd);
        }
    }
}
