//! Golden Master Architecture Guardrail Suite for Keryx (`SPEC-002`, `TC-KRX-GRD-01`..`07`).
//!
//! Normative References:
//! - GL-1005: Code for anything a machine could tell you got wrong.
//! - GL-1015: Industry Software Engineering & Red-COTS Standards (Regels 0 t/m 22).

use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
use egui_macview::theme::{MacAppearance, MacTheme};
use std::fs;
use std::path::{Path, PathBuf};

/// Allowed dimensionless mathematical ratios and identity scalars.
const ALLOWED_RATIOS: &[f64] = &[0.0, 0.5, 1.0, 2.0];
const MAX_PHYSICAL_LINES: usize = 599;
const MAX_SRC_ESLOC: usize = 300;
const MAX_TEST_ESLOC: usize = 500;

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
}

fn calculate_esloc(content: &str) -> usize {
    let mut esloc = 0;
    let mut in_block = false;
    for line in content.lines() {
        let mut trimmed = line.trim();
        if in_block {
            if let Some(pos) = trimmed.find("*/") {
                in_block = false;
                trimmed = trimmed[pos + 2..].trim();
            } else {
                continue;
            }
        }
        while let Some(pos) = trimmed.find("/*") {
            if let Some(end) = trimmed[pos + 2..].find("*/") {
                trimmed = trimmed[pos + 2 + end + 2..].trim();
            } else {
                in_block = true;
                trimmed = trimmed[..pos].trim();
                break;
            }
        }
        if !trimmed.is_empty() && !trimmed.starts_with("//") {
            esloc += 1;
        }
    }
    esloc
}

fn strip_comments_and_strings(content: &str) -> String {
    let mut result = String::with_capacity(content.len());
    let chars: Vec<char> = content.chars().collect();
    let len = chars.len();
    let mut idx = 0;
    let mut in_block_comment = 0;

    while idx < len {
        if in_block_comment > 0 {
            if idx + 1 < len && chars[idx] == '*' && chars[idx + 1] == '/' {
                in_block_comment -= 1;
                idx += 2;
            } else {
                result.push(if chars[idx] == '\n' { '\n' } else { ' ' });
                idx += 1;
            }
            continue;
        }
        if idx + 1 < len && chars[idx] == '/' && chars[idx + 1] == '/' {
            while idx < len && chars[idx] != '\n' {
                result.push(' ');
                idx += 1;
            }
            continue;
        }
        if idx + 1 < len && chars[idx] == '/' && chars[idx + 1] == '*' {
            in_block_comment += 1;
            result.push_str("  ");
            idx += 2;
            continue;
        }
        if chars[idx] == '"' {
            result.push(' ');
            idx += 1;
            while idx < len && chars[idx] != '"' {
                if chars[idx] == '\\' && idx + 1 < len {
                    result.push_str("  ");
                    idx += 2;
                } else {
                    result.push(if chars[idx] == '\n' { '\n' } else { ' ' });
                    idx += 1;
                }
            }
            if idx < len && chars[idx] == '"' {
                result.push(' ');
                idx += 1;
            }
            continue;
        }
        result.push(chars[idx]);
        idx += 1;
    }
    result
}

fn extract_float_literals(line: &str) -> Vec<f64> {
    let mut floats = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut idx = 0;
    while idx < len {
        if chars[idx].is_ascii_digit() {
            if idx > 0
                && (chars[idx - 1].is_alphanumeric()
                    || chars[idx - 1] == '_'
                    || chars[idx - 1] == '.')
            {
                idx += 1;
                continue;
            }
            let start = idx;
            while idx < len && chars[idx].is_ascii_digit() {
                idx += 1;
            }
            if idx < len && chars[idx] == '.' {
                if idx + 1 < len && chars[idx + 1] == '.' {
                    idx += 1;
                    continue;
                }
                if idx + 1 < len && chars[idx + 1].is_ascii_digit() {
                    idx += 1;
                    while idx < len && chars[idx].is_ascii_digit() {
                        idx += 1;
                    }
                    let num_str: String = chars[start..idx].iter().collect();
                    if let Ok(val) = num_str.parse::<f64>() {
                        floats.push(val);
                    }
                }
            }
        }
        idx += 1;
    }
    floats
}

