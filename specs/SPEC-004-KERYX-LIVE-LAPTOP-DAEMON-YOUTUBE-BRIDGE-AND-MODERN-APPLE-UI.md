# SPEC-004: Keryx Live Laptop HTTP Bridge Daemon, YouTube OAuth Upload Passthrough & Modern Apple Studio Chrome (`TC-KRX-052` .. `TC-KRX-055`)

**Status:** Normative Specification (`GL-1015 Regel 12a & Regel 17`)  
**Scope:** Turn the WebAssembly application on GitHub Pages (`https://oversluizen.github.io/Keryx/`) and the local desktop application (`keryx.exe`) into an identical, clean modern Apple Studio frontend that communicates live over HTTP/CORS (`http://127.0.0.1:8090` or tunnel) with the pastor's laptop (`D:/SermonProcessor/db/sermons.db`, local media files, `ffmpeg`, and the existing Windows Credential Manager YouTube OAuth2 upload connection `SermonProcessor / youtube_oauth_token`).

---

## 1. Root-Cause Analysis

1. **Existing YouTube Upload Connection resides in Windows Credential Manager (`SermonProcessor / youtube_oauth_token`):**
   - On the desktop laptop, `keryx.exe` reads the existing `google-auth` JSON credential (containing `client_id`, `client_secret`, `refresh_token`, and scopes `youtube.readonly`, `youtube.upload`, `youtube.force-ssl`) from Windows Credential Manager (`WindowsCredentialStore::new("SermonProcessor", "youtube_oauth_token")`).
   - However, in WebAssembly (`#[cfg(target_arch = "wasm32")]`), the browser sandbox cannot read Windows Credential Manager or `D:/SermonProcessor/db/sermons.db` directly, and `keryx.exe` did not yet run a local HTTP Bridge daemon on `127.0.0.1:8090` to expose its live YouTube upload session and hard-drive catalog to the browser frontend.
2. **"2005 Clutter" in the Top Chrome and Step 1 Canvas:**
   - Stacking a legacy Windows-style `File / Edit / View` text menu bar (`MacMenuBar`) below the toolbar, placing a huge `"YouTube & Database"` diagnostic box with 4 technical buttons (`yt-dlp (-U)`, etc.) at the very top of Step 1, and rendering raw `D:\Video\...` filesystem paths above the waveform made the interface look like a 2005 utility rather than a modern Apple Pro Studio app.

---

## 2. Normative Requirements (`REQ-KRX-052` .. `REQ-KRX-055`)

### 2.1 `REQ-KRX-052`: Enriched `BridgeSessionBundle` with Live YouTube Upload & Disk Status
1. `BridgeSessionBundle` (`src/services/live_bridge.rs`) MUST carry the laptop's live YouTube OAuth & disk status in addition to the catalog, checkpoint, and waveform:
   - `youtube_connected: bool` — `true` when the laptop holds an active or refreshable YouTube OAuth session with upload scopes.
   - `youtube_channel_title: String` — e.g. `"EBG Het Baken"`.
   - `youtube_channel_id: String` — e.g. `"UCZVxjzcHowyzMP3sWpzGxBw"`.
   - `youtube_status_nl: String` — human-readable Dutch connection summary.
   - `ffmpeg_available: bool` — `true` when `ffmpeg` is available on the laptop.
2. When `StudioShell::export_bridge_session_bundle` is called on the laptop, it MUST populate these fields from `self.youtube` (`self.youtube.session` / `self.youtube.report`).
3. When `StudioShell::apply_bridge_session_bundle` is called in the WebApp (or desktop frontend), it MUST synchronize `self.youtube.report.youtube`, `self.youtube.report.ffmpeg`, `self.youtube.status_nl`, and `self.service_status` so the frontend immediately reflects the laptop's live YouTube upload connection!

### 2.2 `REQ-KRX-053`: Embedded Non-Blocking HTTP/CORS Bridge Daemon (`LaptopBridgeDaemon`)
1. `LaptopBridgeDaemon` (`src/services/laptop_bridge_daemon.rs`, `#[cfg(not(target_arch = "wasm32"))]`) MUST bind a non-blocking TCP HTTP server on a configurable address (default `127.0.0.1:8090`, or `127.0.0.1:0` in COTS tests) backed by thread-safe shared state `Arc<Mutex<BridgeDaemonState>>`:
   - Every response MUST include CORS headers allowing the GitHub Pages origin (`Access-Control-Allow-Origin: *`, `Access-Control-Allow-Methods: GET, POST, OPTIONS`, `Access-Control-Allow-Headers: Content-Type`).
   - `OPTIONS /*` $\rightarrow$ `204 No Content` with CORS headers.
   - `GET /api/bridge/session` $\rightarrow$ `200 OK` with serialized `BridgeSessionBundle` JSON.
   - `POST /api/bridge/command` with `BridgeRemoteCommand` JSON (`TriggerYouTubeLogin`, `RefreshCatalogFromYouTube`, `UpdateYouTubeMetadata { video_id, title, description, tags }`, `SyncCheckpoint(WorkspaceCheckpoint)`) $\rightarrow$ queues the command into `BridgeDaemonState::pending_commands` for the laptop `StudioShell` to execute on its real disk and YouTube OAuth session, returning `200 OK` with `BridgeCommandAck`.

