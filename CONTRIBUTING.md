# Contributing to NanoRSS

Thanks for helping. NanoRSS is small on purpose: every change is weighed against the budgets and security rules in
[`docs/design.md`](docs/design.md) (the source of truth, written in Chinese).

## Workflow

```mermaid
flowchart LR
    issue[Issue or idea] --> branch[Branch from master]
    branch --> change[Change + tests + docs]
    change --> pr[Pull request]
    pr --> ci{CI green?<br/>ci-ok}
    ci -- no --> change
    ci -- yes --> review[Review]
    review --> squash[Squash merge<br/>PR title = commit]
    squash --> edge[edge image]
    edge --> release[Tag vX.Y.Z<br/>maintainer only]
```

1. **Branch** from `master` (`feat/…`, `fix/…`, `docs/…`). Never push to `master` directly.
2. **Change** code, tests and docs together (see the checklist below).
3. **Open a pull request.** Its title becomes the squash commit, so it must follow
   [Conventional Commits](https://www.conventionalcommits.org/): `type(scope)?: summary` with one of `feat`, `fix`,
   `perf`, `refactor`, `docs`, `test`, `ci`, `build`, `chore`, `revert`, `style`. CI checks it.
4. **CI is the gate.** `ci-ok` is the single required check; prefer reading CI over long local runs.
5. **Squash merge** and delete the branch. `master` stays linear and always releasable.

## Every change

| Change | Also required |
|---|---|
| `feat`, `fix`, `perf` | An entry under `## [Unreleased]` in `CHANGELOG.md`, **English and Chinese**. CI enforces this (label `skip-changelog` for changes users cannot notice). |
| `fix` touching `src/` | A regression test that fails without the fix: an example test or, better, a property (see [`docs/testing.md`](docs/testing.md)). CI enforces this (label `no-regression-test` only with a reason in the PR). |
| Behaviour or decision | Update `docs/design.md` in the same PR. |
| README content | Keep `README.md` and `README.zh-CN.md` in sync; prefer Mermaid over long prose. |
| UI | Prototype first: `.agents/skills/prototype-first-ui/SKILL.md`; production `web/` only after approval. |
| Schema | A new numbered file in `migrations/` (never edit an applied one) plus its entry in `src/store/migrate.rs`. |

## Local checks

Toolchains are pinned in `mise.toml`. The same gates as CI:

```sh
mise run lint      # cargo fmt --check, clippy -D warnings, pnpm check
mise run test      # cargo test (unit, integration, property tests)
mise run web-test  # node --test over web/src/lib/model (frontend state models)
```

The scale budget (`cargo test --profile ci -- --ignored scale_`) and the image budgets run in CI.

Browser tests (Playwright, in `e2e/`: Chromium, Firefox, WebKit against the real binary) are not a required check.
The `Browsers` workflow runs them on demand and when `e2e/` changes; see `e2e/README.md`.

## Rules that are not negotiable

- All outbound HTTP goes through `src/safehttp`; never a direct-connection fallback for proxies.
- Feed HTML is sanitised (ammonia) before storage; the SPA renders only sanitised HTML.
- Secrets are encrypted at rest and never logged (`safehttp::redact` for URLs).
- The container stays read-only, non-root (65532), without capabilities.
- No `unwrap()` outside tests and provably infallible spots. Rust edition 2024, `rustfmt.toml`.
- Budgets (CI-enforced): image ≤ 12 MiB gzip, idle RSS ≤ 25 MiB, cold start ≤ 300 ms, frontend ≤ 88 KiB gzip,
  timeline p95 < 50 ms at 500 feeds / 500k entries.

Weakening any of these needs a design-doc change in the same PR.

## Dependencies

- Prefer the standard library and existing dependencies. Each new crate or package is a liability; say why in the PR.
- Only versions released **at least two weeks** earlier (Dependabot cooldowns and pnpm `minimumReleaseAge` enforce
  this for updates). Licenses must pass `cargo deny` (`deny.toml`).
- GitHub Actions are pinned by commit SHA with the version in a trailing comment; Docker base images by digest in
  literal `FROM` lines.

## Releases (maintainer)

1. Set the version in `Cargo.toml`, `Cargo.lock`, `web/package.json` and the image tag in `compose.yaml`.
2. Move `## [Unreleased]` in `CHANGELOG.md` under `## [X.Y.Z] - YYYY-MM-DD` (both languages) and update the links.
   Run the `Browsers` workflow on that branch if the interface changed since the last release.
3. Merge, then push the tag `vX.Y.Z`. CI refuses a tag that disagrees with those files, then publishes the image
   (`vX.Y.Z`, `latest`) and the GitHub Release with static binaries, `SHA256SUMS` and that version's notes.

## Security issues

Do not open a public issue; see [`SECURITY.md`](SECURITY.md).
