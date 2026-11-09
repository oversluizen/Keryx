//! Video library catalog, workflow status classification, and multi-criteria filtering.
//!
//! Grounded in `SPEC-001` (`TC-KRX-028`) and `GL-1015`.

use crate::config::TimeScales;
use crate::domain::RedactionSegment;
use crate::services::WhisperTranscript;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Workflow processing status of an ingested sermon video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoWorkflowStatus {
    /// Newly ingested raw video awaiting review and cutting.
    NewRaw,
    /// Currently in editorial, audio restoration, or shorts review.
    InReview,
    /// Approved and published across platforms.
    Published,
}

impl VideoWorkflowStatus {
    /// Parses a database status string into a [`VideoWorkflowStatus`].
    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "new" | "new_raw" | "raw" | "nieuw" => Self::NewRaw,
            "published" | "gepubliceerd" | "completed" => Self::Published,
            _ => Self::InReview,
        }
    }

    /// Returns the canonical database identifier string for this status.
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::NewRaw => "new_raw",
            Self::InReview => "in_review",
            Self::Published => "published",
        }
    }

    /// Returns the Dutch studio display label for this status.
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::NewRaw => "Nieuw",
            Self::InReview => "In Bewerking",
            Self::Published => "Gepubliceerd",
        }
    }
}

/// Filter selector for workflow status in the studio video library bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoFilterStatus {
    /// Show all videos regardless of workflow state.
    All,
    /// Show only newly ingested raw videos.
    NewRaw,
    /// Show only videos currently in review.
    InReview,
    /// Show only completed and published videos.
    Published,
}

impl VideoFilterStatus {
    /// Maps a segmented control index (`0..=3`) to a [`VideoFilterStatus`].
    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::NewRaw,
            2 => Self::InReview,
            3 => Self::Published,
            _ => Self::All,
        }
    }

    /// Maps this filter status to a segmented control index (`0..=3`).
    pub fn to_index(self) -> usize {
        match self {
            Self::All => 0,
            Self::NewRaw => 1,
            Self::InReview => 2,
            Self::Published => 3,
        }
    }

    /// Returns the Dutch label for the status filter segmented control.
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::All => "Alle",
            Self::NewRaw => "Nieuw",
            Self::InReview => "In Bewerking",
            Self::Published => "Gepubliceerd",
        }
    }

    /// Evaluates whether a given [`VideoWorkflowStatus`] satisfies this filter.
    pub fn matches(self, status: VideoWorkflowStatus) -> bool {
        match self {
            Self::All => true,
            Self::NewRaw => status == VideoWorkflowStatus::NewRaw,
            Self::InReview => status == VideoWorkflowStatus::InReview,
            Self::Published => status == VideoWorkflowStatus::Published,
        }
    }
}

/// Catalog entry representing a sermon video in the Keryx library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoCatalogEntry {
    /// YouTube or unique media identifier (e.g. `YTXGTFGjgu0`).
    pub video_id: String,
    /// Optional SQLite primary key in `sermons`.
    pub sermon_id: Option<i64>,
    /// ISO-8601 service date (`YYYY-MM-DD`).
    pub service_date: String,
    /// Sermon title.
    pub title: String,
    /// Primary scripture reference (e.g. `Jozua 6:1-21`).
    pub bible_reference: String,
    /// Speaker full name.
    pub speaker: String,
    /// Sermon series or theme name.
    pub series: String,
    /// Total raw media duration in seconds.
    pub duration_sec: f64,
    /// Sermon trim in-point in seconds.
    pub in_point_sec: f64,
    /// Sermon trim out-point in seconds.
    pub out_point_sec: f64,
    /// Audio zone transition timestamp in seconds.
    pub zone_split_sec: f64,
    /// Current workflow processing status.
    pub status: VideoWorkflowStatus,
    /// Local filesystem path to the raw `.mp4` video file.
    pub video_path: String,
    /// Local or vault path to the sermon `.md` script file.
    pub script_path: String,
    /// Associated Whisper word/segment transcript.
    pub transcript: WhisperTranscript,
    /// Configured pastoral redaction segments for this sermon.
    pub redactions: Vec<RedactionSegment>,
    /// Candidate Short highlight titles for this sermon.
    pub short_titles: Vec<String>,
}

