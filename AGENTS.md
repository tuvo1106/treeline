# AGENTS.md

Working notes for anyone (human or AI) contributing to this repo. Decisions and
the reasons for them are in [docs/adr/](docs/adr/); this file is *how* to work.

## Conventions

- Commit messages: [Conventional Commits](https://www.conventionalcommits.org/)
  (`type(scope): subject`); no `Co-Authored-By` trailer. Enforced by a
  `commit-msg` hook — run `lefthook install` once after cloning. See
  [CONTRIBUTING.md](CONTRIBUTING.md) for setup, checks and the full
  commit/PR/ADR process.
- **Never commit directly to `main`.** One PR per feature. Branch prefixes:
  `feat/<slug>`, `fix/<slug>`, `chore/<slug>`, `docs/<slug>`.
- **This repo is meant to be public.** No secrets, credentials, tokens, or real
  user data committed — ever, not "temporarily," not in a branch you plan to
  squash. A `no-secrets` pre-commit hook backs this up but isn't a substitute for
  not doing it in the first place.
- The library and command-line crate use only the standard library. The window's
  dependencies belong in `gui/`.
- Deleting is the one place a bug costs users data. Read
  [ADR-0004](docs/adr/0004-recycle-with-shfileoperation.md) before changing it.
