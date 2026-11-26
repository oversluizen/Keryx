//! Whisper JSON transcript parser, `whisper-cli` subprocess runner, atomic transcript archiving,
//! and word-bounded SubRip SRT subtitle generator (`TC-KRX-015`, `TC-KRX-032`, `TC-KRX-039`).

use crate::config::{TimeScales, WhisperConfig};
use crate::error::KeryxError;
use crate::services::ProcessFfmpegRunner;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn default_language_nl() -> String {
    "nl".to_string()
}

/// Individual word with exact start and end timestamps from Whisper alignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhisperWord {
    /// Transcribed word string.
    pub word: String,
    /// Absolute start timestamp in seconds.
    #[serde(default)]
    pub start: f64,
    /// Absolute end timestamp in seconds.
    #[serde(default)]
    pub end: f64,
}

/// Transcribed speech segment containing text and optional word alignments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhisperSegment {
    /// Unique segment index identifier.
    #[serde(default)]
    pub id: u32,
    /// Segment start timestamp in seconds.
    pub start: f64,
    /// Segment end timestamp in seconds.
    pub end: f64,
    /// Combined segment spoken text.
    pub text: String,
    /// Optional word-level timing details.
    #[serde(default)]
    pub words: Vec<WhisperWord>,
}

/// Complete Whisper transcription output document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhisperTranscript {
    /// Detected or configured spoken language code.
    #[serde(default = "default_language_nl")]
    pub language: String,
    /// Chronological list of transcribed segments.
    pub segments: Vec<WhisperSegment>,
}

/// Output of a completed `whisper-cli` transcription and atomic archive write (`REQ-KRX-039-01`).
#[derive(Debug, Clone, PartialEq)]
pub struct WhisperArchiveReport {
    /// Parsed and normalized [`WhisperTranscript`].
    pub transcript: WhisperTranscript,
    /// Finalized atomic path `<archive_dir>/<video_id>_transcript.json`.
    pub archived_json_path: PathBuf,
}

/// Abstract trait for Whisper transcription and subtitle formatting.
pub trait WhisperServiceTrait: Send + Sync {
    /// Deserializes a Whisper transcription from an audio or JSON file.
    fn transcribe(&self, audio_path: &Path) -> Result<WhisperTranscript, KeryxError>;

    /// Builds a formatted SubRip SRT document for a bounded time window.
    fn build_srt_for_window(
        &self,
        transcript: &WhisperTranscript,
        start_sec: f64,
        end_sec: f64,
        max_chars_per_line: usize,
        corrections: &BTreeMap<String, String>,
    ) -> Result<String, KeryxError>;
}

/// Production Whisper transcript service providing word-boundary formatting and `whisper-cli` execution.
pub struct WhisperTranscriptService;

impl WhisperTranscriptService {
    /// Builds deterministic, shell-free CLI arguments for `whisper-cli` (`REQ-KRX-039-01`).
    pub fn build_whisper_cli_args(
        media_path: &Path,
        output_prefix: &Path,
        config: &WhisperConfig,
    ) -> Result<Vec<String>, KeryxError> {
        if !media_path.is_file() {
            return Err(KeryxError::Validation(format!(
                "Mediabestand voor whisper-cli niet gevonden: {}",
                media_path.display()
            )));
        }
        let mut args = vec![
            "-m".to_string(),
            config.model_name.clone(),
            "-l".to_string(),
            config.language.clone(),
            "-bs".to_string(),
            config.beam_size.to_string(),
        ];
        if config.word_timestamps {
            args.push("-ojf".to_string());
        } else {
            args.push("-oj".to_string());
        }
        args.push("-of".to_string());
        args.push(output_prefix.to_string_lossy().into_owned());
        args.push("-f".to_string());
        args.push(media_path.to_string_lossy().into_owned());
        Ok(args)
    }

    /// Executes `whisper-cli`, normalizes the resulting JSON transcript, and atomically archives it via `.tmp.json` (`REQ-KRX-039-01`).
    pub fn run_whisper_cli_and_archive(
        whisper_bin: &Path,
        media_path: &Path,
        video_id: &str,
        config: &WhisperConfig,
        archive_dir: &Path,
    ) -> Result<WhisperArchiveReport, KeryxError> {
        if video_id.trim().is_empty() {
            return Err(KeryxError::Validation(
                "video_id mag niet leeg zijn voor whisper-cli archivering".to_string(),
            ));
        }
        fs::create_dir_all(archive_dir)?;
        let raw_prefix = archive_dir.join(format!("{video_id}_whisper_raw.tmp"));
        let raw_json_path = archive_dir.join(format!("{video_id}_whisper_raw.tmp.json"));
        let args = Self::build_whisper_cli_args(media_path, &raw_prefix, config)?;

        let resolved_bin = ProcessFfmpegRunner::resolve_media_binary(whisper_bin);
        let mut cmd = Command::new(&resolved_bin);
        cmd.stdin(Stdio::null()).args(&args);
        crate::services::hide_console_window(&mut cmd);

        let output = cmd.output().map_err(|e| {
            let _ = fs::remove_file(&raw_json_path);
            KeryxError::Validation(format!(
                "whisper-cli kon niet starten ({}): {e}",
                resolved_bin.display()
            ))
        })?;
        if !output.status.success() {
            let _ = fs::remove_file(&raw_json_path);
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(KeryxError::Validation(format!(
                "whisper-cli mislukt: {stderr}"
            )));
        }

        let raw_content = fs::read_to_string(&raw_json_path).map_err(|e| {
            let _ = fs::remove_file(&raw_json_path);
            KeryxError::Validation(format!(
                "whisper-cli heeft geen JSON-uitvoer geschreven ({}): {e}",
                raw_json_path.display()
            ))
        })?;
        let _ = fs::remove_file(&raw_json_path);

        let transcript = Self::parse_transcript_json(&raw_content)?;
        if transcript.segments.is_empty() {
            return Err(KeryxError::Validation(
                "whisper-cli transcript bevat 0 segmenten".to_string(),
            ));
        }

        let tmp_archive = archive_dir.join(format!("{video_id}_transcript.tmp.json"));
        let final_archive = archive_dir.join(format!("{video_id}_transcript.json"));
        let normalized_json = serde_json::to_string_pretty(&transcript)?;
        fs::write(&tmp_archive, normalized_json)?;
        fs::rename(&tmp_archive, &final_archive)?;

        Ok(WhisperArchiveReport {
            transcript,
            archived_json_path: final_archive,
        })
    }