### 2.3 `REQ-KRX-054`: Bidirectional Frontend $\leftrightarrow$ Laptop Command Forwarding
1. `LiveBridgeService::send_remote_command(transport, bridge_url, &cmd) -> Result<BridgeCommandAck, KeryxError>` sends `POST <bridge_url>/api/bridge/command`.
2. On the laptop, `StudioShell::poll_bridge_daemon()` drains incoming `BridgeRemoteCommand` items from `LaptopBridgeDaemon`, executes them (e.g. triggering `self.youtube.connect(true)` for browser OAuth login, `self.youtube.refresh_db()`, or updating the active `WorkspaceCheckpoint`), and pushes the updated `BridgeSessionBundle` back into the daemon state.

### 2.4 `REQ-KRX-055`: Modern Apple Studio Unified Chrome (Eliminating 2005 Clutter)
1. **Single Unified Apple Topbar (`render_top_chrome` in `src/ui/sidebar_panel.rs`):**
   - Remove the legacy `File / Edit / View` text `MacMenuBar` row (`menu_bar_height` is no longer stacked below the toolbar; `Cmd+K` / `Ctrl+K` command palette remains active).
   - Remove the always-visible `"YouTube & Database"` diagnostic box from the top of Step 1 (`render_center_canvas_and_footer` only renders `render_youtube_panel` when the user explicitly toggles `shell.show_connection_drawer = true` via the topbar status button).
   - Remove the raw `D:\Video\...` `MacPathControl` bars from `render_timeline_scrubber_section`; replace them with a clean one-line sermon subtitle badge.
   - The Unified Apple Topbar contains:
     - **Left:** Clickable connection status pill (`● YouTube: EBG Het Baken` when connected, or `● Verbind YouTube & Laptop` when disconnected) that toggles `shell.show_connection_drawer`.
     - **Right:** Appearance segmented control (`Licht / Antraciet / Donker`).

---

## 3. Combinatorial State Matrix (`TC-KRX-052` .. `TC-KRX-055`)

| Scenario ID | Component | Condition / Action | Expected Outcome & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-052-01`** | YouTube Upload Status in `BridgeSessionBundle` (`REQ-KRX-052`) | Laptop `StudioShell` with active YouTube channel `"EBG Het Baken"` exports bundle $\rightarrow$ WebApp applies bundle | WebApp `shell.youtube.report.youtube` becomes `ServiceState::Ok("EBG Het Baken")`, `shell.bridge_connected == true`, and `shell.youtube_is_connected() == true`. |
| **`SC-053-01`** | Live TCP HTTP/CORS Daemon Roundtrip (`REQ-KRX-053`) | Spawn `LaptopBridgeDaemon` on `127.0.0.1:0` $\rightarrow$ send `OPTIONS /api/bridge/session` and `GET /api/bridge/session` via real `UreqTransport` | `OPTIONS` returns `Access-Control-Allow-Origin: *`; `GET` returns valid `BridgeSessionBundle` with matching catalog, waveform, and YouTube status. |
| **`SC-054-01`** | Remote Command Forwarding from WebApp to Laptop (`REQ-KRX-054`) | WebApp sends `BridgeRemoteCommand::SyncCheckpoint(cp)` and `TriggerYouTubeLogin` via `LiveBridgeService::send_remote_command` to running daemon $\rightarrow$ laptop calls `shell.poll_bridge_daemon()` | Laptop receives and applies the remote checkpoint and queues the requested YouTube action; `BridgeCommandAck.accepted == true`. |
| **`SC-055-01`** | Modern Apple Studio Unified Chrome (`REQ-KRX-055`) | Headless `egui` render of `StudioShell` in default state (`show_connection_drawer == false`) vs. drawer open (`true`) | Top chrome height equals single compact toolbar height (no stacked 2005 `File/Edit/View` menu bar); Step 1 renders cleanly without raw path bars or unrequested diagnostic boxes. |

---

## 4. Completeness Audit (`GL-1015 Regel 17` — `SPEC-004`)

| # | Requirement ID | Source Section | Target Module(s) in `src/` | Linked COTS Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-052` (YouTube upload status & channel passthrough in `BridgeSessionBundle`) | §2.1 | `src/services/live_bridge.rs`, `src/ui/youtube_panel.rs` | `test_tc_krx_052_bridge_bundle_carries_live_youtube_upload_status` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-053` (Embedded non-blocking HTTP/CORS `LaptopBridgeDaemon` on `127.0.0.1:8090`) | §2.2 | `src/services/laptop_bridge_daemon.rs` | `test_tc_krx_053_laptop_http_cors_bridge_daemon_live_tcp_roundtrip` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-054` (Bidirectional WebApp $\leftrightarrow$ Laptop remote command forwarding) | §2.3 | `src/services/live_bridge.rs`, `src/services/laptop_bridge_daemon.rs`, `src/ui/youtube_panel.rs` | `test_tc_krx_054_remote_command_forwarding_webapp_to_laptop` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-055` (Modern Apple Studio Unified Topbar without 2005 menu bar or clutter) | §2.4 | `src/ui/sidebar_panel.rs`, `src/ui/youtube_panel.rs`, `src/ui/audio_and_beamer_monitors.rs` | `test_tc_krx_055_modern_apple_unified_topbar_and_collapsible_connection_drawer` | Geïmplementeerd & 100% GREEN |
