use super::*;

fn name(owner: &str, repo: &str) -> Option<RepoName> {
    Some(RepoName { owner: owner.into(), name: repo.into() })
}

#[test]
fn parses_repository_references() {
    assert_eq!(parse_repo("octo/demo"), name("octo", "demo"));
    assert_eq!(parse_repo("  octo/demo.js "), name("octo", "demo.js"));
    assert_eq!(parse_repo("https://github.com/octo/demo"), name("octo", "demo"));
    assert_eq!(parse_repo("https://github.com/octo/demo.git"), name("octo", "demo"));
    assert_eq!(parse_repo("https://www.github.com/octo/demo/releases/tag/v1"), name("octo", "demo"));
    assert_eq!(parse_repo("github.com/octo/demo/"), name("octo", "demo"));
    assert_eq!(parse_repo("HTTPS://GitHub.com/Octo/Demo"), name("Octo", "Demo"));
    for bad in [
        "",
        "octo",
        "octo/demo/extra",
        "https://gitlab.com/octo/demo",
        "https://github.com.evil.test/octo/demo",
        "https://github.com/octo",
        "-octo/demo",
        "octo/..",
        "octo/de mo",
        "octo/demo?x=1",
        "ftp://github.com/octo/demo",
    ] {
        assert_eq!(parse_repo(bad), None, "{bad:?}");
    }
}

#[test]
fn branch_names() {
    for ok in ["main", "release/1.x", "feature_a-b", "v1.2"] {
        assert!(valid_branch(ok), "{ok}");
    }
    for bad in ["", "a..b", "../x", "a//b", "/a", "a/", ".hidden", "x.lock", "a b", "a?b", "a#b", "a%2f"] {
        assert!(!valid_branch(bad), "{bad}");
    }
}

#[test]
fn source_lists() {
    let s = |kind, branch: Option<&str>| SourceSpec { kind, branch: branch.map(Into::into) };
    assert!(check_sources(&[s(SourceKind::Releases, None), s(SourceKind::Commits, Some("dev"))]).is_ok());
    assert!(check_sources(&[]).is_err());
    assert!(check_sources(&[s(SourceKind::Releases, Some("main"))]).is_err());
    assert!(check_sources(&[s(SourceKind::Commits, Some("a..b"))]).is_err());
    assert!(check_sources(&[s(SourceKind::Tags, None), s(SourceKind::Tags, None)]).is_err());
}

#[test]
fn atom_urls() {
    let e = Endpoints::default();
    let url = |kind, branch| e.atom("octo", "demo", kind, branch).unwrap().to_string();
    assert_eq!(url(SourceKind::Releases, None), "https://github.com/octo/demo/releases.atom");
    assert_eq!(url(SourceKind::Tags, None), "https://github.com/octo/demo/tags.atom");
    assert_eq!(url(SourceKind::Commits, None), "https://github.com/octo/demo/commits.atom");
    assert_eq!(url(SourceKind::Commits, Some("release/1.x")), "https://github.com/octo/demo/commits/release/1.x.atom");
}

#[test]
fn canonical_keys() {
    let sha = "0123456789abcdef0123456789ABCDEF01234567";
    assert_eq!(
        canonical_key(&format!("https://github.com/octo/demo/commit/{sha}")),
        Some(format!("gh:commit:{}", sha.to_ascii_lowercase()))
    );
    assert_eq!(canonical_key("https://github.com/octo/demo/releases/tag/v1.0.0"), Some("gh:tag:v1.0.0".into()));
    assert_eq!(canonical_key("https://github.com/octo/demo/releases/tag/pkg%40v1"), Some("gh:tag:pkg@v1".into()));
    assert_eq!(canonical_key("https://github.com/octo/demo/releases/tag/a/b"), Some("gh:tag:a/b".into()));
    assert_eq!(canonical_key("https://github.com/octo/demo/commit/xyz"), None);
    assert_eq!(canonical_key("https://github.com/octo/demo/releases"), None);
    assert_eq!(canonical_key("not a url"), None);
}

#[test]
fn api_timestamps() {
    assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_time("2024-02-29T12:34:56Z"), Some(1_709_210_096));
    assert_eq!(parse_time("2000-03-01T00:00:00Z"), Some(951_868_800));
    for bad in ["", "2024-02-29 12:34:56Z", "2024-13-01T00:00:00Z", "2024-02-29T12:34:56+01:00", "+024-02-29T12:34:56Z"]
    {
        assert_eq!(parse_time(bad), None, "{bad}");
    }
}

/// REST backfill and the Atom feed must agree on dedupe keys, or every
/// overlapping release would show up twice.
#[test]
fn backfill_and_atom_share_keys() {
    let atom = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>tag:github.com,2008:https://github.com/octo/demo/releases</id>
  <title>Release notes from demo</title>
  <updated>2026-11-01T00:00:00Z</updated>
  <entry>
    <id>tag:github.com,2008:Repository/42/v2.0.0</id>
    <updated>2026-11-01T00:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/octo/demo/releases/tag/v2.0.0"/>
    <title>v2.0.0</title>
    <content type="html">&lt;p&gt;Notes&lt;/p&gt;</content>
  </entry>
  <entry>
    <id>tag:github.com,2008:Grit::Commit/0123456789abcdef0123456789abcdef01234567</id>
    <updated>2026-11-01T00:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/octo/demo/commit/0123456789abcdef0123456789abcdef01234567"/>
    <title>Fix things</title>
  </entry>
</feed>"#;
    let mut parsed = feed::parse(atom.as_bytes(), &Url::parse("https://github.com/octo/demo/releases.atom").unwrap())
        .unwrap()
        .entries;
    canonicalize(&mut parsed);

    let release: ApiRelease = serde_json::from_value(serde_json::json!({
        "html_url": "https://github.com/octo/demo/releases/tag/v2.0.0",
        "tag_name": "v2.0.0",
        "name": "",
        "body": "Line one\r\n\r\nLine <two>",
        "draft": false,
        "published_at": "2026-11-01T00:00:00Z",
        "author": {"login": "octo"}
    }))
    .unwrap();
    let r = release_entry(release).unwrap();
    assert_eq!(r.dedupe_key, parsed[0].dedupe_key);
    assert_eq!(r.title, "v2.0.0");
    assert_eq!(r.content_html.as_deref(), Some("<p>Line one</p><p>Line &lt;two&gt;</p>"));
    assert_eq!(r.published_at, parse_time("2026-11-01T00:00:00Z"));

    let commit: ApiCommit = serde_json::from_value(serde_json::json!({
        "sha": "0123456789abcdef0123456789abcdef01234567",
        "html_url": "https://github.com/octo/demo/commit/0123456789abcdef0123456789abcdef01234567",
        "commit": {
            "message": "Fix things\n\nLonger explanation.",
            "author": {"name": "Octo Cat", "date": "2026-10-31T00:00:00Z"},
            "committer": {"name": "GitHub", "date": "2026-11-01T00:00:00Z"}
        },
        "author": null
    }))
    .unwrap();
    let c = commit_entry(commit).unwrap();
    assert_eq!(c.dedupe_key, parsed[1].dedupe_key);
    assert_eq!(c.title, "Fix things");
    assert_eq!(c.author.as_deref(), Some("Octo Cat"));
    assert_eq!(c.published_at, parse_time("2026-11-01T00:00:00Z"));
}
