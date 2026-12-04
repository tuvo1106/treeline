# Contributing

Issues and pull requests are welcome. For anything large, please open an issue
first. treeline supports [Windows only](docs/adr/0005-windows-only.md).

## Setup

You need [rustup](https://rustup.rs), the Microsoft C++ build tools and
[lefthook](https://lefthook.dev). After cloning, install the git hooks:

```powershell
lefthook install
```

To run from source:

```powershell
cargo run --release -- C:\Users --depth 2
```

```powershell
cargo run --release -p treeline-gui -- C:\Users
```

## Checks

Plain `cargo test` covers only the library and command-line tool, so use
`--workspace`:

```powershell
cargo fmt --all
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo test --workspace
```

One test moves a small temporary file to your real Recycle Bin, so it is skipped
unless asked for with `cargo test --workspace -- --ignored`.

## Debugging

To keep `target/` small, development builds carry only file names and line numbers
for treeline's own code, and nothing for dependencies. To step through code and
inspect variables, set `debug = true` under `[profile.dev]` in `Cargo.toml` while
you work. `cargo clean` frees the space `target/` takes.

## Commit messages

[Conventional Commits](https://www.conventionalcommits.org/): `type(scope): subject`, imperative, ≤72 chars.

Types: `feat` `fix` `docs` `refactor` `perf` `test` `build` `ci` `chore` `revert`.

No `Co-Authored-By` trailer.

Enforced by a `commit-msg` hook.

## Before opening a PR

- Branch from `main` as `feat/<slug>`, `fix/<slug>`, `chore/<slug>` or `docs/<slug>`.
- Fill out the [PR template](.github/PULL_REQUEST_TEMPLATE.md).
- `CHANGELOG.md` updated under `[Unreleased]` for anything user-visible.
- A decision that's hard to reverse, non-obvious to the next reader, or reached by rejecting a
  plausible alternative gets an ADR in [docs/adr/](docs/adr/) — see ADR-0001.

## Where things live

- `README.md` — what treeline does and how to use it.
- `ARCHITECTURE.md` — how the code is laid out.
- `AGENTS.md` — how to work in this repo: conventions, branch/PR policy, security posture.
- `docs/adr/` — design decisions and what was rejected.
- `CHANGELOG.md` — what shipped.
