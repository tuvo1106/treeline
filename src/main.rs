use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use treeline::{format_size, scan, Report};

const USAGE: &str = "Usage: treeline [PATH] [--top N]

Shows the largest files and folders directly inside PATH (default: .).
  --top N     number of entries to show (default: 20)
  --          treat what follows as PATH, even if it starts with '-'
  -h, --help  show this help";

struct Args {
    root: PathBuf,
    top: usize,
}

/// Returns `None` when help was requested.
fn parse_args(mut raw: impl Iterator<Item = std::ffi::OsString>) -> Result<Option<Args>, String> {
    let mut root = None;
    let mut top = 20;
    let mut options_done = false;
    while let Some(arg) = raw.next() {
        // After `--`, nothing is read as an option.
        match arg.to_str().filter(|_| !options_done) {
            Some("--") => options_done = true,
            Some("-h" | "--help") => return Ok(None),
            Some("--top") => {
                top = raw
                    .next()
                    .and_then(|v| v.to_str()?.parse().ok())
                    .ok_or("--top needs a number")?;
            }
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ if root.is_none() => root = Some(PathBuf::from(arg)),
            _ => return Err("only one PATH is allowed".into()),
        }
    }
    Ok(Some(Args {
        root: root.unwrap_or_else(|| PathBuf::from(".")),
        top,
    }))
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            return finish(writeln!(io::stdout(), "{USAGE}"));
        }
        Err(message) => {
            eprintln!("treeline: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let report = match scan(&args.root) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("treeline: cannot read {}: {error}", args.root.display());
            // Windows names cannot contain quotes, so one here came from the shell.
            if cfg!(windows) && args.root.to_string_lossy().contains('"') {
                eprintln!("hint: remove the trailing '\\' from the quoted path");
            }
            return ExitCode::FAILURE;
        }
    };

    let written = write_report(&mut io::stdout().lock(), &report, args.top);

    if !report.skipped.is_empty() {
        eprintln!(
            "\nSkipped {} unreadable paths, so the total is low. First few:",
            report.skipped.len()
        );
        for skipped in report.skipped.iter().take(5) {
            eprintln!("  {}: {}", skipped.path.display(), skipped.error);
        }
    }
    finish(written)
}

fn write_report(out: &mut impl Write, report: &Report, top: usize) -> io::Result<()> {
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

/// Turns the result of writing to stdout into an exit code. A reader that
/// stops early, such as `head`, is not a failure.
fn finish(written: io::Result<()>) -> ExitCode {
    match written {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("treeline: cannot write output: {error}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<Args>, String> {
        parse_args(args.iter().map(Into::into))
    }

    #[test]
    fn double_dash_allows_a_path_starting_with_a_dash() {
        let args = parse(&["--top", "3", "--", "-old"]).unwrap().unwrap();

        assert_eq!(args.root, PathBuf::from("-old"));
        assert_eq!(args.top, 3);
    }

    #[test]
    fn dash_argument_without_double_dash_is_an_unknown_option() {
        assert!(parse(&["-old"]).is_err());
    }
}
