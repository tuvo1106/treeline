# treeline

A command-line tool that shows which files and folders are using your disk space.

## Stack

- Rust, standard library only

## Setup

Install [rustup](https://rustup.rs) and, on Windows, the Microsoft C++ build tools. Then:

```bash
cargo run --release -- <PATH> --depth 2 --top 20
```

Sizes are logical file sizes, not size on disk. Symlinks and junctions are not
followed. Hard-linked files are counted once per link. Folders marked
`(incomplete)` contain something that could not be read.

Folders are listed in parallel. If a spinning disk scans slowly, try
`--threads 1`.

## Testing

```bash
cargo test
```

## License

[MIT](LICENSE)
