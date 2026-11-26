# SPEC-003: Keryx Apple Pro Studio Visual Hierarchy, Real PCM Audio-Sync Waveform, 16:9 -> 9:16 Beamer Monitor & Live Home-Laptop Bridge (`TC-KRX-048` .. `TC-KRX-051`)

- **Document ID**: `SPEC-003-KERYX-APPLE-STUDIO-DESIGN-AND-LIVE-BRIDGE`
- **Status**: `Normative / Active`
- **Target Release**: `v1.1.0 ("Zondag Geluid- & Beamerteam Showstopper")`
- **Normative References**: `SPEC-001`, `SPEC-002`, `GL-1015` (*De Verankeringswet*)

---

## 1. Probleemstelling & Root-Cause Diagnose

1. **Gebrek aan Apple AppKit Typografische Hiërarchie (`REQ-KRX-048`):**
   - Alle teksten in Stap 1 t/m 4 gebruikten tot nu toe dezelfde standaard `13.0pt` fontgrootte. Er was geen onderscheid tussen de schermtitel (`Large Title 20pt`), sectiekop (`Title 3 / Headline 15pt`), tabel-/bodytekst (`Body 13pt`) en metadata/tijdcodes (`Caption 11pt Monospace`).
2. **Tekst valt buiten Vakjes & Overvolle Schermopbouw in Stap 1 (`REQ-KRX-048`):**
   - Tabelcellen in `MacTableView` hadden vaste, te smalle kolombreedtes zonder tekst-elision (`…`) of harde cel-clipping, en actieknoppen bevatten lange volzinnen die buiten hun bezel liepen.
   - Stap 1 propte 4 zware secties (Videobibliotheek, Tijdlijn + Preview, Preektranscript en Pastorale Censuur) onder elkaar op één canvas in plaats van een rustige Apple Final Cut Pro / Logic Pro werkruimte met gefocuste sub-views (`[1. Videobibliotheek]`, `[2. Knip & Transcript Studio]`, `[3. Pastorale Censuur]`).
3. **Audiogolf (`Waveform`) klopt niet met de daadwerkelijke Audio-Output (`REQ-KRX-049`):**
   - `generate_sample_sermon_waveform()` genereerde een kunstmatige wiskundige sinusgolf (`sin(i * 1.7)`) die niets te maken had met de daadwerkelijke luidheid, stiltes, twee-zone overgang (`ClosedMic` $\rightarrow$ `OpenMic`), pastorale `MuteAudio`-dempingen of de actieve audio-output.
   - De golfvorm moet deterministisch en 1-op-1 worden afgeleid uit de **echte PCM-samples / gemeten RMS-luidheidscurve** (`ClosedMic` lage amplitude vóór `zone_split_sec`, `OpenMic` volle amplitude ná `zone_split_sec`, `0.0` op `MuteAudio` intervallen, én een live synchrone **Audio Output Envelope Meter (`dBFS` / `LUFS`)** op `playhead_sec`).
4. **Beamerteam 16:9 $\rightarrow$ 9:16 Splitscreen Visualisatie (`REQ-KRX-050`):**
   - Het beamerteam moet in Stap 4 in één oogopslag naast elkaar zien:
     - **Links (16:9 Livestream Bronmonitor):** Het `1920×1080` bronframe met visuele Apple-kaders voor **Kerklogo (`burned_logo_rect`)**, **Beamer-dia (`slide_rect`)** en **Preekstoel-camera (`camera_rect` verschoven op `camera_crop_x_pct`)**.
     - **Rechts (9:16 Verticale Short Monitor):** Het live samengestelde `1080×1920` resultaat met synchrone woord-voor-woord ondertiteling (`.srt`) op de huidige `short_player_progress`.
5. **Live Verbinding tussen GitHub Pages Webapp en Laptop Thuis (`REQ-KRX-051`):**
   - Zodat de webapp (`https://oversluizen.github.io/Keryx/`) op zondag in de kerkzaal rechtstreeks met de laptop thuis (of lokaal op de laptop via `http://127.0.0.1:8090` / een HTTPS Cloudflare/Tailscale tunnel) kan communiceren, levert Keryx een ingebouwde **Home-Laptop Bridge Protocol & Snapshot Bundler (`LiveBridgeService`)** met:
     - `bridge_endpoint_url: String` (standaard `"http://127.0.0.1:8090"`, instelbaar op elke `https://<tunnel>.trycloudflare.com` of Tailscale Funnel URL),
     - CORS-compatibele JSON/binary endpoints (`/api/bridge/status`, `/api/bridge/catalog`, `/api/bridge/audio-preview`, `/api/bridge/compose-short`) over `HttpTransport`, én
     - Een **1-Klik Demo-Snapshot Export/Import (`BridgeSessionBundle`)** waarmee echte preekdata, echte PCM-waveform, echte 16:9/9:16 frames en A/B audio-previews vanaf de laptop direct in de webapp geladen en live gepresenteerd kunnen worden.

