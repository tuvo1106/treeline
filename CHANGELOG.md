# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Command-line scanner that lists the largest files and folders in a directory.
- `--depth N` shows a tree of files and folders up to 256 levels; `--top` applies
  within each folder, and the rest are summed on one line.
- Folders whose totals are missing unreadable content are marked `(incomplete)`.
- Folders are listed in parallel; `--threads N` sets how many at once.
- `treeline-gui`, a window with an expandable tree, size bars, and Explorer and
  copy-path actions.
- The window shows the free and total space of the scanned drive.
- The window shows a running count during a scan and has a **Stop** button.
- The window can move a file or folder to the Recycle Bin, after asking.
- The window and its program file have their own icon.
