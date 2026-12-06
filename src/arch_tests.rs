//! Architecture tests: rules about the repository itself that a reviewer would otherwise have to remember.
//!
//! std only. Each rule is a pure validator over text, and a second test feeds it a synthetic violation, so a rule
//! that stops matching fails here instead of passing silently.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn files_with_extension(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = fs::read_dir(&d) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                todo.push(p);
            } else if p.extension().is_some_and(|e| e == ext) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------------------------------------------------------------
// C8: `safehttp` is the only place that builds an outbound HTTP client.

const CLIENT_CONSTRUCTION: [&str; 5] =
    ["reqwest::Client", "Client::builder", "Client::new", "reqwest::get", "reqwest::blocking"];

/// The part of a source file that ships: no test module, no `//` comments.
fn production_code(src: &str) -> String {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let opens_test_module = line.trim() == "#[cfg(test)]"
            && lines.get(i + 1).is_some_and(|next| next.trim().starts_with("mod ") && next.trim().ends_with('{'));
        if opens_test_module {
            break;
        }
        let code = match line.find("//") {
            Some(at) if !line[..at].contains('"') => &line[..at],
            _ => line,
        };
        out.push_str(code);
        out.push('\n');
    }
    out
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Lines that name one of the client-building paths as a whole token (`MyClient::new` does not count).
fn client_constructions(code: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (n, line) in code.lines().enumerate() {
        for pat in CLIENT_CONSTRUCTION {
            let hit = line.match_indices(pat).any(|(at, _)| !line[..at].chars().next_back().is_some_and(is_ident));
            if hit {
                found.push(format!("line {}: `{pat}`", n + 1));
            }
        }
    }
    found
}

fn is_test_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    name.ends_with("tests.rs") || name == "testutil.rs"
}

#[test]
fn safehttp_is_only_outbound_http_client() {
    let src = root().join("src");
    let safehttp = src.join("safehttp");
    let files = files_with_extension(&src, "rs");
    assert!(files.len() > 20, "the walk found only {} source files", files.len());
    let mut violations = Vec::new();
    for file in files.iter().filter(|f| !f.starts_with(&safehttp) && !is_test_file(f)) {
        let code = production_code(&fs::read_to_string(file).unwrap());
        for v in client_constructions(&code) {
            violations.push(format!("{}: {v}", file.strip_prefix(root()).unwrap().display()));
        }
    }
    assert!(violations.is_empty(), "outbound HTTP belongs in src/safehttp:\n{}", violations.join("\n"));
}

#[test]
fn client_construction_outside_safehttp_is_rejected() {
    for bad in [
        "let c = reqwest::Client::builder().build()?;",
        "let c = Client::builder();",
        "let c = Client::new();",
        "let body = reqwest::get(url).await?;",
        "use reqwest::blocking::Client;",
    ] {
        assert!(!client_constructions(bad).is_empty(), "accepted: {bad}");
    }
    assert!(client_constructions("let c = MyClient::new();").is_empty(), "a longer name is not a client");
    assert!(client_constructions(&production_code("// Client::new() lives in safehttp")).is_empty(), "comments");
    let with_tests = "fn f() {}\n#[cfg(test)]\nmod tests {\n    fn t() { Client::new(); }\n}\n";
    assert!(client_constructions(&production_code(with_tests)).is_empty(), "test modules are not production code");
    let after = "#[cfg(test)]\nmod bench;\nfn f() { Client::new(); }\n";
    assert!(!client_constructions(&production_code(after)).is_empty(), "`mod x;` must not hide what follows");
}

// ---------------------------------------------------------------------------------------------------------------
// C2: JavaScript uses pnpm only.

const FOREIGN_LOCKFILES: [&str; 3] = ["package-lock.json", "yarn.lock", "npm-shrinkwrap.json"];

fn foreign_lockfiles(dir: &Path) -> Vec<PathBuf> {
    FOREIGN_LOCKFILES.iter().map(|f| dir.join(f)).filter(|p| p.exists()).collect()
}

