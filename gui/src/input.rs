//! Turning what is in the path field into a folder to scan.

use std::path::PathBuf;

#[derive(Default)]
pub struct PathField {
    /// What the field shows. Call [`PathField::edited`] after changing it.
    pub text: String,
    /// The exact path behind the text, when it came from somewhere other than
    /// typing. The text cannot hold every file name faithfully.
    picked: Option<PathBuf>,
}

impl PathField {
    pub fn pick(&mut self, path: PathBuf) {
        self.text = path.display().to_string();
        self.picked = Some(path);
    }

    /// Takes a folder named on the command line.
    pub fn argument(&mut self, path: PathBuf) {
        // Windows PowerShell turns the end of `"C:older\"` into a quote, which
        // no Windows name can contain.
        let path = match path.to_str().and_then(|text| text.strip_suffix('"')) {
            Some(rest) => PathBuf::from(rest),
            None => path,
        };
        self.pick(path);
    }

    pub fn edited(&mut self) {
        self.picked = None;
    }

    /// The folder to scan, or `None` if the field is blank.
    pub fn target(&self) -> Option<PathBuf> {
        let path = match &self.picked {
            Some(path) => path.clone(),
            None => PathBuf::from(unquote(&self.text)),
        };
        (!path.as_os_str().is_empty()).then(|| drive_root(path))
    }
}

/// Removes surrounding space and the quotes that "Copy as path" adds.
fn unquote(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .map_or(text, str::trim)
}

/// Reads a bare drive letter as the top of that drive. Windows would otherwise
/// take `C:` to mean the current folder on C.
fn drive_root(path: PathBuf) -> PathBuf {
    match path.to_str().map(str::as_bytes) {
        Some([letter, b':']) if letter.is_ascii_alphabetic() => {
            PathBuf::from(format!("{}:\\", *letter as char))
        }
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Option<PathBuf> {
        let field = PathField {
            text: text.into(),
            ..PathField::default()
        };
        field.target()
    }

    #[test]
    fn strips_space_and_surrounding_quotes() {
        let expected = Some(PathBuf::from(r"C:\Program Files"));
        assert_eq!(typed(r#"  "C:\Program Files"  "#), expected);
        assert_eq!(typed(r"C:\Program Files"), expected);
    }

    #[test]
    fn blank_text_is_no_target() {
        assert_eq!(typed("   "), None);
        assert_eq!(typed(r#""""#), None);
    }

    #[test]
    fn a_bare_drive_letter_means_the_whole_drive() {
        assert_eq!(typed("C:"), Some(PathBuf::from(r"C:\")));
        assert_eq!(typed(r#""d:""#), Some(PathBuf::from(r"d:\")));
        assert_eq!(typed(r"C:\Users"), Some(PathBuf::from(r"C:\Users")));
    }

    #[test]
    fn drops_the_quote_a_shell_leaves_on_an_argument() {
        let passed = |text: &str| {
            let mut field = PathField::default();
            field.argument(text.into());
            field.target()
        };

        let expected = Some(PathBuf::from(r"C:\Program Files"));
        assert_eq!(passed(r#"C:\Program Files""#), expected);
        assert_eq!(passed(r"C:\Program Files"), expected);
        assert_eq!(passed(r#"C:""#), Some(PathBuf::from(r"C:\")));
    }

    #[test]
    fn a_picked_path_survives_until_the_text_is_edited() {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;

        // An unpaired surrogate cannot be shown as text.
        let odd = PathBuf::from(OsString::from_wide(&[0x61, 0xD800]));
        let mut field = PathField::default();

        field.pick(odd.clone());
        assert_eq!(field.target(), Some(odd.clone()));

        field.edited();
        assert_ne!(field.target(), Some(odd));
    }
}
