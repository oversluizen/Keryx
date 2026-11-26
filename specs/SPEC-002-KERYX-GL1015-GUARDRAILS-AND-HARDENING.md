# SPEC-002: Keryx — GL-1015 Mechanical Guardrails, AST Hardening, eSLOC Compliance & Invariant Verification

- **Document ID:** SPEC-002
- **Crate Naam:** `keryx`
- **Repository Pad:** `D:\Programmeren\Keryx`
- **Status:** Normative Specification (Prerequisite Gate M0 vóór `TC-KRX-038..046`)
- **Versie:** 0.1.1-guardrails
- **Normatieve Standaarden:** GL-1015 (Regels 0 t/m 22), GL-1005, NASA JPL Power of Ten, ISO/IEC/IEEE 29119-3:2021, ISO/IEC 25010.

---

## 1. Doel & Scope (Mijlpaal 0 — Anti-Vibecode & Mechanische Verankering)

Voordat enige nieuwe functionele mijlpaal (`M1` t/m `M4`, `TC-KRX-038`..`TC-KRX-046`) in `D:\Programmeren\Keryx` wordt geprogrammeerd, wordt de repository op exact hetzelfde mechanische handhavingsniveau gebracht als de Golden Master (`egui-macview v0.8.1` en `vitrea v0.1.0`). Geen enkele regel vertrouwt op prompt-instructies; elke invariant wordt afgedwongen door `rustc`, `cargo clippy --all-targets -- -D warnings`, `tests/architecture_guard_tests.rs`, `mypka-cli.exe esloc` en `.git/hooks/pre-commit`.

---

## 2. Normatieve Eisen (`REQ-KRX-GRD-01` .. `REQ-KRX-GRD-08`)

### `REQ-KRX-GRD-01` — COTS Compiler & Clippy AST-Lints (`GL-1015 Regel 11 & 19`)
1. `Cargo.toml` definieert verplicht:
   - `[lints.rust]`: `unsafe_code = "deny"`, `dead_code = "deny"`.
   - `[lints.rustdoc]`: `broken_intra_doc_links = "deny"`.
   - `[lints.clippy]`: `unwrap_used = "deny"`, `expect_used = "deny"`, `panic = "deny"`, `todo = "deny"`, `unimplemented = "deny"`, `dbg_macro = "deny"`, `iter_over_hash_type = "deny"`.
2. `clippy.toml` in de crate-root configureert:
   - `allow-unwrap-in-tests = true`
   - `allow-expect-in-tests = true`
   - `allow-panic-in-tests = true`
   - `cognitive-complexity-threshold = 25`
   - `too-many-lines-threshold = 90`
   - `too-many-arguments-threshold = 14`
3. In `src/` zijn `.unwrap(`, `.expect(`, `#[allow(dead_code)]`, `#[allow(clippy::...)]`, `HashMap` en `HashSet` 100% verboden:
   - De 4 `.unwrap()`-aanroepen in `src/domain/text_video_linker.rs` (regels 119, 120, 176, 180) worden vervangen door getypeerde `Option`/`Result`-afhandeling (`KeryxError::Validation`).
   - De 6 `#[allow(clippy::too_many_arguments)]`-attributen (`src/services/ffmpeg_runner.rs:43,145,239`, `src/ui/sidebar_panel.rs:221`, `src/storage/repository.rs:185`, `src/domain/video_library.rs:147`) worden verwijderd door getypeerde parameter-structs en het `clippy.toml` plafond (`too-many-arguments-threshold = 14`).
   - Alle 18 `HashMap`/`HashSet`-verwijzingen in `src/` worden vervangen door deterministische `BTreeMap`/`BTreeSet`.

### `REQ-KRX-GRD-02` — NASA/Google eSLOC & Fysieke Regellimieten over `src/` én `tests/` (`GL-1015 Regel 4`)
1. `D:\Programmeren\mypka-cli\target\release\mypka-cli.exe esloc "D:\Programmeren\Keryx"` en `test_guard_modularity_limits_gl1015` in `tests/architecture_guard_tests.rs` moeten met **0 overtredingen** slagen over zowel `src/` als `tests/`:
   - `src/`: `< 300` soft / `< 400` hard eSLOC en `< 599` fysieke regels per bestand.
   - `tests/`: `< 500` eSLOC en `< 599` fysieke regels per bestand.
   - Anti-cramming: maximaal 2 `;` per regel buiten string-literals en array-types (`[T; N]`).
