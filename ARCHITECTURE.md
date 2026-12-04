# Architecture

A Rust workspace with two crates. Decisions and rejected alternatives are in
[docs/adr/](docs/adr/).

## `treeline`: the library and command-line tool

Standard library only.

| File | What it does |
|---|---|
| `src/lib.rs` | `scan` and `scan_with`: turns folder listings into a `Report` tree. |
| `src/walk.rs` | Lists folders on a pool of worker threads. |
| `src/monitor.rs` | `Monitor`: progress and cancelling, from another thread. |
| `src/size.rs` | Writes byte counts for people. |
| `src/main.rs`, `src/cli.rs`, `src/output.rs` | The command-line tool. |

Workers only list folders. The thread that called `scan` builds the tree from
their results, so the tree needs no locking
([ADR-0002](docs/adr/0002-parallel-scanning-with-std-threads.md)). Entries below
the requested depth are not kept, but still count towards the totals above them.

## `treeline-gui`: the window

Built with egui ([ADR-0003](docs/adr/0003-egui-for-the-window.md)).

| File | What it does |
|---|---|
| `gui/src/main.rs` | The application state, and scanning on another thread. |
| `gui/src/view.rs` | Draws progress, the tree and the status bar. |
| `gui/src/tree.rs` | Which folders are open, and removing entries from a scan. |
| `gui/src/input.rs` | Reads the path field. |
| `gui/src/recycling.rs` | The dialogs and waiting around a move to the Recycle Bin. |
| `gui/src/recycle.rs` | The checks and the Windows call that move an item ([ADR-0004](docs/adr/0004-recycle-with-shfileoperation.md)). |
| `gui/src/explorer.rs` | Opens paths in Explorer. |
| `gui/src/disk.rs` | Asks how full a drive is. |
| `gui/build.rs`, `gui/assets/` | The icon, and adding it to the program file ([ADR-0006](docs/adr/0006-prebuilt-icon-resource.md)). |

Scanning, freeing an old tree, asking about drive space and recycling happen off
the window's thread, and results come back over a channel. The folder picker and
opening Explorer still run on it.
