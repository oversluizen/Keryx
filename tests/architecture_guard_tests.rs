//! Golden Master Architecture Guardrail Suite.
//!
//! Normative References:
//! - GL-1005: Code for anything a machine could tell you got wrong.
//! - GL-1015: Industry Software Engineering & Testing Standards:
//!   - Regel 0: De Verankeringswet (Eerst Verankeren, Dan Pas Bouwen).
//!   - Regel 3: Zero Magic Numbers (100% Data-Driven from tokens/theme/constants).
//!   - Regel 4: NASA/Google eSLOC Modularity Limit (< 400 eSLOC, < 599 physical lines).
//!   - Regel 10 / §3.3: Windows Desktop GUI Subsystem Invariant (#![cfg_attr(not(test), windows_subsystem = "windows")]).
//!   - Regel 12: Zero Hardcoded Colors & Dynamic Appearance Resolvers.
//!   - Sectie 2: "Boring Architecture, Strict Invariants" (No premature generalization).
//!
//! This suite serves as the Golden Master template across all ecosystem projects.

use std::fs;
use std::path::{Path, PathBuf};

/// Allowed dimensionless mathematical ratios and identity scalars.
const ALLOWED_RATIOS: &[f64] = &[0.0, 0.5, 1.0, 2.0];

/// Recursively collects all `.rs` files under a directory.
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

/// Computes executable Source Lines of Code (eSLOC) excluding comments and empty lines.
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

