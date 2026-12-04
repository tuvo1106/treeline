# ADR-0002: Parallel scanning with standard library threads

- **Status:** Accepted
- **Date:** 2026-12-04

## Context

Scanning one folder at a time leaves most of the machine idle. Listing folders in
parallel is the obvious speedup, and there are crates that do it.

## Decision

Use a small pool of `std::thread` workers that only list folders. The calling
thread builds the tree from their results, so the tree needs no locking. The
default is one worker per CPU, up to 16, and `--threads` overrides it.

## Alternatives considered

| Option | Why not |
|---|---|
| `jwalk` | Adds dependencies for a pool that is small enough to own here. |
| `rayon` with recursive tasks | Needs a dependency, and shared or merged tree state. |
| Workers that build the tree themselves | Needs locking around the tree for a gain we have not measured. |

## Consequences

The project stays free of dependencies. Median warm-cache times on a 32-core
Windows machine, from five runs each:

| Folder | Files | 1 thread | 8 threads | 16 threads |
|---|---|---|---|---|
| Rust toolchain | 66,076 | 92 ms | 23 ms | 21 ms |
| `C:\Program Files` | 51,241 | 225 ms | 53 ms | 63 ms |
| `C:\Windows` | 178,585 | 4,634 ms | 1,159 ms | 1,105 ms |

Cold-cache scans and spinning disks were not measured; on a spinning disk, fewer
threads may be faster. Building the tree on one thread limits how far this can
scale.

Waiting folders are taken newest first. In a later comparison of nine runs on
`C:\Windows`, that took 950 ms against 1,095 ms for first-in, first-out order. It
did not reduce memory: peak working set at `--depth 1` was about 22 MB with 16
threads and 15 MB with one, against 10 MB for the old single-threaded scanner.
At `--depth 99` all were within 2 MB of each other.
