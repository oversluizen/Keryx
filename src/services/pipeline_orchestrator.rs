//! End-to-end pipeline orchestrator enforcing human-in-the-loop review gates.

use crate::config::{ChurchProfile, KeryxConfig};
use crate::domain::{
    AudioZoneDetector, ChapterItem, KeryxWorkflow, KeryxWorkflowState, MetadataBuilder,
    ShortsCompositor,
};
use crate::error::KeryxError;
use crate::services::ffmpeg_runner::FfmpegServiceTrait;
use crate::services::ollama_client::LlmServiceTrait;
use crate::services::whisper_runner::WhisperServiceTrait;
use crate::services::youtube_client::YouTubeServiceTrait;
use crate::storage::KeryxRepository;
use std::path::Path;

/// Central pipeline orchestrator coordinating services, repository, and human gates.
pub struct PipelineOrchestrator<W, F, L, Y>
where
    W: WhisperServiceTrait,
    F: FfmpegServiceTrait,
    L: LlmServiceTrait,
    Y: YouTubeServiceTrait,
{
    /// State machine tracking stage and gate approvals.
    pub workflow: KeryxWorkflow,
    /// Persistence repository for videos, sermons, chapters, and shorts.
    pub repository: KeryxRepository,
    /// Application settings.
    pub config: KeryxConfig,
    /// Church metadata and layout parameters.
    pub church_profile: ChurchProfile,
    whisper: W,
    ffmpeg: F,
    llm: L,
    youtube: Y,
}