2. De 4 te grote testsuites worden logisch per domein-verantwoordelijkheid opgesplitst (zonder `part_a`/`part_b` of `slice_` namen conform `GL-1015 Regel 20`):
   - `tests/keryx_core_invariants_tests.rs` (`1630` regels / `1016` eSLOC) $\rightarrow$ opgesplitst in:
     - `tests/keryx_core_invariants_tests.rs` (`TC-KRX-001`..`TC-KRX-011`: Config, Locked Footer, Audio Zones, 9:16 Stack, Markdown & SQLite v3)
     - `tests/keryx_redaction_and_linker_tests.rs` (`TC-KRX-023`, `TC-KRX-028`, `TC-KRX-029`: Pastoral Redaction, Video Library Filters & Bidirectional Text-Video Linker)
     - `tests/keryx_catalog_and_reviewer_invariants_tests.rs` (`TC-KRX-032` & `TC-KRX-033` domain/catalog invariants)
   - `tests/keryx_services_tests.rs` (`782` regels / `482` eSLOC) $\rightarrow$ opgesplitst in:
     - `tests/keryx_services_tests.rs` (`TC-KRX-013`..`TC-KRX-017`: FFmpeg CLI, Ollama fallback, Whisper SRT, YouTube Payload & Pipeline Orchestrator)
     - `tests/keryx_publishing_and_media_services_tests.rs` (`TC-KRX-024`, `TC-KRX-025`, `TC-KRX-026`, `TC-KRX-030`, `TC-KRX-032`: Podcast RSS, 4 Socials, Zero-Python Preflight & Live MediaInspector)
   - `tests/keryx_ui_studio_tests.rs` (`1226` regels / `747` eSLOC) $\rightarrow$ opgesplitst in:
     - `tests/keryx_ui_studio_tests.rs` (`TC-KRX-018`..`TC-KRX-022`, `TC-KRX-027`: 3-Column Shell, Steps 1–4, 3-Way Appearance & Dutch Controles)
     - `tests/keryx_ui_workflow_and_selection_tests.rs` (`TC-KRX-031` & `TC-KRX-033`: Video Library UI, Text-Video Selector, Multi-Sentence Preservation & Gate 3 Preview)
   - `tests/keryx_youtube_tests.rs` (`1369` regels / `898` eSLOC) $\rightarrow$ opgesplitst in:
     - `tests/keryx_youtube_auth_and_refresh_tests.rs` (`TC-KRX-034` & `TC-KRX-035`: Keyring, OAuth Refresh, Loopback Login, Service Status & ProductionDbWriter)
     - `tests/keryx_youtube_download_and_publish_tests.rs` (`TC-KRX-036` & `TC-KRX-037`: `yt-dlp` Worker, Resumable `videos.insert`, `videos.update` & Controle 2 Gate)

### `REQ-KRX-GRD-03` — Centrale `validate_invariants(&self)` & Bit-Exacte `Actie -> Undo -> Redo` (`GL-1015 Regel 12 & 13`)
1. `StudioShell`, `StepIngestCut`, `StepAudioZones`, `StepTextMetadata` en `StepShortsStudio` implementeren elk `pub fn validate_invariants(&self) -> Result<(), String>`:
   - `StepIngestCut::validate_invariants`: controleert `in_point_sec.is_finite()`, `out_point_sec > in_point_sec`, `duration_sec >= out_point_sec`, alle `selected_transcript_segments` binnen `0..transcript.segments.len()`, en `RedactionPlan::new` validatie wanneer `redactions` niet leeg is.
   - `StepAudioZones::validate_invariants`: controleert eindigheid van `zone_split_sec`, `closed_mic_lufs`, `open_mic_lufs`, `restored_lufs`, `true_peak_db` en `(0.0..=1.0).contains(&progress)`.
   - `StepTextMetadata::validate_invariants`: controleert `selected_tab < 3`, niet-lege `locked_church_footer`, en dat alle geselecteerde tabel-indices binnen `chapters` en `qa_pairs` vallen.
   - `StepShortsStudio::validate_invariants`: controleert `(0.0..=100.0).contains(&camera_crop_x_pct)`, `highlights.len() <= TimeScales::max_short_highlights()`, en dat `gate3_approved` nooit `true` is zonder een geldig preview-pad en geldige duur (`can_approve_gate3()`).
   - `StudioShell::validate_invariants`: roept alle vier de `step_*.validate_invariants()` aan plus validatie van `sidebar_width`, `inspector_width` en `appearance_idx < 3`.