#[test]
fn js_uses_pnpm_only() {
    let found: Vec<PathBuf> = ["", "web", "e2e"].iter().flat_map(|d| foreign_lockfiles(&root().join(d))).collect();
    assert!(found.is_empty(), "pnpm is the only package manager, remove: {found:?}");
    assert!(root().join("web/pnpm-lock.yaml").exists(), "web/pnpm-lock.yaml is missing");
}

#[test]
fn foreign_lockfile_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    assert!(foreign_lockfiles(dir.path()).is_empty());
    fs::write(dir.path().join("yarn.lock"), "").unwrap();
    fs::write(dir.path().join("package-lock.json"), "{}").unwrap();
    assert_eq!(foreign_lockfiles(dir.path()).len(), 2);
}

// ---------------------------------------------------------------------------------------------------------------
// C4: workflow actions are pinned by commit SHA with a version comment; Dockerfile bases by digest.

fn is_commit_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `uses:` lines (not local `./` actions) that lack `@<40 hex>` or the trailing `# v1.2.3` comment.
fn unpinned_actions(yaml: &str) -> Vec<String> {
    let mut bad = Vec::new();
    for line in yaml.lines() {
        let t = line.trim_start();
        let t = t.strip_prefix("- ").unwrap_or(t).trim_start();
        let Some(rest) = t.strip_prefix("uses:") else { continue };
        let (spec, comment) = match rest.split_once('#') {
            Some((spec, comment)) => (spec.trim(), comment.trim()),
            None => (rest.trim(), ""),
        };
        let spec = spec.trim_matches(['"', '\'']);
        if spec.starts_with("./") {
            continue;
        }
        let pinned = if spec.starts_with("docker://") {
            spec.contains("@sha256:")
        } else {
            spec.rsplit_once('@').is_some_and(|(_, sha)| is_commit_sha(sha))
        };
        let versioned = comment.strip_prefix('v').is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()));
        if !pinned || (!spec.starts_with("docker://") && !versioned) {
            bad.push(line.trim().to_string());
        }
    }
    bad
}

/// `FROM` lines whose image is neither `scratch`, an earlier stage, nor pinned by `@sha256:`. An image given as
/// `${ARG}` is judged by the ARG's default.
fn unpinned_from(dockerfile: &str) -> Vec<String> {
    let mut args: HashMap<&str, &str> = HashMap::new();
    let mut stages: Vec<&str> = Vec::new();
    let mut bad = Vec::new();
    for line in dockerfile.lines() {
        let t = line.trim();
        if let Some(arg) = t.strip_prefix("ARG ") {
            if let Some((k, v)) = arg.split_once('=') {
                args.insert(k.trim(), v.trim());
            }
            continue;
        }
        let Some(from) = t.get(..5).filter(|p| p.eq_ignore_ascii_case("FROM ")).map(|_| &t[5..]) else { continue };
        let mut words = from.split_whitespace().filter(|w| !w.starts_with("--"));
        let Some(image) = words.next() else { continue };
        let resolved = match image.strip_prefix("${").and_then(|i| i.strip_suffix('}')) {
            Some(name) => args.get(name).copied().unwrap_or(image),
            None => image,
        };
        if !(resolved == "scratch" || stages.contains(&resolved) || resolved.contains("@sha256:")) {
            bad.push(t.to_string());
        }
        if words.next().is_some_and(|w| w.eq_ignore_ascii_case("AS"))
            && let Some(name) = words.next()
        {
            stages.push(name);
        }
    }
    bad
}

