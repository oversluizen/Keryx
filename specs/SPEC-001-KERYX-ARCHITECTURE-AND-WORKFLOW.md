# SPEC-001: Keryx — Transcript-First Sermon Restoration, Alignment, Shorts Studio & Publishing Pipeline

- **Document ID:** SPEC-001
- **Crate Naam:** `keryx`
- **Repository Pad:** `D:\Programmeren\Keryx`
- **Status:** Draft / Normative Baseline (GL-1015 Anchor)
- **Versie:** 0.1.0-alpha
- **Auteurs:** Larry (AI Team Orchestrator) & Jaco Oversluizen
- **UI/UX Engine:** `egui-macview` (`v0.5.0+` — macOS AppKit / AVKit Studio Primitives)
- **Normatieve Standaarden:** ISO/IEC/IEEE 42010:2011, ISO/IEC/IEEE 29119-3:2021, ISO/IEC 25010, EBU R128 (LUFS), WCAG 2.1 AA, SemVer 2.0.0, GL-1015.

---

## 1. Probleemstelling & Architecturale Heroverweging

### 1.1 Waarom de legacy Python-workflow (`SermonProcessor`) faalde
Uit de praktijkverwerking van o.a. de dienst van 1 november 2026 (`YTXGTFGjgu0`) zijn vijf fundamentele ontwerpfouten in de oude Python/PySide6-architectuur vastgesteld:

1. **Verkeerde pijplijn-volgorde (Audio-Heuristiek vóór Begrip):**
   - De oude pipeline probeerde met `YAMNet` en `pyannote` op basis van *alleen geluid* de grenzen van de preek te raden en knipte pas daarna de video om te transcriberen.
   - Gevolg: Bij een zachte microfoon aan het begin of een langere inleiding mist de heuristiek het begin of pakt het hele 64-minuten spreekblok zonder onderscheid.
2. **Blinde, enkelvoudige audio-filterketen:**
   - Het toepassen van `DeepFilterNet` + `dynaudnorm` over één ongedeeld audiobestand verpestte de eerste 5:51 min (waar de zaalmicrofoon nog dicht stond op `-44 LUFS`): de stem werd weggeknepen als ruis en `dynaudnorm` pompte de zaalgalm met `+30 dB` op.
3. **Geen besef van Splitscreen-brongeometrie bij Shorts:**
   - De livestream van EBG Het Baken is een 1920×1080 splitscreen: links de dia (`1126×643`), rechtsboven een kleine camerabox (`794×447` waarin de spreker slechts ~50px breed is op `x ≈ 84%`), en rechtsonder het ingebrande logo op een witte achtergrond.
   - Een enkele 9:16 crop mist de spreker volledig óf levert een onbruikbaar pixelig beeld op.
4. **Fonetische Whisper-verhaspelingen & Bombastische AI-koppen:**
   - Zonder koppeling met de voorbereide preektekst (`.md`/`.docx`) ontstaan hinderlijke transcriptiefouten (*"de buik"* i.p.v. *"de Bijbel"*, *"Jozef"* i.p.v. *"Jozua"*, *"mannenbrieven"* i.p.v. *"Amarnabrieven"*, *"thuis mij luistert"* i.p.v. *"thuis meeluistert"*).
5. **AI-hallucinatie in kerk-metadata & Gebrek aan YouTube Edit-scopes:**
   - Het laten genereren van de kerk-voettekst door een LLM leidde tot verzonnen tradities (*"Evangelische Broedergemeente"*) en een verzonnen URL (`ebg-hetbaken.nl` i.p.v. `www.ebghetbaken.nl`). Bovendien miste het OAuth-token de `youtube.force-ssl` scope om bestaande beschrijvingen bij te werken.

---

## 2. De Herontworpen 6-Stappen Workflow van `Keryx` (100% Rust / Zero-Python)

```
+-----------------------------------------------------------------------------------+
| STAP 1: DUAL-INPUT INGEST & PASTORALE CENSUUR / REDACTIE                          |
|  - Pure Rust aansturing van standalone binaries (ffmpeg, yt-dlp -U, whisper-cli)  |
|  - OAuth 2.0 met readonly + upload + force-ssl scopes                             |
|  - Koppeling van voorbereide spreektekst (.md/.docx) als Ground-Truth referentie  |
|  - In-stream Redactie-intervallen: Wegknippen (SpliceCut) of Dempen (MuteAudio)   |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 2: TRANSCRIPT-FIRST GRENSDETECTIE & AUDIO-ZONE PROFILERING                   |
|  - Volledige audio-extractie + Whisper large-v3-turbo (woord-timestamps)          |
|  - Automatische transcript-filtering van gecensureerde tijdvakken ([GEREDIGEERD]) |
|  - EBU R128 / RMS luidheidsprofiel & stap-detectie (Zone A vs. Zone B schakelpunt)|
|  ==> [CONTROLE 1: Audio & Redactie — Start/Eind, Censuur-blokken & Audio-Zones]   |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 3: ZONE-BEWUSTE AUDIO-RESTAURATIE & MUXING                                   |
|  - Per zone deterministische keten: EERST vaste gain naar doelniveau, DAN pas     |
|    bandpass/EQ en begrensde de-reverb/denoise (met wet/dry mix), GEEN dynaudnorm  |
|  - Automatische 0.4s cosinus-crossfade op zone-overgangen -> EBU R128 -13 LUFS    |
|  - Export van zowel gemuxte preek-MP4 (met -ss/-to) als Podcast-MP3               |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 4: TRANSCRIPT-UITLIJNING, PODCAST RSS 2.0 & VERANKERDE METADATA              |
|  - Lokaal LLM (Ollama qwen3.5:9b / gemma4) lijnt Whisper-tekst uit met brontekst  |
|  - Product A: Zuivere 'Gesproken Preektekst' (.md) met natuurlijke kopjes &       |
|               expliciet gescheiden Vraag/Antwoord-blokken in de Q&A (0% AI-slop)  |
|  - Product B: YouTube Titel, Hoofdstuk-timestamps, Bijbelplaatsen, Tags (<=500ch) |
|               + 100% VERGRENDELD kerk-blok uit church_profile.json                |
|  - Product C: iTunes/Spotify RSS 2.0 Feed (podcast.xml) + R2/S3 MP3 distributie   |
|  ==> [CONTROLE 2: Tekst & Podcast — Gesproken Tekst, YouTube & Podcast Kanalen]   |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 5: SPLITSCREEN-BEWUSTE SHORTS STUDIO (STACK-COMPOSITIE & FRAME PREVIEW)      |
|  - Selectie van 1..3 hoogtepunten met exacte woord-getimede SRT uit Stap 4        |
|  - 9:16 Stack-Compositie (1080x1920) met instelbare Camera X-Focus (%)            |
|  - Verplichte generatie van stilstaand 9:16 preview-frame vóór volledige render   |
|  ==> [CONTROLE 3: Shorts & Socials — 9:16 Preview, 4 Socials & Inplan-schema]     |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 6: MULTI-PLATFORM PUBLICATIE, PODCAST SYNC & ARCHIVERING                     |
|  - YouTube upload (Preek + Shorts) én directe in-place beschrijvings-update       |
|  - Podcast publicatie naar Spotify, Apple Podcasts, YouTube Music & Website       |
|  - Socials publicatie (Direct / Inplannen / Concept) naar YT, IG, FB & TikTok     |
|  - 1-klik WhatsApp / Gemeente-app deeltekst + SQLite SSOT (sermons.db v3)         |
+-----------------------------------------------------------------------------------+
```

---

## 3. Modulaire Crate-Architectuur & COTS-Matrix

Conform **GL-1015 Regel 4** ($\le 300$ soft / $< 400$ hard eSLOC per module) en **Regel 3** (0% hardcoded constanten):

```
D:\Programmeren\Keryx\
├── Cargo.toml
├── SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md
├── CHANGELOG.md
├── README.md
├── config/
│   ├── keryx_config.json           // Paden, Whisper/Ollama/Audio/Shorts parameters
│   └── church_profile.json         // Vergrendelde kerk-metadata & splitscreen-geometrie
├── src/
│   ├── lib.rs                      // Publieke domein-exports
│   ├── main.rs                     // GUI entrypoint (#![cfg_attr(not(test), windows_subsystem = "windows")])
│   ├── config/
│   │   ├── mod.rs
│   │   ├── app_config.rs           // Deserialisatie & validatie van keryx_config.json
│   │   └── church_profile.rs       // Deserialisatie & template-engine voor church_profile.json
│   ├── domain/
│   │   ├── mod.rs
│   │   ├── state_machine.rs        // Statig HFSM voor de 6 stappen & 3 menselijke Controles
│   │   ├── audio_zones.rs          // Zone-detectie wiskunde, vaste gain & crossfade-plan
│   │   ├── redaction.rs            // Privacy & Pastorale Censuur (SpliceCut, MuteAudio, Transcript-redactie)
│   │   ├── video_library.rs        // Video-overzicht, zoek-/statusfilters & catalogus-synchronisatie
│   │   ├── text_video_linker.rs    // Bidirectionele Video <-> Tekst koppeling & fragmentselectie
│   │   ├── transcript_align.rs     // Uitlijning Whisper-segmenten <-> Brontekst & Q&A parser
│   │   ├── metadata_builder.rs     // Deterministische opbouw YouTube/Instagram + Locked Footer
│   │   └── shorts_compositor.rs    // Filter-complex builder (Stack-layout + SAR 1:1 invariant)
│   ├── storage/
│   │   ├── mod.rs
│   │   ├── schema_v3.rs            // Non-destructieve migratie van sermons.db (v2 -> v3)
│   │   ├── production_writer.rs    // Productie-sermons.db: back-up eerst, alleen additieve writes, nooit schemawijziging
│   │   └── repository.rs           // CRUD voor videos, sermons, audio_zones, chapters, shorts
│   ├── services/
│   │   ├── mod.rs
│   │   ├── preflight.rs            // 100% Rust Zero-Python tool-verifier & yt-dlp -U auto-updater
│   │   ├── ffmpeg_runner.rs        // Trait-gebaseerde FFmpeg/FFprobe abstractie (mockable)
│   │   ├── media_inspector.rs      // Live FFprobe JSON-parser & stilstaande frame-extractie
│   │   ├── ollama_client.rs        // Lokale LLM client (qwen3.5:9b / gemma4)
│   │   ├── youtube_client.rs       // OAuth2 (readonly + upload + force-ssl) & videos.insert/update
│   │   ├── http_transport.rs       // HttpTransport-trait (ureq/rustls) — fakes in tests, geen echte credentials
│   │   ├── credential_store.rs     // Windows Credential Manager (Python-keyring-compatibel)
│   │   ├── oauth_token.rs          // google-auth credential-formaat & automatische token-refresh
│   │   ├── oauth_login.rs          // Browser-login via loopback-listener (PKCE S256)
│   │   ├── youtube_api.rs          // YouTube Data API v3 calls (channels/playlistItems/videos)
│   │   ├── youtube_listing.rs      // Goedkope uploads/livestream-lijst (playlistItems + videos.list)
│   │   ├── yt_dlp_downloader.rs    // yt-dlp.exe download (geen overschrijven) + voortgangsparser
│   │   ├── youtube_upload.rs       // Resumable videos.insert (standaard privé) & snippet-behoudende videos.update
│   │   └── service_status.rs       // Echte FFmpeg/Ollama/YouTube status voor de zijbalk
│   │   ├── podcast_publisher.rs    // iTunes/Spotify RSS 2.0 XML generator & R2/S3 distributie
│   │   └── socials_publisher.rs    // Multi-platform Shorts/Reels (YT, IG, FB, TikTok) & WhatsApp
│   └── ui/
│       ├── mod.rs
│       ├── theme.rs                // Tokens, afmetingen & 3-way appearance visuals sync
│       ├── studio_shell.rs         // egui-macview 3-koloms SplitView (Sidebar, Canvas, Inspector)
│       ├── step_ingest_cut.rs      // Stap 1 (MacTrimScrubber, Pastorale Censuur / Redactie-tabel)
│       ├── video_library_panel.rs  // Stap 1 Video-overzicht met zoekbalk, statusfilters & live playhead frame
│       ├── transcript_selector_panel.rs // Stap 1 Interactieve Tekst <-> Video fragmentselector
│       ├── media_preview_worker.rs // Asynchrone achtergrond-worker voor ffprobe/ffmpeg golfvorm & egui::TextureHandle frames
│       ├── youtube_hub.rs          // Achtergrond-hub: verbinding, dienststatus & jobs (UI pollt events)
│       ├── youtube_jobs.rs         // Job: productie-DB verversen + catalogus herladen
│       ├── youtube_downloads.rs    // Job: yt-dlp download met voortgang & yt-dlp -U
│       ├── youtube_panel.rs        // Stap 1 kaart "YouTube & Database" (login, verversen, download)
│       ├── youtube_publish.rs      // Stap 3 publicatie-acties (alleen na Controle 2) & publish-job
│       ├── step_audio_zones.rs     // Stap 2 & Controle 1 (MacLevelIndicator, Zone A/B, Controle 1)
│       ├── step_text_metadata.rs   // Stap 3 & Controle 2 (Preek .md, YouTube & Podcast RSS/Kanalen)
│       └── step_shorts_studio.rs   // Stap 4 & Controle 3 (9:16 Preview TextureHandle, 4 Socials, Planning, Camera Focus)
└── tests/
    ├── architecture_guard_tests.rs // Centrale GL-1015 bewaker (0% const, eSLOC, GUI subsystem)
    ├── keryx_core_invariants_tests.rs
    ├── keryx_redaction_and_linker_tests.rs
    ├── keryx_services_tests.rs
    ├── keryx_ui_studio_tests.rs
    ├── keryx_ui_workflow_and_selection_tests.rs
    ├── keryx_youtube_tests.rs
    ├── keryx_youtube_db_sync_tests.rs
    └── keryx_youtube_download_and_publish_tests.rs
```

### 3.1 Verplichte COTS Crate-Selectie Matrix (`GL-1015 Regel 15` — Nul-Heruitvind-Wet)

Alle domein-, UI-, audio-, netwerk-, XML- en opslagtaken maken verplicht gebruik van bewezen, synchrone COTS-crates (0% `tokio`-bloat, 0% zelfgebouwde crypto/XML/WAV-parsers):

| Domein / Mijlpaal | Verplichte COTS-Crate (`Cargo.toml`) | Normatieve Rol & Invariant |
| :--- | :--- | :--- |
| **Apple HIG UI, NIB-Loader & Glass** (`M0`..`M4`) | `egui = 0.37`, `eframe = 0.37`, `egui-macview = 0.8.1` (`vitrea = 0.1.0`) | 100% AppKit-controls, `MacSceneIR` (`.xib`/`.nib`), `MacTheme` (`Aqua`, `Anthracite`, `DarkAqua`), `MacToastManager`, `MacCommandPalette`. |
| **Workflow HSM & Undo/Redo** (`M0`..`M4`) | `statig = 0.3`, `undo = 0.52` | Formele hiërarchische toestandsmachine voor de 6 stappen & 3 menselijke Controles; omkeerbare command-stack. |
| **SQLite SSOT & Crash-Recovery** (`M0`..`M4`) | `rusqlite = 0.32` (`bundled`) | Read-only productie-discovery, back-up-eerst additieve writes (`ProductionDbWriter`), en lokale v3/checkpoint opslag. |
| **Blocking HTTP, OAuth2 & Win32 Keyring** (`M0`..`M4`) | `ureq = 2.12` (`json`), `url = 2.5`, `windows-sys = 0.59`, `sha2 = 0.10`, `base64 = 0.22`, `getrandom = 0.2` | Deterministische `HttpTransport`-trait, PKCE S256 loopback-login en native Windows Credential Manager (`CredReadW`/`CredWriteW`). |
| **Video Frame Decoding** (`M0`..`M4`) | `image = 0.25` (`png`, `jpeg`) | Pure-Rust RGBA8 frame-decoding naar `egui::TextureHandle` (16:9 playhead & 9:16 Short preview). |
| **In-App 10s A/B Audio-Preview Playback** (**`M1` — `TC-KRX-038`**) | `rodio = { version = "0.20", default-features = false, features = ["wav"] }` | Directe, low-latency Windows WASAPI audio-weergave (`rodio::Sink`) in Stap 2 voor onmiddellijke A/B-vergelijking (*Origineel* vs. *Twee-Zone Hersteld*) met Stop-knop. |
| **Sample-Exacte WAV PCM Inspectie & Synthese** (**`M1` — `TC-KRX-038`**) | `hound = "3.5"` | Pure-Rust IEEE/PCM `.wav` reader/writer voor deterministische sample- en RMS-verificatie van de 10s A/B preview en tweezone-restauratie in COTS-tests. |
| **Cloudflare R2 / AWS S3 SigV4 Signing** (**`M4` — `TC-KRX-045`**) | `rusty-s3 = "0.7"` | Runtime-onafhankelijke AWS Signature Version 4 (`AWS4-HMAC-SHA256`) URL/header-signing bovenop onze synchrone `ureq` `HttpTransport`. |
| **Strikte RSS 2.0 (`podcast.xml`) Parsing & Merge** (**`M4` — `TC-KRX-045`**) | `quick-xml = { version = "0.37", features = ["serialize"] }` | Valideert, parseert en merget bestaande `<item>`-afleveringen in `podcast.xml` zonder handmatige XML-string-concatenatie. |
| **Native OS Map- & Bestandskiezers** (**`M3`/`M4` — `TC-KRX-043`/`044`**) | `rfd = "0.15"` | Native Windows `IFileOpenDialog` voor het kiezen van lokale video-, logo- en configuratiebestanden in de Calibratie- en Onboarding-wizards. |

---

## 4. Normatieve Testspecificaties (`TC-KRX-001` .. `TC-KRX-046`)

