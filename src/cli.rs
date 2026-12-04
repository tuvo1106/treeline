//! Command-line argument parsing.

use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "Usage: treeline [PATH] [--top N]

Shows the largest files and folders directly inside PATH (default: .).
  --top N     number of entries to show (default: 20)
  --          treat what follows as PATH, even if it starts with '-'
  -h, --help  show this help";

pub struct Args {
    pub root: PathBuf,
    pub top: usize,
}

/// Returns `None` when help was requested.
pub fn parse_args(mut raw: impl Iterator<Item = OsString>) -> Result<Option<Args>, String> {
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