2. Elke tab- of state-mutatie via `StudioShell` ondersteunt een deterministische `Actie -> Undo -> Redo` roundtrip waarbij $\text{State}_0 \to \text{State}_1 \neq \text{State}_0 \xrightarrow{\text{Undo}} \text{State}_0 \xrightarrow{\text{Redo}} \text{State}_1$ bit-exact geldt én `shell.validate_invariants().is_ok()` in elke tussenstaat slaagt.

### `REQ-KRX-GRD-04` — Battery-Efficiency, Zero-I/O in Paint-Pass & Safe `eframe` Startup (`GL-1015 Regel 10 & 18`)
1. `.cargo/config.toml` configureert de 8 MB Windows main-thread stack (`link-arg=/STACK:8388608`).
2. `src/main.rs` behoudt `#![cfg_attr(not(test), windows_subsystem = "windows")]` en configureert `eframe::NativeOptions` met `persist_window: false`.
3. Bij rust (`!shell.youtube.is_busy() && !shell.step_ingest.is_inspecting_media && !shell.step_shorts.is_generating_preview && !shell.step_audio.is_processing`) roept `StudioShell::show` **nooit** `request_repaint()` of `request_repaint_after(Duration::ZERO)` aan (`repaint_delay > Duration::ZERO` na 2 opstartframes).
4. Geen enkel UI-renderbestand in `src/ui/` (buiten de achtergrond-worker `src/ui/media_preview_worker.rs` en `src/ui/studio_seeder.rs`) mag `std::fs` of `serde_json` importeren of aanroepen tijdens de `show(&mut self, ui: &mut Ui)` paint-pass.

### `REQ-KRX-GRD-05` — NIB-First & Stack/Form Spacing Discipline in `src/ui/` (`AGENTS.md §3` & `GL-1015 Regel 5`)
1. De 64 handmatige `.add_space(...)` aanroepen in `src/ui/` worden geëlimineerd door de ingebouwde spacing- en layout-engines van `egui-macview` (`MacStackView::vertical().spacing(...)`, `MacForm`, `MacCard`, `MacToolbar`) en waar nodig een enkel declaratief layout-helperpad in `src/ui/theme.rs`, zodat `tests/architecture_guard_tests.rs` elke directe `.add_space(` aanroep in de 9 UI-paneelbestanden verbiedt.

### `REQ-KRX-GRD-06` — Pre-Commit Hook & `mypka-cli.exe` Integratie (`GL-1015 Regel 14 & 16`)
1. `D:\Programmeren\mypka-cli\target\release\mypka-cli.exe init-guard "D:\Programmeren\Keryx"` installeert de canonieke `.git/hooks/pre-commit` hook.
2. `tests/architecture_guard_tests.rs` verifieert dat `.git/hooks/pre-commit` aanwezig is, `mypka-cli.exe` aanroept en **0% `.py`-scripts** bevat.

### `REQ-KRX-GRD-07` — 100%-Spec Wet Structuur (`specs/SPEC-*.md`) (`GL-1015 Regel 1 & 17`)
1. Alle specificaties leven onder `D:\Programmeren\Keryx\specs\SPEC-*.md` (`specs/SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` en `specs/SPEC-002-KERYX-GL1015-GUARDRAILS-AND-HARDENING.md`, waarbij `README.md` naar `specs/SPEC-001-...` verwijst).
2. `tests/architecture_guard_tests.rs` controleert mechanisch dat elk `specs/SPEC-*.md` bestand zowel een combinatorische toestandsmatrix als een `## Volledigheids-Audit` sectie bevat.