Elke eis hieronder wordt vóór implementatie verankerd als een COTS-test in `tests/` (`rstest`, `proptest`, `approx`, `hound`).

| Test ID | Onderdeel | Eis & Invariant |
| :--- | :--- | :--- |
| **`TC-KRX-001`** | Config & Profile Loader | `KeryxConfig` en `ChurchProfile` deserialiseren foutloos uit `config/*.json`; ontbrekende of ongeldige velden leveren een getypeerde `KeryxError` op. |
| **`TC-KRX-002`** | Locked Church Footer Invariant | `MetadataBuilder::build_youtube_description` gebruikt **uitsluitend** `locked_footer_template` uit `church_profile.json` (`https://www.ebghetbaken.nl`, `evangelische baptistengemeente`). Pogingen van LLM-output om de kerk-footer of URL te overschrijven worden genegeerd of geweigerd. |
| **`TC-KRX-003`** | YouTube Tag Budget Invariant | `MetadataBuilder::validate_tags` garandeert dat de totale tag-lengte (inclusief komma's/spaties volgens YouTube-telling) nooit `max_tags_total_chars` (`500`) overschrijdt (`proptest`). |
| **`TC-KRX-004`** | Audio Zone Jump Detection | `AudioZoneDetector::detect_zones` identificeert op een LUFS/RMS-reeks met een stap $\ge 10\text{ dB}$ (zoals `-44 LUFS` $\rightarrow$ `-22 LUFS` op `t = 351.0s`) exact twee afzonderlijke zones (`ClosedMic` en `OpenMic`) op het stilte-minimum rond de sprong. |
| **`TC-KRX-005`** | No-Dynaudnorm & Fixed-Gain-First Invariant | De gegenereerde DSP-filterketen voor een `ClosedMic`-zone past **altijd eerst** een vaste lineaire gain toe vóór ruis-/galmreductie en bevat **nooit** het `dynaudnorm`-filter. |
| **`TC-KRX-006`** | Splitscreen 9:16 Stack & SAR 1:1 Invariant | `ShortsCompositor::build_filter_complex` genereert uit `church_profile.json` een 1080×1920 stack-layout (Logo + Dia + 2× Camera gecentreerd + Witte ondertitelbalk) en eindigt verplicht met `,setsar=1:1,setdar=9/16` zodat VLC en andere spelers de video nooit horizontaal uitrekken. |
| **`TC-KRX-007`** | Preview-Before-Render Gate Invariant | De workflow-statemachine (`KeryxWorkflowState`) weigert de transitie naar `RenderingShorts` of `UploadingShorts` zolang `Gate3PreviewApproved` niet expliciet op `true` staat met een bestaand preview-frame op schijf. |
| **`TC-KRX-008`** | Spoken Sermon Markdown Cleanliness | `SpokenSermonFormatter::format_markdown` produceert een schone `.md` met enkel titel, spreker/datum-regel, klikbare videolink, natuurlijke sectiekoppen zonder AI-nummering (*geen* `"DEEL 1:"` of `"Nieuw Ingesproken Spreektekst"`) en zonder toelichtingskaders bovenaan. |
| **`TC-KRX-009`** | Q&A Question/Answer Separation | `SpokenSermonFormatter::format_qa_section` scheidt zaalvragen en antwoorden van de spreker visueel in expliciete `**Vraag (...):**` en `**Antwoord (...):**` blokken. |
| **`TC-KRX-010`** | YouTube OAuth Scope Completeness | De YouTube-authenticatieconfiguratie vereist alle drie de scopes (`youtube.readonly`, `youtube.upload`, `youtube.force-ssl`) zodat zowel het ophalen van verborgen streams, het uploaden van nieuwe video's als het in-place bijwerken van bestaande beschrijvingen (`videos.update`) werkt. |
| **`TC-KRX-011`** | SQLite Schema v2 $\rightarrow$ v3 Non-Destructive Migration | `Storage::migrate_to_v3` waardeert een bestaande `sermons.db` (schema v2 met 241 video's) op naar v3 (`audio_zones`, `sermon_chapters`, `sermon_shorts`) met 0% dataverlies van bestaande rijen. |
| **`TC-KRX-012`** | GL-1015 Architecture Guard | `architecture_guard_tests.rs` slaagt 100%: alle `.rs`-bestanden in `src/` zijn $< 400$ eSLOC, bevatten 0% hardcoded kleuren/afmetingen/constanten, en `src/main.rs` declareert `#![cfg_attr(not(test), windows_subsystem = "windows")]`. |
| **`TC-KRX-013`** | FFmpeg CLI Invariants & ASTats Parser | `ProcessFfmpegRunner` genereert getypeerde CLI-argumenten zonder shell-injectie voor extractie, twee-zone restauratie, 9:16 preview frames en short MP4 render (+faststart, SAR 1:1, DAR 9/16, CRF/bitrate uit config); `parse_astats_rms_log` extraheert nauwkeurige seconde-luidheidssamples. |
| **`TC-KRX-014`** | Local Ollama LLM Protocol & Fallback | `OllamaProtocolBuilder` genereert de gestructureerde JSON-verzoeken voor Ollama met temperatuur en context window; schakelt bij een fout in het primaire model (`qwen3.5:9b`) deterministisch over naar fallback (`gemma4:latest`); parseert en valideert grensdetectie, analyse en shorts-voorstellen. |
| **`TC-KRX-015`** | Whisper Transcript & Word-Bounded SRT | `WhisperTranscriptService` deserialiseert segment- en woord-timestamps uit Whisper JSON; `build_srt_for_window` genereert woord-nauwkeurige SRT-ondertitels binnen elk tijdsvenster, wikkelt regels af conform `max_chars_per_line` uit `ChurchProfile` en past fonetische correcties toe. |
| **`TC-KRX-016`** | YouTube OAuth Token & REST Payload Builder | `OAuthTokenRecord` valideert de aanwezigheid van `readonly`, `upload` en `force-ssl`; `YouTubeClient` bouwt conforme YouTube Data API v3 JSON-payloads voor `videos.insert` en `videos.update`. |
| **`TC-KRX-017`** | End-to-End Pipeline Orchestrator with 3 Gates | `PipelineOrchestrator` voert de 6 pipeline-stappen stapsgewijs uit en stopt deterministisch bij Gate 1, Gate 2 en Gate 3 zolang de menselijke goedkeuring ontbreekt. |
| **`TC-KRX-018`** | macOS Studio Shell & Navigation | `StudioShell` implementeert de 3-koloms layout via pure AppKit widgets onder een standaard native Windows-venster (`WindowControlsStyle::NativeHost`): de buitenste `full_rect` tekent `theme.window_background()` met `theme.separator()` stroke; `MacToolbar::new("")` fungeert als slanke compacte toolbar (`height_compact`, zonder dubbele venstertitel en zonder dubbele traffic-lights/caption-knoppen) met het segmented appearance control; `MacMenuBar` en `MacCommandPalette` (`⌘K`); `MacSplitView` splitst sidebar, canvas en inspector; de sidebar vult met `theme.window_background()` en toont `MacOutlineView`; het canvas vult met `theme.control_background()` en `MacScrollView`; de inspector vult met `theme.window_background()`, `MacScrollView`, `MacStackView` (`show_separators(true)`) en `MacForm`; `MacCanvasFooter` (24pt); `MacToastManager` en `NSUndoManager`. Elke render-frame roept verplicht `theme.apply_to_egui(ctx)` aan. |
| **`TC-KRX-019`** | Step 1 & 2 Ingest, Cut & Audio-Zones | `StepIngestCut` & `StepAudioZones` tonen `MacPathControl` voor preekscript en videobestand; `MacTrimScrubber` met 64-bar genormaliseerde golfvorm (`.waveform(&waveform)`) en gemarkeerde `MacTimelineZone`s (`ClosedMic` 0..351s, `OpenMic` 351..3849s), versleepbare in/out handles en playhead; `MacLevelIndicator` voor LUFS monitoring (-44.0 raw vs -13.0 restored) en True Peak (-1.0 dB); `MacProgressIndicator` (`Bar` & `Spinning`); Controle 1 Approval Button (`MacButtonCell`). |
| **`TC-KRX-020`** | Step 3 Text & YouTube Metadata | `StepTextMetadata` bevat `MacSegmentedControl` voor omschakeling tussen Uitgeschreven Preek (.md), YouTube Metadata en Podcast RSS; invoer via `MacInputCell` en `MacCard` (0% raw `text_edit_*`); `MacTableView` voor Hoofdstukken en Q&A vraag/antwoord-paren; `MacTokenField` voor YouTube tags met budget teller (`<= 500` tekens); vergrendelde kerk-footer uit `ChurchProfile` (`www.ebghetbaken.nl`, `evangelische baptistengemeente`); Controle 2 Approval Button (`MacButtonCell`) en 'Werk YouTube-beschrijving bij' knop. |
| **`TC-KRX-021`** | Step 4 Shorts Studio & Headless UI Render Tests | `StepShortsStudio` toont 9:16 Preview weergave via `MacCard` + `MacThumbnailCell` voor geselecteerde shorts (*"Bij geen van beide!"* en *"Aan de andere kant van het graf"*); `MacTableView` voor woord-getimede `.srt` ondertitelregels; `MacSegmentedControl` + `MacTokenField` voor YouTube Shorts en Instagram Reels captions/hashtags; Controle 3 Approval Button (`MacButtonCell`, alleen actief indien preview-pad aanwezig). |
| **`TC-KRX-022`** | Three-Way Studio Appearance Mode (`Aqua`, `Anthracite`, `DarkAqua`) | Volledige 100% delegatie van alle themakleuren en oppervlaktetokens aan `egui_macview::MacTheme` (`MacAppearance::Aqua`, `Anthracite`, `DarkAqua`) en `theme.apply_to_egui(ctx)`. `Keryx` bevat 0% eigen `Color32` constructoren en 0% inline kleurdefinities. `Antraciet (Anthracite)` is de standaard rustige studio-tussenmodus met slate-oppervlakken tussen `Aqua` en `DarkAqua`. De topbalk bevat een `MacSegmentedControl` voor live omschakeling tussen de drie thema's. Invariant: `window_background` van `Anthracite` is strikt donkerder dan `Aqua` en heeft een koele slate-blauwe tint ten opzichte van `DarkAqua`. |
| **`TC-KRX-023`** | Privacy & Pastoral Redaction Engine (`src/domain/redaction.rs`) | `RedactionPlan` valideert dat intermediaire `RedactionSegment`-intervallen (`RedactionMode::SpliceCut` en `RedactionMode::MuteAudio`) strikt binnen `[in_point_sec, out_point_sec]` vallen en niet overlappen; berekent de behouden deelintervallen voor `SpliceCut` en gedempte bereiken voor `MuteAudio`; genereert de deterministische FFmpeg filter-expressie (`trim`/`atrim`/`concat` en `volume=enable='between(t,...)'`); en filtert/redigeert Whisper-transcriptsegmenten die met gecensureerde intervallen overlappen zodat geen enkel gecensureerd woord in tekst- of ondertitelexports lekt. |
| **`TC-KRX-024`** | Podcast RSS 2.0 Feed Generator & R2/S3 Distribution (`src/services/podcast_publisher.rs`) | `PodcastFeedBuilder` genereert een valide iTunes/Spotify-conforme RSS 2.0 XML-feed (`<rss version="2.0">`, `<itunes:author>`, `<enclosure url="..." length="..." type="audio/mpeg"/>`, `<itunes:duration>`, hoofdstukken-samenvatting en EBG Het Baken metadata uit `ChurchProfile`) en bouwt getypeerde S3/Cloudflare R2 upload-descriptors voor de MP3-aflevering en `podcast.xml`. |
| **`TC-KRX-025`** | Multi-Platform Socials Publisher (`src/services/socials_publisher.rs`) | `SocialsPublisher` bouwt getypeerde publicatie-payloads voor alle 4 de ondersteunde verticale videoplatformen: **YouTube Shorts**, **Instagram Reels** (Meta Graph API `media_type=REELS`), **Facebook Reels** (`/video_reels`), en **TikTok** (`/v2/post/publish/video/init/`), inclusief ondersteuning voor `PublishSchedule` (`Immediate`, `Scheduled { publish_at_iso8601 }`, `DraftOnly`) en een 1-klik WhatsApp / Gemeente-app deeltekst-formatter. |
| **`TC-KRX-026`** | Zero-Python Preflight Tool Verifier & `yt-dlp` Auto-Updater (`src/services/preflight.rs`) | `PreflightVerifier` verifieert de vereiste standalone cli-tools (`ffmpeg`, `ffprobe`, `yt-dlp`, `deep-filter`, `whisper-cli`, `ollama`) met **0% Python/pip/venv afhankelijkheid** (`has_zero_python_dependency() == true`), en bouwt het deterministische `yt-dlp -U` self-update commando om YouTube-extractiebreuken automatisch te verhelpen. |
| **`TC-KRX-027`** | Studio UI Integration: Censuur, Podcast, 4 Socials & Nederlandse Controles (`src/ui/`) | `StepIngestCut` bevat de Pastorale Censuur / Redactie-sectie (`MacTableView`, `MacInputCell`, `MacPopUpButton` voor `Wegknippen (Cut)` vs `Dempen (Mute)`, `MacButtonCell`) en toont redactie-zones op `MacTrimScrubber`; `StepTextMetadata` bevat de 3e tab `"Podcast RSS & Kanalen"` met `MacToggle`s voor Spotify, Apple Podcasts en YouTube Music; `StepShortsStudio` bevat 4 platform-toggles (`MacToggle` voor YouTube Shorts, Instagram Reels, Facebook Reels, TikTok), publicatieschema (`MacSegmentedControl`: `"Direct"`, `"Inplannen"`, `"Concept"`), camera X-focus `MacSlider`, en een WhatsApp kopieerknop; alle Engelse `"Gate 1/2/3"` UI-labels zijn vervangen door helder Nederlands (`"Controle 1/2/3"`). |
| **`TC-KRX-028`** | Video Library Overview & Multi-Criteria Selection Filters (`src/domain/video_library.rs` & `src/storage/repository.rs`) | `VideoCatalogEntry` en `VideoLibraryFilter` ondersteunen case-insensitive tekstzoeken op preektitel, Bijbeltekst, spreker, serie en YouTube video-ID, gecombineerde workflow-statusfiltering (`VideoFilterStatus::All`, `NewRaw`, `InReview`, `Published`), spreker-/seriefiltering, chronologische sortering, en synchronisatie met `KeryxRepository`. |
| **`TC-KRX-029`** | Bidirectional Video <-> Text Linker & Text-Driven Fragment Selection (`src/domain/text_video_linker.rs`) | `TextVideoLinker` koppelt `WhisperTranscript`-segmenten en woordtimestamps bidirectioneel aan de videotijdlijn: (1) `segment_index_at_time` en `active_word_at_time` voor Time $\rightarrow$ Text; (2) `search_text` voor tekstzoekopdrachten met exacte `[start_sec, end_sec]` sprong-tijdscodes; (3) `resolve_selection` / `resolve_selection_with_redactions` voor het berekenen van het aaneengesloten videobereik `[start_sec, end_sec]` (niet-aaneengesloten selecties worden expliciet geweigerd), netto duur, gecensureerde preektekst (`RedactionPlan`: zowel `SpliceCut` als `MuteAudio` worden uit Short-tekst en `.srt` geweerd) en woord-begrensde `.srt`-regels uit `WhisperWord`-timestamps; (4) 1-klik acties vanuit tekstselectie: `extract_short_from_text_selection` / `extract_short_from_text_selection_with_redactions` met de uniforme **30 / 45 / 90 s** duur-fitness standaard voor alle 4 de social platforms (YouTube Shorts, Instagram Reels, Facebook Reels, TikTok) uit `config/keryx_config.json` (`shorts_constraints` als enige bron van waarheid): **Groen `45–90s`** (`Optimal`, geldig voor alle 4 platforms), **Oranje `30–45s`** (`ShortWarning`, toegestaan met `"Kort fragment"` waarschuwing), **Rood `< 30s` of `> 90s`** (`TooShort` / `TooLong`, geblokkeerd voor 4-platform publicatie; harde bovengrens `90s` omdat Facebook Reels via de API het beperkende platform is — *Noot: verifieer de Facebook Reels 90s API-limiet tegen de live Meta Graph API zodra die integratie wordt gebouwd; de bovengrens kan later worden verruimd*). |
| **`TC-KRX-030`** | Live Media Inspector & Frame Preview Extraction (`src/services/media_inspector.rs`) | `MediaInspector` bouwt en parseert `ffprobe -v quiet -print_format json -show_format -show_streams` uitvoer naar `MediaProbeMetadata` (duur, resolutie, video-/audiocodec, samplerate) en genereert deterministische FFmpeg CLI-argumenten voor zowel playhead frame-extractie (`-ss <sec> -i <video> -frames:v 1`) als 9:16 Short preview-extractie op het exacte middelpunt van het geselecteerde tekstfragment. |
| **`TC-KRX-031`** | Studio UI Integration: Video-Overzicht, Selectiefilters & Interactieve Tekst <-> Video Selector (`src/ui/`) | `StepIngestCut` en `StudioShell` bieden (1) het Video-Overzicht met `MacSearchField`, `MacSegmentedControl` statusfilter (`"Alle"`, `"Nieuw"`, `"In Bewerking"`, `"Gepubliceerd"`) en `MacTableView` (`Datum`, `Titel / Bijbeltekst`, `Spreker`, `Duur`, `Status`) waarmee het aanklikken/selecteren van een video direct de mediapaden, tijdlijn (`MacTrimScrubber`), transcriptie en redacties in de werkruimte laadt; en (2) de Interactieve Tekst $\leftrightarrow$ Video Selector met `MacSearchField`, `MacTableView` (`Tijd`, `Gesproken Tekst`) gekoppeld aan `playhead_sec`, en 1-klik actieknoppen (`"Maak Short van Tekstselectie (Kernfragment)"`, `"Censureer Tekstselectie"`, `"Zet In-punt op Zin"`, `"Zet Uit-punt op Zin"`) die rechtstreeks de tijdlijn, redactietabel en `StepShortsStudio` bijwerken. |
| **`TC-KRX-032`** | Live Read-Only Database/Folder Catalog Discovery, Real Transcript Loading & Async `ffprobe`/`ffmpeg` Waveform + `egui::TextureHandle` Video Frame Pipeline (`src/storage/catalog_loader.rs`, `src/services/media_inspector.rs`, `src/ui/media_preview_worker.rs`) | (1) `KeryxRepository::open_read_only` en `CatalogLoader::discover_live_catalog` lezen `sermons.db` (`SQLITE_OPEN_READ_ONLY`, ondersteunt zowel productie v2-schema als v3-schema zonder enige schrijfactie of migratie) en verrijken de catalogus met echte `.mp4`-bestanden (`Clips`/`Downloads`) en echte Whisper-transcripten (`Archive/Transcripts` en `Temp/Transcripts`, inclusief WhisperX JSON zonder top-level `language` of met ontbrekende woord-timestamps), met expliciete lege-staat melding wanneer een transcript ontbreekt; (2) `MediaInspector` extraheert echte mediaduur (`ffprobe`), echte 64-bar audiogolfvorm (`compute_waveform_from_pcm_s16le` / `extract_audio_waveform`), een echt 16:9 playhead-frame (Stap 1) en een echt 9:16 samengesteld Short preview-frame (`ShortsCompositor::build_single_input_stack_filter_complex`, Stap 4) naar een temp-map en decodeert deze naar RGBA; (3) `MediaPreviewWorker` voert alle `ffprobe`/`ffmpeg`-aanroepen asynchroon uit buiten de UI-thread en laadt de gedecodeerde RGBA-frames in `egui::TextureHandle` voor weergave in `MacThumbnailCell`, met heldere Nederlandse status-/foutmeldingen wanneer `ffmpeg`/`ffprobe` of het videobestand ontbreekt. |
| **`TC-KRX-033`** | Reviewer-Reproduced Workflow Invariants: Playhead-vs-Selection Integrity, Multi-Sentence Preservation, Redaction-Aware Shorts, Session Persistence, Real Gate 3 Preview & 1..3 Highlights (`src/ui/`, `src/domain/text_video_linker.rs`) | (1) `MacTrimScrubber` in Stap 1 dwingt de playhead niet passief binnen `[in_point, out_point]` en synchroniseert de transcriptselectie uitsluitend bij een echte gebruikers-sleepactie (`playhead_dragged`), zodat een tekstselectie buiten `[in, out]` intact blijft en expliciet wordt gemarkeerd; (2) een meervoudige zinsselectie (`len > 1`) wordt nooit door playhead-bewegingen ingeklapt tot één zin; (3) Stap 1 bewerkingen (`in_point_sec`, `out_point_sec`, `redactions`) blijven per video in het sessiegeheugen bewaard bij video-wissels zonder schrijfactie naar `sermons.db`, terwijl Stap 4 bij een video-wissel naar een nog niet-bewerkte video volledig wordt gereset; (4) Controle 3 vereist een echt geëxtraheerd preview-bestand op schijf en een publiceerbare duur (`30..=90s`), wist de preview bij een fout, en reset `gate3_approved` bij elke wijziging van fragment, highlight, preview of `camera_crop_x_pct`; (5) Stap 4 ondersteunt 1..3 afzonderlijke hoogtepunten (`ShortHighlightSlot`), elk met eigen tijdvenster, `.srt`, caption en preview; (6) de snelle `.wav` voor de golfvorm wordt enkel gebruikt wanneer de geprobede duur overeenkomt met de geladen video; (7) het transcript heeft een eigen begrensde `MacScrollView` met auto-scroll naar de actieve zin; (8) de WhatsApp-knop kopieert daadwerkelijk naar het klembord (`OutputCommand::CopyText`) en het Controle 3 goedkeuringslabel claimt geen nog niet-gebouwde render/publicatie-actie. |
| **`TC-KRX-034`** | Echte YouTube-verbinding: Keyring, Token-refresh, Loopback-login \& Live Status (`src/services/credential_store.rs`, `oauth_token.rs`, `oauth_login.rs`, `http_transport.rs`, `youtube_api.rs`) | (1) `WindowsCredentialStore` leest het bestaande OAuth-token uit Windows Credential Manager met exact de opzoeklogica van Python `keyring` (eerst target `<keyring_service>` met `UserName == <keyring_token_key>`, anders target `<keyring_token_key>@<keyring_service>`), zodat het token van de oude SermonProcessor zonder nieuwe login wordt hergebruikt; (2) `StoredGoogleCredential` parseert het google-auth `authorized_user`-formaat (`token`, `refresh_token`, `token_uri`, `client_id`, `client_secret`, `scopes`, `expiry`), behoudt onbekende velden ongewijzigd en lekt **nooit** geheimen via `Debug`/`Display`/foutmeldingen; (3) `OAuthTokenManager` gebruikt een geldig opgeslagen access-token, ververst automatisch via `grant_type=refresh_token` wanneer het (binnen `token_expiry_skew_seconds`) verlopen is, schrijft een ververst token **niet** terug naar de gedeelde keyring, en weigert een credential zonder alle drie de scopes; (4) bij ontbrekend of ingetrokken token (`invalid_grant`) volgt een browser-login via een loopback-listener op `127.0.0.1` met PKCE (S256) en `state`-controle; alleen dan wordt het nieuwe credential in google-auth-formaat naar de keyring geschreven; (5) alle netwerkverkeer loopt via de `HttpTransport`-trait zodat tests met fakes draaien zonder echte credentials; (6) de hardgecodeerde statusregel `\"Diensten: FFmpeg OK \| Ollama OK \| YouTube OK\"` is vervangen door een echte, asynchroon bepaalde status (FFmpeg op PATH, Ollama TCP-bereikbaarheid, YouTube-kanaal via `channels.list?mine=true`). |
| **`TC-KRX-035`** | Productie-DB verversen vanaf YouTube met back-up \& additieve writes (`src/services/youtube_listing.rs`, `src/storage/production_writer.rs`) | (1) `YouTubeApi::fetch_channel_uploads` haalt alle uploads én afgelopen livestreams op via de uploads-playlist (`playlistItems.list`, 1 unit per 50) plus gebatchte `videos.list` (1 unit per 50) en telt de verbruikte quota; (2) `ProductionDbWriter` schrijft **rechtstreeks** in de gedeelde productie-`sermons.db` van de oude SermonProcessor, maar maakt vóór de eerste schrijfactie van een sessie een tijdgestempelde kopie van `sermons.db` (+ `-wal`/`-shm` indien aanwezig) in `production_db.backup_dir` en verifieert die; zonder geverifieerde back-up wordt niets geschreven; (3) alleen additieve, transactionele writes: `INSERT`/UPSERT met expliciete `WHERE` (nieuwe video's krijgen de schema-defaults `status='pending'`, `video_type='uploaded'`, `priority='track_b'`; bestaande rijen krijgen alleen een gewijzigde titel of een gevulde lege kolom; pijplijnkolommen zoals `status` en `local_raw_path` blijven onaangeroerd), plus één `quota_log`-regel; nooit `DROP`, `DELETE`, `TRUNCATE` of tabel-herbouw; (4) nooit een schemawijziging: ontbreken de verwachte productiekolommen, dan weigert de writer zonder te schrijven; de database wordt nooit aangemaakt; (5) lopende/geplande livestreams (`liveBroadcastContent != none`), eigen Keryx/SermonProcessor-uploads (`sermons.youtube_upload_id`) en onbekende video's die niet nieuwer zijn dan de nieuwste `videos.published_at` (buiten het door de oude SermonProcessor gevolgde venster) worden overgeslagen; dubbele playlist-items worden ontdubbeld; `published_at` volgt de oude regel `max(snippet.publishedAt, liveStreamingDetails.actualEndTime)`; (6) na het verversen wordt het Video-Overzicht uit de DB herladen zonder sessie-bewerkingen te verliezen. |
| **`TC-KRX-036`** | `yt-dlp` Download met Voortgangsbalk buiten de UI-thread (`src/services/yt_dlp_downloader.rs`, `src/ui/youtube_downloads.rs`) | (1) `YtDlpDownloader` bouwt getypeerde argumenten zonder shell (`--newline`, `--no-overwrites`, `--no-playlist`, `-f <yt_dlp_format>`, `--merge-output-format mp4`, een eigen `--progress-template` met `KERYX-PROGRESS <bytes> <totaal> <schatting>`, `-o <temp_downloads_dir>/<id>.%(ext)s`) en valideert de video-ID; (2) voortgangsregels worden geparseerd naar een fractie `0.0..=1.0` (totaal of schatting; onbekend = onbepaald); (3) een bestaand `<id>.mp4` wordt **nooit** overschreven: de download wordt dan overgeslagen; (4) de download draait op een achtergrondthread en stuurt voortgang naar de Studio (`MacProgressIndicator`), fouten van `yt-dlp` (stderr-staart) worden als Nederlandse melding getoond; (5) na een geslaagde download wordt het pad alleen in een **lege** `videos.local_raw_path` vastgelegd (via `ProductionDbWriter`, met back-up-eerst) en wordt het Video-Overzicht bijgewerkt; (6) `yt-dlp -U` is als expliciete knop beschikbaar. |
| **`TC-KRX-037`** | Echte resumable `videos.insert` \& `videos.update`, alleen na Controle 2, standaard privé (`src/services/youtube_upload.rs`, `src/services/youtube_client.rs`, `src/ui/youtube_publish.rs`) | (1) `youtube_api.upload_privacy_status` staat standaard op `private`; `resolve_upload_privacy` staat `private` altijd toe en een andere waarde **alleen** als die expliciet in de configuratie is gezet, anders wordt de upload vóór enig netwerkverkeer geweigerd (ook `church_profile.default_privacy_status` staat op `private`); (2) `upload_video_resumable` start een resumable sessie (`uploadType=resumable`, `X-Upload-Content-Length`), stuurt het bestand via `PUT` met `Content-Range`, en hervat na een onderbreking/5xx via de status-query `Content-Range: bytes */<totaal>` → `308 Range` vanaf de juiste offset (maximaal `upload_max_resume_attempts`); (3) `update_video_description` leest eerst de huidige snippet (`videos.list`) en schrijft via `videos.update?part=snippet` alleen de beschrijving bij, met behoud van titel, categorie, tags en talen (geen read-only velden); (4) `YouTubeClient` implementeert `YouTubeServiceTrait` met deze echte calls; de nep-ID `mock_video_id_12345` bestaat niet meer; (5) Stap 3 zet een publicatie-actie (beschrijving bijwerken / preek uploaden) alleen klaar als Controle 2 (`gate2_approved`) is goedgekeurd; de upload gebruikt uitsluitend de geknipte `<id>_sermon.mp4`; na succes wordt de nieuwe video-ID alleen in een **lege** `sermons.youtube_upload_id` vastgelegd en het quotaverbruik in `quota_log`. |
| **`TC-KRX-038`** | Live Stap 2 Audio-Zone Scan, 10s A/B Audio-Preview & Twee-Zone DSP Restauratie Worker (`src/services/audio_restoration_worker.rs`, `src/ui/step_audio_zones.rs`, `src/ui/studio_shell.rs`) | (1) `AudioRestorationService` en de bijbehorende achtergrond-worker draaien `ffmpeg astats` over het `[in_point_sec, out_point_sec]` bereik van de geselecteerde video (met redaction-filtering uit Stap 1), berekenen via `AudioZoneDetector` het daadwerkelijke schakelpunt (`zone_split_sec`) en de gemeten LUFS van Zone A (`ClosedMic`) en Zone B (`OpenMic`), en werken `StepAudioZones` live bij zonder de UI-thread te blokkeren; (2) een **"Genereer 10s A/B Audio-Preview"**-actie extraheert en restaureert een 10-seconden fragment rond `zone_split_sec` (`[split - 5s, split + 5s]`) naar een tijdelijk `.wav`-bestand (`<id>_zone_ab_preview.wav`) zodat de gebruiker de twee-zone gain- en cosinus-crossfade-overgang vóór de volledige render kan verifiëren; (3) na goedkeuring van **Controle 1 (`gate1_approved == true`)** rendert de worker de geknipte en twee-zone gerestaureerde preek atomair via een `.tmp`-bestand naar `<temp_clips_dir>/<id>_sermon.mp4` én `<output_podcast_dir>/<id>_podcast.mp3` (vaste lineaire gain eerst, 0.4s cosinus-crossfade, EBU R128 `-13.0 LUFS`, `0% dynaudnorm`, inclusief alle Stap 1 `SpliceCut` en `MuteAudio` redacties); zonder `gate1_approved` weigert de service elke volledige render; (4) elke wijziging aan `in_point_sec`, `out_point_sec`, `redactions` of `zone_split_sec` trekt `gate1_approved` en het eerder gerenderde pad deterministisch in. |
| **`TC-KRX-039`** | Live Whisper-CLI Transcriptie & Lokale Ollama (`qwen3.5:9b` / `gemma4`) Uitlijn-Worker (`src/services/whisper_runner.rs`, `src/services/ollama_client.rs`, `src/ui/step_text_metadata.rs`) | (1) Voor een gedownloade video zonder bestaand transcript start een achtergrond-worker `whisper-cli` (model `large-v3-turbo`, woord-timestamps) en slaat het JSON-transcript atomair op in `Archive/Transcripts`; (2) in Stap 3 roept een achtergrond-worker `OllamaClient` aan (met automatische fallback van `qwen3.5:9b` naar `gemma4:latest`) om het Whisper-transcript uit te lijnen met het gekoppelde preekscript (`.md`/`.docx`) tot de schone *Gesproken Preektekst (`.md`)*, hoofdstuk-timestamps, expliciet gescheiden Q&A Vraag/Antwoord-blokken, YouTube-tags (`<= 500` tekens) en 1..3 Short-voorstellen, met behoud van de 100% vergrendelde kerk-footer uit `church_profile.json`. |
| **`TC-KRX-040`** | Live 9:16 Short `.mp4` Render & YouTube Short Publicatie Worker na Controle 3 (`src/services/shorts_render_worker.rs`, `src/ui/step_shorts_studio.rs`) | (1) Zolang `gate3_approved == false` of het 9:16 preview-frame niet op schijf bestaat, weigert de Short-render service elke MP4-export; (2) na goedkeuring van **Controle 3** rendert een achtergrond-worker voor elk goedgekeurd hoogtepunt (`1..=3`) atomair de volledige `1080×1920` `.mp4` (`<output_shorts_dir>/<id>_short_<slot>.mp4`) met de 9:16 Stack-layout (`setsar=1:1,setdar=9/16`), de gekozen `camera_crop_x_pct`, de woord-getimede `.srt` ondertitels en de gerestaureerde audio; (3) na een geslaagde render kan de Short via de resumable `YouTubeClient` (standaard `private`) worden geüpload. |
| **`TC-KRX-041`** | Integratie `egui-macview v0.6.9` Studio Controls (`MacPlayerView`, `MacDatePicker`, `MacDisclosureGroup`) (`src/ui/`) | (1) Het rauwe ISO-8601 invoerveld voor het inplannen van Shorts in Stap 4 is vervangen door `MacDatePicker` (`TextFieldAndStepper` & `ClockAndCalendar`) met veilige datum/tijd-conversie naar ISO-8601; (2) Stap 1 en Stap 4 gebruiken `MacPlayerView` transport-controls voor play/pause/scrub-interactie; (3) geavanceerde secties (zoals redactie-invoer en DSP-details) gebruiken `MacDisclosureGroup`. |
| **`TC-KRX-042`** | Crash-Safe Workspace Checkpointing, Atomaire Bestands-Writes & Subprocess Watchdog/Cancel (`src/storage/workspace_checkpoint.rs`, `src/services/process_watchdog.rs`) | (1) Bewerkingen uit Stap 1–4 (`in_point_sec`, `out_point_sec`, `redactions`, `zone_split_sec`, `chapters`, `qa_pairs`, `highlights`, `gate1..3`) worden per video atomair gecached in een lokaal workspace-checkpoint zodat Keryx na herstart zonder dataverlies hervat; (2) alle media- en transcript-exports schrijven eerst naar `*.tmp` en voeren pas na `exit code 0` en niet-lege bestandsverificatie een atomaire `fs::rename` uit; (3) langlopende subprocessen (`ffmpeg`, `whisper-cli`, `yt-dlp`) zijn voorzien van een annuleer-signaal (`CancelToken`) vanuit de Studio-UI. |
| **`TC-KRX-043`** | Visuele Multi-Church Splitscreen & 1-Camera Calibratie-Wizard (`src/ui/church_calibration_wizard.rs`, `src/config/church_profile.rs`) | Interactieve calibratie-weergave waarin een kerk op een stilstaand referentieframe van haar livestream visueel de rechthoeken voor `slide_rect`, `camera_rect` en `burned_logo_rect` (of een `SingleCamera 16:9` profiel) instelt en valideert, en het resultaat direct wegschrijft naar `church_profile.json`. |
| **`TC-KRX-044`** | Data-Gedreven Meertalige `i18n` (`nl.json`, `en.json`, `de.json`, `es.json`) & First-Run Tool Preflight Wizard (`src/config/i18n.rs`, `src/services/preflight.rs`) | Alle zichtbare UI-labels en LLM-prompts worden geladen uit externe `config/i18n/<lang>.json` bundels met 100% sleutel-pariteit; de First-Run Preflight Wizard controleert en installeert ontbrekende standalone binaries met SHA-256 checksum-verificatie. |
| **`TC-KRX-045`** | Live Cloudflare R2/S3 Podcast Syndicatie & Meta/TikTok Reels OAuth Publicatie (`src/services/podcast_publisher.rs`, `src/services/socials_publisher.rs`) | Echte geauthenticeerde S3/R2 `PUT`-uploads voor `<id>_podcast.mp3` en `podcast.xml` via `HttpTransport`, plus live OAuth-gekoppelde publicatie-aanroepen voor Instagram Reels, Facebook Reels en TikTok achter **Controle 2** en **Controle 3**. |
| **`TC-KRX-046`** | Automatische Schijfruimte-Beheerder (`StorageLifecyclePolicy`) (`src/services/storage_lifecycle.rs`) | Configureerbare retentie-service die na een instelbaar aantal dagen voor reeds gepubliceerde video's (`VideoFilterStatus::Published`) tijdelijke ruwe downloads en tussenliggende `.wav`/preview-bestanden veilig opruimt, met dry-run rapportage en vrije-schijfruimte-indicator in `MacCanvasFooter`. |

---

## 5. Industriële Uitvoerings-Roadmap in 5 Mijlpalen (`M0` .. `M4`)

0. **Mijlpaal 0 (`v0.1.1-guardrails` — Mechanische GL-1015 Guardrails & AST/eSLOC Hardening, zie [`specs/SPEC-002-KERYX-GL1015-GUARDRAILS-AND-HARDENING.md`](specs/SPEC-002-KERYX-GL1015-GUARDRAILS-AND-HARDENING.md)):**
   - **Verplichte Gate vóór Mijlpaal 1:** `Cargo.toml [lints]`, `clippy.toml`, `.cargo/config.toml` (`/STACK:8388608`), `.git/hooks/pre-commit` (`mypka-cli.exe init-guard`), eliminatie van alle 28 AST-overtredingen (`.unwrap`, `#[allow]`, `HashMap`/`HashSet`) en 64 `.add_space(` aanroepen in `src/`, opsplitsing van de 4 te grote testbestanden zodat `mypka-cli.exe esloc` 0 overtredingen meldt, `validate_invariants(&self)` + Undo/Redo roundtrip en de uitgebreide `tests/architecture_guard_tests.rs` (`TC-KRX-GRD-01`..`07`).
1. **Mijlpaal 1 (`v0.2.0` — De Volledig Werkende End-to-End Motor voor EBG Het Baken):**
   - `WP-1.1`: **`TC-KRX-038`** — Live Stap 2 Audio-Zone Scan, 10s A/B Audio-Preview & Twee-Zone DSP Restauratie Worker (`<id>_sermon.mp4` + `<id>_podcast.mp3`).
   - `WP-1.2`: **`TC-KRX-039`** — Live `whisper-cli` Transcriptie & Lokale Ollama (`qwen3.5:9b` / `gemma4`) Uitlijn-Worker.
   - `WP-1.3`: **`TC-KRX-040`** — Live 9:16 Short `.mp4` Render & YouTube Short Publicatie Worker na Controle 3.
2. **Mijlpaal 2 (`v0.3.0` — Studio UX, `egui-macview v0.6.9` & Crash-Resilience):**
   - `WP-2.1`: **`TC-KRX-041`** — Integratie `MacDatePicker`, `MacPlayerView` en `MacDisclosureGroup`.
   - `WP-2.2`: **`TC-KRX-042`** — Crash-Safe Workspace Checkpointing, Atomaire Bestands-Writes & Subprocess Cancel/Watchdog.
3. **Mijlpaal 3 (`v0.9.0` — Multi-Church Onboarding & Visuele Calibratie):**
   - `WP-3.1`: **`TC-KRX-043`** — Visuele Splitscreen- & 1-Camera Calibratie-Wizard (`rfd`).
   - `WP-3.2`: **`TC-KRX-044`** — Data-Gedreven `i18n` (`NL/EN/DE/ES`) & First-Run Tool Preflight Wizard (`rfd`).
4. **Mijlpaal 4 (`v1.0.0` — Commercial GA: Omni-Channel Syndicatie & Storage Hygiene):**
   - `WP-4.1`: **`TC-KRX-045`** — Live Cloudflare R2/S3 Podcast Uploader (`rusty-s3`, `quick-xml`) & Meta/TikTok Reels OAuth Publicatie.
   - `WP-4.2`: **`TC-KRX-046`** — Automatische Schijfruimte-Beheerder (`StorageLifecyclePolicy`).

---

## 6. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 1 — `WP-1.1 / TC-KRX-038`

### 6.1 Functionele & Technische Eisen (`REQ-KRX-038-01` .. `REQ-KRX-038-06`)

1. **`REQ-KRX-038-01` (Live Stap 2 `ffmpeg astats` Luidheidsscan binnen `[in_point_sec, out_point_sec]`):**
   - `AudioRestorationWorker::build_astats_scan_args(input_video, in_point_sec, out_point_sec)` genereert getypeerde FFmpeg CLI-argumenten (`-v info -ss <in> -to <out> -i <video> -vn -af astats=metadata=1:reset=1,ametadata=print:key=lavfi.astats.Overall.RMS_level -f null -`) en weigert ongeldige grenzen (`!in.is_finite() || !out.is_finite() || in < 0.0 || out <= in`) met `KeryxError::Validation`.
   - `AudioRestorationWorker::scan_and_detect_zones` voert de scan uit via `ProcessFfmpegRunner`, parseert de RMS-tijdreeks (`parse_astats_rms_log`), corrigeert de relatieve tijdstempels met `+ in_point_sec`, en berekent via `AudioZoneDetector::detect_zones` de gedetecteerde zones (`ClosedMic` / `OpenMic`), `zone_split_sec`, `closed_mic_lufs` en `open_mic_lufs`.
2. **`REQ-KRX-038-02` (10s A/B Audio-Preview Extractie: Origineel vs. Twee-Zone Hersteld + `hound` Verificatie):**
   - Rond `zone_split_sec` wordt een venster `[preview_start, preview_end]` bepaald van maximaal `10.0s` (`[split - 5.0s, split + 5.0s]`, geclamped binnen `[in_point_sec, out_point_sec]`).
   - De worker genereert twee 16-bit PCM `.wav`-bestanden in de tijdelijke audiomap:
     1. **Preview A (Origineel):** `<temp_audio_dir>/<video_id>_preview_a_raw.wav` (onbewerkte audio in `[preview_start, preview_end]`).
     2. **Preview B (Twee-Zone Hersteld):** `<temp_audio_dir>/<video_id>_preview_b_restored.wav` (met de twee-zone `AudioZoneDetector::build_ffmpeg_audio_filter`-keten verschoven naar het lokale 10s-venster: vaste lineaire gain eerst voor Zone A en Zone B, highpass/lowpass/EQ, 0.4s cosinus-crossfade op het lokale overgangspunt, en `0% dynaudnorm`).
   - Via de COTS-crate **`hound`** verifieert de worker (en de COTS-test) dat beide gegenereerde `.wav`-bestanden valide PCM-headers en $> 0$ samples bevatten, en dat in Preview B de RMS-amplitude van de zachte `ClosedMic`-helft daadwerkelijk omhoog is gebracht richting het niveau van de `OpenMic`-helft.
3. **`REQ-KRX-038-03` (In-App 10s A/B Audio-Preview Playback via `rodio`):**
   - `StepAudioZones` biedt directe in-app weergaveknoppen (`"Beluister A: Origineel (10s)"`, `"Beluister B: Hersteld (10s)"`, `"Stop Audio-Preview"`) aangestuurd via `rodio::OutputStream` en `rodio::Sink` (met een veilige non-panicking fallback-statusmelding op headless CI-machines zonder fysiek audio-outputdevice).
4. **`REQ-KRX-038-04` (Controle 1 Gate-Invariant & Atomaire Twee-Zone Render naar `_sermon.mp4` + `_podcast.mp3`):**
   - Zolang `gate1_approved == false`, weigert `AudioRestorationWorker::render_restored_sermon_and_podcast` elke uitvoering met `KeryxError::GateNotApproved { gate_number: 1, .. }`.
   - Na goedkeuring van **Controle 1 (`gate1_approved == true`)** bouwt en draait de worker de volledige twee-zone restauratie- en redactie-render over `[in_point_sec, out_point_sec]` (inclusief alle Stap 1 `SpliceCut` en `MuteAudio` redacties uit `RedactionPlan`):
     - Schrijft eerst naar `<temp_clips_dir>/<video_id>_sermon.tmp.mp4` en hernoemt pas na `exit code 0` en bestandsgrootte $> 0$ atomair naar `<temp_clips_dir>/<video_id>_sermon.mp4`.
     - Extraheert en encodeert vanuit dezelfde gerestaureerde audiostroom atomair `<output_podcast_dir>/<video_id>_podcast.tmp.mp3` $\rightarrow$ `<output_podcast_dir>/<video_id>_podcast.mp3`.
5. **`REQ-KRX-038-05` (Automatische Invalidering van Controle 1 bij Wijzigingen):**
   - Elke mutatie aan `in_point_sec`, `out_point_sec`, `redactions` (in Stap 1) of `zone_split_sec` (in Stap 2) zet `step_audio.gate1_approved = false` en wist `restored_sermon_mp4_path` / `restored_podcast_mp3_path`, zodat nooit een verouderde render onder een eerder goedgekeurde Controle 1 kan doorstromen naar Stap 3.
6. **`REQ-KRX-038-06` (Non-Blocking UI Worker & `validate_invariants(&self)`):**
   - Alle `ffmpeg`-scans, 10s A/B preview-extracties en volledige MP4/MP3-renders draaien buiten de UI-thread via `mpsc::Receiver`-kanalen; `StepAudioZones::validate_invariants(&self)` controleert dat `restored_sermon_mp4_path` en `restored_podcast_mp3_path` nooit gezet zijn wanneer `gate1_approved == false`.

### 6.2 Combinatorische Toestandsmatrix (`WP-1.1 / TC-KRX-038`)

| Scenario ID | Input `[in_point, out_point]` | Redacties (`SpliceCut` / `MuteAudio`) | `gate1_approved` | Actie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SC-038-01`** | Ongeldig (`in >= out`, `< 0` of `NaN`) | Geen | `false` | `build_astats_scan_args` / `scan_and_detect_zones` | Geweigerd met `Err(KeryxError::Validation)` vóór processtart. |
| **`SC-038-02`** | Geldig (`[0.0, 20.0]`) met tweezone-audio (`-44 dBFS` $\rightarrow$ `-22 dBFS` op `10.0s`) | Geen | `false` | Live Stap 2 `scan_and_detect_zones` | Detecteert exact 2 zones (`ClosedMic` `0..10s`, `OpenMic` `10..20s`), zet `zone_split_sec ≈ 10.0s`, `gate1_approved` blijft `false`. |
| **`SC-038-03`** | Geldig (`[0.0, 20.0]`, `split = 10.0s`) | Geen | `false` | `generate_ab_preview_wavs` (`[5.0s, 15.0s]`) | Schrijft `_preview_a_raw.wav` en `_preview_b_restored.wav`; `hound` bevestigt dat in Preview B de `ClosedMic`-helft (`5..10s`) met vaste gain is versterkt en `0% dynaudnorm` in de filterketen zit. |
| **`SC-038-04`** | Geldig (`[0.0, 20.0]`) | Geen of Geldig | **`false`** | `render_restored_sermon_and_podcast` | **Geweigerd** met `Err(KeryxError::GateNotApproved { gate_number: 1, .. })`; geen enkel `.mp4` of `.mp3` bestand aangemaakt. |
| **`SC-038-05`** | Geldig (`[0.0, 20.0]`) | `MuteAudio [2.0, 4.0]` + `SpliceCut [14.0, 16.0]` | **`true`** | `render_restored_sermon_and_podcast` | Atomair gerenderd via `.tmp` naar `<id>_sermon.mp4` (netto duur `18.0s`) en `<id>_podcast.mp3`; paden gekoppeld aan `StepAudioZones` en `StepIngestCut`. |
| **`SC-038-06`** | Geldig, reeds gerenderd | Wijziging van `in_point`, `out_point`, `redactions` of `zone_split_sec` | Was `true` $\rightarrow$ wordt **`false`** | Mutatie in Stap 1 of Stap 2 | `gate1_approved` wordt direct `false`, `restored_sermon_mp4_path` en `restored_podcast_mp3_path` worden gewist, `validate_invariants()` slaagt. |

### 6.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-1.1 / TC-KRX-038`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `COTS-M1` (`rodio = 0.20`, `hound = 3.5` in `Cargo.toml`) | §3.1 | `Cargo.toml` | `tests/keryx_audio_restoration_worker_tests.rs` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-038-01` (Live `ffmpeg astats` scan & 2-zone detectie op `[in, out]`) | §4 `TC-KRX-038`, §6.1.1 | `src/services/audio_restoration_worker.rs` | `test_tc_krx_038_live_astats_zone_scan_and_ab_preview_hound_verification` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-038-02` (10s A/B Preview WAV-extractie + `hound` RMS-verificatie + `0% dynaudnorm`) | §4 `TC-KRX-038`, §6.1.2 | `src/services/audio_preview_player.rs` | `test_tc_krx_038_live_astats_zone_scan_and_ab_preview_hound_verification` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-038-03` (In-app `rodio` A/B playback met headless-veilige fallback) | §3.1, §6.1.3 | `src/services/audio_preview_player.rs`, `src/ui/step_audio_zones.rs` | `test_tc_krx_038_ui_step2_worker_gate1_invalidation_and_playback` | Geïmplementeerd & 100% GREEN |
| 5 | `REQ-KRX-038-04` (Controle 1 gate-blokkade & atomaire `.tmp` render naar `_sermon.mp4` + `_podcast.mp3` incl. redacties) | §4 `TC-KRX-038`, §6.1.4 | `src/services/audio_restoration_worker.rs` | `test_tc_krx_038_gate1_enforced_atomic_sermon_mp4_and_podcast_mp3_render` | Geïmplementeerd & 100% GREEN |
| 6 | `REQ-KRX-038-05` (Automatische Controle 1 & render-invalidering bij wijziging van trim, redactie of split) | §4 `TC-KRX-038`, §6.1.5 | `src/ui/step_audio_zones.rs`, `src/ui/studio_shell.rs`, `src/ui/audio_zones_worker_ui.rs` | `test_tc_krx_038_ui_step2_worker_gate1_invalidation_and_playback` | Geïmplementeerd & 100% GREEN |
| 7 | `REQ-KRX-038-06` (`StepAudioZones::validate_invariants(&self)` + `< 300` eSLOC + `0` `.add_space(`) | §6.1.6, `SPEC-002` | `src/ui/step_audio_zones.rs`, `src/ui/audio_zones_worker_ui.rs` | `tests/architecture_guard_tests.rs` & `tests/keryx_audio_restoration_worker_tests.rs` | Geïmplementeerd & 100% GREEN |

---

## 7. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 1 — `WP-1.2 / TC-KRX-039`

### 7.1 Functionele & Technische Eisen (`REQ-KRX-039-01` .. `REQ-KRX-039-06`)

1. **`REQ-KRX-039-01` (Getypeerde `whisper-cli` Subprocess Runner & Atomaire Transcript-Archivering):**
   - `WhisperTranscriptService::build_whisper_cli_args(audio_or_video_path, output_prefix, config)` bouwt deterministische, shell-vrije CLI-argumenten voor `whisper-cli` (`-m <model>`, `-l <language>`, `-bs <beam_size>`, `-ojf` voor volledige JSON inclusief woord-timestamps indien `word_timestamps == true`, `-of <output_prefix>`, `-f <input>`) en weigert een leeg of niet-bestaand mediapad met `KeryxError::Validation`.
   - `WhisperTranscriptService::run_whisper_cli_and_archive(whisper_bin, media_path, video_id, config, archive_dir)` voert `whisper-cli` uit (met `CREATE_NO_WINDOW` op Windows), parseert de gegenereerde JSON via `parse_transcript_json`, valideert dat `segments` niet leeg is, en schrijft het genormaliseerde JSON-transcript atomair via `<archive_dir>/<video_id>_transcript.tmp.json` $\rightarrow$ `<archive_dir>/<video_id>_transcript.json`.
2. **`REQ-KRX-039-02` (Live `OllamaClient` HTTP-Transport `/api/generate` met Automatische `qwen3.5:9b` $\rightarrow$ `gemma4:latest` Fallback):**
   - `OllamaClient` accepteert een `Arc<dyn HttpTransport>` (standaard `UreqTransport`) en roept `POST <endpoint_url>/api/generate` aan met `OllamaProtocolBuilder::build_generate_payload`.
   - De Ollama HTTP-envelope (`{"model": "...", "response": "<inner_json>", "done": true}`) wordt geparseerd en bij HTTP-fout, netwerkfout of ongeldige JSON-structuur van `primary_model` (`qwen3.5:9b`) schakelt `execute_with_fallback` deterministisch over naar `fallback_model` (`gemma4:latest`).
3. **`REQ-KRX-039-03` (Redactie-Bewuste Preek-Uitlijning, Q&A-Scheiding & Nul-AI-Slop Markdown):**
   - Vóórdat een transcript naar `OllamaClient` of `SpokenSermonFormatter` gaat, past de uitlijn-worker verplicht `RedactionPlan::redact_and_rebase_transcript` toe op alle Stap 1 `SpliceCut` en `MuteAudio` intervallen, zodat **geen enkel gecensureerd woord** ooit naar de LLM-prompt, de *Gesproken Preektekst (`.md`)*, de Q&A-tabel of de YouTube-beschrijving lekt.
   - Het uitgelijnde resultaat produceert via `SpokenSermonFormatter::format_markdown` de schone *Gesproken Preektekst (`.md`)* (zonder `"DEEL 1:"` of AI-disclaimers, met fonetische correcties en expliciet gescheiden `**Vraag (...):**` / `**Antwoord (...):**` blokken) en schrijft deze atomair via `.tmp` naar `<archive_transcripts_dir>/<video_id>_spoken_sermon.md`.
4. **`REQ-KRX-039-04` (Verankerde YouTube Metadata, Tag-Budget $\le 500$ & 100% Vergrendelde Kerk-Footer):**
   - De worker werkt `StepTextMetadata` bij met de uitgelijnde titel, samenvatting, hoofdstukken (`chapters`), Q&A-paren (`qa_pairs`) en tags die verplicht door `MetadataBuilder::fit_tags_to_budget(&tags, max_tags_total_chars)` zijn begrensd ($\le 500$ tekens).
   - `StepTextMetadata::locked_church_footer` blijft **100% onwijzigbaar** verankerd vanuit `church_profile.json` (`https://www.ebghetbaken.nl`, `evangelische baptistengemeente`); elke poging in LLM-output om een eigen kerk-footer of afwijkende URL in `summary` te smokkelen wordt door `MetadataBuilder::sanitize_summary` gestript.
5. **`REQ-KRX-039-05` (Automatische Invalidering van Controle 2 bij Her-Uitlijning of Tekstwijziging):**
   - Elke nieuwe Whisper-transcriptie of Ollama-uitlijning zet `step_text.gate2_approved = false` en `step_text.youtube_updated = false`, zodat gewijzigde tekst of metadata altijd opnieuw door een mens bij **Controle 2** moet worden goedgekeurd vóór YouTube- of Podcast-publicatie.
6. **`REQ-KRX-039-06` (Non-Blocking Stap 1/3 Worker & `StepTextMetadata::validate_invariants(&self)`):**
   - Alle `whisper-cli` en `OllamaClient` taken draaien buiten de UI-thread via `mpsc::Receiver`; `StepTextMetadata::validate_invariants(&self)` verifieert dat `!is_over_tag_budget()`, dat `locked_church_footer` altijd `www.ebghetbaken.nl` bevat, en dat geen enkel hoofdstuk of Q&A-item leeg is.

### 7.2 Combinatorische Toestandsmatrix (`WP-1.2 / TC-KRX-039`)

| Scenario ID | Media / Transcript Status | Ollama Primary (`qwen3.5:9b`) | Fallback (`gemma4:latest`) | Redacties (`SpliceCut` / `MuteAudio`) | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SC-039-01`** | Ontbrekend mediapad of `whisper-cli` exit $\ne 0$ | N.v.t. | N.v.t. | Geen | Geweigerd met `Err(KeryxError::Validation)` zonder achtergebleven `.tmp.json` bestand. |
| **`SC-039-02`** | Geldig audiobestand + `whisper-cli` produceert JSON met 0-ID's | N.v.t. | N.v.t. | Geen | `run_whisper_cli_and_archive` normaliseert segment-ID's (`1..=N`) en schrijft atomair `<id>_transcript.json` naar `Archive/Transcripts`. |
| **`SC-039-03`** | Transcript met gecensureerde naam (`"Jan Jansen"` in `[20..30s]`) | HTTP 200 OK (met poging tot foute footer `"Broedergemeente"` en $>500$ chars aan tags) | Niet nodig | `MuteAudio [20..30s]` | `"Jan Jansen"` komt **niet** voor in de Ollama-prompt of `.md`; foute footer wordt gestript; tags worden begrensd op $\le 500$ tekens; `locked_church_footer` blijft intact (`ebghetbaken.nl`). |
| **`SC-039-04`** | Geldig transcript | HTTP 500 / OOM of ongeldige JSON | HTTP 200 OK met valide `SermonAlignmentEnvelope` | Geen | `OllamaClient` schakelt automatisch over van `qwen3.5:9b` naar `gemma4:latest`, schrijft `<id>_spoken_sermon.md` atomair weg en vult `StepTextMetadata`. |
| **`SC-039-05`** | Geldig transcript | HTTP 500 | HTTP 503 | Geen | Geeft getypeerde `Err(KeryxError::Validation)` terug; UI toont Nederlandse fout-toast en behoudt bestaande `StepTextMetadata` zonder crash. |
| **`SC-039-06`** | `gate2_approved` was `true` | HTTP 200 OK (nieuwe uitlijning) | Niet nodig | Geen | `gate2_approved` en `youtube_updated` worden direct gereset naar `false`; `validate_invariants()` slaagt 100%. |

### 7.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-1.2 / TC-KRX-039`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-039-01` (`whisper-cli` runner + atomaire `.tmp.json` $\rightarrow$ `_transcript.json` archivering) | §4 `TC-KRX-039`, §7.1.1 | `src/services/whisper_runner.rs` | `test_tc_krx_039_whisper_cli_runner_and_atomic_transcript_archive` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-039-02` (Live `OllamaClient` `/api/generate` over `HttpTransport` + `qwen3.5:9b` $\rightarrow$ `gemma4:latest` fallback) | §4 `TC-KRX-039`, §7.1.2 | `src/services/ollama_client.rs` | `test_tc_krx_039_ollama_http_alignment_fallback_and_redaction_shield` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-039-03` (Redactie-schild vóór LLM + schone `.md` + Q&A scheiding + atomaire `_spoken_sermon.md`) | §4 `TC-KRX-039`, §7.1.3 | `src/services/transcript_align_worker.rs` | `test_tc_krx_039_ollama_http_alignment_fallback_and_redaction_shield` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-039-04` (Tag-budget $\le 500$ + onwijzigbare `locked_church_footer` + strip foute LLM-footer) | §4 `TC-KRX-002`/`003`/`039`, §7.1.4 | `src/services/transcript_align_worker.rs` | `test_tc_krx_039_ollama_http_alignment_fallback_and_redaction_shield` | Geïmplementeerd & 100% GREEN |
| 5 | `REQ-KRX-039-05` (Automatische Controle 2 reset bij nieuwe uitlijning + UI worker integratie) | §7.1.5 | `src/ui/step_text_metadata.rs`, `src/ui/text_alignment_worker_ui.rs` | `test_tc_krx_039_ui_step3_alignment_worker_and_gate2_reset` | Geïmplementeerd & 100% GREEN |
| 6 | `REQ-KRX-039-06` (`StepTextMetadata::validate_invariants(&self)` + `< 300` eSLOC + `0` `.add_space(`) | §7.1.6, `SPEC-002` | `src/ui/step_text_metadata.rs`, `src/ui/text_alignment_worker_ui.rs` | `tests/architecture_guard_tests.rs` & `tests/keryx_whisper_and_ollama_worker_tests.rs` | Geïmplementeerd & 100% GREEN |

---

## 8. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 1 — `WP-1.3 / TC-KRX-040`

### 8.1 Functionele & Technische Eisen (`REQ-KRX-040-01` .. `REQ-KRX-040-06`)

1. **`REQ-KRX-040-01` (Controle 3 Gate-Blokkade & 30–90s Duur-/Preview-Invariant):**
   - `ShortsRenderWorker::render_approved_short_mp4` weigert elke uitvoering met `KeryxError::GateNotApproved { gate: "Controle 3 (Shorts & Socials)", .. }` zolang:
     1. `gate3_approved == false`, óf
     2. `preview_frame_path` ontbreekt of niet als echt bestand op schijf bestaat (`!Path::is_file`), óf
     3. de netto duur (`end_sec - start_sec`) niet publiceerbaar is volgens `ShortDurationFitness::evaluate(dur, &constraints).is_publishable()` (`< 30.0s` of `> 90.0s`).
2. **`REQ-KRX-040-02` (9:16 Stack-Video Compositor over Volledige Fragmentduur met Audio & SAR 1:1 / DAR 9:16):**
   - `ShortsCompositor::build_single_input_video_filter_complex(profile, output_label, camera_crop_x_pct, duration_sec)` genereert de 4-laags `1080×1920` stack-filtergraaf (`color=c=<hex>:s=1080x1920:d=<duration>[bg]`, gecentreerd logo, dia, 2× spreker-camera met `camera_crop_x_pct` en `,setsar=1:1,setdar=9/16[<out>]`).
   - De FFmpeg render-opdracht neemt verplicht zowel de samengestelde 9:16 videostroom (`-map [out]`) als de audiostroom (`-map 0:a`) mee, met `-c:v libx264 -crf <video_crf> -c:a aac -b:a <audio_bitrate_kbps>k -movflags +faststart`.
3. **`REQ-KRX-040-03` (Atomaire `.tmp.mp4` Render & Companion `.srt` Export per Highlight-Slot `1..=3`):**
   - Voor het actieve (en door Controle 3 goedgekeurde) highlight-slot (`slot_idx` `0..3`, weergegeven als `1..=3`) schrijft de worker eerst naar `<output_shorts_dir>/<video_id>_short_<slot_num>.tmp.mp4` en hernoemt pas na `exit code 0` en bestandsgrootte $> 0$ atomair naar `<output_shorts_dir>/<video_id>_short_<slot_num>.mp4`.
   - Tegelijk schrijft de worker de woord-getimede `srt_lines` van het slot atomair weg naar `<output_shorts_dir>/<video_id>_short_<slot_num>.srt` in valide SubRip-formaat.
4. **`REQ-KRX-040-04` (Controle 3 Gated Resumable YouTube Short Upload, Standaard `private`):**
   - `ShortsRenderWorker::upload_rendered_short_to_youtube` weigert elke upload zolang `gate3_approved == false` of het gerenderde `<video_id>_short_<slot_num>.mp4`-bestand nog niet op schijf bestaat.
   - Bij upload voegt de worker automatisch `#Shorts` toe aan de titel (indien nog niet aanwezig), gebruikt `YouTubeApiConfig::resolve_upload_privacy` (standaard `private`, weigert `public` tenzij expliciet geconfigureerd), en uploadt het `.mp4`-bestand via `YouTubeApi::upload_video_resumable`.
5. **`REQ-KRX-040-05` (Automatische Invalidering van Gerenderde Short bij Wijziging van Range, Preview of Camera Focus):**
   - Elke wijziging aan `short_start_sec`, `short_end_sec`, `camera_crop_x_pct` of het opnieuw genereren van het preview-frame trekt `gate3_approved` in én wist `rendered_short_mp4_path`, `rendered_short_srt_path` en `uploaded_youtube_short_id` op zowel `StepShortsStudio` als het actieve `ShortHighlightSlot`.
6. **`REQ-KRX-040-06` (Non-Blocking Stap 4 Render/Upload Worker & `StepShortsStudio::validate_invariants(&self)`):**
   - De Stap 4 UI biedt na goedkeuring van **Controle 3** de actieknoppen `"Render 9:16 Short (.mp4 + .srt)"` en `"Upload Short naar YouTube (standaard privé)"` die buiten de UI-thread draaien; `StepShortsStudio::validate_invariants(&self)` verifieert dat `rendered_short_mp4_path` en `uploaded_youtube_short_id` nooit gezet zijn wanneer `gate3_approved == false`.

### 8.2 Combinatorische Toestandsmatrix (`WP-1.3 / TC-KRX-040`)

| Scenario ID | Fragmentduur | Preview PNG op Schijf | `gate3_approved` | Actie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SC-040-01`** | Geldig (`45.0s`) | Ontbreekt of bestaat niet | `false` of `true` | `render_approved_short_mp4` | Geweigerd met `Err(KeryxError::GateNotApproved)`; geen `.mp4` of `.srt` aangemaakt. |
| **`SC-040-02`** | Ongeldig (`18.0s < 30s` of `95.0s > 90s`) | Bestaat op schijf | `false` | `approve_gate3` / `render_approved_short_mp4` | `can_approve_gate3()` is `false`; render wordt geweigerd met `Err(KeryxError::GateNotApproved)`. |
| **`SC-040-03`** | Geldig (`30.0s..=90.0s`) | Bestaat op schijf | **`false`** | `render_approved_short_mp4` | Geweigerd met `Err(KeryxError::GateNotApproved)` omdat Controle 3 niet door een mens is bevestigd. |
| **`SC-040-04`** | Geldig (`30.0s..=90.0s`) | Bestaat op schijf | **`true`** | `render_approved_short_mp4` | Atomair gerenderd via `.tmp.mp4` naar `<id>_short_1.mp4` (`1080×1920`, `SAR 1:1`, `DAR 9:16`, met audio) + `<id>_short_1.srt`. |
| **`SC-040-05`** | Geldig & gerenderd (`_short_1.mp4` bestaat) | Bestaat op schijf | **`true`** | `upload_rendered_short_to_youtube` | Resumable upload naar YouTube Data API v3 (`privacyStatus = "private"`, titel bevat `#Shorts`), retourneert nieuwe YouTube Short video-ID. |
| **`SC-040-06`** | Geldig, gerenderd & geüpload | Wijziging van `camera_crop_x_pct` of `[start, end]` | Was `true` $\rightarrow$ wordt **`false`** | Mutatie in Stap 4 | `gate3_approved` wordt `false`, `rendered_short_mp4_path` en `uploaded_youtube_short_id` worden gewist, `validate_invariants()` slaagt. |

### 8.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-1.3 / TC-KRX-040`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-040-01` (Controle 3 gate-, preview- & 30–90s duur-blokkade vóór render) | §4 `TC-KRX-007`/`040`, §8.1.1 | `src/services/shorts_render_worker.rs` | `test_tc_krx_040_gate3_enforced_atomic_9x16_short_mp4_and_srt_render` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-040-02` (9:16 `1080×1920` stack-video filter met duur, audio, `setsar=1:1,setdar=9/16` & `+faststart`) | §4 `TC-KRX-006`/`040`, §8.1.2 | `src/domain/shorts_compositor.rs`, `src/services/shorts_render_worker.rs` | `test_tc_krx_040_gate3_enforced_atomic_9x16_short_mp4_and_srt_render` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-040-03` (Atomaire `.tmp.mp4` $\rightarrow$ `<id>_short_<slot>.mp4` + `<id>_short_<slot>.srt` export) | §4 `TC-KRX-040`, §8.1.3 | `src/services/shorts_render_worker.rs` | `test_tc_krx_040_gate3_enforced_atomic_9x16_short_mp4_and_srt_render` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-040-04` (Controle 3 gated resumable YouTube Short upload, standaard `private` + `#Shorts`) | §4 `TC-KRX-037`/`040`, §8.1.4 | `src/services/shorts_render_worker.rs` | `test_tc_krx_040_resumable_youtube_short_upload_and_ui_invalidation` | Geïmplementeerd & 100% GREEN |
| 5 | `REQ-KRX-040-05` (Automatische Controle 3 & render-invalidering bij wijziging van focus of range) | §8.1.5 | `src/ui/shorts_highlights.rs`, `src/ui/shorts_render_worker_ui.rs` | `test_tc_krx_040_resumable_youtube_short_upload_and_ui_invalidation` | Geïmplementeerd & 100% GREEN |
| 6 | `REQ-KRX-040-06` (`StepShortsStudio::validate_invariants(&self)` + `< 300` eSLOC + `0` `.add_space(`) | §8.1.6, `SPEC-002` | `src/ui/inspector_panel.rs`, `src/ui/shorts_render_worker_ui.rs` | `tests/architecture_guard_tests.rs` & `tests/keryx_shorts_render_worker_tests.rs` | Geïmplementeerd & 100% GREEN |

---

## 9. Gedetailleerde Specificatie & Verankeringsmatrix — `WP-WASM / TC-KRX-047`: Volwaardige WebAssembly (`wasm32-unknown-unknown`) Build, Lokale `whisper-server` (`Optie A`) & GitHub Pages Pipeline

### 9.1 Functionele & Technische Eisen (`REQ-KRX-047-01` .. `REQ-KRX-047-06`)

1. **`REQ-KRX-047-01` (Optie A — Lokale `whisper-server` HTTP Client op `http://127.0.0.1:8080/inference` over `HttpTransport`):**
   - `WhisperConfig` in `config/keryx_config.json` krijgt een geconfigureerd `server_endpoint_url` (standaard `"http://127.0.0.1:8080"`).
   - `HttpBody` in `src/services/http_transport.rs` wordt uitgebreid met `MultipartWav { field_name: String, file_name: String, wav_bytes: Vec<u8>, form_fields: Vec<(String, String)> }` (of getypeerde multipart/form-data opbouw), zodat `WhisperTranscriptService::transcribe_via_server(transport, server_url, wav_bytes, config)` zowel op native Windows als in de browser (`wasm32`) via `POST <server_url>/inference` (`response_format="verbose_json"`, `temperature="0.0"`, `language="<lang>"`) rechtstreeks tegen een lokale `whisper-server.exe` (`whisper.cpp` HTTP server met `large-v3-turbo` op de lokale GPU) kan transcriberen en de ontvangen woord-getimede JSON via `parse_transcript_json` normaliseert.
2. **`REQ-KRX-047-02` (Pure-Rust PCM Twee-Zone Audio-Scanner & DSP Restauratie Engine voor `wasm32` én Native via `hound`):**
   - Zodat twee-zone audio-analyse, 10s A/B preview-generatie en pastorale audio-redactie (`SpliceCut` / `MuteAudio`) ook in een browser (`wasm32-unknown-unknown`, waar geen `ffmpeg.exe` subprocess kan worden gestart) **100% echt en ongemankeerd** werken, biedt `AudioRestorationWorker::scan_and_restore_pcm_wav_bytes(wav_bytes, in_point_sec, out_point_sec, redactions, config)`:
     1. Decodeert 16-bit PCM `.wav`-bytes in pure Rust via **`hound::WavReader::new(Cursor::new(wav_bytes))`**.
     2. Berekent per seconde de echte RMS-luidheid in dBFS en detecteert via `AudioZoneDetector::detect_zones` exact dezelfde `ClosedMic` en `OpenMic` zones en `zone_split_sec`.
     3. Past in pure Rust de vaste lineaire zone-gain (`10^(gain_db / 20)`), de `0.4s` cosinus-crossfade op `zone_split_sec`, en alle `MuteAudio` (sample $= 0$) en `SpliceCut` (sample-interval weggesneden) redacties toe, en codeert het gerestaureerde resultaat via **`hound::WavWriter`** terug naar valide 16-bit PCM `.wav`-bytes (`0% dynaudnorm`, met i16-saturatie tegen clipping).
3. **`REQ-KRX-047-03` (Pure-Rust 9:16 Splitscreen Stack Frame Compositor via `image` voor `wasm32` én Native):**
   - `ShortsCompositor::compose_9x16_stack_rgba_frame(source_rgba, src_w, src_h, profile, camera_crop_x_pct)` voert de volledige 4-laags `1080×1920` Splitscreen Stack-compositie (witte/geconfigureerde achtergrondcanvas, gecentreerd logo uit `burned_logo_rect`, geschaalde dia uit `slide_rect`, en 2× spreker-camera uit `camera_rect` op `camera_crop_x_pct`) 100% in pure Rust uit op een RGBA8-framebuffer via de COTS-crate **`image`**.
   - Hierdoor genereert Stap 4 in de browser (`wasm32`) zonder `ffmpeg.exe` subprocess een echt, pixel-exact `1080×1920` 9:16 preview-frame in `egui::TextureHandle` waarmee **Controle 3** volwaardig kan worden beoordeeld en goedgekeurd.
4. **`REQ-KRX-047-04` (Cross-Target `Cargo.toml` & Geverifieerde `cargo check --target wasm32-unknown-unknown` Compilatie met Exitcode 0):**
   - `Cargo.toml` scheidt OS-specifieke C/Win32-crates (`rusqlite`, `ureq`, `rodio`) onder `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` en voegt voor `[target.'cfg(target_arch = "wasm32")'.dependencies]` `wasm-bindgen`, `wasm-bindgen-futures`, `web-sys` en `getrandom = { version = "0.2", features = ["js"] }` toe.
   - OS-gebonden opslag- en subprocess-modules in `src/storage/` en `src/services/` zijn voorzien van zuivere `#[cfg(not(target_arch = "wasm32"))]` / `#[cfg(target_arch = "wasm32")]` grenzen zodat alle pure-Rust domein-, UI-, `hound` PCM DSP-, `image` 9:16 compositor- en `whisper-server` HTTP-modules op beide targets identiek compileren.
   - Zowel `cargo check --target wasm32-unknown-unknown` als `cargo clippy --all-targets -- -D warnings` (native) slagen voor 100% met exitcode `0` en `0` warnings.
5. **`REQ-KRX-047-05` (Dubbel `main.rs` Entrypoint + `index.html` + `Trunk.toml`):**
   - `src/main.rs` ondersteunt zowel native Windows (`eframe::run_native`) als WebAssembly (`#[cfg(target_arch = "wasm32")]` entrypoint op `<canvas id="keryx_canvas">`).
6. **`REQ-KRX-047-06` (GitHub Actions Workflow `.github/workflows/deploy-wasm-pages.yml`):**
   - Geautomatiseerde GitHub Actions pipeline die `wasm32-unknown-unknown` en `trunk` installeert, `trunk build --release` draait en de gebouwde WASM-distributie publiceert naar **GitHub Pages**.

### 9.2 Combinatorische Toestandsmatrix (`WP-WASM / TC-KRX-047`)

| Scenario ID | Onderdeel | Input / Conditie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-047-01`** | Optie A `whisper-server` HTTP (`REQ-KRX-047-01`) | 16 kHz `.wav` bytes $\rightarrow$ `POST http://127.0.0.1:8080/inference` (HTTP 200 met `verbose_json`) | Bouwt valide multipart request met `response_format=verbose_json`, parseert segmenten + woord-timestamps naar `WhisperTranscript` (`language = "nl"`, genormaliseerde ID's `1..=N`). |
| **`SC-047-02`** | Optie A `whisper-server` Foutafhandeling | `whisper-server` onbereikbaar of HTTP 500 | Retourneert getypeerde `Err(KeryxError::Validation)` met heldere Nederlandse melding dat `whisper-server` op `:8080` niet bereikbaar is. |
| **`SC-047-03`** | Pure-Rust `hound` PCM Twee-Zone DSP + Redactie (`REQ-KRX-047-02`) | 20s 16-bit PCM `.wav` in-memory (`0..10s` `-40 dBFS` `ClosedMic`, `10..20s` `-18 dBFS` `OpenMic`, `MuteAudio [2..4s]`, `SpliceCut [14..16s]`) | Detecteert split op `~10.0s`, versterkt Zone A met vaste lineaire gain, past 0.4s cosinus-crossfade toe, dempt `[2..4s]` naar `0`, knipt `[14..16s]` weg (netto duur `18.0s`), en levert valide `.wav`-bytes terug. |
| **`SC-047-04`** | Pure-Rust `image` 9:16 Splitscreen Stack Compositor (`REQ-KRX-047-03`) | `1920×1080` RGBA8 bronframe met onderscheidende kleuren in `burned_logo_rect`, `slide_rect` en `camera_rect` (`focus = 84%`) | Componeert exact een `1080×1920` RGBA8 buffer met witte achtergrond, gecentreerd logo bovenaan, dia in het midden en 2× spreker-camera onderaan. |
| **`SC-047-05`** | Cross-Target `wasm32-unknown-unknown` & GitHub Pages (`REQ-KRX-047-04`..`06`) | Echte uitvoering van `cargo check --target wasm32-unknown-unknown` + validatie van `index.html`, `Trunk.toml` en `.github/workflows/deploy-wasm-pages.yml` | `cargo check --target wasm32-unknown-unknown` eindigt met exitcode `0` en `0` errors; `index.html` bevat `<canvas id="keryx_canvas">`; GitHub Actions workflow bouwt en deployt naar GitHub Pages. |

### 9.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-WASM / TC-KRX-047`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-047-01` (Optie A: `WhisperTranscriptService::transcribe_via_server` op `http://127.0.0.1:8080/inference` over `HttpTransport`) | §9.1.1 | `src/services/whisper_runner.rs`, `src/services/http_transport.rs` | `test_tc_krx_047_optie_a_whisper_server_http_inference_and_error_handling` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-047-02` (Pure-Rust `hound` PCM twee-zone scanner, vaste gain, cosinus-crossfade & `SpliceCut`/`MuteAudio` DSP engine) | §9.1.2 | `src/services/pcm_dsp_engine.rs` | `test_tc_krx_047_pure_rust_pcm_two_zone_dsp_and_redaction_engine` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-047-03` (Pure-Rust `image` `1080×1920` 9:16 Splitscreen Stack RGBA frame compositor) | §9.1.3 | `src/domain/shorts_compositor.rs` | `test_tc_krx_047_pure_rust_9x16_splitscreen_stack_rgba_compositor` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-047-04` (`Cargo.toml` target-split & geverifieerde `cargo check --target wasm32-unknown-unknown` exitcode 0) | §9.1.4 | `Cargo.toml`, `src/main.rs`, `src/storage/mod.rs`, `src/services/mod.rs` | `test_tc_krx_047_wasm_target_assets_and_github_pages_workflow` & `test_tc_krx_041_wasm32_target_cross_compile_and_studio_snapshot_undo_redo` | Geïmplementeerd & 100% GREEN |
| 5 | `REQ-KRX-047-05` & `06` (`src/main.rs` web entrypoint, `index.html`, `Trunk.toml`, `.github/workflows/deploy-wasm-pages.yml`) | §9.1.5, §9.1.6 | `src/main.rs`, `index.html`, `Trunk.toml`, `.github/workflows/deploy-wasm-pages.yml` | `test_tc_krx_047_wasm_target_assets_and_github_pages_workflow` | Geïmplementeerd & 100% GREEN |

---

## 10. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 2 — `WP-2.1 / TC-KRX-041`: Integratie `egui-macview v0.8.1` Studio Controls (`MacDatePicker`, `MacPlayerView`, `MacDisclosureGroup`) & Content-Aware `StudioSnapshot` Undo/Redo

### 10.1 Functionele & Technische Eisen (`REQ-KRX-041-01` .. `REQ-KRX-041-06`)

1. **`REQ-KRX-041-01` (Per-Slot `MacDatePicker` & Bidirectionele ISO-8601 Parser/Formatter voor `1..=3` Shorts in Stap 4):**
   - Zowel `StepShortsStudio` als elke `ShortHighlightSlot` (`1..=3`) bewaart een eigen `scheduled_date: MacDate` en `schedule_mode_idx: usize` (standaard slot 1: `2026-11-02 19:00:00` $\leftrightarrow$ `"2026-11-02T19:00:00Z"`), zodat bij wisselen tussen Short 1, Short 2 en Short 3 (`select_highlight_slot(idx)`) elk Short-moment zijn eigen onafhankelijke publicatiedatum en tijdstip behoudt.
   - Wanneer in Stap 4 de publicatiemodus op `"Inplannen"` (`schedule_mode_idx == 1`) staat, vervangt `MacDatePicker::new().date(&mut step.scheduled_date).style(MacDatePickerStyle::TextFieldAndStepper).elements(MacDatePickerElementFlags::DateAndTime).theme(theme)` (plus een uitklapbare `ClockAndCalendar`-weergave) het rauwe tekstinvoerveld.
   - `format_mac_date_iso8601(date: MacDate) -> String` en `parse_iso8601_to_mac_date(iso: &str) -> Result<MacDate, KeryxError>` verzorgen een 100% deterministische, bidirectionele conversie tussen `MacDate` en RFC-3339 / ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`), inclusief strikte kalendervalidatie (`month` in `1..=12`, `day` in `1..=date.days_in_month()`, schrikkeljaarcontrole, `hour < 24`, `minute < 60`, `second < 60`) waarbij ongeldige kalenderdata zoals `"2026-02-30T19:00:00Z"` direct met `Err(KeryxError::Validation)` worden geweigerd.
2. **`REQ-KRX-041-02` (`MacPlayerView` AVKit Transport-Controls, Live Play-Loop `advance_playback(dt_sec)` & Teleprompter Sync in Stap 1 & Stap 4):**
   - **Stap 1 (`StepIngestCut`):** Onder het 16:9 playhead-videovoorbeeld in `src/ui/video_library_panel.rs` wordt een `MacPlayerView` (`MacPlayerControlsStyle::Inline`) getoond die bidirectioneel gekoppeld is aan `step.is_playing_preview: bool`, `playhead_progress = playhead_sec / duration_sec.max(1.0)`, `step.player_volume: f32`, `step.player_muted: bool`, en `step.player_rate: f32` (`0.5x..=2.0x`).
   - **Live Play-Loop & Teleprompter Sync (`StepIngestCut::advance_playback(&mut self, dt_sec: f64)`):** Zolang `is_playing_preview == true`, verhoogt `advance_playback(dt_sec)` de `playhead_sec` met `dt_sec * (player_rate as f64)`, synchroniseert `active_playhead_segment` automatisch met de preekzin waar de playhead zich bevindt (live teleprompter-highlighting), en pauzeert automatisch (`is_playing_preview = false`) zodra `playhead_sec >= out_point_sec`.
   - **Stap 4 (`StepShortsStudio`):** Onder de 9:16 preview-kaart wordt een compacte `MacPlayerView` (`MacPlayerControlsStyle::Inline`) getoond voor het gekozen Short-tijdsvenster (`[short_start_sec, short_end_sec]`), inclusief `StepShortsStudio::advance_short_playback(&mut self, dt_sec: f64)` die `short_player_progress` van `0.0` naar `1.0` laat lopen en op `1.0` (`short_end_sec`) automatisch pauzeert (`short_is_playing = false`).
3. **`REQ-KRX-041-03` (`MacDisclosureGroup` voor Pastorale Censuur & Geavanceerde Inplan-Kalender):**
   - **Stap 1 (`StepIngestCut`):** De sectie *"Pastorale Censuur & Privacy-Redactie (SpliceCut / MuteAudio)"* in `src/ui/video_library_panel.rs` wordt ondergebracht in een `MacDisclosureGroup::new("step1_redaction_disclosure", ..., &mut step.redaction_disclosure_open).with_trailing_add_button(true).theme(theme)` zodat het scherm overzichtelijk blijft én een klik op de trailing `+` knop direct een nieuw redactie-interval vanuit de huidige tekstselectie of conceptinvoer toevoegt.
   - **Stap 4 (`StepShortsStudio`):** In de inplan-sectie (`schedule_mode_idx == 1`) opent een `MacDisclosureGroup::new("step4_calendar_disclosure", "Visuele Kalender & Klok (ClockAndCalendar)", &mut step.calendar_disclosure_open)` de visuele `MacDatePickerStyle::ClockAndCalendar` matrix.
4. **`REQ-KRX-041-04` (State Invariants & Kalender-Validatie in `validate_invariants(&self)`):**
   - `StepIngestCut::validate_invariants(&self)` controleert dat `player_volume` binnen `0.0..=1.0` ligt en `player_rate` binnen `0.25..=4.0`.
   - `StepShortsStudio::validate_invariants(&self)` controleert voor zowel de actieve view als alle `1..=3` `highlight_slots` dat `scheduled_date` een geldige kalenderdatum is (`month` in `1..=12`, `day` in `1..=days_in_month()`, `hour < 24`, `minute < 60`, `second < 60`) en dat `scheduled_iso8601` exact overeenkomt met `format_mac_date_iso8601(scheduled_date)`.
5. **`REQ-KRX-041-05` (Zero Raw `egui` Spacing / Zero Magic Numbers / `< 300` eSLOC):**
   - Alle nieuwe hulpfuncties voor `MacDate`, `MacPlayerView`, `MacDisclosureGroup` en `StudioSnapshot` worden ondergebracht in een toegewijde module `src/ui/studio_ux_controls.rs` (`< 280` eSLOC), zodat alle UI-modules strikt `< 300` eSLOC blijven met `0` `.add_space(` aanroepen.
6. **`REQ-KRX-041-06` (Content-Aware `StudioSnapshot` Undo/Redo via `NSUndoManager`-patroon op `StudioShell`):**
   - `StudioShell` legt via `record_studio_snapshot(&mut self)` vóór en tijdens inhoudelijke studio-mutaties een `StudioSnapshot` vast op `undo_stack: Vec<StudioSnapshot>` en `redo_stack: Vec<StudioSnapshot>`.
   - `StudioSnapshot` omvat: `active_tab: StudioStepTab`, `in_point_sec: f64`, `out_point_sec: f64`, `redactions: Vec<RedactionInterval>`, `zone_split_sec: f64`, `camera_crop_x_pct: u8`, en `scheduled_date: MacDate`.
   - `shell.undo()` en `shell.redo()` herstellen niet alleen de actieve tab, maar ook knippunten, pastorale redacties, twee-zone split, 9:16 camera-focus en inplandatum, waarbij afhankelijke gates (Controle 1, 2 en 3) en `validate_invariants()` 100% consistent blijven.

### 10.2 Combinatorische Toestandsmatrix (`WP-2.1 / TC-KRX-041`)

| Scenario ID | Studio Stap & Control | Gebruikersactie / State Mutatie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-041-01`** | Stap 4 Per-Slot `MacDatePicker` & ISO-8601 Parser (`REQ-KRX-041-01`) | Slot 1 krijgt `2026-11-15T18:30:00Z`, Slot 2 krijgt `2026-11-18T09:00:00Z`; plus poging om `"2026-02-30T19:00:00Z"` te parsen | Wisselen tussen Slot 1 en Slot 2 behoudt beider `MacDate` en `scheduled_iso8601`; `"2026-02-30T19:00:00Z"` wordt geweigerd met `Err(KeryxError::Validation)`. |
| **`SC-041-02`** | Stap 4 `MacDate` Schrikkeljaar & Maandgrens (`step_segment`) | Dag- en maand-stepping op `MacDate` (bijv. 31 jan $\rightarrow$ feb) via `MacDatePicker` | `MacDate::days_in_month()` clampt dag automatisch naar 28/29; `validate_invariants()` slaagt en `scheduled_iso8601` blijft geldig RFC-3339. |
| **`SC-041-03`** | Stap 1 & Stap 4 `MacPlayerView` Scrubbing, `advance_playback(dt)` & Teleprompter Sync (`REQ-KRX-041-02`) | `is_playing_preview = true` met `player_rate = 1.5` en `advance_playback(10.0)` tot voorbij `out_point_sec` | `playhead_sec` loopt op met `15.0s`, `active_playhead_segment` volgt live het bijbehorende transcriptsegment, en bij `out_point_sec` stopt de speler op exact `out_point_sec` met `is_playing_preview = false`. |
| **`SC-041-04`** | Stap 1 `MacDisclosureGroup` (Pastorale Censuur + Trailing `+`) (`REQ-KRX-041-03`) | Inklappen (`redaction_disclosure_open = false`), uitklappen (`true`) en klik op trailing `+` | Ingeklaarde groep verbergt de redactietabel zonder state-verlies; klik op trailing `+` voegt direct het geconfigureerde redactie-interval toe. |
| **`SC-041-05`** | Corrupte `MacDate` of `player_volume` (`REQ-KRX-041-04`) | `scheduled_date.month = 13` of `player_volume = 1.5` | `shell.validate_invariants()` retourneert direct `Err(...)` (`REQ-KRX-041-04`). |
| **`SC-041-06`** | Content-Aware `StudioSnapshot` Undo/Redo (`REQ-KRX-041-06`) | Wijzig `in_point_sec`, voeg redactie toe, wijzig `zone_split_sec` en `camera_crop_x_pct` $\rightarrow$ `shell.undo()` $\rightarrow$ `shell.redo()` | `undo()` herstelt exact de vorige domeinwaarden; `redo()` past de wijziging opnieuw toe; `shell.validate_invariants()` slaagt na elke stap. |

### 10.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-2.1 / TC-KRX-041`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-041-01` (Per-slot `MacDatePicker` + bidirectionele `MacDate` $\leftrightarrow$ ISO-8601 parser/formatter in Stap 4) | §4 `TC-KRX-041`, §10.1.1 | `src/ui/studio_ux_controls.rs`, `src/ui/step_shorts_studio.rs`, `src/ui/shorts_highlights.rs` | `test_tc_krx_041_mac_date_picker_per_slot_iso8601_sync_and_invalid_date_rejection` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-041-02` (`MacPlayerView` transport-controls, `advance_playback(dt)` play-loop & teleprompter sync in Stap 1 & Stap 4) | §4 `TC-KRX-041`, §10.1.2 | `src/ui/studio_ux_controls.rs`, `src/ui/video_library_panel.rs`, `src/ui/step_ingest_cut.rs` | `test_tc_krx_041_mac_player_view_transport_live_play_loop_and_teleprompter_sync` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-041-03` (`MacDisclosureGroup` met trailing `+` voor Pastorale Censuur & Kalender) | §4 `TC-KRX-041`, §10.1.3 | `src/ui/studio_ux_controls.rs`, `src/ui/video_library_panel.rs`, `src/ui/inspector_panel.rs` | `test_tc_krx_041_mac_disclosure_group_trailing_add_and_headless_render` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-041-04` & `05` (`validate_invariants()` op `MacDate`/`player_volume` + `< 300` eSLOC + `0` `.add_space(`) | §10.1.4, §10.1.5 | `src/ui/studio_ux_controls.rs`, `src/ui/transcript_selector_panel.rs`, `src/ui/shorts_render_worker_ui.rs` | `tests/architecture_guard_tests.rs` & `tests/keryx_studio_ux_controls_tests.rs` | Geïmplementeerd & 100% GREEN |
| 5 | `REQ-KRX-041-06` & `REQ-KRX-047-04` (Content-aware `StudioSnapshot` Undo/Redo + geverifieerde `cargo check --target wasm32-unknown-unknown`) | §9.1.4, §10.1.6 | `src/ui/studio_shell_state.rs`, `src/ui/studio_shell.rs`, `Cargo.toml`, `src/main.rs` | `test_tc_krx_041_wasm32_target_cross_compile_and_studio_snapshot_undo_redo` | Geïmplementeerd & 100% GREEN |

---

## 11. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 2 — `WP-2.2 / TC-KRX-042`: Crash-Safe Workspace Checkpointing, Atomic File Writes & Subprocess Cancel/Watchdog

### 11.1 Functionele & Technische Eisen (`REQ-KRX-042-01` .. `REQ-KRX-042-05`)

1. **`REQ-KRX-042-01` (Crash-Safe Workspace Checkpointing via `WorkspaceCheckpoint` & Atomaire `.tmp` $\rightarrow$ `keryx_workspace_state.json` Rename):**
   - Een nieuwe service-module `src/services/workspace_checkpoint.rs` biedt `WorkspaceCheckpoint` (volledig `Serialize` / `Deserialize`) met:
     - `schema_version: u32` (`1`),
     - `active_video_id: String`,
     - `active_tab_index: usize` (`0..=3`),
     - `in_point_sec: f32`, `out_point_sec: f32`, `playhead_sec: f32`,
     - `redactions: Vec<RedactionSegment>`,
     - `zone_split_sec: f32`, `closed_mic_lufs: f32`, `open_mic_lufs: f32`, `restored_lufs: f32`, `true_peak_db: f32`, `gate1_approved: bool`,
     - `cleaned_markdown: String`, `youtube_title: String`, `youtube_description: String`, `tags: Vec<String>`, `chapters: Vec<(String, String)>`, `qa_list: Vec<(String, String)>`, `gate2_approved: bool`,
     - `selected_short_idx: usize`, `short_start_sec: f32`, `short_end_sec: f32`, `camera_crop_x_pct: f32`, `schedule_mode_idx: usize`, `scheduled_iso8601: String`, `caption: String`, `srt_lines: Vec<(String, String, String)>`, `gate3_approved: bool`.
   - `WorkspaceCheckpointService::save_atomic(checkpoint: &WorkspaceCheckpoint, target_path: &Path) -> Result<(), KeryxError>` schrijft altijd eerst naar `<target_path>.tmp`, flusht de bytes en voert daarna een atomaire `std::fs::rename` naar `target_path` uit, zodat bij stroomuitval of crash nooit een half-geschreven JSON-bestand ontstaat.
   - `WorkspaceCheckpointService::load_checked(target_path: &Path) -> Result<WorkspaceCheckpoint, KeryxError>` leest en valideert `schema_version == 1`, tijdgrenzen (`0.0 <= in_point_sec < out_point_sec`), `camera_crop_x_pct` (`0.0..=100.0`) en de ISO-8601 datum (`parse_iso8601_to_mac_date`).
2. **`REQ-KRX-042-02` (Bidirectionele `StudioShell` Extractie & Herstel met Gate-Veiligheid):**
   - `StudioShell::export_workspace_checkpoint(&self) -> WorkspaceCheckpoint` en `StudioShell::restore_workspace_checkpoint(&mut self, cp: &WorkspaceCheckpoint) -> Result<(), KeryxError>` herstellen een opgeslagen sessie exact in alle 4 de stappen (`StepIngestCut`, `StepAudioZones`, `StepTextMetadata`, `StepShortsStudio`).
   - Indien tijdens herstel blijkt dat een vereist preview-bestand voor Controle 3 niet op schijf aanwezig is, zet `restore_workspace_checkpoint` `gate3_approved` veilig terug naar `false` zodat `shell.validate_invariants()` altijd 100% geldig blijft.
   - `StudioShell::save_checkpoint_to_path(&self, path: &Path)` en `StudioShell::load_checkpoint_from_path(&mut self, path: &Path)` maken 1-klik / automatische sessie-persistentie mogelijk zonder `std::fs` of `serde_json` in `src/ui/` aan te roepen (`REQ-KRX-GRD-04`).
3. **`REQ-KRX-042-03` (Coöperatieve Subprocess Annulering & Timeout Watchdog via `SubprocessCancelToken`):**
   - `SubprocessCancelToken` (gebaseerd op `Arc<AtomicBool>`) stelt de gebruiker en een timeout-watchdog in staat om een lopend extern subprocess (`ffmpeg`, `ffprobe`, `whisper-cli`, `yt-dlp`) onmiddellijk te annuleren (`token.cancel()`, `token.is_cancelled()`).
   - `WorkspaceCheckpointService::run_command_with_watchdog(cmd: &mut Command, timeout: Duration, cancel_token: &SubprocessCancelToken, context_nl: &str) -> Result<std::process::Output, KeryxError>` start het kindproces, pollt met korte intervallen op voltooiing, `cancel_token.is_cancelled()` of `elapsed >= timeout`, en roept bij annulering of timeout direct `child.kill()` en `child.wait()` aan om verweesde (`zombie`) achtergrondprocessen te voorkomen.
4. **`REQ-KRX-042-04` (Automatische Opruiming van `.tmp.*` Bestanden bij Annulering of Fout):**
   - `WorkspaceCheckpointService::cleanup_temp_artifacts(dir: &Path) -> Result<usize, KeryxError>` verwijdert achtergebleven tijdelijke `.tmp`, `.tmp.mp4`, `.tmp.mp3` en `.tmp.wav` bestanden na een geannuleerde of afgebroken rendertaak, zonder voltooide productiebestanden aan te raken.
5. **`REQ-KRX-042-05` (Zero Disk I/O in `src/ui/` & `< 300` eSLOC Guard):**
   - Alle bestands- en JSON-operaties leven in `src/services/workspace_checkpoint.rs` (`< 280` eSLOC); `src/ui/` roept uitsluitend de getypeerde service-methoden aan zodat `TC-KRX-GRD-02`..`06` 100% groen blijven.

### 11.2 Combinatorische Toestandsmatrix (`WP-2.2 / TC-KRX-042`)

| Scenario ID | Onderdeel | Conditie / Actie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-042-01`** | Atomaire Checkpoint Roundtrip (`REQ-KRX-042-01` & `02`) | Wijzig Stap 1..4 in `StudioShell` $\rightarrow$ `save_checkpoint_to_path` $\rightarrow$ nieuwe `StudioShell` $\rightarrow$ `load_checkpoint_from_path` | `.tmp` bestand is hernoemd naar `keryx_workspace_state.json`; alle 4 de stappen (`in/out`, `redactions`, `zone_split_sec`, `cleaned_markdown`, `chapters`, `qa_list`, `scheduled_date`, `camera_crop_x_pct`) zijn 1-op-1 hersteld en `validate_invariants()` slaagt. |
| **`SC-042-02`** | Corrupt of Ongeldig Checkpoint (`REQ-KRX-042-01`) | `in_point_sec >= out_point_sec`, `schema_version = 99` of ongeldige `scheduled_iso8601` (`"2026-02-30T19:00:00Z"`) in JSON | `load_checked` weigert het bestand met `Err(KeryxError::Validation)` en laat de actieve `StudioShell` ongewijzigd en geldig. |
| **`SC-042-03`** | Subprocess Annulering via `SubprocessCancelToken` (`REQ-KRX-042-03`) | Langlopend subprocess wordt gestart terwijl `cancel_token.cancel()` wordt geactiveerd | Proces wordt direct via `child.kill()` + `child.wait()` beëindigd en retourneert `Err(KeryxError::Validation)` met duidelijke Nederlandse annuleringsmelding. |
| **`SC-042-04`** | Subprocess Watchdog Timeout (`REQ-KRX-042-03`) | Subprocess overschrijdt `timeout` (bijv. `150ms`) | Watchdog beëindigt kindproces automatisch en retourneert `Err(KeryxError::Validation)` met Nederlandse timeout-melding. |
| **`SC-042-05`** | Opruiming Tijdelijke `.tmp.*` Bestanden (`REQ-KRX-042-04`) | Werkmap bevat `video.tmp.mp4`, `audio.tmp.mp3`, `state.json.tmp` én voltooide `video_sermon.mp4` | `cleanup_temp_artifacts` verwijdert exact de 3 `.tmp*` bestanden (`returned count == 3`) en laat `video_sermon.mp4` ongemoeid. |

### 11.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-2.2 / TC-KRX-042`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-042-01` & `02` (Atomaire `.tmp` $\rightarrow$ `keryx_workspace_state.json` checkpoint save/load + `StudioShell` roundtrip) | §4 `TC-KRX-042`, §11.1.1, §11.1.2 | `src/services/workspace_checkpoint.rs`, `src/ui/studio_shell_state.rs` | `test_tc_krx_042_atomic_workspace_checkpoint_roundtrip_and_corruption_guard` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-042-03` (`SubprocessCancelToken` & `run_command_with_watchdog` kill/wait op cancel & timeout) | §4 `TC-KRX-042`, §11.1.3 | `src/services/workspace_checkpoint.rs` | `test_tc_krx_042_subprocess_cancel_token_and_watchdog_timeout` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-042-04` (`cleanup_temp_artifacts` opruiming van `.tmp*` zonder dataverlies) | §4 `TC-KRX-042`, §11.1.4 | `src/services/workspace_checkpoint.rs` | `test_tc_krx_042_temp_artifact_cleanup_preserves_final_outputs` | Geïmplementeerd & 100% GREEN |
| 4 | `REQ-KRX-042-05` (Zero Disk I/O in `src/ui/`, `< 300` eSLOC, `wasm32` compatibiliteit) | §11.1.5, `SPEC-002` | `src/services/workspace_checkpoint.rs`, `src/ui/studio_shell_state.rs` | `tests/architecture_guard_tests.rs` & `tests/keryx_workspace_checkpoint_tests.rs` | Geïmplementeerd & 100% GREEN |

---

## 12. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 3 — `WP-3.1 / TC-KRX-043`: Multi-Church White-Label, Visuele Splitscreen Kalibratie & 1-Camera Modus (`rfd`)

### 12.1 Functionele & Technische Eisen (`REQ-KRX-043-01` .. `REQ-KRX-043-05`)

1. **`REQ-KRX-043-01` (`ShortsCompositionMode`: `SplitscreenStack` vs. `SingleCameraCenterCrop` in `ChurchProfile` & `ShortsCompositor`):**
   - `ShortsStackLayout` (of `ChurchProfile`) krijgt een geconfigureerde `composition_mode: ShortsCompositionMode` (`#[serde(default)]`, standaard `ShortsCompositionMode::SplitscreenStack` voor achterwaartse compatibiliteit met `config/church_profile.json` van EBG Het Baken).
   - **`ShortsCompositionMode::SplitscreenStack`**: De bestaande 4-laags compositie (`1080×1920` canvas met logo bovenaan, dia in het midden, 2× spreker-camera onderaan en ondertitelzone).
   - **`ShortsCompositionMode::SingleCameraCenterCrop`**: Voor kerken die met één enkele 16:9 camera zonder ingebrande Beamer-splitscreen uitzenden:
     - `ShortsCompositor::build_single_input_video_filter_complex` en `ShortsCompositor::compose_9x16_stack_rgba_frame` croppen het `16:9` bronbeeld (bijv. `1920×1080`) direct naar een verticale `9:16` strook (`crop_w = (src_h * 9 / 16) & !1`, `crop_h = src_h & !1`) gecentreerd rond `camera_crop_x_pct` (`0.0..=100.0`), schalen deze naar `1080×1920` (`SAR 1:1`, `DAR 9:16`), en plaatsen indien geconfigureerd het kerklogo in `logo_zone`.
2. **`REQ-KRX-043-02` (Multi-Church White-Label Validatie & Atomaire `ChurchProfile` Export/Import):**
   - `ChurchProfile::validate(&self)` ondersteunt naast EBG Het Baken (`https://www.ebghetbaken.nl`) elke geldige HTTPS kerk-URL (`website_url.starts_with("https://") && website_url.contains('.')`) en verifieert dat `slide_rect`, `camera_rect` en `burned_logo_rect` (indien `width > 0 && height > 0`) volledig binnen `source_width × source_height` vallen (`x + width <= source_width` en `y + height <= source_height`).
   - `ChurchProfile::save_atomic(&self, path: &Path) -> Result<(), KeryxError>` valideert het profiel, schrijft naar `<path>.tmp`, flusht en hernoemt atomair naar `path`.
3. **`REQ-KRX-043-03` (Visuele Splitscreen & 1-Camera Kalibratie-Controller `CalibrationWizardState`):**
   - Een nieuwe module `src/domain/calibration_wizard.rs` biedt `CalibrationWizardState` waarmee elke kerk via genormaliseerde of pixel-gebonden rechthoeken (`slide_rect`, `camera_rect`, `burned_logo_rect`), `composition_mode` (`SplitscreenStack` of `SingleCameraCenterCrop`), `church_name`, `website_url` en `background_hex` live kan kalibreren, valideren en via `ShortsCompositor::compose_9x16_stack_rgba_frame` direct een `1080×1920` kalibratie-preview kan inspecteren.
4. **`REQ-KRX-043-04` (COTS Bestandsdialoog via `rfd = "0.15"` op Native Targets):**
   - `Cargo.toml` voegt onder `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` `rfd = "0.15"` toe (conform `SPEC-001` §3.1) voor het selecteren/opslaan van een `church_profile.json` of lokaal videobestand via `CalibrationWizardState::pick_profile_path_native()`.
5. **`REQ-KRX-043-05` (Zero Magic Numbers & `< 300` eSLOC Guard):**
   - Alle aangepaste en nieuwe modules (`src/config/church_profile.rs`, `src/domain/shorts_compositor.rs`, `src/domain/calibration_wizard.rs`) blijven strikt `< 300` eSLOC.

### 12.2 Combinatorische Toestandsmatrix (`WP-3.1 / TC-KRX-043`)

| Scenario ID | Modus / Onderdeel | Input / Conditie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-043-01`** | `SplitscreenStack` (EBG Het Baken standaard) | Bestaand `config/church_profile.json` zonder expliciet `composition_mode` veld | Deserialiseert foutloos naar `ShortsCompositionMode::SplitscreenStack`; `validate()` slaagt. |
| **`SC-043-02`** | `SingleCameraCenterCrop` (1-Camera Kerk) | `1920×1080` bronframe met `composition_mode = SingleCameraCenterCrop` en `camera_crop_x_pct = 50.0` | FFmpeg filter en pure-Rust RGBA compositor croppen een `606×1080` (`9:16`) strook rond het midden (`x = 657`) en schalen naar exact `1080×1920` (`SAR 1:1`, `DAR 9:16`). |
| **`SC-043-03`** | Out-of-Bounds Kalibratie-Rechthoek | `camera_rect.x + camera_rect.width > source_width` (bijv. `1600 + 500 > 1920`) of `http://` niet-HTTPS URL | `profile.validate()` en `wizard.apply_to_profile()` weigeren direct met `Err(KeryxError::Validation)`. |
| **`SC-043-04`** | Multi-Church White-Label Atomaire Opslag | Nieuwe kerk (`"Gereformeerde Kerk Voorbeeld"`, `"https://www.gkvoorbeeld.nl"`) $\rightarrow$ `save_atomic` $\rightarrow$ `load_from_path` | `.tmp` wordt atomair hernoemd; herladen profiel is 100% gelijk en valideert groen. |

### 12.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-3.1 / TC-KRX-043`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-043-01` (`ShortsCompositionMode::SplitscreenStack` & `SingleCameraCenterCrop` in FFmpeg + pure-Rust RGBA compositor) | §4 `TC-KRX-043`, §12.1.1 | `src/config/church_profile.rs`, `src/domain/shorts_compositor.rs` | `test_tc_krx_043_single_camera_center_crop_and_splitscreen_stack_modes` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-043-02` & `03` (`CalibrationWizardState`, bounding-box validatie & multi-church white-label `save_atomic`) | §4 `TC-KRX-043`, §12.1.2, §12.1.3 | `src/domain/calibration_wizard.rs`, `src/config/church_profile.rs` | `test_tc_krx_043_calibration_wizard_bounds_validation_and_atomic_profile_save` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-043-04` & `05` (`rfd` COTS integratie, `< 300` eSLOC, `wasm32` compatibiliteit) | §3.1, §12.1.4, §12.1.5 | `Cargo.toml`, `src/domain/calibration_wizard.rs` | `tests/keryx_calibration_and_i18n_tests.rs` & `tests/architecture_guard_tests.rs` | Geïmplementeerd & 100% GREEN |

---

## 13. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 3 — `WP-3.2 / TC-KRX-044`: Data-Driven `i18n` (`NL / EN / DE / ES`) & First-Run Tool Preflight Wizard

### 13.1 Functionele & Technische Eisen (`REQ-KRX-044-01` .. `REQ-KRX-044-04`)

1. **`REQ-KRX-044-01` (Data-Driven `i18n` Taalcatalogus `StudioLocale`: `NL`, `EN`, `DE`, `ES`):**
   - Een nieuwe module `src/config/i18n.rs` definieert `StudioLocale` (`Nl`, `En`, `De`, `Es`, standaard `StudioLocale::Nl`) en een volledig getypeerde `I18nCatalog` (`Serialize`, `Deserialize`) met alle studio-kernlabels (staptitels `step1_title`..`step4_title`, `gate1_label`..`gate3_label`, `undo_label`, `redo_label`, `render_short_label`, `preflight_ok_label`, `preflight_missing_label`) én taalspecifieke Ollama-systeeminstructies (`ollama_language_directive()`) zodat zowel de Studio UI als de lokale LLM-uitlijning meertalig inzetbaar zijn voor kerken in Nederland, het Verenigd Koninkrijk/VS, Duitsland en Spanje/Latijns-Amerika.
   - `I18nCatalog::for_locale(locale: StudioLocale) -> Self` levert voor alle 4 de talen een 100% gevulde, niet-lege vertalingscatalogus (`validate()`).
2. **`REQ-KRX-044-02` (Live First-Run Tool Preflight Wizard & Diagnostisch Rapport in `PreflightVerifier`):**
   - `PreflightVerifier` in `src/services/preflight.rs` wordt uitgebreid met:
     - `ToolProbeStatus`: `{ kind: ExternalToolKind, binary_name: String, available: bool, version_line: String, remediation_hint: String }`.
     - `PreflightReport`: `{ tools: Vec<ToolProbeStatus>, all_required_ready: bool, summary_line: String }`.
     - `PreflightVerifier::probe_environment(custom_overrides: Option<&[(ExternalToolKind, String)]>, locale: StudioLocale) -> PreflightReport` die elk van de vereiste native tools (`ffmpeg`, `ffprobe`, `yt-dlp`, `deep-filter`, `whisper-cli`, `ollama`) daadwerkelijk op aanwezigheid controleert (met gebruik van `ProcessFfmpegRunner::resolve_media_binary` en `hide_console_window`), per ontbrekende tool een gelokaliseerde herstelinstructie (`remediation_hint` in `NL/EN/DE/ES`) geeft, en de Zero-Python invariant handhaaft.
3. **`REQ-KRX-044-03` (`StudioShell` Locale-Switch & Preflight Status Integratie):**
   - `StudioShell` krijgt `locale: StudioLocale` (standaard `StudioLocale::Nl`), `i18n: I18nCatalog`, en `set_locale(&mut self, locale: StudioLocale)` zodat de gebruiker of het kerkprofiel runtime kan schakelen tussen Nederlands (`NL`), Engels (`EN`), Duits (`DE`) en Spaans (`ES`).
4. **`REQ-KRX-044-04` (Zero Magic Numbers & `< 300` eSLOC Guard):**
   - Alle nieuwe en bijgewerkte bestanden (`src/config/i18n.rs`, `src/services/preflight.rs`, `src/ui/studio_shell_state.rs`) blijven strikt `< 300` eSLOC.

### 13.2 Combinatorische Toestandsmatrix (`WP-3.2 / TC-KRX-044`)

| Scenario ID | Onderdeel | Input / Conditie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-044-01`** | 4-Talen `I18nCatalog` (`NL`, `EN`, `DE`, `ES`) | `for locale in [Nl, En, De, Es]` $\rightarrow$ `I18nCatalog::for_locale(locale)` | Elke catalogus slaagt voor `validate()`, heeft unieke gelokaliseerde UI-strings en een niet-lege `ollama_language_directive`. |
| **`SC-044-02`** | `StudioShell::set_locale` Runtime Switch | `shell.set_locale(StudioLocale::De)` $\rightarrow$ `StudioLocale::Es` $\rightarrow$ `StudioLocale::Nl` | `shell.i18n` en `shell.tab_name(...)` schakelen direct om naar de gekozen taal; `shell.validate_invariants()` slaagt. |
| **`SC-044-03`** | Live Tool Preflight Wizard (`probe_environment`) | Uitvoering met een niet-bestaand binary-pad (`"nonexistent_keryx_binary_xyz"`) én met een geldig commando | Aanwezige tool krijgt `available == true` met `version_line`; ontbrekende tool krijgt `available == false` met gelokaliseerde `remediation_hint` zonder panic. |

### 13.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-3.2 / TC-KRX-044`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-044-01` & `03` (`StudioLocale` `NL/EN/DE/ES`, `I18nCatalog` & `StudioShell::set_locale`) | §4 `TC-KRX-044`, §13.1.1, §13.1.3 | `src/config/i18n.rs`, `src/ui/studio_shell_state.rs` | `test_tc_krx_044_i18n_four_locales_and_studio_shell_language_switch` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-044-02` (`PreflightVerifier::probe_environment` met gelokaliseerde remediation hints & Zero-Python check) | §4 `TC-KRX-044`, §13.1.2 | `src/services/preflight.rs` | `test_tc_krx_044_first_run_preflight_wizard_probe_and_remediation_hints` | Geïmplementeerd & 100% GREEN |
| 3 | `REQ-KRX-044-04` (`< 300` eSLOC, `0` `.unwrap()`, `wasm32` compatibiliteit) | §13.1.4, `SPEC-002` | `src/config/i18n.rs`, `src/services/preflight.rs` | `tests/architecture_guard_tests.rs` & `tests/keryx_calibration_and_i18n_tests.rs` | Geïmplementeerd & 100% GREEN |

---

## 14. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 4 — `WP-4.1 / TC-KRX-045`: Live Cloudflare R2 / S3 Podcast Uploader (`rusty-s3` & `quick-xml`) + Meta/TikTok Reels OAuth Publicatie

### 14.1 Functionele & Technische Eisen (`REQ-KRX-045-01` .. `REQ-KRX-045-05`)

1. **`REQ-KRX-045-01` (AWS Signature V4 Presigned `PUT` & Live Cloudflare R2 / S3 Podcast Uploader via COTS `rusty-s3 = "0.7"`):**
   - `Cargo.toml` voegt `rusty-s3 = "0.7"` en `quick-xml = "0.37"` toe (conform `SPEC-001` §3.1).
   - `PodcastFeedBuilder::presign_r2_put_url(endpoint_url, bucket, region, access_key, secret_key, object_key, ttl_secs)` gebruikt `rusty_s3::Bucket`, `rusty_s3::Credentials` en `rusty_s3::actions::PutObject` om een cryptografisch ondertekende AWS SigV4 `PUT`-URL te genereren.
   - `PodcastFeedBuilder::publish_episode_and_feed_to_r2(transport, r2_cfg, profile, feed_url, cover_url, existing_xml_opt, new_episode, mp3_bytes, gate2_approved)`:
     1. Weigert met `Err(KeryxError::GateNotApproved)` wanneer `gate2_approved == false` (**Controle 2** blokkade).
     2. Parset eventuele bestaande afleveringen uit `existing_xml_opt` via **`quick-xml`**, voegt `new_episode` idempotent toe (vervangt op gelijke `episode_guid` of voegt vooraan toe), en bouwt de vernieuwde `podcast.xml`.
     3. Uploadt eerst de MP3-bytes (`HttpBody::Bytes`) met `Content-Type: audio/mpeg` naar de SigV4-ondertekende R2 `PUT`-URL voor `episodes/<slug>.mp3`, en uploadt pas na HTTP 2xx van de MP3 de bijgewerkte `podcast.xml` (`application/rss+xml`) naar R2.
2. **`REQ-KRX-045-02` (Lossless RSS 2.0 XML Parsing & Validatie via COTS `quick-xml = "0.37"`):**
   - `PodcastFeedBuilder::parse_episodes_from_rss_xml(xml: &str) -> Result<Vec<PodcastEpisodeMeta>, KeryxError>` gebruikt `quick_xml::Reader` en `quick_xml::events::Event` om bestaande `<item>` blokken (`<title>`, `<itunes:author>`, `<description>`, `<pubDate>`, `<guid>`, `<enclosure url="..." length="..."/>`, `<itunes:duration>`) deterministisch en foutveilig te parsen en syntactisch ongeldige XML te weigeren.
3. **`REQ-KRX-045-03` (Controle 3 Gated Live Meta Graph Reels & TikTok Content Posting API v2 HTTP Client over `HttpTransport`):**
   - `SocialsPublisher::publish_instagram_reel(transport, api_base, ig_user_id, access_token, post, gate3_approved)`:
     1. Weigert met `Err(KeryxError::GateNotApproved)` wanneer `gate3_approved == false`.
     2. Roept stap 1 (`POST /{ig_user_id}/media` met `media_type=REELS`, `video_url`, `caption`) en stap 2 (`POST /{ig_user_id}/media_publish` met `creation_id`) aan met `Authorization: Bearer <access_token>`.
   - `SocialsPublisher::publish_tiktok_video(transport, api_base, access_token, post, gate3_approved)`:
     1. Weigert met `Err(KeryxError::GateNotApproved)` wanneer `gate3_approved == false`.
     2. Roept `POST /v2/post/publish/video/init/` aan met `Authorization: Bearer <access_token>` en retourneert het gepubliceerde `publish_id`.
4. **`REQ-KRX-045-04` (Zero Secret Leakage & `< 300` eSLOC Guard):**
   - Geen enkele R2 `secret_key` of Meta/TikTok `access_token` wordt gelogd in `Debug`-output of foutmeldingen; alle modules blijven strikt `< 300` eSLOC.

### 14.2 Combinatorische Toestandsmatrix (`WP-4.1 / TC-KRX-045`)

| Scenario ID | Onderdeel | Conditie / Actie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-045-01`** | Controle 2 Blokkade op R2 Podcast Upload | `gate2_approved == false` bij `publish_episode_and_feed_to_r2` | Direct geweigerd met `Err(KeryxError::GateNotApproved)`; `0` HTTP requests verstuurd. |
| **`SC-045-02`** | `quick-xml` Merge + `rusty-s3` SigV4 R2 Upload | Bestaande `podcast.xml` (1 aflevering) + nieuwe aflevering + `gate2_approved == true` | `quick-xml` behoudt aflevering 1 en voegt aflevering 2 toe; `rusty-s3` ondertekent beide `PUT`-URL's (`X-Amz-Signature`); MP3 wordt vóór `podcast.xml` geüpload. |
| **`SC-045-03`** | Controle 3 Gated Meta Instagram Reels & TikTok Publish | `gate3_approved == false` vs. `gate3_approved == true` | Bij `false` geweigerd met `GateNotApproved`; bij `true` voert Instagram container + `media_publish` uit en TikTok `/v2/post/publish/video/init/`. |

### 14.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-4.1 / TC-KRX-045`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-045-01` & `02` (`rusty-s3` SigV4 presigning, `quick-xml` RSS merge & Controle 2 gated R2 upload) | §3.1, §4 `TC-KRX-045`, §14.1.1, §14.1.2 | `src/services/podcast_r2_uploader.rs` | `test_tc_krx_045_gate2_r2_sigv4_podcast_upload_and_quick_xml_rss_merge` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-045-03` & `04` (Controle 3 gated Meta Instagram Reels 2-step & TikTok v2 HTTP publicatie) | §4 `TC-KRX-045`, §14.1.3, §14.1.4 | `src/services/socials_publisher.rs` | `test_tc_krx_045_gate3_instagram_reels_and_tiktok_live_http_publishing` | Geïmplementeerd & 100% GREEN |

---

## 15. Gedetailleerde Specificatie & Verankeringsmatrix Mijlpaal 4 — `WP-4.2 / TC-KRX-046`: `StorageLifecyclePolicy` Automatisch Schijfbeheer

### 15.1 Functionele & Technische Eisen (`REQ-KRX-046-01` .. `REQ-KRX-046-04`)

1. **`REQ-KRX-046-01` (`StorageLifecyclePolicy` & Geconfigureerde Retentiedrempels):**
   - Een nieuwe service-module `src/services/storage_lifecycle.rs` definieert `StorageLifecyclePolicy`:
     - `raw_downloads_retention_days: u64` (standaard `30` dagen voor grote ruwe 2–4 GB livestreamdownloads in `temp_downloads_dir`),
     - `temp_audio_retention_days: u64` (standaard `7` dagen voor tussentijdse `.wav` bestanden in `temp_audio_dir`),
     - `protect_unpublished_videos: bool` (standaard `true`: bestanden van een `video_id` die nog niet de status `VideoWorkflowStatus::Published` heeft, worden **nooit** verwijderd, ongeacht hun leeftijd).
2. **`REQ-KRX-046-02` (Veilige Dry-Run & Uitvoering zonder Verlies van Archief- of Ongepubliceerde Data):**
   - `StorageLifecycleManager::evaluate_and_prune(policy, paths, published_video_ids, file_ages_days, dry_run) -> Result<StoragePruneReport, KeryxError>`:
     1. Scant uitsluitend `temp_downloads_dir` en `temp_audio_dir` — raakt **nooit** `archive_transcripts_dir`, `output_shorts_dir` of `database_path` (`sermons.db`) aan.
     2. Controleert per bestand of de bijbehorende `video_id` in `published_video_ids` (`BTreeSet<String>`) zit wanneer `protect_unpublished_videos == true`.
     3. Indien `age_days >= retention_days` én het item gepubliceerd is (of een `.tmp` restant is), wordt het bestand opgenomen in `StoragePruneReport { pruned_files: Vec<PathBuf>, reclaimed_bytes: u64, skipped_protected_files: usize }` en bij `dry_run == false` daadwerkelijk van schijf verwijderd.
3. **`REQ-KRX-046-03` (`BTreeSet` Determinisme, `< 300` eSLOC & `wasm32` Compatibiliteit):**
   - Gebruikt uitsluitend `BTreeSet` / `BTreeMap` (`0` `HashMap`/`HashSet`), blijft strikt `< 300` eSLOC, en compileert op zowel native Windows als `wasm32-unknown-unknown`.

### 15.2 Combinatorische Toestandsmatrix (`WP-4.2 / TC-KRX-046`)

| Scenario ID | Onderdeel | Conditie / Actie | Verwachte Uitkomst & Invariant |
| :--- | :--- | :--- | :--- |
| **`SC-046-01`** | Bescherming Ongepubliceerde Preken (`protect_unpublished_videos == true`) | Ruwe download `UNPUB01.mp4` is `45` dagen oud (`> 30d`), maar `UNPUB01` zit **niet** in `published_video_ids` | `UNPUB01.mp4` wordt **niet** verwijderd (`skipped_protected_files == 1`); bestand blijft op schijf. |
| **`SC-046-02`** | Opruiming Gepubliceerde Ruwe Downloads & Temp Audio (`dry_run` vs. `execute`) | Gepubliceerde `PUB01.mp4` (`45` dagen oud in `temp_downloads_dir`), `PUB01.wav` (`10` dagen oud in `temp_audio_dir`), én `PUB01_transcript.json` in `archive_transcripts_dir` | Bij `dry_run == true` worden `PUB01.mp4` en `PUB01.wav` gerapporteerd maar nog niet gewist; bij `dry_run == false` worden beide gewist (`reclaimed_bytes > 0`), terwijl `PUB01_transcript.json` en `PUB01_short_1.mp4` 100% onaangeraakt blijven. |

### 15.3 Volledigheids-Audit (`GL-1015 Regel 17` — `WP-4.2 / TC-KRX-046`)

| # | Eisen-ID / Invariant | Bron-sectie in `SPEC-001` | Doel-module(s) in `src/` | Gekoppelde COTS-Test in `tests/` | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `REQ-KRX-046-01` & `02` (`StorageLifecyclePolicy`, bescherming ongepubliceerde preken & archief-immuniteit) | §4 `TC-KRX-046`, §15.1.1, §15.1.2 | `src/services/storage_lifecycle.rs` | `test_tc_krx_046_storage_lifecycle_policy_protects_unpublished_and_archives` | Geïmplementeerd & 100% GREEN |
| 2 | `REQ-KRX-046-03` (`BTreeSet` determinisme, `< 300` eSLOC, `wasm32` compatibiliteit) | §15.1.3, `SPEC-002` | `src/services/storage_lifecycle.rs` | `tests/architecture_guard_tests.rs` & `tests/keryx_cloud_and_lifecycle_tests.rs` | Geïmplementeerd & 100% GREEN |