impl<W, F, L, Y> PipelineOrchestrator<W, F, L, Y>
where
    W: WhisperServiceTrait,
    F: FfmpegServiceTrait,
    L: LlmServiceTrait,
    Y: YouTubeServiceTrait,
{
    /// Constructs a new pipeline orchestrator initialized at Step 1.
    pub fn new(
        config: KeryxConfig,
        church_profile: ChurchProfile,
        repository: KeryxRepository,
        whisper: W,
        ffmpeg: F,
        llm: L,
        youtube: Y,
    ) -> Self {
        Self {
            workflow: KeryxWorkflow::new(),
            repository,
            config,
            church_profile,
            whisper,
            ffmpeg,
            llm,
            youtube,
        }
    }

    /// Step 1 & 2: Ingest livestream, extract audio, measure loudness, and transcribe.
    ///
    /// Halts at `IngestingAndCutting` waiting for Gate 1 approval.
    pub fn step1_and_2_ingest_and_detect_zones(
        &mut self,
        video_path: &Path,
        _source_text: Option<&str>,
    ) -> Result<(), KeryxError> {
        let temp_audio = Path::new(&self.config.paths.temp_audio_dir).join("extracted.wav");
        self.ffmpeg.extract_audio(video_path, &temp_audio)?;

        let samples = self.ffmpeg.measure_loudness(&temp_audio)?;
        let _zones = if !samples.is_empty() {
            let mut timeseries = Vec::new();
            for s in samples {
                timeseries.push((s.timestamp_seconds, s.rms_dbfs));
            }
            AudioZoneDetector::detect_zones(
                &timeseries,
                self.config.audio_restoration.zone_jump_threshold_db,
                self.config.audio_restoration.min_zone_duration_seconds,
                self.config.audio_restoration.target_lufs,
            )
        } else {
            Vec::new()
        };

        let _transcript = self.whisper.transcribe(&temp_audio)?;

        // Halts at Step 1/2: Gate 1 approval required before proceeding to restoration
        self.workflow.current_state = KeryxWorkflowState::IngestingAndCutting;
        Ok(())
    }

    /// Approves Gate 1 (Sermon start/end cuts and audio zone boundaries).
    pub fn approve_gate1(&mut self) {
        self.workflow.approve_gate1();
    }

    /// Step 3 & 4: Audio restoration, transcript alignment, and metadata formatting.
    ///
    /// Enforces Gate 1 precondition and halts at `AligningAndMetadata` waiting for Gate 2 approval.
    pub fn step3_and_4_restore_audio_and_align(
        &mut self,
        video_path: &Path,
        speaker_name: &str,
        service_date: &str,
        _video_url: &str,
    ) -> Result<(), KeryxError> {
        self.workflow
            .transition_to(KeryxWorkflowState::RestoringAudio)?;

        let restored_video = Path::new(&self.config.paths.temp_audio_dir).join("restored.mp4");
        self.ffmpeg
            .restore_and_mux(video_path, "", &restored_video)?;

        self.workflow
            .transition_to(KeryxWorkflowState::AligningAndMetadata)?;

        let analysis = self.llm.analyze_sermon("", "")?;
        let chapters: Vec<ChapterItem> = analysis.chapters.into_iter().map(Into::into).collect();

        let _description = MetadataBuilder::build_youtube_description(
            &analysis.summary,
            &chapters,
            &self.church_profile,
            speaker_name,
            service_date,
        );

        let shorts = self.llm.propose_shorts("")?;
        for short in shorts {
            self.workflow.register_short(&short.title, &short.title);
        }

        // Halts at Step 4: Gate 2 approval required
        Ok(())
    }

    /// Approves Gate 2 (Clean spoken text, chapters, and YouTube metadata).
    pub fn approve_gate2(&mut self) {
        self.workflow.approve_gate2();
    }

    /// Step 5: Generates still 9:16 preview frames for selected shorts.
    ///
    /// Enforces Gate 2 precondition and halts waiting for Gate 3 approval.
    pub fn step5_generate_shorts_previews(
        &mut self,
        video_path: &Path,
        logo_path: &Path,
    ) -> Result<(), KeryxError> {
        self.workflow
            .transition_to(KeryxWorkflowState::GeneratingShortsPreviews)?;

        let filter = ShortsCompositor::build_stack_filter_complex(
            &self.church_profile,
            &video_path.to_string_lossy(),
            &logo_path.to_string_lossy(),
            "out",
        );

        let short_keys: Vec<String> = self.workflow.selected_shorts.keys().cloned().collect();
        for key in short_keys {
            let preview_path = Path::new(&self.config.paths.output_shorts_dir)
                .join(format!("preview_{}.png", key));
            self.ffmpeg
                .generate_preview_frame(video_path, &filter, 0.0, &preview_path)?;
            self.workflow.set_short_preview_path(&key, &preview_path);
        }

        // Halts at Step 5: Gate 3 visual inspection required
        Ok(())
    }

    /// Approves Gate 3 (Visual inspection of 9:16 Preview frames).
    pub fn approve_gate3(&mut self) {
        self.workflow.approve_gate3();
    }

    /// Step 6: Render full 9:16 Shorts and upload or update YouTube video in-place.
    ///
    /// Enforces Gate 3 precondition.
    pub fn step6_render_and_publish_shorts(
        &mut self,
        video_path: &Path,
        video_id_to_update: Option<&str>,
    ) -> Result<(), KeryxError> {
        self.workflow
            .transition_to(KeryxWorkflowState::RenderingFullShorts)?;

        let short_keys: Vec<String> = self.workflow.selected_shorts.keys().cloned().collect();
        for key in &short_keys {
            let output_short =
                Path::new(&self.config.paths.output_shorts_dir).join(format!("{}.mp4", key));
            self.ffmpeg.render_short(
                video_path,
                "",
                0.0,
                self.config.shorts_constraints.target_min_seconds,
                self.config.shorts_constraints.video_crf,
                self.config.shorts_constraints.audio_bitrate_kbps,
                &output_short,
            )?;
        }

        self.workflow
            .transition_to(KeryxWorkflowState::PublishingShorts)?;

        if let Some(vid) = video_id_to_update {
            self.youtube.update_video_description(vid, "Updated")?;
        }

        self.workflow.current_state = KeryxWorkflowState::Completed;
        Ok(())
    }
}
