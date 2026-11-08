//! Non-destructive database migrations from schema v2 to v3.

use crate::error::KeryxError;
use rusqlite::Connection;

/// Applies schema migration v3 to the SQLite database while preserving existing rows.
pub fn migrate_to_v3(conn: &Connection) -> Result<(), KeryxError> {
    let current_version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let target_version = 1 + 2;

    if current_version < target_version {
        let tx = conn.unchecked_transaction()?;

        // Base v2 tables (created if not present for fresh databases)
        tx.execute(
            "CREATE TABLE IF NOT EXISTS videos (
                video_id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                upload_date TEXT,
                duration_seconds REAL,
                description TEXT
            );",
            [],
        )?;

        tx.execute(
            "CREATE TABLE IF NOT EXISTS sermons (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                video_id TEXT NOT NULL,
                speaker TEXT NOT NULL,
                service_date TEXT NOT NULL,
                bible_reference TEXT,
                FOREIGN KEY(video_id) REFERENCES videos(video_id)
            );",
            [],
        )?;

        tx.execute(
            "CREATE TABLE IF NOT EXISTS bible_books (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE
            );",
            [],
        )?;

        tx.execute(
            "CREATE TABLE IF NOT EXISTS tags (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE
            );",
            [],
        )?;

        // New v3 tables
        tx.execute(
            "CREATE TABLE IF NOT EXISTS audio_zones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sermon_id INTEGER NOT NULL,
                zone_kind TEXT NOT NULL,
                start_seconds REAL NOT NULL,
                end_seconds REAL NOT NULL,
                average_lufs REAL NOT NULL,
                gain_db REAL NOT NULL,
                FOREIGN KEY(sermon_id) REFERENCES sermons(id)
            );",
            [],
        )?;

        tx.execute(
            "CREATE TABLE IF NOT EXISTS sermon_chapters (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sermon_id INTEGER NOT NULL,
                title TEXT NOT NULL,
                start_seconds REAL NOT NULL,
                timestamp_str TEXT NOT NULL,
                FOREIGN KEY(sermon_id) REFERENCES sermons(id)
            );",
            [],
        )?;

        tx.execute(
            "CREATE TABLE IF NOT EXISTS sermon_shorts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sermon_id INTEGER NOT NULL,
                title TEXT NOT NULL,
                start_seconds REAL NOT NULL,
                end_seconds REAL NOT NULL,
                preview_path TEXT,
                output_path TEXT,
                status TEXT NOT NULL,
                FOREIGN KEY(sermon_id) REFERENCES sermons(id)
            );",
            [],
        )?;

        tx.execute("PRAGMA user_version = 3;", [])?;
        tx.commit()?;
    }

    Ok(())
}
