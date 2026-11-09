//! Domain logic for audio restoration, metadata, transcripts, and shorts composition.

pub mod audio_zones;
pub mod metadata_builder;
pub mod redaction;
pub mod shorts_compositor;
pub mod state_machine;
pub mod transcript_align;

pub use audio_zones::{AudioZone, AudioZoneDetector, AudioZoneKind};
pub use metadata_builder::{ChapterItem, MetadataBuilder};
pub use redaction::{RedactionMode, RedactionPlan, RedactionSegment};
pub use shorts_compositor::ShortsCompositor;
pub use state_machine::{KeryxWorkflow, KeryxWorkflowState, SelectedShort};
pub use transcript_align::{QaExchange, SpokenSermonFormatter, TranscriptSection};
