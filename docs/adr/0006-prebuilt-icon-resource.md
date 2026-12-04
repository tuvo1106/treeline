# ADR-0006: Commit the icon as a compiled resource

- **Status:** Accepted
- **Date:** 2026-12-04

## Context

Explorer, shortcuts and the Start menu take a program's icon from a resource
inside the program file. Cargo does not add one by itself.

## Decision

Commit a compiled resource file, `gui/assets/treeline.res`, and have
`gui/build.rs` hand it to the Microsoft linker. `gui/assets/make-icon.ps1` draws
the icon and writes that file.

## Alternatives considered

| Option | Why not |
|---|---|
| A crate such as `embed-resource` or `winresource` | Adds build dependencies and a resource compiler step for one icon that rarely changes. |
| Write the resource file from `build.rs` | More code in every build, and the drawing would still need a separate script. |
| Set only the window's icon | The program file and its shortcuts would keep the generic icon. |

## Consequences

The binary file cannot be reviewed as text, so after changing the drawing the
script must be run and its output committed. Adding version information to the
program would mean extending the script or moving to a resource crate.
