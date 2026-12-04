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

/// Writes up to `top` entries, each followed by its own children, indented,
/// then one line summing up any that were left out. Percentages are shares of
/// the whole scan, so they compare across levels.
fn write_entries(
    out: &mut impl Write,
    entries: &[Entry],
    total: u64,
    top: usize,
    level: usize,
) -> io::Result<()> {
    let (shown, hidden) = entries.split_at(top.min(entries.len()));
    for entry in shown {
        let suffix = if entry.is_dir { "\\" } else { "" };
        let label = format!("{}{suffix}", entry.name.to_string_lossy());
        write_line(
            out,
            entry.totals.bytes,
            total,
            level,
            &label,
            entry.incomplete,
        )?;
        write_entries(out, &entry.children, total, top, level + 1)?;
    }
    if !hidden.is_empty() {
        let bytes = hidden.iter().map(|entry| entry.totals.bytes).sum();
        let label = format!("... {} more", hidden.len());
        let incomplete = hidden.iter().any(|entry| entry.incomplete);
        write_line(out, bytes, total, level, &label, incomplete)?;
    }
    Ok(())
}

fn write_line(
    out: &mut impl Write,
    bytes: u64,
    total: u64,
    level: usize,
    label: &str,
    incomplete: bool,
) -> io::Result<()> {
    let share = if total == 0 {
        0.0
    } else {
        bytes as f64 * 100.0 / total as f64
    };
    let note = if incomplete { "  (incomplete)" } else { "" };
    writeln!(
        out,
        "{:>10}  {share:5.1}%  {:indent$}{label}{note}",
        format_size(bytes),
        "",
        indent = level * 2
    )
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
        assert_eq!(lines[2], "      40 B   40.0%    ... 1 more");
        assert_eq!(lines[3], "");
    }
}
