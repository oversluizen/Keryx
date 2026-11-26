# SPEC-005: Keryx v2.0 Modern Apple Cinema Studio Layout, Always-Live 16:9 Sermon Monitor & Direct Port-8090 WebApp Server (`TC-KRX-056` .. `TC-KRX-058`)

**Status:** Normative Specification (`GL-1015 Regel 12a & Regel 17`)  
**Scope:** Replace the legacy 3-column 2005 tree/form layout with a spacious full-width **Keryx v2.0 Modern Apple Cinema Studio** layout (Final Cut Pro / Apple Podcasts Studio paradigm), populate Step 1's 16:9 video monitor with a live rendered HD sermon frame at all times (never an empty gray box), and serve the compiled WebAssembly app directly from `LaptopBridgeDaemon` on `http://127.0.0.1:8090/` in addition to GitHub Pages (`https://oversluizen.github.io/Keryx/`).

---

## 1. Root-Cause Analysis

1. **Why the Screen Still Looked Like 2005:**
   - The window was still divided into a cramped 3-column `MacSplitView`: a narrow left tree view (`DIENSTEN & STATUS / WORKFLOW STAPPEN`), a narrow right text form (`PUBLICATIE CONTROLES: In afwachting`), and a squeezed center column.
   - In Step 1, `playhead_frame_rgba` started as `None`, rendering an empty dark-gray box instead of a live 16:9 sermon video monitor, and the video monitor was stacked above the transcript table instead of sitting side-by-side in a widescreen cinema workspace.
2. **Why the Browser Needed Same-Origin Port-8090 Hosting:**
   - Opening `https://oversluizen.github.io/Keryx/` (HTTPS) and making XHR calls to `http://127.0.0.1:8090` (HTTP) can be blocked by browser Mixed-Content rules or delayed by GitHub CDN caching. Serving `dist/` (`index.html`, `*.js`, `*.wasm`) directly from `LaptopBridgeDaemon` on `http://127.0.0.1:8090/` eliminates Mixed-Content and CDN caching completely while keeping GitHub Pages identical.

---

## 2. Normative Requirements (`REQ-KRX-056` .. `REQ-KRX-058`)

### 2.1 `REQ-KRX-056`: Direct Static WebApp Hosting on `LaptopBridgeDaemon` (`http://127.0.0.1:8090/`)
1. `LaptopBridgeDaemon` (`src/services/laptop_bridge_daemon.rs`) MUST serve static WebAssembly assets from a configurable directory (default `"dist"`):
   - `GET /` or `GET /index.html` $\rightarrow$ `200 OK` (`Content-Type: text/html; charset=utf-8`)
   - `GET /*.js` $\rightarrow$ `200 OK` (`Content-Type: application/javascript; charset=utf-8`)
   - `GET /*.wasm` $\rightarrow$ `200 OK` (`Content-Type: application/wasm`)
2. Binary `.wasm` responses MUST be written as raw bytes (never corrupted by UTF-8 string conversion).

### 2.2 `REQ-KRX-057`: Always-Live 16:9 HD Sermon Monitor Frame in Step 1 (`refresh_live_16x9_monitor_frame`)
1. `StepIngestCut::refresh_live_16x9_monitor_frame(&mut self)` MUST synthesize a `640×360` (`16:9`) RGBA frame into `self.playhead_frame_rgba` (and invalidate `self.playhead_texture` so `egui` uploads it on the next frame) whenever no disk-extracted FFmpeg frame is loaded or when the user selects a new sermon or transcript line.
2. The synthesized 16:9 frame reflects the active sermon title, active speaker, current `playhead_sec`, and the active spoken transcript line at `playhead_sec`, ensuring the Step 1 video monitor is **never** an empty gray rectangle.

### 2.3 `REQ-KRX-058`: Keryx v2.0 Modern Apple Cinema Studio Layout (`cinema_layout_mode`)
1. `StudioShell` introduces `pub cinema_layout_mode: bool` (initialized to `true` by default) and `pub studio_version_badge: String` (`"Keryx Studio v2.0 — Apple Cinema Edition"`).
2. **Modern Apple Unified Top Navigation Bar (`render_top_chrome`):**
   - Displays the version & church badge (`Keryx v2.0 • EBG Het Baken`), a direct 1-click **YouTube Login / Status Pill** (when `youtube.login_required` is true, clicking it directly triggers `youtube.connect(true)` or sends `BridgeRemoteCommand::TriggerYouTubeLogin` to the laptop!), the **4 Workflow Step Pills** centered right in the top bar (`1. Preek & Teleprompter`, `2. Audio-Herstel`, `3. Tekst & YouTube`, `4. 9:16 Beamer & Shorts`), and the theme switcher on the right.
3. **Full-Width Cinema Workspace (`cinema_layout_mode == true`):**
   - Replaces the cramped 3-column `MacOutlineView` tree + right `MacForm` inspector with a spacious full-width Apple Cinema canvas and a sleek top status strip showing the active sermon and the 3 gate badges (`Controle 1`, `Controle 2`, `Controle 3`).
4. **Side-by-Side Step 1 Cinema & Teleprompter Deck (`workspace_mode_idx == 0`):**
   - **Top Deck (Side-by-Side 2-Column Split):**
     - **Left Card:** Large `16:9` HD Sermon Video Monitor (`playhead_texture`), transport player bar, and live playhead VU meter (`Ruw dBFS -> Hersteld -16.0 LUFS`).
     - **Right Card:** Interactive Sermon Teleprompter with prominent 1-click action buttons (`Zet In-punt`, `Zet Uit-punt`, `Maak 9:16 Short`, `Censureer Selectie`).
   - **Bottom Deck (Full-Width):** Wide 64-bar Two-Zone Audio Waveform Scrubber (`Zone A: Gesloten Mic` vs. `Zone B: Open Preekmic` + redaction markers).

---

## 3. Completeness Audit (`GL-1015 Regel 17` — `SPEC-005`)

| # | Requirement ID | Source Section | Target Module(s) in `src/` | Linked COTS Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-056` (Static WebApp HTML/JS/WASM hosting on `LaptopBridgeDaemon` port `8090`) | §2.1 | `src/services/laptop_bridge_daemon.rs` | `test_tc_krx_056_laptop_daemon_serves_static_webapp_html_and_binary_wasm` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-057` (Always-live 16:9 HD sermon monitor frame in Step 1, never empty gray box) | §2.2 | `src/ui/apple_typography.rs`, `src/ui/step_ingest_cut.rs` | `test_tc_krx_057_step1_always_has_live_16x9_hd_monitor_frame` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-058` (Keryx v2.0 Modern Apple Cinema full-width layout & side-by-side Step 1 deck) | §2.3 | `src/ui/studio_shell.rs`, `src/ui/sidebar_panel.rs`, `src/ui/audio_and_beamer_monitors.rs` | `test_tc_krx_058_v2_modern_apple_cinema_layout_and_direct_youtube_login_pill` | Geïmplementeerd & 100% GREEN |
