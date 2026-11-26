//! YouTube and social media metadata generation and invariant enforcement.

use crate::config::ChurchProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Timed chapter marker for YouTube description timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterItem {
    /// Formatted timestamp string (e.g. `00:00` or `05:51`).
    pub timestamp_str: String,
    /// Chapter title label.
    pub title: String,
}

impl ChapterItem {
    /// Constructs a new timed chapter marker.
    pub fn new(timestamp_str: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            timestamp_str: timestamp_str.into(),
            title: title.into(),
        }
    }
}

/// Metadata builder enforcing church branding invariants and character budgets.
pub struct MetadataBuilder;

impl MetadataBuilder {
    /// Constructs a complete YouTube description using strictly the locked church footer.
    ///
    /// Any hallucinated church blocks or incorrect URLs in the AI-generated summary
    /// are stripped before appending the locked footer.
    pub fn build_youtube_description(
        summary: &str,
        chapters: &[ChapterItem],
        profile: &ChurchProfile,
        speaker: &str,
        date: &str,
    ) -> String {
        let sanitized_summary = Self::sanitize_summary_text(summary);
        let mut parts = Vec::new();

        if !sanitized_summary.is_empty() {
            parts.push(sanitized_summary);
        }

        if !chapters.is_empty() {
            let mut chapter_lines = Vec::new();
            for ch in chapters {
                chapter_lines.push(format!("{} {}", ch.timestamp_str, ch.title));
            }
            parts.push(chapter_lines.join("\n"));
        }

        let locked_footer = profile.render_locked_footer(speaker, date);
        parts.push(locked_footer);

        parts.join("\n\n")
    }

    /// Strips unauthorized church variations or hallucinated website domains from AI output.
    fn sanitize_summary_text(summary: &str) -> String {
        let forbidden_substrings = [
            "ebg-hetbaken.nl",
            "Evangelische Broedergemeente",
            "Broedergemeente",
            "Over EBG",
            "Over de gemeente",
            "Over Evangelische",
        ];

        let mut clean_lines = Vec::new();
        for line in summary.lines() {
            let has_forbidden = forbidden_substrings
                .iter()
                .any(|needle| line.contains(needle));
            if !has_forbidden {
                clean_lines.push(line);
            }
        }
        clean_lines.join("\n").trim().to_string()
    }

    /// Fits tags into YouTube's character budget while eliminating case-insensitive duplicates.
    pub fn fit_tags_to_budget(tags: &[String], max_chars: usize) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut selected = Vec::new();
        let mut current_total_chars = 0;

        for tag in tags {
            let trimmed = tag.trim();
            if trimmed.is_empty() {
                continue;
            }

            let lower = trimmed.to_lowercase();
            if seen.contains(&lower) {
                continue;
            }

            // In YouTube format, tags are separated by commas
            let added_cost = if selected.is_empty() {
                trimmed.len()
            } else {
                trimmed.len() + 1
            };

            if current_total_chars + added_cost <= max_chars {
                seen.insert(lower);
                selected.push(trimmed.to_string());
                current_total_chars += added_cost;
            }
        }

        selected
    }
}