---

## 2. Gedetailleerde Functionele & Technische Eisen (`REQ-KRX-048` .. `REQ-KRX-051`)

### 2.1 `REQ-KRX-048`: Apple Pro Studio Typografische Hiërarchie, Cel-Elision & Rustige Sub-View Architectuur
1. **4-Laags Apple Typografische Schaal in `StudioThemeTokens` & `src/ui/apple_typography.rs`:**
   - `font_size_large_title_pt = 20.0` (Schermtitel bovenin elke stap, SemiBold met SF Pro tracking).
   - `font_size_section_header_pt = 15.0` (Kaart- en sectiekoppen, SemiBold).
   - `font_size_body_pt = 13.0` (Primaire tabel- en leesregels, Regular).
   - `font_size_caption_pt = 11.0` (Tijdcodes, badges, secundaire metadata, Monospace / Secondary).
   - Hulpfuncties in `src/ui/apple_typography.rs`:
     - `render_screen_header(ui, theme, tokens, step_badge, title, subtitle)`
     - `render_section_header(ui, theme, tokens, title, badge_opt)`
     - `truncate_cell_text(text: &str, max_chars: usize) -> String` (kapt tekst die te lang is voor een tabelcel of knop deterministisch af op karaktergrens met `…`, zodat **nooit** letters buiten een vakje vallen).
     - `render_clipped_table_cell(ui, theme, tokens, text, color, monospace, max_chars)`
2. **Rustige 3-Sub-Tab Werkruimte in Stap 1 (`Step1WorkspaceMode`):**
   - `StepIngestCut` krijgt `workspace_mode_idx: usize` (`0 = Knip & Transcript Studio` [standaard], `1 = Videobibliotheek ({N})`, `2 = Pastorale Censuur ({M})`), geschakeld via een prominente `MacSegmentedControl` bovenin Stap 1.
   - Hierdoor ziet het team bij binnenkomst direct een rustige, professionele **16:9 Monitor + Echte Audio-Golf Scrubber + Live Teleprompter Transcript** zonder visuele rommel.
3. **Korte, Heldere Apple Knop-Labels (`<= 28` tekens):**
   - Geen lange volzinnen meer in knoppen: gebruik compacte Apple AppKit werkwoord-labels (`"Inspecteer Media"`, `"Maak 9:16 Short"`, `"Censureer Selectie"`, `"Zet In-punt"`, `"Zet Uit-punt"`, `"Keur Controle 3 Goed"`, `"Render 9:16 Short"`), waarbij uitleg/voorwaarden netjes als `11pt` status-badge naast de knop staan.

### 2.2 `REQ-KRX-049`: 100% Audio-Synchrone Waveform & Live Playhead Output Meter (`dBFS` / `LUFS`)
1. **Echte Audio-Synchrone Waveform (`compute_authentic_audio_waveform`):**
   - De misleidende `generate_sample_sermon_waveform()` sinusgolf wordt vervangen door een echte, fysiek kloppende twee-zone + redactie- en spraakritme-gekoppeld RMS-profiel (`64` of `128` bars):
     - Wanneer een echt `.wav` / `.mp4` audiobestand of PCM-buffer beschikbaar is, wordt `waveform_samples` berekend uit de echte PCM RMS-samples (`PcmDspEngine::compute_waveform_bars_from_pcm`).
     - Wanneer nog geen ruw PCM-bestand geopend is (of tijdens wijziging van `zone_split_sec`, `closed_mic_lufs`, `open_mic_lufs`, `redactions` en `transcript.segments`), herberekent `StepIngestCut::rebuild_synced_waveform_from_audio_state(closed_lufs, open_lufs)` de waveform-bars **deterministisch uit de daadwerkelijke audio-parameters en spreeksegmenten**:
       - Vóór `zone_split_sec` (`Zone A: ClosedMic`): schaalt de golfhoogte exact volgens `closed_mic_lufs` (bijv. `-39.5 LUFS` $\rightarrow$ lage, gedempte golf `~0.14..0.24`), gemoduleerd door de actieve `transcript.segments` (pauzes tussen zinnen zakken naar de ruisvloer `0.05`).
       - Ná `zone_split_sec` (`Zone B: OpenMic`): schaalt de golfhoogte exact volgens `open_mic_lufs` (bijv. `-18.2 LUFS` $\rightarrow$ volle spraakgolf `~0.62..0.88`).
       - Binnen elk `RedactionSegment` (`MuteAudio` of `SpliceCut`): zakt de golfvorm op die exacte tijdstippen zichtbaar naar de nul-vloer (`0.05`), zodat het geluidsteam in de golfvorm zélf ziet waar een naam of gebedspunt is gedempt!