fn check_ast_violations_in_source(rel: &str, raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let stripped = strip_comments_and_strings(raw);
    for (line_idx, line) in stripped.lines().enumerate() {
        for forbidden in [
            ".unwrap(",
            ".expect(",
            "allow(dead_code)",
            "allow(clippy::",
            "HashMap",
            "HashSet",
        ] {
            if line.contains(forbidden) {
                out.push(format!(
                    "  - {rel}:{}: Forbidden AST construct `{forbidden}`",
                    line_idx + 1
                ));
            }
        }
    }
    out
}

fn check_ui_widget_and_spacing_violations(rel: &str, raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let stripped = strip_comments_and_strings(raw);
    let is_theme = rel.ends_with("theme.rs");
    let is_worker = rel.ends_with("media_preview_worker.rs") || rel.ends_with("studio_seeder.rs");
    for (line_idx, line) in stripped.lines().enumerate() {
        let ln = line_idx + 1;
        if line.contains("ScrollArea::") {
            out.push(format!("  - {rel}:{ln}: Raw egui::ScrollArea forbidden. Use MacScrollView."));
        }
        if line.contains("text_edit_singleline(") || line.contains("text_edit_multiline(") {
            out.push(format!("  - {rel}:{ln}: Raw egui text_edit forbidden. Use MacInputCell or MacCard."));
        }
        if !is_theme && line.contains(".add_space(") {
            out.push(format!("  - {rel}:{ln}: Manual .add_space( forbidden in UI panels (`REQ-KRX-GRD-05`)."));
        }
        if !is_worker && (line.contains("std::fs") || line.contains("serde_json")) {
            out.push(format!("  - {rel}:{ln}: Disk I/O or JSON parsing (`std::fs`/`serde_json`) forbidden in UI view modules (`REQ-KRX-GRD-04`)."));
        }
    }
    out
}

#[test]
fn test_guard_zero_magic_numbers_and_hardcoded_colors() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);
    assert!(!files.is_empty());

    let mut violations = Vec::new();
    for file_path in &files {
        let file_str = file_path.to_string_lossy();
        let content = fs::read_to_string(file_path).unwrap();
        let rel = file_path.strip_prefix(manifest_dir).unwrap_or(file_path).to_string_lossy();

        if !file_str.contains("theme") && !file_str.contains("token") && !file_str.contains("config") {
            let stripped = strip_comments_and_strings(&content);
            for (line_idx, line) in stripped.lines().enumerate() {
                for val in extract_float_literals(line) {
                    if !ALLOWED_RATIOS.iter().any(|&r| (val - r).abs() < 1e-6) {
                        violations.push(format!("  - {rel}:{}: Disallowed numeric literal `{val}`", line_idx + 1));
                    }
                }
            }
        }

        for (line_idx, original_line) in content.lines().enumerate() {
            let code_part = original_line.split("//").next().unwrap_or("").trim();
            for pat in [
                "Color32::from_rgb(",
                "Color32::from_rgba_premultiplied(",
                "Color32::from_rgba_unmultiplied(",
                "Color32::from_hex(",
                "Color32::from_gray(",
            ] {
                if code_part.contains(pat) {
                    violations.push(format!("  - {rel}:{}: Inline color constructor `{pat}` forbidden", line_idx + 1));
                }
            }
        }
    }
    assert!(violations.is_empty(), "Magic Number / Color Guard:\n{}", violations.join("\n"));
}

