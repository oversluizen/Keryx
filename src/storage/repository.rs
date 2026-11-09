//! SQLite repository providing data access and transactions.

use crate::domain::{VideoCatalogEntry, VideoWorkflowStatus};
use crate::error::KeryxError;
use crate::storage::schema_v3::migrate_to_v3;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

/// Thread-safe SQLite repository for sermons, metadata, chapters, and shorts.
#[derive(Clone)]
pub struct KeryxRepository {
    conn: Arc<Mutex<Connection>>,
}

/// Stored record representing an extracted audio zone.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredAudioZone {
    /// Auto-increment primary key ID.
    pub id: i64,
    /// Foreign key reference to sermons table.
    pub sermon_id: i64,
    /// Zone kind descriptor string (`ClosedMic` or `OpenMic`).
    pub zone_kind: String,
    /// Start offset in seconds.
    pub start_seconds: f64,
    /// End offset in seconds.
    pub end_seconds: f64,
    /// Integrated measured loudness in LUFS.
    pub average_lufs: f64,
    /// Applied linear compensation gain in decibels.
    pub gain_db: f64,
}

/// Stored record representing a sermon chapter marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChapter {
    /// Auto-increment primary key ID.
    pub id: i64,
    /// Foreign key reference to sermons table.
    pub sermon_id: i64,
    /// Chapter title label.
    pub title: String,
    /// Formatted timestamp display string (`MM:SS`).
    pub timestamp_str: String,
}

/// Stored record representing a generated or proposed short clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredShort {
    /// Auto-increment primary key ID.
    pub id: i64,
    /// Foreign key reference to sermons table.
    pub sermon_id: i64,
    /// Short video title.
    pub title: String,
    /// Path to preview frame image.
    pub preview_path: Option<String>,
    /// Path to rendered MP4 video.
    pub output_path: Option<String>,
    /// Production status (`draft`, `approved`, `published`).
    pub status: String,
}

impl KeryxRepository {
    /// Opens or creates a SQLite database at the specified file path.
    pub fn open(path: &Path) -> Result<Self, KeryxError> {
        let conn = Connection::open(path)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Opens an in-memory SQLite database for ephemeral operations or testing.
    pub fn open_in_memory() -> Result<Self, KeryxError> {
        let conn = Connection::open_in_memory()?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>, KeryxError> {
        self.conn.lock().map_err(|e| {
            KeryxError::Database(rusqlite::Error::ToSqlConversionFailure(Box::new(
                std::io::Error::other(e.to_string()),
            )))
        })
    }

    /// Runs all pending schema migrations up to v3.
    pub fn migrate(&self) -> Result<(), KeryxError> {
        let conn = self.lock_conn()?;
        migrate_to_v3(&conn)
    }

    /// Retrieves the current PRAGMA user_version.
    pub fn user_version(&self) -> Result<u32, KeryxError> {
        let conn = self.lock_conn()?;
        let ver: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        Ok(ver)
    }

    /// Inserts a video entry into the `videos` table.
    pub fn insert_video(
        &self,
        video_id: &str,
        title: &str,
        upload_date: &str,
        duration_seconds: f64,
        description: &str,
    ) -> Result<(), KeryxError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO videos (video_id, title, upload_date, duration_seconds, description)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![video_id, title, upload_date, duration_seconds, description],
        )?;
        Ok(())
    }

    /// Inserts a sermon entry into the `sermons` table and returns the generated rowid.
    pub fn insert_sermon(
        &self,
        video_id: &str,
        speaker: &str,
        service_date: &str,
        bible_reference: &str,
    ) -> Result<i64, KeryxError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO sermons (video_id, speaker, service_date, bible_reference)
             VALUES (?1, ?2, ?3, ?4)",
            params![video_id, speaker, service_date, bible_reference],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Inserts an audio zone record into `audio_zones`.
    pub fn insert_audio_zone(
        &self,
        sermon_id: i64,
        zone_kind: &str,
        start_seconds: f64,
        end_seconds: f64,
        average_lufs: f64,
        gain_db: f64,
    ) -> Result<i64, KeryxError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO audio_zones (sermon_id, zone_kind, start_seconds, end_seconds, average_lufs, gain_db)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![sermon_id, zone_kind, start_seconds, end_seconds, average_lufs, gain_db],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Inserts a sermon chapter record into `sermon_chapters`.
    pub fn insert_chapter(
        &self,
        sermon_id: i64,
        title: &str,
        start_seconds: f64,
        timestamp_str: &str,
    ) -> Result<i64, KeryxError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO sermon_chapters (sermon_id, title, start_seconds, timestamp_str)
             VALUES (?1, ?2, ?3, ?4)",
            params![sermon_id, title, start_seconds, timestamp_str],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Inserts a short clip record into `sermon_shorts`.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_short(
        &self,
        sermon_id: i64,
        title: &str,
        start_seconds: f64,
        end_seconds: f64,
        preview_path: Option<&str>,
        output_path: Option<&str>,
        status: &str,
    ) -> Result<i64, KeryxError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO sermon_shorts (sermon_id, title, start_seconds, end_seconds, preview_path, output_path, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![sermon_id, title, start_seconds, end_seconds, preview_path, output_path, status],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Retrieves all audio zones for a given sermon.
    pub fn get_audio_zones(&self, sermon_id: i64) -> Result<Vec<StoredAudioZone>, KeryxError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, sermon_id, zone_kind, start_seconds, end_seconds, average_lufs, gain_db
             FROM audio_zones WHERE sermon_id = ?1 ORDER BY start_seconds ASC",
        )?;
        let rows = stmt.query_map([sermon_id], |row| {
            Ok(StoredAudioZone {
                id: row.get("id")?,
                sermon_id: row.get("sermon_id")?,
                zone_kind: row.get("zone_kind")?,
                start_seconds: row.get("start_seconds")?,
                end_seconds: row.get("end_seconds")?,
                average_lufs: row.get("average_lufs")?,
                gain_db: row.get("gain_db")?,
            })
        })?;