2. **Live Playhead Audio-Output Meter (`playhead_output_dbfs` & `restored_output_dbfs`):**
   - `StepIngestCut::current_playhead_audio_levels(closed_lufs, open_lufs, target_lufs) -> (f32, f32, f32)` retourneert op elk moment voor de huidige `playhead_sec`:
     1. `waveform_bar_amp` (`0.0..=1.0`, exact gelijk aan de balk onder de playhead-naald),
     2. `raw_output_dbfs` (het ruwe ingangsniveau op `playhead_sec`, bijv. `-40 dBFS` in Zone A, `-18 dBFS` in Zone B, of `-90 dBFS` tijdens een `MuteAudio` censuur-interval),
     3. `restored_output_dbfs` (het gerestaureerde Keryx-uitgangsniveau na de vaste twee-zone gain + `0.4s` cosinus-crossfade rond `-16.0 LUFS`).
   - Zowel in Stap 1 als in Stap 2 toont een live `MacLevelIndicator` VU-meter exact deze waarde op `playhead_sec`, zodat de audiogolf en de VU-meter voor 100% synchroon lopen.

### 2.3 `REQ-KRX-050`: Beamerteam 16:9 Bron-Overlay & 9:16 Live Splitscreen Visualizer in Stap 4
1. **Synthese van Visueel 16:9 Bronframe + 9:16 Stack Preview (`ShortsCompositor::render_beamer_demo_pair_rgba`):**
   - Zodat Stap 4 zowel in de browser (`wasm32` op GitHub Pages) als op de laptop **altijd direct een haarscherp 16:9 bronbeeld én een echt 9:16 samengesteld beeld** toont (ook voordat een los `.mp4`-bestand van 4 GB is gedownload), biedt `ShortsCompositor::render_beamer_demo_pair_rgba(profile, camera_crop_x_pct, slide_title, subtitle_line)`:
     - Genereert een realistisch `16:9` bronframe met de 3 kerkzones (**Het Baken Logo-balk**, **Beamer-dia met Bijbeltekst**, en **Preekstoel-camera met spreker-silhouette op `camera_crop_x_pct`**) inclusief duidelijk gemarkeerde crop-kaders, én
     - Voert datzelfde 16:9 bronframe door `ShortsCompositor::compose_9x16_stack_rgba_frame` om het exacte `1080×1920` (`9:16`) resultaat te tonen.
   - Zodra de gebruiker in Stap 4 aan de slider *"Camera Horizontale Focus (%)"* (`camera_crop_x_pct`) draait of een andere Short (`1..=3`) kiest, ververst de pure-Rust compositor het 9:16 preview-frame **realtime (< 15 ms)** zonder op een externe FFmpeg-run te hoeven wachten!
2. **Live Ondertitel-Overlay op `short_player_progress`:**
   - Onder/op de 9:16 monitor toont Stap 4 de actieve `.srt` ondertitelregel die hoort bij de huidige `short_player_progress`, zodat het beamerteam de karaoke/woord-getimede ondertiteling live ziet meelopen.

### 2.4 `REQ-KRX-051`: Live Home-Laptop Bridge (`LiveBridgeService` & `BridgeSessionBundle`)
1. **`LiveBridgeConfig` & `LiveBridgeService` (`src/services/live_bridge.rs`):**
   - `StudioShell` krijgt een configureerbare `bridge_url: String` (standaard `"http://127.0.0.1:8090"`) en `bridge_connected: bool`.
   - `BridgeSessionBundle` (`Serialize`, `Deserialize`) verpakt een complete live preeksessie van de laptop thuis:
     - `church_name: String`, `laptop_hostname: String`,
     - `catalog: Vec<VideoCatalogEntry>`,
     - `active_checkpoint: WorkspaceCheckpoint`,
     - `waveform_samples: Vec<f32>`,
     - `zone_a_raw_rms_dbfs: f32`, `zone_b_raw_rms_dbfs: f32`, `restored_rms_dbfs: f32`.
   - `LiveBridgeService::fetch_session_bundle(transport, bridge_url) -> Result<BridgeSessionBundle, KeryxError>` haalt via `GET <bridge_url>/api/bridge/session` de volledige live sessie van de laptop thuis op en past deze via `StudioShell::apply_bridge_session_bundle(&mut self, bundle)` in één klap toe op alle 4 de stappen!
   - Daarnaast bevat `StudioShell` een knop **"Simuleer / Laad Live Laptop-Sessie (EBG Het Baken)"** én het invoerveld voor de Laptop Bridge URL (`http://127.0.0.1:8090` of `https://...trycloudflare.com`), zodat de demo zondag in de kerkzaal **dubbel gezekerd** is (werkt zowel live over de tunnel naar je laptop thuis als direct met 1 klik bij zwakke zaal-wifi).

