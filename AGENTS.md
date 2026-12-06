# AGENTS.md

Judgment calls and approval gates only. Code, config and CI enforce the rest (`mise.toml`, `src/arch_tests.rs`, clippy lints, `web/src/**/*.test.ts`).

- Every commit ends with exactly one trailer, applied silently: `Co-Authored-By: Codex with DeepSeek v4.1 Flash (1M context) <noreply@openai.com>`
- `docs/design.md` (Chinese) is the source of truth for behaviour and decisions; update it when they change. Code, comments, commits: English. README, changelog, release notes: English and Chinese.
- UI: fix a defect with one correct answer directly in `web/`. Propose a design change (layout, wording, interaction) to the user first and build it only after approval. Keep `docs/ui/` consistent.
- Push release tags `vX.Y.Z` only with the user's approval.
- Never weaken a security invariant without updating the design doc: no direct-connection fallback for a proxy, secrets never logged.
- Validate through CI (`ci-ok`). Branch from `master`, squash merge. `feat`/`fix`/`perf` add a bilingual `CHANGELOG.md` entry; a `fix` touching `src/` adds a regression test that fails without the fix.