#[test]
fn test_guard_ast_hygiene_and_cargo_lints_tc_krx_grd_01() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo_toml = fs::read_to_string(manifest_dir.join("Cargo.toml")).unwrap();
    for req_lint in [
        "unsafe_code = \"deny\"",
        "dead_code = \"deny\"",
        "unwrap_used = \"deny\"",
        "todo = \"deny\"",
        "iter_over_hash_type = \"deny\"",
    ] {
        assert!(cargo_toml.contains(req_lint), "Cargo.toml missing lint `{req_lint}`");
    }
    let lib_rs = fs::read_to_string(manifest_dir.join("src/lib.rs")).unwrap();
    assert!(
        lib_rs.contains("clippy::expect_used") && lib_rs.contains("clippy::panic"),
        "src/lib.rs must deny clippy::expect_used and clippy::panic"
    );
    assert!(manifest_dir.join("clippy.toml").is_file(), "clippy.toml must exist");

    // Positive self-check (`REQ-KRX-GRD-08`)
    assert!(!check_ast_violations_in_source("bad.rs", "let x = opt.unwrap();").is_empty());
    assert!(!check_ast_violations_in_source("bad.rs", "use std::collections::HashMap;").is_empty());
    assert!(!check_ast_violations_in_source("bad.rs", "#[allow(clippy::too_many_arguments)]").is_empty());

    let mut files = Vec::new();
    collect_rs_files(&manifest_dir.join("src"), &mut files);
    let mut violations = Vec::new();
    for file_path in &files {
        let rel = file_path.strip_prefix(manifest_dir).unwrap_or(file_path).to_string_lossy();
        let raw = fs::read_to_string(file_path).unwrap();
        violations.extend(check_ast_violations_in_source(&rel, &raw));
    }
    assert!(violations.is_empty(), "TC-KRX-GRD-01 AST Hygiene Violations:\n{}", violations.join("\n"));
}

#[test]
fn test_guard_modularity_limits_gl1015_tc_krx_grd_02() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut violations = Vec::new();

    for (dir_name, max_esloc) in [("src", MAX_SRC_ESLOC), ("tests", MAX_TEST_ESLOC)] {
        let mut files = Vec::new();
        collect_rs_files(&manifest_dir.join(dir_name), &mut files);
        assert!(!files.is_empty());

        for file_path in &files {
            let rel = file_path.strip_prefix(manifest_dir).unwrap_or(file_path).to_string_lossy();
            let fname = file_path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if fname.contains("part_") || fname.contains("slice_") || fname.ends_with("_ts.rs") {
                violations.push(format!("  - {rel}: Forbidden slice/part filename (`GL-1015 Regel 20`)"));
            }
            let content = fs::read_to_string(file_path).unwrap();
            let physical = content.lines().count();
            let esloc = calculate_esloc(&content);

            if physical >= MAX_PHYSICAL_LINES {
                violations.push(format!("  - {rel}: {physical} physical lines >= {MAX_PHYSICAL_LINES}"));
            }
            if esloc >= max_esloc {
                violations.push(format!("  - {rel}: {esloc} eSLOC >= {max_esloc}"));
            }
            for (line_idx, line) in content.lines().enumerate() {
                let code_part = line.split("//").next().unwrap_or("").trim();
                if !code_part.contains('"') && !code_part.ends_with('\\') {
                    let cleaned = code_part.replace("; 2]", "]").replace("; 3]", "]").replace("; 4]", "]");
                    if cleaned.matches(';').count() >= 3 {
                        violations.push(format!("  - {rel}:{}: Multi-statement cramming (>=3 `;`)", line_idx + 1));
                    }
                }
            }
        }
    }
    assert!(violations.is_empty(), "TC-KRX-GRD-02 eSLOC / Modularity Violations:\n{}", violations.join("\n"));
}

#[test]
fn test_guard_pure_macview_widgets_and_zero_add_space_tc_krx_grd_03_04() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(!check_ui_widget_and_spacing_violations("src/ui/panel.rs", "ui.add_space(8.0);").is_empty());
    assert!(!check_ui_widget_and_spacing_violations("src/ui/panel.rs", "use std::fs;").is_empty());

    let mut files = Vec::new();
    collect_rs_files(&manifest_dir.join("src").join("ui"), &mut files);
    let mut violations = Vec::new();
    for file_path in &files {
        let rel = file_path.strip_prefix(manifest_dir).unwrap_or(file_path).to_string_lossy().replace('\\', "/");
        let raw = fs::read_to_string(file_path).unwrap();
        violations.extend(check_ui_widget_and_spacing_violations(&rel, &raw));
    }
    assert!(violations.is_empty(), "TC-KRX-GRD-03/04 UI Spacing & Zero-I/O Violations:\n{}", violations.join("\n"));
}

