//! What a query asks for besides its terms: folders or files only, a set of
//! extensions, and a folder to stay below.

use crate::text;

#[derive(Clone, Debug)]
pub struct Constraints {
    folders_only: bool,
    files_only: bool,
    extensions: Vec<String>,
    scope: Option<String>,
    is_ascii: bool,
    scope_units: Vec<u16>,
    extension_units: Vec<Vec<u16>>,
}

impl Constraints {
    /// `None` when nothing is restricted.
    pub fn new<S: AsRef<str>>(
        folders_only: bool,
        files_only: bool,
        extensions: &[S],
        scope: Option<&str>,
    ) -> Option<Self> {
        let mut dotted: Vec<String> = Vec::new();

        for extension in extensions {
            let extension = text::lower(extension.as_ref().trim().trim_start_matches('.'));

            if !extension.is_empty() && !dotted.contains(&extension) {
                dotted.push(extension);
            }
        }

        let scope = scope
            .filter(|scope| !scope.is_empty())
            .map(|scope| if scope.ends_with('\\') { scope.to_owned() } else { format!("{scope}\\") });

        // An extension only makes sense for files.
        let by_extension = !dotted.is_empty();
        let constraints = Self {
            folders_only: folders_only && !files_only && !by_extension,
            files_only: (files_only && !folders_only) || by_extension,
            is_ascii: scope.as_deref().is_none_or(str::is_ascii) && dotted.iter().all(|e| e.is_ascii()),
            scope_units: scope.iter().flat_map(|scope| scope.encode_utf16()).collect(),
            extension_units: dotted.iter().map(|e| e.encode_utf16().collect()).collect(),
            extensions: dotted,
            scope,
        };

        let restricts = constraints.folders_only || constraints.files_only || constraints.scope.is_some();
        restricts.then_some(constraints)
    }

    pub fn folders_only(&self) -> bool {
        self.folders_only
    }

    pub fn files_only(&self) -> bool {
        self.files_only
    }

    /// Lower-case, without the dot.
    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }

    /// Ends in a backslash.
    pub fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    /// The drive the scope is on, as an upper-case letter.
    pub fn scope_drive(&self) -> Option<u8> {
        match self.scope.as_deref()?.as_bytes() {
            [drive, b':', ..] if drive.is_ascii_alphabetic() => Some(drive.to_ascii_uppercase()),
            _ => None,
        }
    }

    /// The check for index rows. Letters outside ASCII must match in case, as
    /// in the C# engine: folding them would mean decoding every row.
    pub fn accepts_bytes(&self, path: &[u8], is_directory: bool) -> bool {
        if !self.accepts_kind(is_directory) {
            return false;
        }

        if let Some(scope) = &self.scope {
            let below =
                path.len() > scope.len() && path[..scope.len()].eq_ignore_ascii_case(scope.as_bytes());

            if !below {
                return false;
            }
        }

        self.extensions.is_empty()
            || self.extensions.iter().any(|extension| {
                path.len() > extension.len() + 1
                    && path[path.len() - extension.len() - 1] == b'.'
                    && path[path.len() - extension.len()..].eq_ignore_ascii_case(extension.as_bytes())
            })
    }

    /// The check for paths that do not come from an index row; ignores case in
    /// every script.
    pub fn accepts(&self, path: &str, is_directory: bool) -> bool {
        if self.is_ascii && path.is_ascii() {
            return self.accepts_bytes(path.as_bytes(), is_directory);
        }

        if !self.accepts_kind(is_directory) {
            return false;
        }

        let path: Vec<u16> = path.encode_utf16().collect();

        if self.scope.is_some()
            && (path.len() <= self.scope_units.len()
                || !text::starts_with_ignore_case(&path, &self.scope_units))
        {
            return false;
        }

        self.extension_units.is_empty()
            || self.extension_units.iter().any(|extension| {
                path.len() > extension.len() + 1
                    && path[path.len() - extension.len() - 1] == b'.' as u16
                    && text::starts_with_ignore_case(&path[path.len() - extension.len()..], extension)
            })
    }

    fn accepts_kind(&self, is_directory: bool) -> bool {
        !(self.folders_only && !is_directory || self.files_only && is_directory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_checks_agree_on_ascii_paths() {
        let rules = Constraints::new(false, false, &[".MD"], Some(r"D:\Projects")).unwrap();

        for (path, is_directory, expected) in [
            (r"D:\Projects\glide\README.md", false, true),
            (r"d:\projects\glide\readme.MD", false, true),
            (r"D:\Projects", true, false),
            (r"D:\ProjectsOld\a.md", false, false),
            (r"C:\Projects\a.md", false, false),
            (r"D:\Projects\glide\notes.txt", false, false),
            (r"D:\Projects\glide\docs.md", true, false),
        ] {
            assert_eq!(rules.accepts_bytes(path.as_bytes(), is_directory), expected, "{path}");
            assert_eq!(rules.accepts(path, is_directory), expected, "{path}");
        }

        assert_eq!(rules.scope_drive(), Some(b'D'));
        assert!(rules.files_only());
    }

    #[test]
    fn nothing_restricted_means_no_constraints() {
        assert!(Constraints::new(false, false, &[" . "], Some("")).is_none());
        assert!(Constraints::new(true, true, &[] as &[&str], None).is_none());
    }

    #[test]
    fn other_scripts_ignore_case_outside_the_index() {
        let rules = Constraints::new(false, false, &[] as &[&str], Some(r"D:\ÁREA")).unwrap();

        assert!(rules.accepts(r"d:\área\x", false));
        assert!(!rules.accepts_bytes(r"d:\área\x".as_bytes(), false));
        assert!(rules.accepts_bytes(r"d:\ÁREA\x".as_bytes(), false));
    }
}
