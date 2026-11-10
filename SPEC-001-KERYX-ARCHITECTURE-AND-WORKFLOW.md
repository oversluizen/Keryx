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
    ├── keryx_services_tests.rs
    └── keryx_ui_studio_tests.rs
```

---

## 4. Normatieve Testspecificaties (`TC-KRX-001` .. `TC-KRX-037`)

Elke eis hieronder wordt vóór implementatie verankerd als een COTS-test in `tests/keryx_core_invariants_tests.rs`, `tests/keryx_services_tests.rs` en `tests/keryx_ui_studio_tests.rs` (`rstest`, `proptest`, `mockall`).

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