        let mut zones = Vec::new();
        for r in rows {
            zones.push(r?);
        }
        Ok(zones)
    }

    /// Retrieves all chapters for a given sermon.
    pub fn get_chapters(&self, sermon_id: i64) -> Result<Vec<StoredChapter>, KeryxError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, sermon_id, title, timestamp_str
             FROM sermon_chapters WHERE sermon_id = ?1 ORDER BY start_seconds ASC",
        )?;
        let rows = stmt.query_map([sermon_id], |row| {
            Ok(StoredChapter {
                id: row.get("id")?,
                sermon_id: row.get("sermon_id")?,
                title: row.get("title")?,
                timestamp_str: row.get("timestamp_str")?,
            })
        })?;

        let mut chapters = Vec::new();
        for r in rows {
            chapters.push(r?);
        }
        Ok(chapters)
    }

    /// Retrieves all shorts for a given sermon.
    pub fn get_shorts(&self, sermon_id: i64) -> Result<Vec<StoredShort>, KeryxError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, sermon_id, title, preview_path, output_path, status
             FROM sermon_shorts WHERE sermon_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([sermon_id], |row| {
            Ok(StoredShort {
                id: row.get("id")?,
                sermon_id: row.get("sermon_id")?,
                title: row.get("title")?,
                preview_path: row.get("preview_path")?,
                output_path: row.get("output_path")?,
                status: row.get("status")?,
            })
        })?;

        let mut shorts = Vec::new();
        for r in rows {
            shorts.push(r?);
        }
        Ok(shorts)
    }

    /// Counts total rows in `videos` table.
    pub fn count_videos(&self) -> Result<usize, KeryxError> {
        let conn = self.lock_conn()?;
        let count: usize = conn.query_row("SELECT count(*) FROM videos", [], |r| r.get(0))?;
        Ok(count)
    }

    /// Inserts or updates a [`VideoCatalogEntry`] across `videos` and `sermons`.
    pub fn upsert_video_catalog_entry(&self, entry: &VideoCatalogEntry) -> Result<i64, KeryxError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO videos (video_id, title, upload_date, duration_seconds, description)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                entry.video_id,
                entry.title,
                entry.service_date,
                entry.duration_sec,
                entry.status.as_db_str()
            ],
        )?;
        conn.execute(
            "DELETE FROM sermons WHERE video_id = ?1",
            params![entry.video_id],
        )?;
        conn.execute(
            "INSERT INTO sermons (video_id, speaker, service_date, bible_reference)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                entry.video_id,
                entry.speaker,
                entry.service_date,
                entry.bible_reference
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Lists all [`VideoCatalogEntry`] rows stored in `videos` and `sermons`.
    pub fn list_video_catalog_entries(&self) -> Result<Vec<VideoCatalogEntry>, KeryxError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT v.video_id, s.id, COALESCE(s.service_date, v.upload_date, ''),
                    v.title, COALESCE(s.bible_reference, ''), COALESCE(s.speaker, ''),
                    COALESCE(v.duration_seconds, 0.0), COALESCE(v.description, 'in_review')
             FROM videos v
             LEFT JOIN sermons s ON s.video_id = v.video_id
             ORDER BY COALESCE(s.service_date, v.upload_date, '') DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let vid: String = row.get(0)?;
            let sermon_id: Option<i64> = row.get(1)?;
            let date: String = row.get(2)?;
            let title: String = row.get(3)?;
            let bible_ref: String = row.get(4)?;
            let speaker: String = row.get(5)?;
            let dur: f64 = row.get(6)?;
            let status_str: String = row.get(7)?;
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
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}