/// Strips comments (`//...` and `/*...*/`) and string literals (`"..."`) from source code,
/// preserving newlines and line indices for accurate violation reporting.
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
                if chars[idx] == '\n' {
                    result.push('\n');
                } else {
                    result.push(' ');
                }
                idx += 1;
            }
            continue;
        }

        // Line comment
        if idx + 1 < len && chars[idx] == '/' && chars[idx + 1] == '/' {
            while idx < len && chars[idx] != '\n' {
                result.push(' ');
                idx += 1;
            }
            continue;
        }

        // Block comment start
        if idx + 1 < len && chars[idx] == '/' && chars[idx + 1] == '*' {
            in_block_comment += 1;
            result.push(' ');
            result.push(' ');
            idx += 2;
            continue;
        }

        // String literal
        if chars[idx] == '"' {
            result.push(' ');
            idx += 1;
            while idx < len && chars[idx] != '"' {
                if chars[idx] == '\\' && idx + 1 < len {
                    result.push(' ');
                    result.push(' ');
                    idx += 2;
                } else {
                    if chars[idx] == '\n' {
                        result.push('\n');
                    } else {
                        result.push(' ');
                    }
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

/// Extracts all floating point literals from stripped source line.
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

// ============================================================================
// Guardrail 1: Zero Magic Numbers & Hardcoded Geometry (GL-1015 Regel 3)
// ============================================================================

#[test]
fn test_guard_zero_magic_numbers_in_ui_components() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");

    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);
    assert!(
        !files.is_empty(),
        "Architecture Guard Error: Found zero source files in src/!"
    );

    let mut violations = Vec::new();

    for file_path in &files {
        let file_str = file_path.to_string_lossy();
        // Allow tokens / theme definition files to declare baseline constants
        if file_str.contains("theme") || file_str.contains("token") || file_str.contains("config") {
            continue;
        }

        let content = fs::read_to_string(file_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", file_path.display()));
        let relative_path = file_path
            .strip_prefix(manifest_dir)
            .unwrap_or(file_path)
            .to_string_lossy();

        let stripped = strip_comments_and_strings(&content);
        for (line_idx, line) in stripped.lines().enumerate() {
            let line_num = line_idx + 1;
            let floats = extract_float_literals(line);
            for val in floats {
                let is_allowed = ALLOWED_RATIOS
                    .iter()
                    .any(|&ratio| (val - ratio).abs() < 1e-6);

                if !is_allowed {
                    violations.push(format!(
                        "  - {relative_path}:{line_num}: Disallowed numeric literal `{val}` found. \
                         All geometry dimensions must resolve via theme/tokens/constants. \
                         Allowed ratios: {ALLOWED_RATIOS:?}"
                    ));
                }
            }
        }
    }

    if !violations.is_empty() {
        panic!(
            "\n[FATAL ARCHITECTURE GUARD VIOLATION] GL-1015 Regel 3 (Zero Magic Numbers):\n\
             Found {} hardcoded numeric literals in components:\n{}\n\
             Remediation: Extract dimensions into theme/token constants.\n",
            violations.len(),
            violations.join("\n")
        );
    }
}

// ============================================================================
// Guardrail 2: Zero Hardcoded Colors (GL-1015 Regel 12)
// ============================================================================

#[test]
fn test_guard_zero_hardcoded_colors_in_ui_components() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");

    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);

    let mut violations = Vec::new();

    for file_path in &files {
        let content = fs::read_to_string(file_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", file_path.display()));
        let relative_path = file_path
            .strip_prefix(manifest_dir)
            .unwrap_or(file_path)
            .to_string_lossy();

        for (line_idx, original_line) in content.lines().enumerate() {
            let line_num = line_idx + 1;
            let code_part = original_line.split("//").next().unwrap_or("").trim();
            if code_part.is_empty() {
                continue;
            }

            for forbidden_pattern in [
                "Color32::from_rgb(",
                "Color32::from_rgba_premultiplied(",
                "Color32::from_rgba_unmultiplied(",
                "Color32::from_hex(",
                "Color32::from_gray(",
            ] {
                if code_part.contains(forbidden_pattern) {
                    violations.push(format!(
                        "  - {relative_path}:{line_num}: Inline color constructor `{forbidden_pattern}` forbidden. \
                         All colors must resolve via egui_macview::MacTheme."
                    ));
                }
            }

            if code_part.contains('"') {
                for part in code_part.split('"') {
                    if part.starts_with('#')
                        && (part.len() == 4 || part.len() == 7 || part.len() == 9)
                        && part[1..].chars().all(|c| c.is_ascii_hexdigit())
                    {
                        violations.push(format!(
                            "  - {relative_path}:{line_num}: Hardcoded hex color `{part}` forbidden in UI code. \
                             Colors must resolve via dynamic theme resolvers."
                        ));
                    }
                }
            }
        }
    }

    if !violations.is_empty() {
        panic!(
            "\n[FATAL ARCHITECTURE GUARD VIOLATION] GL-1015 Regel 12 (Zero Hardcoded Colors):\n\
             Found {} hardcoded color violations in UI components:\n{}\n\
             Remediation: All colors must be sourced from dynamic theme/token resolvers.\n",
            violations.len(),
            violations.join("\n")
        );
    }
}

// ============================================================================
// Guardrail 2b: Pure MacView AppKit Widgets Invariant (GL-1015)
// ============================================================================

#[test]
fn test_guard_pure_macview_appkit_widgets_in_ui() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ui_dir = manifest_dir.join("src").join("ui");

    let mut files = Vec::new();
    collect_rs_files(&ui_dir, &mut files);
    assert!(!files.is_empty(), "No UI files found in src/ui");

    let mut violations = Vec::new();
    for file_path in &files {
        let content = fs::read_to_string(file_path).unwrap();
        let relative_path = file_path
            .strip_prefix(manifest_dir)
            .unwrap_or(file_path)
            .to_string_lossy();

        for (line_idx, line) in content.lines().enumerate() {
            let code_part = line.split("//").next().unwrap_or("").trim();
            if code_part.contains("ScrollArea::") {
                violations.push(format!(
                    "  - {relative_path}:{}: Raw egui::ScrollArea forbidden. Use MacScrollView.",
                    line_idx + 1
                ));
            }
            if code_part.contains("text_edit_singleline(")
                || code_part.contains("text_edit_multiline(")
            {
                violations.push(format!(
                    "  - {relative_path}:{}: Raw egui text_edit forbidden. Use MacInputCell or MacCard.",
                    line_idx + 1
                ));
            }
        }
    }

    if !violations.is_empty() {
        panic!(
            "\n[FATAL ARCHITECTURE GUARD VIOLATION] Pure MacView AppKit Invariant:\n{}\n",
            violations.join("\n")
        );
    }
}

// ============================================================================
// Guardrail 3: Modularity Limits (< 400 eSLOC & < 599 Physical Lines) (GL-1015 Regel 4)
// ============================================================================

