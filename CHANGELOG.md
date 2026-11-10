# Changelog — Keryx

All notable changes to `keryx` are documented in this file following [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).

## [Unreleased]
### Added
- `TC-KRX-034`: real YouTube connection in pure Rust. Reuses the old SermonProcessor OAuth token from Windows Credential Manager (Python-keyring compatible lookup), refreshes it automatically in memory, falls back to a PKCE loopback browser login, and shows real FFmpeg/Ollama/YouTube status instead of the hard-coded "OK" line.
- `TC-KRX-035`: "Ververs DB vanaf YouTube" writes directly into the production `sermons.db` through `ProductionDbWriter`: verified timestamped backup (`.db` + `-wal`/`-shm`) before the first write per session, additive transactional UPSERTs only, no schema changes, new videos only when newer than the newest catalog entry (old SermonProcessor window), own uploads and upcoming streams skipped, `published_at = max(publishedAt, actualEndTime)` like the old app.
- `TC-KRX-036`: `yt-dlp.exe` downloads (max 1080p, merged `.mp4`) on a worker thread with a live `MacProgressIndicator`; existing files are never overwritten; a finished download is recorded only in an empty `videos.local_raw_path`; explicit "yt-dlp bijwerken (-U)" button.
- `TC-KRX-037`: real resumable `videos.insert` (with resume via `bytes */N` status query) and snippet-preserving `videos.update`; the fake `mock_video_id_12345` is gone. Uploads default to `private` (`youtube_api.upload_privacy_status`, also `church_profile.default_privacy_status`); any other privacy is refused unless explicitly configured. Step 3 buttons only queue a publication after Controle 2; uploads use the cut `<id>_sermon.mp4` only and record the new id in an empty `sermons.youtube_upload_id` plus `quota_log`.

## [0.1.0-alpha] - 2026-11-08
### Added
- Initial repository foundation at `D:\Programmeren\Keryx`.
- Normative architecture and workflow specification `SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` (`TC-KRX-001`..`TC-KRX-012`).
- Data-driven configurations `config/keryx_config.json` and `config/church_profile.json` (locked EBG Het Baken footer, splitscreen geometry, two-zone audio presets).
- GL-1015 Architecture Guard (`tests/architecture_guard_tests.rs`).
