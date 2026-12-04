# treeline

See which files and folders are using your disk space, in a window or on the
command line. For Windows only; Linux and macOS are
[not supported](docs/adr/0005-windows-only.md).

- Scans folders in parallel.
- The window shows an expandable tree with size bars and the drive's free space.
- Open anything in Explorer, copy its path, or move it to the Recycle Bin.
- The command-line tool prints the largest entries, to any depth you ask for.

```text
> treeline project --depth 2 --top 3
   60.0 MB   65.2%  target\
   48.0 MB   52.2%    debug\
   12.0 MB   13.0%    release\
   32.0 MB   34.8%  assets\
   30.0 MB   32.6%    intro.mp4
    2.0 MB    2.2%    logo.png
   24.0 KB    0.0%  src\
   24.0 KB    0.0%    main.rs
    3.0 KB    0.0%  ... 1 more

Total: 92.0 MB (96496640 bytes) in 6 files
```

## Install

There are no prebuilt downloads yet, so you build it yourself. You need
[rustup](https://rustup.rs), Rust 1.96 or later (`rustup update` gets it) and the
Microsoft C++ build tools. Then, from a clone of this repository:

```powershell
cargo install --locked --path gui
```

```powershell
cargo install --locked --path .
```

The first installs the window, `treeline-gui`, and the second the command-line
tool, `treeline`.

## The window

```powershell
treeline-gui C:\Users
```

The folder is optional; you can also type one or use **Browse…**. While a scan
runs, the window counts what it has found, and **Stop** abandons it. The bottom
bar shows how much space is free on the drive, as of the last scan.

Click an arrow or double-click a name to open a folder. Right-click an entry to
show it in Explorer, copy its path, or move it to the Recycle Bin. treeline asks
first, and the space is not freed until the Recycle Bin is emptied. Paths longer
than 259 characters have to be removed in Explorer.

## The command line

```text
treeline [PATH] [--depth N] [--top N] [--threads N]
```

| Option | Meaning | Default |
|---|---|---|
| `--depth N` | Levels below `PATH` to show, 1 to 256 | 1 |
| `--top N` | Entries to show in each folder | 20 |
| `--threads N` | Folders to list at once, 1 to 256 | one per CPU, up to 16 |

If a spinning disk scans slowly, try `--threads 1`.

## What the numbers mean

- Sizes are logical file sizes, not size on disk, so compressed, sparse and
  cloud-only files can take less room than shown.
- Units are binary (1 KB is 1,024 bytes), as in Explorer.
- Symlinks and junctions inside the scanned folder are not followed.
- Hard-linked files are counted once per link.
- Folders marked `(incomplete)` contain something that could not be read, so
  their totals are low.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) to build and test, and
[ARCHITECTURE.md](ARCHITECTURE.md) for how the code is laid out.

## License

[MIT](LICENSE)
