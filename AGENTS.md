# AGENTS.md

Working notes for anyone (human or AI) contributing to this repo — how to work in the code,
and why things are the way they are. `DESIGN.md`/`ARCHITECTURE.md` (if this project has one)
is the source of truth for *what* we're building; this file is *how*.

## Conventions

- Commit messages: [Conventional Commits](https://www.conventionalcommits.org/)
  (`type(scope): subject`); no `Co-Authored-By` trailer. Enforced by a
  `commit-msg` hook — run `lefthook install` once after cloning. See
  [CONTRIBUTING.md](CONTRIBUTING.md) for the full commit/PR/ADR process.
- **Never commit directly to `main`.** One PR per feature. Branch prefixes:
  `feat/<slug>`, `fix/<slug>`, `chore/<slug>`, `docs/<slug>`.
- **Build as if this repo were public.** No secrets, credentials, tokens, or
  real user data committed — ever, not "temporarily," not in a branch you plan
  to squash. Config comes from environment variables (`.env`, gitignored). A
  `no-secrets` pre-commit hook backs this up but isn't a substitute for not
  doing it in the first place.