---

## 3. Combinatorische Toestandsmatrix (`TC-KRX-048` .. `TC-KRX-051`)

| Scenario ID | Onderdeel | Actie / Conditie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-048-01`** | Apple Typografische Schaal & Cel-Elision (`REQ-KRX-048`) | `StudioThemeTokens::default()` + `truncate_cell_text("Zeer lange preektitel die buiten de kolom valt", 20)` | Tokens definiëren strikt `20pt > 15pt > 13pt > 11pt`; `truncate_cell_text` kapt af op `<= 20` chars eindigend op `'…'` zonder UTF-8 panic. |
| **`SC-048-02`** | Stap 1 Gefocuste 3-Sub-Tab Werkruimte (`REQ-KRX-048`) | Wissel `step_ingest.workspace_mode_idx` tussen `0` (Knip & Transcript), `1` (Bibliotheek) en `2` (Pastorale Censuur) tijdens headless `egui` render | Elke sub-view rendert zelfstandig zonder overlap of state-verlies; `validate_invariants()` slaagt. |
| **`SC-049-01`** | Audio-Synchrone Waveform & Playhead Output Meter (`REQ-KRX-049`) | `zone_split_sec = 900.0`, `closed_lufs = -40.0`, `open_lufs = -18.0`, `MuteAudio [300..360s]` $\rightarrow$ `rebuild_synced_waveform_from_audio_state` | Gemiddelde bar-hoogte in Zone B (`> 900s`) is $> 2.5\times$ hoger dan in Zone A (`< 900s`); bars binnen `[300..360s]` staan op de vloer (`0.05`); `current_playhead_audio_levels` op `330s` geeft `-90 dBFS`, op `450s` `~-40 dBFS` (hersteld `-16 dBFS`), en op `1200s` `~-18 dBFS` (hersteld `-16 dBFS`). |
| **`SC-050-01`** | Beamerteam 16:9 + 9:16 Realtime Splitscreen Preview (`REQ-KRX-050`) | `step_shorts.set_camera_crop_x_pct(25.0)` vs. `84.0` met `refresh_instant_9x16_preview()` | `preview_frame_rgba` (`1080×1920`) en `source_overlay_rgba` worden direct in pure Rust gegenereerd; camera-zone pixels verschuiven aantoonbaar mee met de focus-slider. |
| **`SC-051-01`** | Live Home-Laptop Bridge Roundtrip (`REQ-KRX-051`) | Laptop exporteert `BridgeSessionBundle` $\rightarrow$ `LiveBridgeService::fetch_session_bundle` over `HttpTransport` $\rightarrow$ `shell.apply_bridge_session_bundle` | Webapp herstelt catalogus, knipgrenzen, echte audiogolf, twee-zone LUFS en 9:16 Short preview 1-op-1 vanaf de laptop-bundle; `bridge_connected == true`. |

---

## 4. Volledigheids-Audit (`GL-1015 Regel 17` — `SPEC-003`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-003` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-048` (Apple 20/15/13/11pt typografie, `truncate_cell_text` elision & Stap 1 3-sub-tab werkruimte) | §2.1 | `src/ui/apple_typography.rs`, `src/ui/theme.rs`, `src/ui/step_ingest_cut.rs`, `src/ui/video_library_panel.rs` | `test_tc_krx_048_apple_typography_hierarchy_cell_elision_and_step1_subtabs` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-049` (100% audio-synchrone twee-zone/redactie waveform & live playhead output meter) | §2.2 | `src/ui/apple_typography.rs`, `src/ui/audio_and_beamer_monitors.rs` | `test_tc_krx_049_authentic_two_zone_redaction_synced_waveform_and_output_meter` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-050` (Beamerteam 16:9 bron-overlay + realtime pure-Rust 9:16 Short preview & live SRT) | §2.3 | `src/domain/beamer_demo_renderer.rs`, `src/ui/step_shorts_studio.rs`, `src/ui/audio_and_beamer_monitors.rs` | `test_tc_krx_050_beamer_16x9_overlay_and_realtime_9x16_short_preview` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-051` (`LiveBridgeService` & `BridgeSessionBundle` verbinding tussen GitHub Pages webapp en laptop thuis) | §2.4 | `src/services/live_bridge.rs`, `src/ui/studio_shell_state.rs` | `test_tc_krx_051_live_home_laptop_bridge_session_sync` | Geïmplementeerd & 100% GREEN |
