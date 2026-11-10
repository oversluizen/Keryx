//! Guarded writer for the shared production `sermons.db` (`TC-KRX-035`, `TC-KRX-036`, `TC-KRX-037`).
//!
//! Binding write policy (user decision 2026-11-10):
//! - before the first write of a writer session a timestamped copy of `sermons.db`
//!   (+ `-wal`/`-shm` when present) is made and verified; without a verified backup nothing is written;
//! - only additive, transactional writes: `INSERT`/UPSERT with explicit `WHERE`, or an `UPDATE`
//!   that fills an empty column of exactly one row; never `DROP`, `DELETE`, `TRUNCATE` or table rebuilds;
//! - never a schema change: when the expected production columns are missing the writer refuses;
//! - the database file is never created (`SQLITE_OPEN_READ_WRITE` without `CREATE`).

use crate::error::KeryxError;
use crate::services::RemoteVideo;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Columns the old SermonProcessor schema (v2) must provide before Keryx writes.
const REQUIRED_COLUMNS: [(&str, &str); 9] = [
    ("videos", "video_id"),
    ("videos", "title"),
    ("videos", "published_at"),
    ("videos", "channel_id"),
    ("videos", "thumbnail_url"),
    ("videos", "local_raw_path"),
    ("sermons", "youtube_upload_id"),
    ("quota_log", "operation"),
    ("quota_log", "units_used"),
];

/// Verified backup of the production database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRecord {
    /// Copied files (`.db`, and `-wal`/`-shm` when present).
    pub files: Vec<PathBuf>,
}

/// Outcome of [`ProductionDbWriter::sync_remote_videos`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// New rows inserted into `videos`.
    pub inserted: usize,
    /// Existing rows whose title changed or whose empty columns were filled.
    pub updated: usize,
    /// Existing rows left untouched.
    pub unchanged: usize,
    /// `live`/`upcoming` broadcasts skipped (not a finished recording yet).
    pub skipped_not_finished: usize,
    /// Videos that are Keryx/SermonProcessor outputs (`sermons.youtube_upload_id`).
    pub skipped_own_uploads: usize,
    /// Unknown videos dated on/before the newest catalog entry (outside the tracked window).
    pub skipped_older_than_catalog: usize,
}

/// Session-scoped guarded writer.
pub struct ProductionDbWriter {
    db_path: PathBuf,
    backup_dir: PathBuf,
    busy_timeout: Duration,
    backup: Option<BackupRecord>,
}

impl ProductionDbWriter {
    /// Creates a writer; nothing is touched until the first write.
    pub fn new(db_path: &Path, backup_dir: &Path, busy_timeout_ms: u64) -> Self {
        Self {
            db_path: db_path.to_path_buf(),
            backup_dir: backup_dir.to_path_buf(),
            busy_timeout: Duration::from_millis(busy_timeout_ms),
            backup: None,
        }
    }

    /// The verified backup of this session, if one was made.
    pub fn backup(&self) -> Option<&BackupRecord> {
        self.backup.as_ref()
    }

    /// Makes and verifies the session backup once; later calls return the same record.
    pub fn ensure_backup(&mut self) -> Result<BackupRecord, KeryxError> {
        if let Some(b) = &self.backup {
            return Ok(b.clone());
        }
        if !self.db_path.is_file() {
            return Err(KeryxError::Validation(format!(
                "Productiedatabase niet gevonden: {} (Keryx maakt nooit een nieuwe aan)",
                self.db_path.display()
            )));
        }
        fs::create_dir_all(&self.backup_dir)?;
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S_%3f");
        let stem = self
            .db_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sermons");
        let mut files = Vec::new();
        for suffix in ["", "-wal", "-shm"] {
            let src = PathBuf::from(format!("{}{suffix}", self.db_path.display()));
            if !src.is_file() {
                continue;
            }
            let dst = self.backup_dir.join(format!("{stem}_{stamp}.db{suffix}"));
            let copied = fs::copy(&src, &dst)?;
            let on_disk = fs::metadata(&dst)?.len();
            if copied != on_disk || !dst.is_file() {
                return Err(KeryxError::Validation(format!(
                    "Back-up niet geverifieerd: {}",
                    dst.display()
                )));
            }
            files.push(dst);
        }
        let record = BackupRecord { files };
        self.backup = Some(record.clone());
        Ok(record)
    }

