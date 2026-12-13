//! Structural enforcement of the layering documented in `ARCHITECTURE.md`:
//! pure crates stay free of renderer/platform dependencies, backends depend
//! only on crates below them, and platform identifiers appear only inside
//! the trees that own them.

use std::fs;
use std::path::{Path, PathBuf};

const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Trees never scanned: version control, build output, vendored third-party
/// code, and dev tools. Tools may name any backend (spec-parity links the
/// web and tui crates); `beamterm-renderer` is a workspace-excluded patched
/// crates.io copy.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "vendor",
    "remote-out",
    "assets",
    "node_modules",
    "crates/beamterm-renderer",
    "tools",
];

const WEB_TREES: &[&str] = &[
    "src/",
    "examples/",
    "tests/",
    // The TUI reaches web_sys through beamterm for browser-cell rendering.
    "crates/panel-kit-tui/",
    "crates/panel-kit-bb/",
];

/// (identifier, source trees allowed to mention it)
const TOKENS: &[(&str, &[&str])] = &[
    ("web_sys::", WEB_TREES),
    ("wasm_bindgen", WEB_TREES),
    ("js_sys::", WEB_TREES),
    ("dioxus::", &["src/", "examples/", "tests/", "crates/panel-kit-bb/"]),
    ("ratatui::", &["crates/panel-kit-tui/", "examples/"]),
    ("crossterm::", &["crates/panel-kit-tui/", "examples/"]),
    // The web backend's opt-in `bevy` embedding feature (src/bevy.rs) is the
    // one bevy:: site outside the bevy crate.
    ("bevy::", &["crates/panel-kit-bevy/", "src/"]),
    ("winit::", &["crates/panel-kit-bevy/"]),
    ("beamterm", &["crates/panel-kit-tui/"]),
];

/// Platform/renderer crates that must not appear in a pure crate's
/// dependency sections.
const PLATFORM_CRATES: &[&str] = &[
    "ratatui",
    "crossterm",
    "bevy",
    "dioxus",
    "web-sys",
    "wasm-bindgen",
    "wasm-bindgen-futures",
    "js-sys",
    "gloo",
    "beamterm-renderer",
    "winit",
];

#[derive(Clone, Copy)]
struct Member {
    manifest: &'static str,
    /// panel-kit crates this member may depend on.
    panel_kit: &'static [&'static str],
    /// Platform/renderer crates denied as direct dependencies.
    denied: &'static [&'static str],
    /// Pure crates: `denied` also applies to dev- and build-dependencies.
    pure: bool,
}

const MEMBERS: &[Member] = &[
    Member {
        manifest: "crates/panel-kit-core/Cargo.toml",
        panel_kit: &[],
        denied: PLATFORM_CRATES,
        pure: true,
    },
    Member {
        manifest: "crates/panel-kit-grammar/Cargo.toml",
        panel_kit: &["panel-kit-core"],
        denied: PLATFORM_CRATES,
        pure: true,
    },
    Member {
        manifest: "crates/panel-kit-graph-layout/Cargo.toml",
        panel_kit: &["panel-kit-core"],
        denied: PLATFORM_CRATES,
        pure: true,
    },
    // Root package = the web backend.
    Member {
        manifest: "Cargo.toml",
        panel_kit: &["panel-kit-core", "panel-kit-grammar"],
        denied: &[
            "ratatui",
            "crossterm",
            "bevy",
            "beamterm-renderer",
            "winit",
            "panel-kit-tui",
            "panel-kit-bevy",
            "panel-kit-bb",
        ],
        pure: false,
    },
    Member {
        manifest: "crates/panel-kit-tui/Cargo.toml",
        panel_kit: &["panel-kit-core"],
        denied: &[
            "dioxus",
            "bevy",
            "web-sys",
            "wasm-bindgen",
            "wasm-bindgen-futures",
            "js-sys",
            "gloo",
            "panel-kit",
            "panel-kit-bevy",
            "panel-kit-bb",
        ],
        pure: false,
    },
    Member {
        manifest: "crates/panel-kit-bevy/Cargo.toml",
        panel_kit: &["panel-kit-core", "panel-kit-graph-layout"],
        denied: &[
            "dioxus",
            "web-sys",
            "wasm-bindgen",
            "wasm-bindgen-futures",
            "js-sys",
            "gloo",
            "ratatui",
            "crossterm",
            "beamterm-renderer",
            "panel-kit",
            "panel-kit-tui",
            "panel-kit-bb",
        ],
        pure: false,
    },
];