#[test]
fn workflow_actions_and_dockerfile_are_pinned() {
    let workflows = files_with_extension(&root().join(".github/workflows"), "yml");
    assert!(!workflows.is_empty(), "no workflows found");
    let mut bad = Vec::new();
    for w in &workflows {
        for line in unpinned_actions(&fs::read_to_string(w).unwrap()) {
            bad.push(format!("{}: {line}", w.file_name().unwrap().to_string_lossy()));
        }
    }
    assert!(bad.is_empty(), "pin actions as `uses: x/y@<40-hex sha> # vX.Y.Z`:\n{}", bad.join("\n"));
    let dockerfile = read("Dockerfile");
    assert!(dockerfile.contains("@sha256:"), "the Dockerfile pins no image at all");
    let bad = unpinned_from(&dockerfile);
    assert!(bad.is_empty(), "pin base images by `@sha256:` digest:\n{}", bad.join("\n"));
}

#[test]
fn unpinned_action_or_image_is_rejected() {
    const SHA: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";
    assert_eq!(unpinned_actions("      - uses: actions/checkout@v4").len(), 1, "a tag is not a pin");
    assert_eq!(unpinned_actions("      - uses: actions/checkout@main # v4").len(), 1);
    assert_eq!(unpinned_actions(&format!("- uses: actions/checkout@{} # v4", &SHA[..39])).len(), 1, "short sha");
    assert_eq!(unpinned_actions(&format!("- uses: actions/checkout@{}", SHA)).len(), 1, "no version comment");
    assert_eq!(unpinned_actions(&format!("- uses: actions/checkout@{SHA} # latest")).len(), 1, "not a version");
    assert_eq!(unpinned_actions("- uses: docker://alpine:3").len(), 1);
    assert!(unpinned_actions(&format!("- uses: actions/checkout@{SHA} # v7.0.1")).is_empty());
    assert!(unpinned_actions("- uses: ./.github/actions/local").is_empty());
    assert!(unpinned_actions("run: echo uses").is_empty());

    let digest = format!("sha256:{}", "a".repeat(64));
    assert_eq!(unpinned_from("FROM debian:13").len(), 1);
    assert_eq!(unpinned_from("FROM --platform=$BUILDPLATFORM debian:13 AS build").len(), 1);
    assert_eq!(unpinned_from("ARG SRC=debian:13\nFROM ${SRC} AS binary").len(), 1, "an ARG default is judged too");
    assert_eq!(unpinned_from("FROM ${UNKNOWN}").len(), 1);
    assert!(unpinned_from("FROM scratch AS prebuilt").is_empty());
    assert!(unpinned_from(&format!("FROM debian:13@{digest} AS build\nFROM build AS again")).is_empty());
    assert!(
        unpinned_from(&format!("ARG SRC=build\nFROM debian@{digest} AS build\nFROM ${{SRC}} AS binary")).is_empty()
    );
}

// ---------------------------------------------------------------------------------------------------------------
// C12: migrations are numbered without gaps and registered.

fn is_migration_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".sql") else { return false };
    let Some((number, slug)) = stem.split_once('_') else { return false };
    number.len() == 4
        && number.bytes().all(|b| b.is_ascii_digit())
        && !slug.is_empty()
        && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn migration_problems(files: &[String], registry: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut names: Vec<&String> = files.iter().collect();
    names.sort();
    for (i, name) in names.iter().enumerate() {
        if !is_migration_name(name) {
            problems.push(format!("`{name}` is not named NNNN_snake_case.sql"));
            continue;
        }
        let expected = i + 1;
        if name[..4].parse::<usize>().ok() != Some(expected) {
            problems.push(format!("`{name}` should be number {expected:04}: numbers start at 0001 and have no gaps"));
        }
        if !registry.contains(name.as_str()) {
            problems.push(format!("`{name}` is not registered in src/store/migrate.rs"));
        }
    }
    let registered = registry.matches("include_str!(").count();
    if registered != files.len() {
        problems.push(format!("migrate.rs registers {registered} files, migrations/ has {}", files.len()));
    }
    problems
}

