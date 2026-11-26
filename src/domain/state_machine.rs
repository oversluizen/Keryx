//! Workflow finite state machine enforcing human approval gates.

use crate::error::KeryxError;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Discrete operational states of the Keryx restoration and publishing pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeryxWorkflowState {
    /// Step 1: Ingestion, sermon boundary trimming, and initial audio zone detection.
    IngestingAndCutting,
    /// Step 2 & 3: Dual-zone acoustic restoration, equalization, and MP4/MP3 muxing.
    RestoringAudio,
    /// Step 4: Transcript alignment, speaker export markdown, and YouTube metadata.
    AligningAndMetadata,
    /// Step 5a: Generation of 9:16 frame preview images for selected shorts.
    GeneratingShortsPreviews,
    /// Step 5b: Full video rendering of approved 9:16 vertical shorts.
    RenderingFullShorts,
    /// Step 6a: Uploading or description in-place update of primary sermon video.
    PublishingMainVideo,
    /// Step 6b: Uploading finalized shorts to YouTube Shorts and Instagram Reels.
    PublishingShorts,
    /// Terminal state: All outputs rendered, published, and archived into SQLite.
    Completed,
}

/// Selected short excerpt awaiting visual inspection and rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedShort {
    /// Unique identifier for the short clip.
    pub short_id: String,
    /// Working title of the short.
    pub title: String,
    /// Optional preview frame image path on disk.
    pub preview_path: Option<PathBuf>,
}

/// Stateful orchestrator enforcing the 3 human-in-the-loop approval gates.
#[derive(Debug, Clone)]
pub struct KeryxWorkflow {
    /// Active state of the pipeline.
    pub current_state: KeryxWorkflowState,
    /// Gate 1: Human validation of sermon start/end cut and audio zone boundaries.
    pub gate1_cut_and_zones_approved: bool,
    /// Gate 2: Human review of clean transcript, chapters, and YouTube metadata.
    pub gate2_text_and_metadata_approved: bool,
    /// Gate 3: Human visual sign-off on 9:16 preview frame and caption text.
    pub gate3_shorts_preview_approved: bool,
    /// Registry of selected shorts and their generated preview image paths.
    pub selected_shorts: BTreeMap<String, SelectedShort>,
}

impl Default for KeryxWorkflow {
    fn default() -> Self {
        Self::new()
    }
}

impl KeryxWorkflow {
    /// Constructs a fresh workflow starting at `IngestingAndCutting`.
    pub fn new() -> Self {
        Self {
            current_state: KeryxWorkflowState::IngestingAndCutting,
            gate1_cut_and_zones_approved: false,
            gate2_text_and_metadata_approved: false,
            gate3_shorts_preview_approved: false,
            selected_shorts: BTreeMap::new(),
        }
    }

    /// Approves Gate 1 (Sermon boundaries and audio zones).
    pub fn approve_gate1(&mut self) {
        self.gate1_cut_and_zones_approved = true;
    }

    /// Approves Gate 2 (Spoken text, chapters, and YouTube metadata).
    pub fn approve_gate2(&mut self) {
        self.gate2_text_and_metadata_approved = true;
    }

    /// Registers a candidate short highlight.
    pub fn register_short(&mut self, short_id: &str, title: &str) {
        self.selected_shorts.insert(
            short_id.to_string(),
            SelectedShort {
                short_id: short_id.to_string(),
                title: title.to_string(),
                preview_path: None,
            },
        );
    }

    /// Assigns a generated preview frame image path to a registered short.
    pub fn set_short_preview_path(&mut self, short_id: &str, path: &Path) {
        if let Some(short) = self.selected_shorts.get_mut(short_id) {
            short.preview_path = Some(path.to_path_buf());
        }
    }

    /// Approves Gate 3 (Visual inspection of 9:16 Shorts preview frames).
    pub fn approve_gate3(&mut self) {
        self.gate3_shorts_preview_approved = true;
    }

    /// Attempts a transition to a target workflow state while enforcing Gate preconditions.
    pub fn transition_to(&mut self, target: KeryxWorkflowState) -> Result<(), KeryxError> {
        match target {
            KeryxWorkflowState::RestoringAudio => {
                if !self.gate1_cut_and_zones_approved {
                    return Err(KeryxError::GateNotApproved {
                        gate: "Gate 1 (Cut & Audio Zones)".to_string(),
                        details:
                            "Cannot restore audio before sermon boundaries and zones are approved"
                                .to_string(),
                    });
                }
            }
            KeryxWorkflowState::GeneratingShortsPreviews
            | KeryxWorkflowState::PublishingMainVideo => {
                if !self.gate2_text_and_metadata_approved {
                    return Err(KeryxError::GateNotApproved {
                        gate: "Gate 2 (Text & Metadata)".to_string(),
                        details: "Cannot generate shorts or publish video before text and metadata are approved"
                            .to_string(),
                    });
                }
            }
            KeryxWorkflowState::RenderingFullShorts | KeryxWorkflowState::PublishingShorts => {
                if !self.gate3_shorts_preview_approved {
                    return Err(KeryxError::GateNotApproved {
                        gate: "Gate 3 (Shorts Preview)".to_string(),
                        details:
                            "Cannot render or publish shorts before Gate 3 preview is approved"
                                .to_string(),
                    });
                }
                if self.selected_shorts.is_empty() {
                    return Err(KeryxError::GateNotApproved {
                        gate: "Gate 3 (Shorts Preview)".to_string(),
                        details: "No shorts have been selected for rendering".to_string(),
                    });
                }
                for short in self.selected_shorts.values() {
                    match &short.preview_path {
                        Some(p) if !p.as_os_str().is_empty() => {}
                        _ => {
                            return Err(KeryxError::GateNotApproved {
                                gate: "Gate 3 (Shorts Preview)".to_string(),
                                details: format!(
                                    "Short '{}' is missing a valid preview frame path",
                                    short.title
                                ),
                            });
                        }
                    }
                }
            }
            KeryxWorkflowState::IngestingAndCutting
            | KeryxWorkflowState::AligningAndMetadata
            | KeryxWorkflowState::Completed => {}
        }

        self.current_state = target;
        Ok(())
    }
}