/// The browser-terminal host lands with the ABI work; its rule is ready
/// before that branch merges and is checked whenever the directory exists.
const BB: Member = Member {
    manifest: "crates/panel-kit-bb/Cargo.toml",
    panel_kit: &["panel-kit-core", "panel-kit"],
    denied: &[
        "ratatui",
        "crossterm",
        "bevy",
        "beamterm-renderer",
        "winit",
        "gloo",
        "panel-kit-tui",
        "panel-kit-bevy",
    ],
    pure: false,
};

fn members() -> Vec<Member> {
    let mut all: Vec<Member> = MEMBERS.to_vec();
    if Path::new(REPO).join("crates/panel-kit-bb").is_dir() {
        all.push(BB);
    }
    all
}

#[derive(Default)]
struct Sections {
    normal: Vec<String>,
    dev: Vec<String>,
    build: Vec<String>,
}

/// Crate names per dependency kind. Entries in this workspace's manifests
/// are single-line tables, so the crate name is the identifier before the
/// first `=` of its line.
fn sections(manifest: &str) -> Sections {
    let mut out = Sections::default();
    let mut kind: Option<&str> = None;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            let header = &line[1..line.len() - 1];
            kind = if header == "dependencies"
                || (header.starts_with("target.") && header.ends_with(".dependencies"))
            {
                Some("normal")
            } else if header == "dev-dependencies"
                || (header.starts_with("target.") && header.ends_with(".dev-dependencies"))
            {
                Some("dev")
            } else if header == "build-dependencies"
                || (header.starts_with("target.") && header.ends_with(".build-dependencies"))
            {
                Some("build")
            } else {
                None
            };
            continue;
        }
        let Some(kind) = kind else { continue };
        let Some(eq) = line.find('=') else { continue };
        let name = line[..eq].trim();
        let is_name = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !is_name {
            continue;
        }
        match kind {
            "normal" => out.normal.push(name.to_string()),
            "dev" => out.dev.push(name.to_string()),
            _ => out.build.push(name.to_string()),
        }
    }
    out
}

fn check_member(member: &Member, parsed: &Sections) -> Vec<String> {
    let mut problems = Vec::new();
    let mut audit = |names: &[String], label: &str, problems: &mut Vec<String>| {
        for name in names {
            if name.starts_with("panel-kit") && !member.panel_kit.contains(&name.as_str()) {
                problems.push(format!(
                    "{}: [{}] depends on `{}`; allowed panel-kit crates: {:?}",
                    member.manifest, label, name, member.panel_kit
                ));
            }
            if member.denied.contains(&name.as_str()) {
                problems.push(format!(
                    "{}: [{}] depends on platform crate `{}`",
                    member.manifest, label, name
                ));
            }
        }
    };
    audit(&parsed.normal, "dependencies", &mut problems);
    if member.pure {
        audit(&parsed.dev, "dev-dependencies", &mut problems);
        audit(&parsed.build, "build-dependencies", &mut problems);
    }
    problems
}

fn collect_rs_files(dir: &Path, rel: &str, out: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let child_rel = if rel.is_empty() {
            name.to_string()
        } else {
            format!("{rel}/{name}")
        };
        let path = entry.path();
        if path.is_dir() {
            if !SKIP_DIRS.contains(&child_rel.as_str()) {
                collect_rs_files(&path, &child_rel, out);
            }
        } else if child_rel.ends_with(".rs") {
            out.push((path, child_rel));
        }
    }
}

#[test]
fn manifests_respect_the_dependency_dag() {
    let mut problems = Vec::new();
    for member in members() {
        let path = Path::new(REPO).join(member.manifest);
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", member.manifest));
        problems.extend(check_member(&member, &sections(&text)));
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn source_trees_keep_platform_identifiers_in_their_backends() {
    let mut files = Vec::new();
    collect_rs_files(Path::new(REPO), "", &mut files);
    let mut problems = Vec::new();
    for (path, rel) in &files {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        for (token, allowed) in TOKENS {
            if text.contains(token) && !allowed.iter().any(|tree| rel.starts_with(tree)) {
                problems.push(format!("{rel}: mentions `{token}`; allowed trees: {allowed:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
