# AGENTS.md

Instructions for AI coding agents working in this repository.

- Run the checks that match your change before opening a pull request:
  `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `conformance/run.sh <pack>` for a changed pack,
  `cargo xtask targets docs --check`, `pnpm format:check`, `pnpm lint`,
  `pnpm spellcheck` and `pnpm docs:build`.
- The version lives in `Cargo.toml` (`workspace.package`) and
  `packages/cli/package.json`, always the same. Check the latest published
  version on https://www.npmjs.com/package/@ndnci/codabra first: a version that
  is not published yet stays as it is.
- Keep the documentation (`apps/docs`) and `CHANGELOG.md` up to date with
  user-facing changes.
- Each commit has a single author, the maintainer's Git identity: never add
  `Co-authored-by` or any trailer attributing work to an agent or tool.

## Language and commit conventions

- Everything in the repository is written in English: code, identifiers,
  comments, documentation, commit messages and pull request titles. The
  **Spelling** job (CSpell, `cspell.json`) enforces it; run `pnpm spellcheck`
  locally.
- A technical term the dictionaries do not know goes into
  `.cspell/project-words.txt`. Text that is meant to be in another language
  (sample translations in tests or examples) gets a `cspell:ignore` comment at
  the top of its file listing those words, never an entry in the project words.
- Commit messages and pull request titles follow Conventional Commits:
  `type(scope): summary` (`feat(nextjs): …`, `fix: …`), with type one of feat,
  fix, docs, style, refactor, perf, test, build, ci, chore or revert. The **PR
  title** check enforces it on the title, which becomes the squash commit on
  `main`; the `commit-msg` hook (Husky, installed by `pnpm install`) enforces it
  on every local commit. Both run `.github/scripts/check-commit-message.sh`.

## Git workflow

`main` is protected: nobody commits or pushes to it directly, and a pull request
merges only once its **CI ok** check passes. History keeps one squash commit per
pull request.

1. Start every task on a new branch from an up-to-date `main`:
   `git switch main && git pull --ff-only && git switch -c <type>/<short-topic>`
   (`feat`, `fix`, `docs`, `ci`, `refactor`, `test` or `chore`).
2. Commit on that branch and run the relevant checks locally.
3. Push the branch and open the pull request: `git push -u origin HEAD`, then
   `gh pr create` with a clear title (it becomes the squash commit's message)
   and description.
4. For the maintainer's own work, enable auto-merge:
   `gh pr merge --auto --squash`, then follow the checks with
   `gh pr checks --watch`. The pull request merges by itself once they pass.
5. If a check fails, fix it with new commits on the same branch. Never bypass
   the checks.
6. Finish every task by giving the pull request's link.

A pull request that changes only text (Markdown, `apps/docs`),
`.github/FUNDING.yml` or the spelling dictionaries (`cspell.json`, `.cspell/`)
skips the Rust and conformance jobs, and its merge starts no CI run and no image
on `main`. The generated pages (`apps/docs/format/generate.md`,
`capabilities.md`), the published schemas and every file under `crates/`,
`targets/`, `conformance/`, `examples/` and `xtask/` stay code. The list is
written three times, keep them in step: `paths` and the `changes` job in
`.github/workflows/ci.yml`, `paths` in `.github/workflows/container.yml`.

Pull requests from other contributors are reviewed and merged by the maintainer
by hand. Pushing anything other than a work branch (`main`, tags, releases,
packages) still needs an explicit request. Dependabot pull requests merge by
themselves once the required checks pass (`dependabot-auto-merge.yml`).