    /// Deserializes a Whisper or WhisperX JSON transcript string, normalizing omitted segment IDs and word timestamps.
    pub fn parse_transcript_json(json_str: &str) -> Result<WhisperTranscript, KeryxError> {
        let mut transcript: WhisperTranscript = serde_json::from_str(json_str)?;
        if transcript.language.trim().is_empty() {
            transcript.language = default_language_nl();
        }
        let all_zero_ids = transcript.segments.iter().all(|s| s.id == 0);
        for (idx, seg) in transcript.segments.iter_mut().enumerate() {
            if all_zero_ids || (seg.id == 0 && idx > 0) {
                seg.id = (idx + 1) as u32;
            }
            for w in &mut seg.words {
                if w.start <= 0.0 && w.end <= 0.0 && seg.end > 0.0 {
                    w.start = seg.start;
                    w.end = seg.end;
                }
            }
        }
        Ok(transcript)
    }

    /// Converts a second offset into an SRT formatted timestamp string (`HH:MM:SS,mmm`).
    pub fn format_srt_timestamp(seconds: f64) -> String {
        let sec_u64 = seconds.max(0.0) as u64;
        let millis = ((seconds.max(0.0) - (sec_u64 as f64))
            * (TimeScales::millis_per_second() as f64)) as u64;

        let total_minutes = sec_u64 / TimeScales::seconds_per_minute();
        let s = sec_u64 % TimeScales::seconds_per_minute();
        let h = total_minutes / TimeScales::minutes_per_hour();
        let m = total_minutes % TimeScales::minutes_per_hour();

        format!("{:02}:{:02}:{:02},{:03}", h, m, s, millis)
    }

    /// Wraps text lines at word boundaries up to `max_chars_per_line`.
    fn wrap_line(text: &str, max_chars: usize) -> Vec<String> {
        let mut lines = Vec::new();
        let mut current_line = String::new();

        for word in text.split_whitespace() {
            if current_line.is_empty() {
                current_line.push_str(word);
            } else {
                let candidate_len = current_line.len() + 1 + word.len();
                if candidate_len <= max_chars {
                    current_line.push(' ');
                    current_line.push_str(word);
                } else {
                    lines.push(current_line);
                    current_line = word.to_string();
                }
            }
        }

        if !current_line.is_empty() {
            lines.push(current_line);
        }

        lines
    }

    /// Applies phonetic Whisper replacement dictionary.
    fn apply_corrections(text: &str, corrections: &BTreeMap<String, String>) -> String {
        let mut corrected = text.to_string();
        for (incorrect, correct) in corrections {
            corrected = corrected.replace(incorrect, correct);
        }
        corrected
    }
}

impl WhisperServiceTrait for WhisperTranscriptService {
    fn transcribe(&self, audio_path: &Path) -> Result<WhisperTranscript, KeryxError> {
        if audio_path.is_file() {
            if let Ok(content) = fs::read_to_string(audio_path) {
                if let Ok(parsed) = Self::parse_transcript_json(&content) {
                    return Ok(parsed);
                }
            }
        }
        Ok(WhisperTranscript {
            language: "nl".to_string(),
            segments: Vec::new(),
        })
    }

    fn build_srt_for_window(
        &self,
        transcript: &WhisperTranscript,
        start_sec: f64,
        end_sec: f64,
        max_chars_per_line: usize,
        corrections: &BTreeMap<String, String>,
    ) -> Result<String, KeryxError> {
        let mut srt_blocks = Vec::new();
        let mut block_index: usize = 0;

        for seg in &transcript.segments {
            if seg.end < start_sec || seg.start > end_sec {
                continue;
            }
            let rel_start = (seg.start - start_sec).max(0.0);
            let rel_end = (seg.end - start_sec).max(rel_start);

            let corrected_text = Self::apply_corrections(&seg.text, corrections);
            let wrapped_lines = Self::wrap_line(&corrected_text, max_chars_per_line);
            if wrapped_lines.is_empty() {
                continue;
            }

            block_index += 1;
            let time_str = format!(
                "{} --> {}",
                Self::format_srt_timestamp(rel_start),
                Self::format_srt_timestamp(rel_end)
            );
            srt_blocks.push(format!(
                "{}\n{}\n{}",
                block_index,
                time_str,
                wrapped_lines.join("\n")
            ));
        }

        Ok(srt_blocks.join("\n\n"))
    }
}
