mod cli;
mod output;

use std::io::{self, Write};
use std::process::ExitCode;

use treeline::scan;

fn main() -> ExitCode {
    let args = match cli::parse_args(std::env::args_os().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            return finish(writeln!(io::stdout(), "{}", cli::USAGE));
        }
        Err(message) => {
            eprintln!("treeline: {message}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };

    let report = match scan(&args.root, args.depth, args.threads) {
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

    let written = output::write_report(&mut io::stdout().lock(), &report, args.top);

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
