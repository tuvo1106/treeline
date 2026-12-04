//! Printing a scan report.

use std::io::{self, Write};

use treeline::{format_size, Report};

pub fn write_report(out: &mut impl Write, report: &Report, top: usize) -> io::Result<()> {
    for entry in report.entries.iter().take(top) {
        let share = if report.totals.bytes == 0 {
            0.0
        } else {
            entry.totals.bytes as f64 * 100.0 / report.totals.bytes as f64
        };
        let name = entry.path.file_name().unwrap_or(entry.path.as_os_str());
        let suffix = if entry.is_dir { "\\" } else { "" };
        writeln!(
            out,
            "{:>10}  {share:5.1}%  {}{suffix}",
            format_size(entry.totals.bytes),
            name.to_string_lossy()
        )?;
    }
    writeln!(
        out,
        "\nTotal: {} ({} bytes) in {} files",
        format_size(report.totals.bytes),
        report.totals.bytes,
        report.totals.files
    )?;
    out.flush()
}