impl VideoCatalogEntry {
    /// Constructs a new [`VideoCatalogEntry`] with empty transcript/redactions collections.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        video_id: impl Into<String>,
        service_date: impl Into<String>,
        title: impl Into<String>,
        bible_reference: impl Into<String>,
        speaker: impl Into<String>,
        series: impl Into<String>,
        duration_sec: f64,
        in_point_sec: f64,
        out_point_sec: f64,
        zone_split_sec: f64,
        status: VideoWorkflowStatus,
        video_path: impl Into<String>,
        script_path: impl Into<String>,
    ) -> Self {
        Self {
            video_id: video_id.into(),
            sermon_id: None,
            service_date: service_date.into(),
            title: title.into(),
            bible_reference: bible_reference.into(),
            speaker: speaker.into(),
            series: series.into(),
            duration_sec,
            in_point_sec,
            out_point_sec,
            zone_split_sec,
            status,
            video_path: video_path.into(),
            script_path: script_path.into(),
            transcript: WhisperTranscript {
                language: "nl".to_string(),
                segments: Vec::new(),
            },
            redactions: Vec::new(),
            short_titles: Vec::new(),
        }
    }

    /// Formats `duration_sec` as `MM:SS` (or `HH:MM:SS` when at least one hour).
    pub fn formatted_duration(&self) -> String {
        let total_secs = self.duration_sec.max(0.0).round() as u64;
        let secs_per_min = TimeScales::seconds_per_minute();
        let mins_per_hr = TimeScales::minutes_per_hour();
        let secs = total_secs % secs_per_min;
        let total_mins = total_secs / secs_per_min;
        if total_mins >= mins_per_hr {
            let hours = total_mins / mins_per_hr;
            let mins = total_mins % mins_per_hr;
            format!("{hours:02}:{mins:02}:{secs:02}")
        } else {
            format!("{total_mins:02}:{secs:02}")
        }
    }

    /// Formats combined sermon title and scripture reference for table display.
    pub fn title_and_scripture(&self) -> String {
        if self.bible_reference.trim().is_empty() {
            self.title.clone()
        } else {
            format!("{} ({})", self.title, self.bible_reference)
        }
    }
}

/// Multi-criteria filter and sorter for the sermon video library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoLibraryFilter {
    /// Case-insensitive text search across title, scripture, speaker, series, and video ID.
    pub search_query: String,
    /// Workflow status filter.
    pub status_filter: VideoFilterStatus,
    /// Optional speaker substring/exact filter.
    pub speaker_filter: Option<String>,
    /// Optional series substring/exact filter.
    pub series_filter: Option<String>,
    /// Whether to sort chronologically descending (`true` = newest first).
    pub descending_date: bool,
}

impl Default for VideoLibraryFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoLibraryFilter {
    /// Creates a default [`VideoLibraryFilter`] showing all videos sorted newest-first.
    pub fn new() -> Self {
        Self {
            search_query: String::new(),
            status_filter: VideoFilterStatus::All,
            speaker_filter: None,
            series_filter: None,
            descending_date: true,
        }
    }

    /// Evaluates whether a [`VideoCatalogEntry`] matches all active filter criteria.
    pub fn matches(&self, entry: &VideoCatalogEntry) -> bool {
        if !self.status_filter.matches(entry.status) {
            return false;
        }

        if let Some(ref spk) = self.speaker_filter {
            let needle = spk.trim().to_lowercase();
            if !needle.is_empty() && !entry.speaker.to_lowercase().contains(&needle) {
                return false;
            }
        }

        if let Some(ref ser) = self.series_filter {
            let needle = ser.trim().to_lowercase();
            if !needle.is_empty() && !entry.series.to_lowercase().contains(&needle) {
                return false;
            }
        }

        let q = self.search_query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }

        entry.title.to_lowercase().contains(&q)
            || entry.bible_reference.to_lowercase().contains(&q)
            || entry.speaker.to_lowercase().contains(&q)
            || entry.series.to_lowercase().contains(&q)
            || entry.video_id.to_lowercase().contains(&q)
            || entry.service_date.to_lowercase().contains(&q)
    }

    /// Filters and chronologically sorts a slice of [`VideoCatalogEntry`] records.
    pub fn apply(&self, entries: &[VideoCatalogEntry]) -> Vec<VideoCatalogEntry> {
        let mut filtered: Vec<VideoCatalogEntry> = entries
            .iter()
            .filter(|e| self.matches(e))
            .cloned()
            .collect();

        filtered.sort_by(|a, b| {
            let cmp = a
                .service_date
                .cmp(&b.service_date)
                .then_with(|| a.video_id.cmp(&b.video_id));
            if self.descending_date {
                match cmp {
                    Ordering::Less => Ordering::Greater,
                    Ordering::Greater => Ordering::Less,
                    Ordering::Equal => Ordering::Equal,
                }
            } else {
                cmp
            }
        });

        filtered
    }
}
