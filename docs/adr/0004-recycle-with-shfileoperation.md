# ADR-0004: Recycle through the Windows shell, and never delete outright

- **Status:** Accepted
- **Date:** 2026-12-04

## Context

The window shows what is using disk space, so it should be able to get rid of it.
A mistake here costs the user data, and the standard library can only delete
permanently.

## Decision

The window only offers **Move to Recycle Bin**, done with the shell's
`SHFileOperationW`, declared by the `windows-sys` crate. It passes
`FOF_ALLOWUNDO` and `FOF_WANTNUKEWARNING` and leaves out `FOF_NOCONFIRMATION`, so
that Windows asks before destroying anything it cannot recycle.

Before calling it, treeline refuses paths that Windows might read as naming
something else (relative or `\\?\` paths, wildcards, names ending in a dot or
space), whole drives and shares, paths too long for the shell, items that are no
longer the kind of thing that was scanned, and items now reached through a link
below the scanned folder.

## Alternatives considered

| Option | Why not |
|---|---|
| Delete with `std::fs` | Permanent, so a mistake cannot be undone. |
| The `trash` crate | It chooses the shell flags, and they are the safety here. |
| `IFileOperation` | The newer interface, but it needs COM and much more unsafe code. |
| Declaring `SHFileOperationW` by hand | Its structure is laid out differently on 32-bit and 64-bit; `windows-sys` is already in the dependency tree and gets this right. |

## Consequences

Paths longer than 259 characters have to be removed in Explorer. Depending on
their Recycle Bin settings, users may be asked to confirm twice. The test that
moves a real file to the Recycle Bin is ignored by default.
