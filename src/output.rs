//! Printing a scan report.

use std::io::{self, Write};

use treeline::{format_size, Entry, Report};

pub fn write_report(out: &mut impl Write, report: &Report, top: usize) -> io::Result<()> {
    write_entries(out, &report.entries, report.totals.bytes, top, 0)?;
    writeln!(
        out,
        "\nTotal: {} ({} bytes) in {} files",
        format_size(report.totals.bytes),
        report.totals.bytes,
        report.totals.files
    )?;
    out.flush()
}

/// Writes up to `top` entries, each followed by its own children, indented.
/// Percentages are shares of the whole scan, so they compare across levels.
fn write_entries(
    out: &mut impl Write,
    entries: &[Entry],
    total: u64,
    top: usize,
    level: usize,
) -> io::Result<()> {
    for entry in entries.iter().take(top) {
        let share = if total == 0 {
            0.0
        } else {
            entry.totals.bytes as f64 * 100.0 / total as f64
        };
        let suffix = if entry.is_dir { "\\" } else { "" };
        let note = if entry.incomplete {
            "  (incomplete)"
        } else {
            ""
        };
        writeln!(
            out,
            "{:>10}  {share:5.1}%  {:indent$}{}{suffix}{note}",
            format_size(entry.totals.bytes),
            "",
            entry.name.to_string_lossy(),
            indent = level * 2
        )?;
        write_entries(out, &entry.children, total, top, level + 1)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use treeline::Totals;

    use super::*;

    fn entry(name: &str, bytes: u64, children: Vec<Entry>) -> Entry {
        Entry {
            name: name.into(),
            is_dir: !children.is_empty(),
            totals: Totals { bytes, files: 1 },
            incomplete: false,
            children,
        }
    }

    #[test]
    fn marks_incomplete_entries() {
        let mut locked = entry("locked", 0, vec![]);
        locked.incomplete = true;
        let report = Report {
            entries: vec![locked],
            ..Report::default()
        };
        let mut out = Vec::new();

        write_report(&mut out, &report, 1).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert!(text
            .lines()
            .next()
            .unwrap()
            .ends_with("locked  (incomplete)"));
    }

    #[test]
    fn indents_children_and_limits_each_folder() {
        let children = vec![entry("a", 60, vec![]), entry("b", 40, vec![])];
        let report = Report {
            entries: vec![entry("big", 100, children)],
            totals: Totals {
                bytes: 100,
                files: 2,
            },
            skipped: Vec::new(),
        };
        let mut out = Vec::new();

        write_report(&mut out, &report, 1).unwrap();

        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "     100 B  100.0%  big\\");
        assert_eq!(lines[1], "      60 B   60.0%    a");
        assert_eq!(lines[2], "");
    }
}
