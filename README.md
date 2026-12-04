# treeline

A command-line tool and a window that show which files and folders are using your
disk space. For Windows only; Linux and macOS are
[not supported](docs/adr/0005-windows-only.md).

## Stack

- Rust. The library and command-line tool use only the standard library
- [egui](https://github.com/emilk/egui) for the window, in the separate
  `treeline-gui` crate under `gui/`

## Setup

Install [rustup](https://rustup.rs) and the Microsoft C++ build tools. Then:

```bash
cargo run --release -- <PATH> --depth 2 --top 20
```

Sizes are logical file sizes, not size on disk. Symlinks and junctions are not
followed. Hard-linked files are counted once per link. Folders marked
`(incomplete)` contain something that could not be read.

Folders are listed in parallel. If a spinning disk scans slowly, try
`--threads 1`.

To open the window instead, optionally scanning a folder straight away:

```bash
cargo run --release -p treeline-gui -- <PATH>
```

While a scan runs, the window counts what it has found, and **Stop** abandons it.
The bottom bar shows how much space is free on the drive, as of the last scan.
Click an arrow or double-click a name to open a folder. Right-click an entry to
show it in Explorer, copy its path, or move it to the Recycle Bin. treeline asks
first, and the space is not freed until the Recycle Bin is emptied.

## Testing

```bash
cargo test --workspace
```

One test moves a small temporary file to your real Recycle Bin, so it is skipped
unless asked for with `cargo test --workspace -- --ignored`.

## License

[MIT](LICENSE)