#[test]
fn migrations_are_contiguous_and_registered() {
    let files: Vec<String> = files_with_extension(&root().join("migrations"), "sql")
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    assert!(!files.is_empty(), "no migrations found");
    let problems = migration_problems(&files, &read("src/store/migrate.rs"));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn broken_migration_set_is_rejected() {
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let registry = r#"include_str!("../../migrations/0001_init.sql"), include_str!("../../migrations/0002_more.sql")"#;
    assert!(migration_problems(&names(&["0001_init.sql", "0002_more.sql"]), registry).is_empty());
    assert!(!migration_problems(&names(&["0001_init.sql", "0003_more.sql"]), registry).is_empty(), "gap");
    assert!(!migration_problems(&names(&["0002_more.sql", "0003_x.sql"]), registry).is_empty(), "starts at 2");
    assert!(!migration_problems(&names(&["0001_init.sql", "0002_More.sql"]), registry).is_empty(), "uppercase");
    assert!(!migration_problems(&names(&["1_init.sql"]), registry).is_empty(), "short number");
    assert!(!migration_problems(&names(&["0001_init.sql", "0002_more.sql", "0003_new.sql"]), registry).is_empty());
    assert!(!migration_problems(&names(&["0001_init.sql"]), registry).is_empty(), "registered but missing");
}

// ---------------------------------------------------------------------------------------------------------------
// C11: the two READMEs have the same shape and link the same documents.

/// Levels of the ATX headings (`## Title`), outside fenced code blocks.
fn heading_levels(md: &str) -> Vec<usize> {
    let mut fence: Option<&str> = None;
    let mut levels = Vec::new();
    for line in md.lines() {
        let t = line.trim_start();
        let marker = if t.starts_with("```") {
            Some("```")
        } else if t.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        match (fence, marker) {
            (None, Some(m)) => fence = Some(m),
            (Some(open), Some(m)) if open == m => fence = None,
            (None, None) => {
                let hashes = t.bytes().take_while(|&b| b == b'#').count();
                if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
                    levels.push(hashes);
                }
            }
            _ => {}
        }
    }
    levels
}

fn missing_links<'a>(md: &str, targets: &[&'a str]) -> Vec<&'a str> {
    targets.iter().copied().filter(|t| !md.contains(&format!("]({t})")) && !md.contains(&format!("]({t}#"))).collect()
}

const COMMON_LINKS: [&str; 6] =
    ["LICENSE", "CONTRIBUTING.md", "AGENTS.md", "docs/testing.md", "SECURITY.md", "CHANGELOG.md"];

#[test]
fn readmes_stay_in_sync() {
    let (en, zh) = (read("README.md"), read("README.zh-CN.md"));
    let (en_levels, zh_levels) = (heading_levels(&en), heading_levels(&zh));
    assert!(en_levels.len() > 10, "found only {} headings", en_levels.len());
    assert_eq!(en_levels, zh_levels, "README.md and README.zh-CN.md must have the same heading structure");
    let mut en_targets = vec!["README.zh-CN.md"];
    en_targets.extend(COMMON_LINKS);
    let mut zh_targets = vec!["README.md"];
    zh_targets.extend(COMMON_LINKS);
    assert_eq!(missing_links(&en, &en_targets), Vec::<&str>::new(), "README.md lacks links");
    assert_eq!(missing_links(&zh, &zh_targets), Vec::<&str>::new(), "README.zh-CN.md lacks links");
}

#[test]
fn diverging_readmes_are_rejected() {
    let a = "# T\n\n## One\n\n### Sub\n\n## Two\n";
    assert_eq!(heading_levels(a), [1, 2, 3, 2]);
    assert_ne!(heading_levels(a), heading_levels("# T\n\n## One\n\n## Two\n"), "a missing section");
    assert_ne!(heading_levels(a), heading_levels("# T\n\n## One\n\n#### Sub\n\n## Two\n"), "a different level");
    assert_eq!(heading_levels("# T\n```sh\n# comment\n```\n#nospace\n"), [1], "fences and `#word` are not headings");
    assert_eq!(
        missing_links("see [a](LICENSE) and [b](docs/testing.md#x)", &["LICENSE", "docs/testing.md", "SECURITY.md"]),
        ["SECURITY.md"]
    );
}
