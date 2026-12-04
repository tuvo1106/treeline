//! Command-line argument parsing.

use std::ffi::OsString;
use std::path::PathBuf;

use treeline::{MAX_DEPTH, MAX_THREADS};

pub const USAGE: &str = "Usage: treeline [PATH] [--depth N] [--top N] [--threads N]

Shows the largest files and folders under PATH (default: .).
  --depth N   levels below PATH to show, 1 to 256 (default: 1)
  --top N     number of entries to show in each folder (default: 20)
  --threads N folders to list at once, 1 to 256 (default: one per CPU)
  --          treat what follows as PATH, even if it starts with '-'
  -h, --help  show this help";

pub struct Args {
    pub root: PathBuf,
    pub depth: usize,
    pub top: usize,
    pub threads: usize,
}

/// Returns `None` when help was requested.
pub fn parse_args(mut raw: impl Iterator<Item = OsString>) -> Result<Option<Args>, String> {
    let mut root = None;
    let mut depth = 1;
    let mut top = 20;
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut options_done = false;
    while let Some(arg) = raw.next() {
        // After `--`, nothing is read as an option.
        match arg.to_str().filter(|_| !options_done) {
            Some("--") => options_done = true,
            Some("-h" | "--help") => return Ok(None),
            Some("--depth") => {
                depth = raw
                    .next()
                    .and_then(|v| v.to_str()?.parse().ok())
                    .filter(|n| (1..=MAX_DEPTH).contains(n))
                    .ok_or_else(|| format!("--depth needs a number from 1 to {MAX_DEPTH}"))?;
            }
            Some("--threads") => {
                threads = raw
                    .next()
                    .and_then(|v| v.to_str()?.parse().ok())
                    .filter(|n| (1..=MAX_THREADS).contains(n))
                    .ok_or_else(|| format!("--threads needs a number from 1 to {MAX_THREADS}"))?;
            }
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
        depth,
        top,
        threads,
    }))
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
    fn depth_defaults_to_one_and_has_limits() {
        assert_eq!(parse(&[]).unwrap().unwrap().depth, 1);
        assert_eq!(parse(&["--depth", "3"]).unwrap().unwrap().depth, 3);
        assert!(parse(&["--depth", "0"]).is_err());
        assert!(parse(&["--depth", "256"]).is_ok());
        assert!(parse(&["--depth", "257"]).is_err());
    }

    #[test]
    fn threads_must_be_in_range() {
        assert_eq!(parse(&["--threads", "8"]).unwrap().unwrap().threads, 8);
        assert!(parse(&["--threads", "0"]).is_err());
        assert!(parse(&["--threads", "257"]).is_err());
    }

    #[test]
    fn dash_argument_without_double_dash_is_an_unknown_option() {
        assert!(parse(&["-old"]).is_err());
    }
}