### `REQ-KRX-GRD-08` — Self-Checking Golden Master `tests/architecture_guard_tests.rs`
1. Elke guard-functie in `tests/architecture_guard_tests.rs` bevat een positieve zelf-test (synthetische slechte code-string die aantoonbaar door de guard wordt geweigerd) zodat een guard nooit per ongeluk tot een no-op kan verworden.

---

## 3. Combinatorische Verificatie- & Toestandsmatrix (`GL-1015 Regel 17`)

| Target / Guardrail | Modifiers / Trigger | Input / Conditie | Verwachte Staat & Mechanische Gate (`TC-KRX-GRD-*`) |
| :--- | :--- | :--- | :--- |
| **`Cargo.toml` & `rustc` / `clippy`** | `cargo clippy --all-targets -- -D warnings` | Productiecode in `src/` met `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `dbg!()`, `unsafe`, `dead_code` of `HashMap`/`HashSet` iteratie | **BLOCKED (Compile Error)**: Geweigerd door `[lints.rust]` / `[lints.clippy]` én door `test_guard_ast_hygiene_and_zero_dead_code` (`TC-KRX-GRD-01`). |
| **Bestandsomvang (`src/` & `tests/`)** | `mypka-cli.exe esloc` & `cargo test --test architecture_guard_tests` | Bestand in `src/` $\ge 300$ eSLOC of in `tests/` $\ge 500$ eSLOC of $\ge 599$ fysieke regels of $\ge 3$ `;` op één regel | **BLOCKED (Test/CLI Failure)**: Geweigerd door `test_guard_modularity_limits_gl1015` en `mypka-cli.exe esloc` (`TC-KRX-GRD-02`). |
| **UI Spacing & Primitives (`src/ui/`)** | `cargo test --test architecture_guard_tests` | Bestand in `src/ui/` (buiten `theme.rs`) roept `ui.add_space(`, `ScrollArea::` of `text_edit_*(` aan | **BLOCKED (Test Failure)**: Geweigerd door `test_guard_pure_macview_appkit_widgets_and_zero_add_space` (`TC-KRX-GRD-03`). |
| **UI Paint-Pass I/O & Battery Idle** | `StudioShell::show(ui)` bij `is_busy() == false` (na 2 frames) | Geen actieve achtergrond-worker (`youtube`, `media_rx`, `preview_rx`) | **IDLE (`repaint_delay > Duration::ZERO`)** + `0` verwijzingen naar `std::fs` / `serde_json` in UI paint-modules (`TC-KRX-GRD-04`). |
| **State Containers (`StudioShell` & Steps 1–4)** | `shell.validate_invariants()` & `Actie -> Undo -> Redo` | Elke geldige UI-actie gevolgd door `shell.undo()` en `shell.redo()`; of een corrupte staat (`in_point >= out_point`, `gate3_approved` zonder preview) | Geldige roundtrip herstelt $\text{State}_0$ en $\text{State}_1$ bit-exact met `validate_invariants() == Ok(())`; corrupte staat retourneert `Err(reason)` (`TC-KRX-GRD-05`). |
| **Windows GUI Entrypoint & Stack** | `cargo test --test architecture_guard_tests` | `src/main.rs` en `.cargo/config.toml` | Vereist `#![cfg_attr(not(test), windows_subsystem = "windows")]`, `persist_window: false` en `/STACK:8388608` (`TC-KRX-GRD-06`). |
| **Git Pre-Commit & Spec Directory** | `git commit` / `mypka-cli.exe init-guard` | `.git/hooks/pre-commit` en `specs/SPEC-*.md` | Hook roept `mypka-cli.exe ssot-check --auto-sync` aan (`0% .py`); alle specs staan in `specs/` met kruistabel en `Volledigheids-Audit` (`TC-KRX-GRD-07`). |

---

## 4. Volledigheids-Audit (`GL-1015 Regel 17` — 100% Dekking van Bestaande Overtredingen)

Onderstaande tabel legt **elke** door `mypka-cli.exe esloc` en `rg` gevonden overtreding in `D:\Programmeren\Keryx` vast met de exacte herstelactie in Mijlpaal 0:

| # | Bestandspad in `D:\Programmeren\Keryx` | Huidige Bevinding / Overtreding | Normatieve Herstelactie in Mijlpaal 0 (`SPEC-002`) | Verificatie-Test |
| :- | :--- | :--- | :--- | :--- |
| **1** | `Cargo.toml` | Mist `[lints.rust]`, `[lints.rustdoc]` en `[lints.clippy]`. | Voeg de 10 verplichte `deny`/`forbid` lints toe en registreer de opgesplitste `[[test]]`-targets. | `TC-KRX-GRD-01` |
| **2** | `clippy.toml` *(nieuw)* | Bestand ontbreekt. | Maak `clippy.toml` aan met test-unwrap/expect toelating en functie-complexiteitsplafonds (`25` / `90` / `14`). | `TC-KRX-GRD-01` |
| **3** | `.cargo/config.toml` *(nieuw)* | Bestand ontbreekt (`8 MB` Windows stack guard). | Configureer `[target.x86_64-pc-windows-msvc]` met `rustflags = ["-C", "link-arg=/STACK:8388608"]`. | `TC-KRX-GRD-06` |
| **4** | `.git/hooks/pre-commit` | Ontbreekt of niet verankerd. | Installeer via `mypka-cli.exe init-guard` en verifieer in `architecture_guard_tests.rs`. | `TC-KRX-GRD-07` |
| **5** | `src/domain/text_video_linker.rs` | `4×` `.unwrap()` op regels 119, 120, 176 en 180. | Vervang door veilige `.first()` / `.last()` pattern-matching met `KeryxError::Validation`. | `TC-KRX-GRD-01` |
| **6** | `src/services/ffmpeg_runner.rs` | `3×` `#[allow(clippy::too_many_arguments)]` op regels 43, 145 en 239. | Verwijder de `#[allow(...)]`-attributen (gedekt door `clippy.toml` drempel `14`). | `TC-KRX-GRD-01` |
| **7** | `src/ui/sidebar_panel.rs` | `1×` `#[allow(clippy::too_many_arguments)]` (r. 221) + `3×` `.add_space(`. | Verwijder `#[allow(...)]` en vervang `.add_space(` door `MacStackView`/container-padding. | `TC-KRX-GRD-01`, `TC-KRX-GRD-03` |
| **8** | `src/storage/repository.rs` | `1×` `#[allow(clippy::too_many_arguments)]` op regel 185. | Verwijder `#[allow(...)]`. | `TC-KRX-GRD-01` |
| **9** | `src/domain/video_library.rs` | `1×` `#[allow(clippy::too_many_arguments)]` op regel 147. | Verwijder `#[allow(...)]`. | `TC-KRX-GRD-01` |
| **10** | `src/domain/state_machine.rs` | `3×` `HashMap` op regels 4, 51 en 68. | Vervang door `std::collections::BTreeMap`. | `TC-KRX-GRD-01` |
| **11** | `src/domain/metadata_builder.rs` | `2×` `HashSet` op regels 5 en 87. | Vervang door `std::collections::BTreeSet`. | `TC-KRX-GRD-01` |
| **12** | `src/domain/transcript_align.rs` | `3×` `HashMap` op regels 3, 41 en 114. | Vervang door `std::collections::BTreeMap`. | `TC-KRX-GRD-01` |
| **13** | `src/storage/catalog_loader.rs` | `2×` `HashSet` op regels 11 en 192. | Vervang door `std::collections::BTreeSet`. | `TC-KRX-GRD-01` |
| **14** | `src/services/youtube_listing.rs` | `2×` `HashSet`/`HashMap` op regels 159 en 162. | Vervang door `BTreeSet` en `BTreeMap`. | `TC-KRX-GRD-01` |
| **15** | `src/services/whisper_runner.rs` | `4×` `HashMap` op regels 6, 65, 136 en 159. | Vervang door `std::collections::BTreeMap`. | `TC-KRX-GRD-01` |
| **16** | `src/ui/youtube_panel.rs` | `2×` `HashMap` (regels 13, 27) + `3×` `.add_space(`. | Vervang `HashMap` door `BTreeMap` en elimineer `.add_space(`. | `TC-KRX-GRD-01`, `TC-KRX-GRD-03` |
| **17** | `src/ui/inspector_panel.rs` | `19×` `.add_space(`. | Vervang door `MacStackView::vertical().spacing(...)` en `MacCard`-layout. | `TC-KRX-GRD-03` |
| **18** | `src/ui/step_text_metadata.rs` | `10×` `.add_space(` + mist `validate_invariants(&self)`. | Vervang `.add_space(` en implementeer `validate_invariants(&self)`. | `TC-KRX-GRD-03`, `TC-KRX-GRD-05` |
| **19** | `src/ui/transcript_selector_panel.rs` | `7×` `.add_space(`. | Vervang door `MacStackView::vertical().spacing(...)`. | `TC-KRX-GRD-03` |
| **20** | `src/ui/step_audio_zones.rs` | `7×` `.add_space(` + mist `validate_invariants(&self)`. | Vervang `.add_space(` en implementeer `validate_invariants(&self)`. | `TC-KRX-GRD-03`, `TC-KRX-GRD-05` |
| **21** | `src/ui/step_shorts_studio.rs` | `7×` `.add_space(` + mist `validate_invariants(&self)`. | Vervang `.add_space(` en implementeer `validate_invariants(&self)`. | `TC-KRX-GRD-03`, `TC-KRX-GRD-05` |
| **22** | `src/ui/video_library_panel.rs` | `5×` `.add_space(`. | Vervang door `MacStackView::vertical().spacing(...)`. | `TC-KRX-GRD-03` |
| **23** | `src/ui/step_ingest_cut.rs` | `3×` `.add_space(` + mist `validate_invariants(&self)`. | Vervang `.add_space(` en implementeer `validate_invariants(&self)`. | `TC-KRX-GRD-03`, `TC-KRX-GRD-05` |
| **24** | `src/ui/studio_shell.rs` | Mist `validate_invariants(&self)`. | Implementeer `validate_invariants(&self)` die alle 4 stappen en shell-dimensies verifieert. | `TC-KRX-GRD-05` |
| **25** | `tests/keryx_core_invariants_tests.rs` | `1630` fysieke regels (`\ge 599`), `1016` eSLOC (`\ge 500`). | Splits op in 3 domein-specifieke testbestanden, elk $< 550$ regels en $< 450$ eSLOC. | `TC-KRX-GRD-02` |
| **26** | `tests/keryx_services_tests.rs` | `782` fysieke regels (`\ge 599`), `482` eSLOC. | Splits op in 2 domein-specifieke testbestanden, elk $< 450$ regels en $< 300$ eSLOC. | `TC-KRX-GRD-02` |
| **27** | `tests/keryx_ui_studio_tests.rs` | `1226` fysieke regels (`\ge 599`), `747` eSLOC (`\ge 500`). | Splits op in 2 domein-specifieke testbestanden, elk $< 550$ regels en $< 420$ eSLOC. | `TC-KRX-GRD-02` |
| **28** | `tests/keryx_youtube_tests.rs` | `1369` fysieke regels (`\ge 599`), `898` eSLOC (`\ge 500`). | Splits op in 2 domein-specifieke testbestanden, elk $< 550$ regels en $< 460$ eSLOC. | `TC-KRX-GRD-02` |
| **29** | `tests/architecture_guard_tests.rs` | Mist checks voor `tests/` eSLOC, AST-lints, `.git/hooks/pre-commit`, `.add_space(`, `validate_invariants`, Undo/Redo en `specs/SPEC-*.md`. | Breid uit met `TC-KRX-GRD-01`..`07` inclusief positieve zelf-checks (onder $< 500$ eSLOC). | `TC-KRX-GRD-01`..`07` |
