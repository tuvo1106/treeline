# ADR-0005: Support Windows only

- **Status:** Accepted
- **Date:** 2026-12-04

## Context

treeline was written on and for Windows. The scanner and command-line tool use
only the standard library, so the question of supporting Linux and macOS is open
unless settled.

## Decision

Support Windows only. No Linux or macOS port is planned.

## Alternatives considered

| Option | Why not |
|---|---|
| Support all three | The window's file manager, trash and free-space features would each need a version per platform, the scanner would have to handle mount points and pseudo file systems such as `/proc`, and each platform would need testing. |
| Support only the command-line tool elsewhere | It would still need the mount point handling and testing. |

## Consequences

Windows APIs and conventions can be used without a fallback for other systems.
The window uses Windows APIs directly, so it does not build elsewhere. The library
and command-line tool have nothing built or tested on Linux or macOS.
