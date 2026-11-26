//! Live read-only catalog and transcript discovery across `sermons.db` and media directories.
//!
//! Grounded in `SPEC-001` (`TC-KRX-032`) and `GL-1015`.

use crate::config::PathsConfig;
use crate::domain::{VideoCatalogEntry, VideoWorkflowStatus};
use crate::error::KeryxError;
use crate::services::{WhisperTranscript, WhisperTranscriptService};
use crate::storage::KeryxRepository;
use rusqlite::Connection;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Stateless loader discovering sermons, videos, and Whisper transcripts from read-only DB and folders.
pub struct CatalogLoader;

impl CatalogLoader {
    /// Queries a SQLite connection supporting both the production v2 `sermons.db` schema and the v3 schema.
    pub(crate) fn query_catalog_entries(
        conn: &Connection,
    ) -> Result<Vec<VideoCatalogEntry>, KeryxError> {
        if Self::has_column(conn, "videos", "published_at") {
            Self::query_production_v2_catalog(conn)
        } else {
            Self::query_v3_catalog(conn)
        }
    }

    fn has_column(conn: &Connection, table: &str, col_name: &str) -> bool {
        let sql = format!("PRAGMA table_info({table})");
        let Ok(mut stmt) = conn.prepare(&sql) else {
            return false;
        };
        let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
            return false;
        };
        for r in rows.flatten() {
            if r.eq_ignore_ascii_case(col_name) {
                return true;
            }
        }
        false
    }

    fn query_first_bible_passage(conn: &Connection, sermon_id: i64) -> String {
        let sql = "SELECT bb.canonical, bp.chapter, bp.verse_start, bp.verse_end
                   FROM bible_passages bp
                   JOIN bible_books bb ON bp.book_id = bb.id
                   WHERE bp.sermon_id = ?1
                   ORDER BY bp.id ASC LIMIT 1";
        let Ok(mut stmt) = conn.prepare(sql) else {
            return String::new();
        };
        stmt.query_row([sermon_id], |row| {
            let book: String = row.get(0)?;
            let ch: i64 = row.get(1)?;
            let vs: Option<i64> = row.get(2)?;
            let ve: Option<i64> = row.get(3)?;
            let formatted = match (vs, ve) {
                (Some(s), Some(e)) if e > s => format!("{book} {ch}:{s}-{e}"),
                (Some(s), _) => format!("{book} {ch}:{s}"),
                _ => format!("{book} {ch}"),
            };
            Ok(formatted)
        })
        .unwrap_or_default()
    }

    fn query_production_v2_catalog(
        conn: &Connection,
    ) -> Result<Vec<VideoCatalogEntry>, KeryxError> {
        let mut stmt = conn.prepare(
            "SELECT v.video_id, s.id, COALESCE(v.published_at, ''),
                    v.title, COALESCE(s.theme, ''), COALESCE(s.speaker_name, ''),
                    COALESCE(s.start_seconds, 0), COALESCE(s.end_seconds, 0),
                    COALESCE(v.status, 'pending'),
                    COALESCE(s.clipped_video_path, ''), COALESCE(v.local_raw_path, '')
             FROM videos v
             LEFT JOIN sermons s ON s.video_id = v.video_id
             ORDER BY COALESCE(v.published_at, '') DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let (vid, sermon_id, published_at): (String, Option<i64>, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?);
            let (v_title, s_theme, s_speaker): (String, String, String) =
                (row.get(3)?, row.get(4)?, row.get(5)?);
            let (start_s, end_s, raw_status): (i64, i64, String) =
                (row.get(6)?, row.get(7)?, row.get(8)?);
            let (clipped_path, raw_path): (String, String) = (row.get(9)?, row.get(10)?);
            let date = published_at.chars().take(10).collect::<String>();
            let title = if s_theme.trim().is_empty() {
                v_title
            } else {
                s_theme
            };
            let speaker = if s_speaker.trim().is_empty() {
                "EBG Het Baken".to_string()
            } else {
                s_speaker
            };
            let dur = if end_s > start_s {
                (end_s - start_s) as f64
            } else {
                0.0
            };
            let status = match raw_status.trim().to_lowercase().as_str() {
                "uploaded" | "published" => VideoWorkflowStatus::Published,
                "pending" | "new" | "new_raw" => VideoWorkflowStatus::NewRaw,
                _ => VideoWorkflowStatus::InReview,
            };
            let video_path = if !clipped_path.trim().is_empty() {
                clipped_path
            } else if !raw_path.trim().is_empty() {
                raw_path
            } else {
                format!("E:\\SermonProcessor\\Temp\\Downloads\\{vid}.mp4")
            };
            let mut entry = VideoCatalogEntry::new(
                &vid,
                date,
                title,
                "",
                speaker,
                "",
                dur,
                0.0,
                dur,
                dur * 0.5,
                status,
                video_path,
                "",
            );
            entry.sermon_id = sermon_id;
            Ok(entry)
        })?;
        let mut out = rows.collect::<Result<Vec<_>, _>>()?;
        for entry in &mut out {
            if let Some(sid) = entry.sermon_id {
                entry.bible_reference = Self::query_first_bible_passage(conn, sid);
            }
        }
        Ok(out)
    }

    fn query_v3_catalog(conn: &Connection) -> Result<Vec<VideoCatalogEntry>, KeryxError> {
        let mut stmt = conn.prepare(
            "SELECT v.video_id, s.id, COALESCE(s.service_date, v.upload_date, ''),
                    v.title, COALESCE(s.bible_reference, ''), COALESCE(s.speaker, ''),
                    COALESCE(v.duration_seconds, 0.0), COALESCE(v.description, 'in_review')
             FROM videos v
             LEFT JOIN sermons s ON s.video_id = v.video_id
             ORDER BY COALESCE(s.service_date, v.upload_date, '') DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let (vid, sermon_id, date, title): (String, Option<i64>, String, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            let (bible_ref, speaker, dur, status_str): (String, String, f64, String) =
                (row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?);
            let mut entry = VideoCatalogEntry::new(
                &vid,
                date,
                title,
                bible_ref,
                speaker,
                "",
                dur,
                0.0,
                dur,
                dur * 0.5,
                VideoWorkflowStatus::from_db_str(&status_str),
                format!("D:\\Video\\{vid}_raw.mp4"),
                "",
            );
            entry.sermon_id = sermon_id;
            Ok(entry)
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Discovers the live video catalog from `paths.database_path` (read-only) and local media folders.
    pub fn discover_live_catalog(
        paths: &PathsConfig,
    ) -> Result<Vec<VideoCatalogEntry>, KeryxError> {
        let mut entries = Vec::new();
        let db_path = Path::new(&paths.database_path);
        if db_path.exists() {
            let repo = KeryxRepository::open_read_only(db_path)?;
            entries = repo.list_video_catalog_entries()?;
        }

        let mut seen_ids: BTreeSet<String> = BTreeSet::new();
        for entry in &mut entries {
            seen_ids.insert(entry.video_id.clone());
            seen_ids.insert(entry.video_id.replace('-', "_"));
            Self::enrich_entry_paths(entry, paths);
        }

        let clips_dir = Path::new(&paths.temp_clips_dir);
        if let Ok(read_dir) = fs::read_dir(clips_dir) {
            for item in read_dir.flatten() {
                let p = item.path();
                if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                        .trim_end_matches("_sermon")
                        .to_string();
                    let norm_stem = stem.replace('-', "_");
                    if !stem.is_empty()
                        && !seen_ids.contains(&stem)
                        && !seen_ids.contains(&norm_stem)
                    {
                        seen_ids.insert(stem.clone());
                        seen_ids.insert(norm_stem);
                        let mut extra = VideoCatalogEntry::new(
                            &stem,
                            "",
                            format!("Geknipte Preekvideo ({stem})"),
                            "",
                            "EBG Het Baken",
                            "",
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            VideoWorkflowStatus::InReview,
                            p.to_string_lossy().to_string(),
                            "",
                        );
                        Self::enrich_entry_paths(&mut extra, paths);
                        entries.push(extra);
                    }
                }
            }
        }

        Ok(entries)
    }

    fn enrich_entry_paths(entry: &mut VideoCatalogEntry, paths: &PathsConfig) {
        let id = &entry.video_id;
        let alt_id = id.replace('-', "_");
        let clips_dir = Path::new(&paths.temp_clips_dir);
        let dl_dir = Path::new(&paths.temp_downloads_dir);

        for candidate in [
            clips_dir.join(format!("{id}_sermon.mp4")),
            clips_dir.join(format!("{alt_id}_sermon.mp4")),
            PathBuf::from(&entry.video_path),
            dl_dir.join(format!("{id}.mp4")),
            dl_dir.join(format!("{alt_id}.mp4")),
        ] {
            if !candidate.as_os_str().is_empty() && candidate.exists() {
                entry.video_path = candidate.to_string_lossy().to_string();
                break;
            }
        }

        if let Some(tx_path) = Self::find_transcript_path(id, Some(paths)) {
            entry.script_path = tx_path.to_string_lossy().to_string();
            if entry.status == VideoWorkflowStatus::NewRaw {
                entry.status = VideoWorkflowStatus::InReview;
            }
        } else if (clips_dir.join(format!("{id}_sermon.mp4")).exists()
            || clips_dir.join(format!("{alt_id}_sermon.mp4")).exists())
            && entry.status == VideoWorkflowStatus::NewRaw
        {
            entry.status = VideoWorkflowStatus::InReview;
        }
    }

    /// Resolves the filesystem path to a Whisper transcript JSON file for `video_id`, if present.
    pub fn find_transcript_path(video_id: &str, paths: Option<&PathsConfig>) -> Option<PathBuf> {
        let default_paths = PathsConfig::default();
        let cfg = paths.unwrap_or(&default_paths);
        let alt_id = video_id.replace('-', "_");
        let archive_dir = Path::new(&cfg.archive_transcripts_dir);
        let temp_tx_dir = Path::new(&cfg.temp_clips_dir)
            .parent()
            .map(|p| p.join("Transcripts"))
            .unwrap_or_else(|| PathBuf::from("E:/SermonProcessor/Temp/Transcripts"));

        [
            archive_dir.join(format!("{video_id}_transcript.json")),
            archive_dir.join(format!("{alt_id}_transcript.json")),
            temp_tx_dir.join(format!("{video_id}_transcript.json")),
            temp_tx_dir.join(format!("{alt_id}_transcript.json")),
        ]
        .into_iter()
        .find(|candidate| candidate.exists())
    }

    /// Loads and parses the Whisper transcript JSON for `entry` from disk, if available.
    pub fn load_transcript_for_entry(
        entry: &VideoCatalogEntry,
        paths: Option<&PathsConfig>,
    ) -> Option<WhisperTranscript> {
        let script_p = Path::new(&entry.script_path);
        if script_p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && script_p.exists()
        {
            if let Ok(raw) = fs::read_to_string(script_p) {
                if let Ok(tx) = WhisperTranscriptService::parse_transcript_json(&raw) {
                    return Some(tx);
                }
            }
        }
        let tx_path = Self::find_transcript_path(&entry.video_id, paths)?;
        let raw = fs::read_to_string(tx_path).ok()?;
        WhisperTranscriptService::parse_transcript_json(&raw).ok()
    }
}
