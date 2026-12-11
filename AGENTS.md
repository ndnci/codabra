# AGENTS.md

Instructions for AI coding agents working in this repository.

- Run the checks that match your change (`pnpm format:check`, `pnpm lint`,
  `pnpm typecheck`, `pnpm test`, `pnpm build`) before opening a pull request.
- Keep the documentation (`apps/docs`) and `CHANGELOG.md` up to date with
  user-facing changes.
- Each commit has a single author, the maintainer's Git identity: never add
  `Co-authored-by` or any trailer attributing work to an agent or tool.
- Write commit messages and pull request titles as Conventional Commits
  (`feat(nextjs): …`, `fix: …`, `docs: …`).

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

Pull requests from other contributors are reviewed and merged by the maintainer
by hand. Pushing anything other than a work branch (`main`, tags, releases,
packages) still needs an explicit request.
