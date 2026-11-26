//! Clean markdown formatting for colleague speakers and Q&A interaction parsing.

use std::collections::BTreeMap;

/// Structured section within a sermon transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptSection {
    /// Natural human section heading title.
    pub title: String,
    /// Formatted start timestamp (e.g. `00:00` or `12:34`).
    pub timestamp_str: String,
    /// Clean body paragraphs.
    pub body: String,
}

/// Question and answer interaction record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QaExchange {
    /// Name of attendee asking question from the congregation.
    pub questioner: String,
    /// Verbatim transcribed question text.
    pub question: String,
    /// Name of speaker providing response.
    pub speaker: String,
    /// Spoken answer text.
    pub answer: String,
}

/// Formatter generating clean speaker-oriented Markdown documents.
pub struct SpokenSermonFormatter;

impl SpokenSermonFormatter {
    /// Generates a clean Markdown document stripped of AI labels, headers, and meta blockquotes.
    pub fn format_markdown(
        title: &str,
        speaker: &str,
        church: &str,
        date: &str,
        video_url: &str,
        sections: &[TranscriptSection],
        corrections: &BTreeMap<String, String>,
    ) -> String {
        let mut doc = Vec::new();

        // 1. Title and metadata header
        doc.push(format!("# {}", title.trim()));
        doc.push(format!(
            "*Preek {} · {} · {}*\n*Video: {}*",
            speaker.trim(),
            church.trim(),
            date.trim(),
            video_url.trim()
        ));
        doc.push("---".to_string());

        // 2. Sections
        for section in sections {
            let clean_title = Self::strip_ai_labels(&section.title);
            let heading = format!("## {} [{}]", clean_title, section.timestamp_str);
            doc.push(heading);

            let clean_body = Self::apply_corrections(&section.body, corrections);
            let stripped_body = Self::strip_blockquotes_and_ai_noise(&clean_body);
            if !stripped_body.is_empty() {
                doc.push(stripped_body);
            }
        }

        doc.join("\n\n")
    }

    /// Strips sensationalist or automated AI section labels.
    fn strip_ai_labels(title: &str) -> String {
        let mut cleaned = title.to_string();
        let labels_to_remove = [
            "DEEL 1:",
            "DEEL 2:",
            "DEEL 3:",
            "DEEL 4:",
            "DEEL 5:",
            "DEEL 1",
            "DEEL 2",
            "DEEL 3",
            "DEEL 4",
            "DEEL 5",
            "Nieuw Ingesproken Spreektekst",
            "Sectie:",
            "Inleiding:",
        ];

        for label in labels_to_remove {
            cleaned = cleaned.replace(label, "");
        }
        cleaned.trim().to_string()
    }

    /// Strips introductory blockquotes (e.g. `> Let op: ...`) and automated notes.
    fn strip_blockquotes_and_ai_noise(body: &str) -> String {
        let mut lines = Vec::new();
        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('>') {
                continue;
            }
            if trimmed.contains("Nieuw Ingesproken Spreektekst") {
                continue;
            }
            lines.push(line);
        }
        lines.join("\n").trim().to_string()
    }

    /// Applies phonetic Whisper replacement dictionary.
    fn apply_corrections(text: &str, corrections: &BTreeMap<String, String>) -> String {
        let mut corrected = text.to_string();
        for (incorrect, correct) in corrections {
            corrected = corrected.replace(incorrect, correct);
        }
        corrected
    }

    /// Formats Q&A interactions into clearly separated question and answer blocks.
    pub fn format_qa_exchanges(qa_items: &[QaExchange]) -> String {
        let mut blocks = Vec::new();

        for item in qa_items {
            let block = format!(
                "**Vraag ({} uit de zaal):**\n*{}*\n\n**Antwoord ({}):**\n{}",
                item.questioner.trim(),
                item.question.trim(),
                item.speaker.trim(),
                item.answer.trim()
            );
            blocks.push(block);
        }

        blocks.join("\n\n---\n\n")
    }
}
