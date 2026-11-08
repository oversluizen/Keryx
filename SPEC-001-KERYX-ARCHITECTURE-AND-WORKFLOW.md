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

## 2. De Herontworpen 6-Stappen Workflow van `Keryx`

```
+-----------------------------------------------------------------------------------+
| STAP 1: DUAL-INPUT INGEST (YouTube Unlisted/Public Stream + Optionele Preektekst) |
|  - OAuth 2.0 met readonly + upload + force-ssl scopes                             |
|  - Koppeling van voorbereide spreektekst (.md/.docx) als Ground-Truth referentie  |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 2: TRANSCRIPT-FIRST GRENSDETECTIE & AUDIO-ZONE PROFILERING                   |
|  - Volledige audio-extractie + Whisper large-v3-turbo (woord-timestamps)          |
|  - Semantische bepaling van Preek Start/Eind op basis van transcript + brontekst  |
|  - EBU R128 / RMS luidheidsprofiel & stap-detectie (Zone A vs. Zone B schakelpunt)|
|  ==> [GATE 1 in GUI: Controleer Start/Eind, Audio-Zones & 10s A/B Voorluisteren]  |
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
| STAP 4: TRANSCRIPT-UITLIJNING, SPREKERS-EXPORT & VERANKERDE METADATA              |
|  - Lokaal LLM (Ollama qwen3.5:9b / gemma4) lijnt Whisper-tekst uit met brontekst  |
|  - Product A: Zuivere 'Gesproken Preektekst' (.md) met natuurlijke kopjes &       |
|               expliciet gescheiden Vraag/Antwoord-blokken in de Q&A (0% AI-slop)  |
|  - Product B: YouTube Titel, Hoofdstuk-timestamps, Bijbelplaatsen, Tags (<=500ch) |
|               + 100% VERGRENDELD kerk-blok uit church_profile.json                |
|  ==> [GATE 2 in GUI: Controleer Gesproken Tekst, Hoofdstukken & YouTube Metadata] |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 5: SPLITSCREEN-BEWUSTE SHORTS STUDIO (STACK-COMPOSITIE & FRAME PREVIEW)      |
|  - Selectie van 1..3 hoogtepunten met exacte woord-getimede SRT uit Stap 4        |
|  - 9:16 Stack-Compositie (1080x1920) uit church_profile.json:                     |
|      [Logo Zone 0..250] + [Dia Crop 250..867] + [Camera 2x Crop 867..1761] +      |
|      [Witte Ondertitelbalk 1761..1920] met SAR=1:1 en DAR=9:16                    |
|  - Verplichte generatie van stilstaand 9:16 preview-frame vóór volledige render   |
|  ==> [GATE 3 in GUI: Visuele keuring 9:16 Preview + YouTube/Instagram teksten]    |
+-----------------------------------------------------------------------------------+
                                         |
                                         v
+-----------------------------------------------------------------------------------+
| STAP 6: PUBLICATIE, ARCHIVERING & IN-PLACE UPDATE                                 |
|  - YouTube upload (Preek + Shorts) én directe in-place beschrijvings-update       |
|  - Kant-en-klare Instagram Reels export (MP4 + kopieerbare caption & hashtags)    |
|  - Volledige SQLite SSOT registratie (sermons.db schema v3)                       |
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
│   │   ├── state_machine.rs        // Statig HFSM voor de 6 stappen & 3 menselijke Gates
│   │   ├── audio_zones.rs          // Zone-detectie wiskunde, vaste gain & crossfade-plan
│   │   ├── transcript_align.rs     // Uitlijning Whisper-segmenten <-> Brontekst & Q&A parser
│   │   ├── metadata_builder.rs     // Deterministische opbouw YouTube/Instagram + Locked Footer
│   │   └── shorts_compositor.rs    // Filter-complex builder (Stack-layout + SAR 1:1 invariant)
│   ├── storage/
│   │   ├── mod.rs
│   │   ├── schema_v3.rs            // Non-destructieve migratie van sermons.db (v2 -> v3)
│   │   └── repository.rs           // CRUD voor videos, sermons, audio_zones, chapters, shorts
│   ├── services/
│   │   ├── mod.rs
│   │   ├── ffmpeg_runner.rs        // Trait-gebaseerde FFmpeg/FFprobe abstractie (mockable)
│   │   ├── ollama_client.rs        // Lokale LLM client (qwen3.5:9b / gemma4)
│   │   └── youtube_client.rs       // OAuth2 (readonly + upload + force-ssl) & videos.insert/update
│   └── ui/
│       ├── mod.rs
│       ├── theme.rs                // Tokens, afmetingen & 3-way appearance visuals sync
│       ├── studio_shell.rs         // egui-macview 3-koloms SplitView (Sidebar, Canvas, Inspector)
│       ├── step_ingest_cut.rs      // Stap 1 & Gate 1 (MacTrimScrubber, golfvorm, start/eind)
│       ├── step_audio_zones.rs     // Stap 2 & 3 (MacLevelIndicator, Zone A/B, A/B preview)
│       ├── step_text_metadata.rs   // Stap 4 & Gate 2 (MacSegmentedControl, MacTableView, MacTokenField)
│       └── step_shorts_studio.rs   // Stap 5 & Gate 3 (9:16 Frame Preview, SRT-tabel, YT/IG export)
└── tests/
    ├── architecture_guard_tests.rs // Centrale GL-1015 bewaker (0% const, eSLOC, GUI subsystem)
    └── keryx_core_invariants_tests.rs
```