    fn open_checked(&mut self) -> Result<Connection, KeryxError> {
        self.ensure_backup()?;
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&self.db_path, flags)?;
        conn.busy_timeout(self.busy_timeout)?;
        for (table, column) in REQUIRED_COLUMNS {
            if !has_column(&conn, table, column)? {
                return Err(KeryxError::Validation(format!(
                    "Onverwacht schema in {}: kolom {table}.{column} ontbreekt. Keryx wijzigt nooit het schema; \
                     er is niets geschreven.",
                    self.db_path.display()
                )));
            }
        }
        Ok(conn)
    }

    /// Inserts new finished videos and refreshes titles / fills empty metadata, in one transaction.
    ///
    /// Only videos newer than the newest `videos.published_at` are inserted: the old
    /// SermonProcessor tracks a curated window, so older unknown channel videos stay out.
    pub fn sync_remote_videos(
        &mut self,
        videos: &[RemoteVideo],
        quota: Option<(&str, u32)>,
    ) -> Result<SyncReport, KeryxError> {
        let mut conn = self.open_checked()?;
        let tx = conn.transaction()?;
        let mut report = SyncReport::default();
        let latest: Option<String> = tx.query_row(
            "SELECT MAX(published_at) FROM videos WHERE COALESCE(published_at, '') <> ''",
            [],
            |r| r.get(0),
        )?;
        let latest = latest.as_deref().and_then(parse_utc);
        for v in videos {
            if v.live_broadcast_content != "none" {
                report.skipped_not_finished += 1;
                continue;
            }
            let own: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sermons WHERE youtube_upload_id = ?1)",
                [&v.video_id],
                |r| r.get(0),
            )?;
            if own {
                report.skipped_own_uploads += 1;
                continue;
            }
            let existed: bool = tx
                .query_row(
                    "SELECT 1 FROM videos WHERE video_id = ?1",
                    [&v.video_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            let published = v.effective_published_at();
            let is_newer = match (latest, parse_utc(&published)) {
                (Some(l), Some(p)) => p > l,
                (None, _) => true,
                (Some(_), None) => false,
            };
            if !existed && !is_newer {
                report.skipped_older_than_catalog += 1;
                continue;
            }
            let changed = tx.execute(
                "INSERT INTO videos (video_id, title, published_at, channel_id, thumbnail_url)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(video_id) DO UPDATE SET
                    title = excluded.title,
                    published_at = COALESCE(NULLIF(videos.published_at, ''), excluded.published_at),
                    channel_id = COALESCE(NULLIF(videos.channel_id, ''), excluded.channel_id),
                    thumbnail_url = COALESCE(NULLIF(videos.thumbnail_url, ''), excluded.thumbnail_url)
                 WHERE videos.title IS NOT excluded.title
                    OR (COALESCE(videos.published_at, '') = '' AND excluded.published_at <> '')
                    OR (COALESCE(videos.channel_id, '') = '' AND excluded.channel_id <> '')
                    OR (COALESCE(videos.thumbnail_url, '') = '' AND excluded.thumbnail_url <> '')",
                params![v.video_id, v.title, published, v.channel_id, v.thumbnail_url],
            )?;
            match (existed, changed > 0) {
                (false, _) => report.inserted += 1,
                (true, true) => report.updated += 1,
                (true, false) => report.unchanged += 1,
            }
        }
        if let Some((operation, units)) = quota {
            tx.execute(
                "INSERT INTO quota_log (operation, units_used) VALUES (?1, ?2)",
                params![operation, units],
            )?;
        }
        tx.commit()?;
        Ok(report)
    }

    /// Records a finished download in `videos.local_raw_path` only when that column is empty.
    pub fn record_local_raw_path(
        &mut self,
        video_id: &str,
        path: &Path,
    ) -> Result<bool, KeryxError> {
        let conn = self.open_checked()?;
        let n = conn.execute(
            "UPDATE videos SET local_raw_path = ?2
             WHERE video_id = ?1 AND COALESCE(local_raw_path, '') = ''",
            params![video_id, path.to_string_lossy()],
        )?;
        Ok(n > 0)
    }

    /// Stores a new upload id in the existing `sermons` row only when it has none yet.
    pub fn record_youtube_upload_id(
        &mut self,
        source_video_id: &str,
        uploaded_video_id: &str,
    ) -> Result<bool, KeryxError> {
        let conn = self.open_checked()?;
        let n = conn.execute(
            "UPDATE sermons SET youtube_upload_id = ?2
             WHERE video_id = ?1 AND COALESCE(youtube_upload_id, '') = ''",
            params![source_video_id, uploaded_video_id],
        )?;
        Ok(n > 0)
    }

    /// Appends one `quota_log` row (`video_id` must exist in `videos` or be `None`).
    pub fn log_quota(
        &mut self,
        operation: &str,
        units: u32,
        video_id: Option<&str>,
    ) -> Result<(), KeryxError> {
        let conn = self.open_checked()?;
        conn.execute(
            "INSERT INTO quota_log (operation, units_used, video_id)
             SELECT ?1, ?2, ?3 WHERE ?3 IS NULL OR EXISTS (SELECT 1 FROM videos WHERE video_id = ?3)",
            params![operation, units, video_id],
        )?;
        Ok(())
    }
}

fn parse_utc(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(s.trim())
        .ok()
        .map(|d| d.with_timezone(&chrono::Utc))
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, KeryxError> {
    let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let names = stmt.query_map([table], |r| r.get::<_, String>(0))?;
    for n in names {
        if n?.eq_ignore_ascii_case(column) {
            return Ok(true);
        }
    }
    Ok(false)
}