#[test]
fn test_guard_modularity_limits_gl1015() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");

    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);
    assert!(
        !files.is_empty(),
        "Architecture Guard Error: Found zero source files in src/!"
    );

    let mut violations = Vec::new();

    for file_path in &files {
        let content = fs::read_to_string(file_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", file_path.display()));
        let relative_path = file_path
            .strip_prefix(manifest_dir)
            .unwrap_or(file_path)
            .to_string_lossy();

        let physical_lines = content.lines().count();
        let esloc = calculate_esloc(&content);

        if physical_lines >= 599 {
            violations.push(format!(
                "  - {relative_path}: {physical_lines} physical lines exceeds GL-1015 hard ceiling (max 598 lines)."
            ));
        }

        if esloc >= 400 {
            violations.push(format!(
                "  - {relative_path}: {esloc} eSLOC exceeds GL-1015 modularity limit (max 399 eSLOC)."
            ));
        }

        // Anti-Cramming Rule: No multi-statement cramming to fake LOC reduction
        for (line_idx, line) in content.lines().enumerate() {
            let code_part = line.split("//").next().unwrap_or("").trim();
            if !code_part.contains('"') && !code_part.ends_with('\\') {
                let without_arrays = code_part
                    .replace("; 2]", "]")
                    .replace("; 3]", "]")
                    .replace("; 4]", "]");
                if without_arrays.matches(';').count() >= 3 {
                    violations.push(format!(
                        "  - {relative_path}:{}: Multi-statement single-line cramming forbidden (>= 3 semicolons): `{code_part}`",
                        line_idx + 1
                    ));
                }
            }
        }
    }

    if !violations.is_empty() {
        panic!(
            "\n[FATAL ARCHITECTURE GUARD VIOLATION] GL-1015 Regel 4 (Modularity & NASA/Google eSLOC):\n\
             Found {} modularity ceiling violations:\n{}\n\
             Remediation: Refactor large modules into submodules following the Single Responsibility Principle.\n",
            violations.len(),
            violations.join("\n")
        );
    }
}

// ============================================================================
// Guardrail 4: Windows Desktop GUI Subsystem Invariant (GL-1015 Regel 10 & §3.3)
// ============================================================================

#[test]
fn test_guard_windows_gui_subsystem_attribute() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_bin = manifest_dir.join("src").join("bin");
    let examples = manifest_dir.join("examples");
    let src_main = manifest_dir.join("src").join("main.rs");

    let mut entrypoints = Vec::new();
    if src_main.exists() {
        entrypoints.push(src_main);
    }
    if src_bin.exists() {
        collect_rs_files(&src_bin, &mut entrypoints);
    }
    if examples.exists() {
        collect_rs_files(&examples, &mut entrypoints);
    }

    let required_attr = "#![cfg_attr(not(test), windows_subsystem = \"windows\")]";
    let mut violations = Vec::new();

    for file_path in &entrypoints {
        let content = fs::read_to_string(file_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", file_path.display()));
        let relative_path = file_path
            .strip_prefix(manifest_dir)
            .unwrap_or(file_path)
            .to_string_lossy();

        // Check if this binary/example is a GUI entrypoint (depends on or uses eframe/winit/gui frameworks)
        let is_gui = content.contains("eframe")
            || content.contains("winit")
            || content.contains("run_native")
            || content.contains("iced")
            || content.contains("slint")
            || content.contains("tauri");

        if is_gui && !content.contains(required_attr) {
            if content.contains("windows_subsystem") {
                violations.push(format!(
                    "  - {relative_path}: Incorrect windows_subsystem declaration. \
                     MUST be `#![cfg_attr(not(test), windows_subsystem = \"windows\")]` to avoid console popups in debug builds."
                ));
            } else {
                violations.push(format!(
                    "  - {relative_path}: Missing mandatory Windows GUI Subsystem attribute `{required_attr}`. \
                     GL-1015 §3.3 mandates all GUI binaries and examples suppress attached console allocation on Windows."
                ));
            }
        }
    }

    if !violations.is_empty() {
        panic!(
            "\n[FATAL ARCHITECTURE GUARD VIOLATION] GL-1015 §3.3 (Windows Desktop GUI Subsystem Wet):\n\
             Found {} GUI entrypoint(s) missing or violating `#![cfg_attr(not(test), windows_subsystem = \"windows\")]`:\n{}\n\
             Remediation: Add `#![cfg_attr(not(test), windows_subsystem = \"windows\")]` at the crate root of each GUI binary or example.\n",
            violations.len(),
            violations.join("\n")
        );
    }
}