---

## 4. Normatieve Testspecificaties (`TC-KRX-001` .. `TC-KRX-022`)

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
| **`TC-KRX-019`** | Step 1 & 2 Ingest, Cut & Audio-Zones | `StepIngestCut` & `StepAudioZones` tonen `MacPathControl` voor preekscript en videobestand; `MacTrimScrubber` met 64-bar genormaliseerde golfvorm (`.waveform(&waveform)`) en gemarkeerde `MacTimelineZone`s (`ClosedMic` 0..351s, `OpenMic` 351..3849s), versleepbare in/out handles en playhead; `MacLevelIndicator` voor LUFS monitoring (-44.0 raw vs -13.0 restored) en True Peak (-1.0 dB); `MacProgressIndicator` (`Bar` & `Spinning`); Gate 1 Approval Button (`MacButtonCell`). |
| **`TC-KRX-020`** | Step 3 Text & YouTube Metadata | `StepTextMetadata` bevat `MacSegmentedControl` voor omschakeling tussen Uitgeschreven Preek (.md) en YouTube Metadata; invoer via `MacInputCell` en `MacCard` (0% raw `text_edit_*`); `MacTableView` voor Hoofdstukken en Q&A vraag/antwoord-paren; `MacTokenField` voor YouTube tags met budget teller (`<= 500` tekens); vergrendelde kerk-footer uit `ChurchProfile` (`www.ebghetbaken.nl`, `evangelische baptistengemeente`); Gate 2 Approval Button (`MacButtonCell`) en 'Werk YouTube-beschrijving bij' knop. |
| **`TC-KRX-021`** | Step 4 Shorts Studio & Headless UI Render Tests | `StepShortsStudio` toont 9:16 Preview weergave via `MacCard` + `MacThumbnailCell` voor geselecteerde shorts (*"Bij geen van beide!"* en *"Aan de andere kant van het graf"*); `MacTableView` voor woord-getimede `.srt` ondertitelregels; `MacSegmentedControl` + `MacTokenField` voor YouTube Shorts en Instagram Reels captions/hashtags; Gate 3 Approval Button (`MacButtonCell`, alleen actief indien preview-pad aanwezig). |
| **`TC-KRX-022`** | Three-Way Studio Appearance Mode (`Aqua`, `Anthracite`, `DarkAqua`) | Volledige 100% delegatie van alle themakleuren en oppervlaktetokens aan `egui_macview::MacTheme` (`MacAppearance::Aqua`, `Anthracite`, `DarkAqua`) en `theme.apply_to_egui(ctx)`. `Keryx` bevat 0% eigen `Color32` constructoren en 0% inline kleurdefinities. `Antraciet (Anthracite)` is de standaard rustige studio-tussenmodus met slate-oppervlakken tussen `Aqua` en `DarkAqua`. De topbalk bevat een `MacSegmentedControl` voor live omschakeling tussen de drie thema's. Invariant: `window_background` van `Anthracite` is strikt donkerder dan `Aqua` en heeft een koele slate-blauwe tint ten opzichte van `DarkAqua`. |