#[test]
fn test_guard_state_invariants_undo_redo_and_battery_idle_tc_krx_grd_04_05() {
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    // Initial state must pass validate_invariants (`REQ-KRX-GRD-03`)
    assert!(shell.validate_invariants().is_ok(), "Initial StudioShell invariants failed: {:?}", shell.validate_invariants());

    // Actie -> Undo -> Redo bit-exact roundtrip (`GL-1015 Regel 13`)
    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    shell.set_active_tab(StudioTab::AudioZones);
    assert_eq!(shell.active_tab, StudioTab::AudioZones);
    assert!(shell.validate_invariants().is_ok());

    shell.undo();
    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    assert!(shell.validate_invariants().is_ok());

    shell.redo();
    assert_eq!(shell.active_tab, StudioTab::AudioZones);
    assert!(shell.validate_invariants().is_ok());

    // Corrupting state must be caught by validate_invariants
    let saved_in = shell.step_ingest.in_point_sec;
    shell.step_ingest.in_point_sec = shell.step_ingest.out_point_sec + 10.0;
    assert!(shell.validate_invariants().is_err(), "Inverted in/out bounds must fail validate_invariants()");
    shell.step_ingest.in_point_sec = saved_in;
    assert!(shell.validate_invariants().is_ok());

    // Battery-Efficiency Idle Check: when no background job is running, repaint_delay must be > Duration::ZERO after 2 warm-up frames
    shell.youtube.jobs.refreshing = false;
    shell.youtube.jobs.publishing = false;
    shell.step_ingest.is_inspecting_media = false;
    shell.step_shorts.is_generating_preview = false;
    shell.step_audio.is_processing = false;

    let ctx = egui::Context::default();
    for _ in 0..2 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            shell.show(ui);
        });
        out.textures_delta.clear();
    }
    let idle_out = ctx.run_ui(egui::RawInput::default(), |ui| {
        shell.show(ui);
    });
    let repaint_delay = idle_out
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.repaint_delay)
        .unwrap_or(std::time::Duration::MAX);
    assert!(
        repaint_delay > std::time::Duration::ZERO,
        "TC-KRX-GRD-04 Battery Idle violation: StudioShell requested continuous 0ms repaint while idle!"
    );
}

#[test]
fn test_guard_windows_subsystem_stack_precommit_and_specs_tc_krx_grd_06_07() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let main_rs = fs::read_to_string(manifest_dir.join("src/main.rs")).unwrap();
    assert!(
        main_rs.contains("#![cfg_attr(not(test), windows_subsystem = \"windows\")]"),
        "src/main.rs missing mandatory windows_subsystem attribute"
    );
    let cargo_cfg = fs::read_to_string(manifest_dir.join(".cargo/config.toml")).expect(".cargo/config.toml must exist");
    assert!(cargo_cfg.contains("/STACK:8388608"), ".cargo/config.toml must configure 8 MB stack");

    let pre_commit = manifest_dir.join(".git/hooks/pre-commit");
    assert!(pre_commit.is_file(), ".git/hooks/pre-commit must be installed via mypka-cli.exe init-guard");
    let hook_src = fs::read_to_string(&pre_commit).unwrap();
    assert!(
        hook_src.contains("mypka-cli.exe") && !hook_src.contains(".py"),
        ".git/hooks/pre-commit must invoke mypka-cli.exe with zero .py scripts"
    );

    let spec2 = fs::read_to_string(manifest_dir.join("specs/SPEC-002-KERYX-GL1015-GUARDRAILS-AND-HARDENING.md"))
        .expect("specs/SPEC-002 must exist");
    assert!(
        spec2.contains("Combinatorische") && spec2.contains("## 4. Volledigheids-Audit"),
        "SPEC-002 must contain both a combinatorial state matrix and a Volledigheids-Audit section (`GL-1015 Regel 17`)"
    );
}
