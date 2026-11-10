# Changelog — Keryx

All notable changes to `keryx` are documented in this file following [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).

## [Unreleased]
### Added
- `TC-KRX-034`: real YouTube connection in pure Rust. Reuses the old SermonProcessor OAuth token from Windows Credential Manager (Python-keyring compatible lookup), refreshes it automatically in memory, falls back to a PKCE loopback browser login, and shows real FFmpeg/Ollama/YouTube status instead of the hard-coded "OK" line.

## [0.1.0-alpha] - 2026-11-08
### Added
- Initial repository foundation at `D:\Programmeren\Keryx`.
- Normative architecture and workflow specification `SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` (`TC-KRX-001`..`TC-KRX-012`).
- Data-driven configurations `config/keryx_config.json` and `config/church_profile.json` (locked EBG Het Baken footer, splitscreen geometry, two-zone audio presets).
- GL-1015 Architecture Guard (`tests/architecture_guard_tests.rs`).
