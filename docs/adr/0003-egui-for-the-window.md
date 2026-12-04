# ADR-0003: egui for the window, in its own crate

- **Status:** Accepted
- **Date:** 2026-12-04

## Context

treeline needs a window for browsing results. The project had no dependencies, and
any GUI toolkit adds many.

## Decision

Build the window with `eframe`/`egui`, plus `rfd` for the folder picker, in a
`treeline-gui` workspace member. The library and command-line crate stay free of
dependencies.

## Alternatives considered

| Option | Why not |
|---|---|
| A second binary in the root crate | Command-line builds would compile the GUI dependencies. |
| Tauri | Adds a web front end and a second language. |
| Native Win32 controls | Far more code, much of it unsafe, for a tree with bars. |

## Consequences

Plain `cargo run` and `cargo test` at the root still cover only the command-line
crate; use `--workspace` for everything. The window keeps the whole tree in
memory, down to the scanner's depth limit, so scanning a very large drive costs
far more memory than the command-line default.
