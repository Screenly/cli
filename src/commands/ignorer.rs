use std::path::{Path, PathBuf};

use anyhow::Result;

/// `.ignore` rules of an Edge App directory. The rules themselves live in
/// libedgeapp so `edge-app deploy` and `edge-app run` agree on what belongs
/// to an app; this keeps the path-based API the CLI uses.
pub struct Ignorer {
    base_path: PathBuf,
    rules: libedgeapp::Ignorer,
}

impl Ignorer {
    pub fn new<P: AsRef<Path>>(path: P) -> Result<Self> {
        let base_path = path.as_ref().to_path_buf();
        let rules = libedgeapp::Ignorer::from_dir(&base_path)?;
        Ok(Self { base_path, rules })
    }

    pub fn is_ignored(&self, path: &Path) -> bool {
        let relative_path = path.strip_prefix(&self.base_path).unwrap_or(path);
        // The rules are written with `/` and `edge-app run` matches request
        // paths, which always use `/`; normalise so Windows agrees.
        let relative_path = relative_path
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        self.rules.is_ignored(&relative_path)
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;

    use tempfile::tempdir;

    use super::Ignorer;

    #[test]
    fn test_when_no_ignore_file_should_ignore_nothing() {
        let dir = tempdir().unwrap();
        let ignorer = Ignorer::new(dir.path()).unwrap();
        assert!(!ignorer.is_ignored(Path::new("some_file.txt")));
    }

    #[test]
    fn test_ignore_when_specific_file_in_ignore_list_should_ignore_it() {
        let dir = tempdir().unwrap();

        File::create(dir.path().join(".ignore"))
            .unwrap()
            .write_all(b"file_to_ignore.txt")
            .unwrap();

        let ignorer = Ignorer::new(dir.path()).unwrap();

        assert!(ignorer.is_ignored(Path::new("file_to_ignore.txt")));
        assert!(!ignorer.is_ignored(Path::new("other_file.txt")));
    }

    #[test]
    fn test_ignore_when_file_has_blank_line_should_not_ignore_root() {
        let dir = tempdir().unwrap();

        File::create(dir.path().join(".ignore"))
            .unwrap()
            .write_all(b"node_modules/\n\n")
            .unwrap();

        let ignorer = Ignorer::new(dir.path()).unwrap();

        assert!(!ignorer.is_ignored(dir.path()));
        assert!(ignorer.is_ignored(&dir.path().join("node_modules/react")));
    }

    #[test]
    fn test_ignore_when_pattern_specified_should_ignore_files_matching_that_pattern() {
        let dir = tempdir().unwrap();
        File::create(dir.path().join(".ignore"))
            .unwrap()
            .write_all(b"*.log")
            .unwrap();

        let ignorer = Ignorer::new(dir.path()).unwrap();
        assert!(ignorer.is_ignored(Path::new("error.log")));
        assert!(ignorer.is_ignored(Path::new("info.log")));
        assert!(!ignorer.is_ignored(Path::new("file.txt")));
    }

    #[test]
    fn test_ignore_when_pattern_has_regex_metacharacters_should_match_literally() {
        let dir = tempdir().unwrap();

        File::create(dir.path().join(".ignore"))
            .unwrap()
            .write_all(b"file(1)*.txt\na+b*")
            .unwrap();

        let ignorer = Ignorer::new(dir.path()).unwrap();

        assert!(ignorer.is_ignored(Path::new("file(1) copy.txt")));
        assert!(!ignorer.is_ignored(Path::new("file1.txt")));
        assert!(ignorer.is_ignored(Path::new("a+b.js")));
        assert!(!ignorer.is_ignored(Path::new("aab.x")));
    }

    #[test]
    fn test_ignore_when_path_is_built_from_components_should_match_slash_rules() {
        let dir = tempdir().unwrap();

        File::create(dir.path().join(".ignore"))
            .unwrap()
            .write_all(b"assets/\nsrc/secret.txt")
            .unwrap();

        let ignorer = Ignorer::new(dir.path()).unwrap();

        // `join` uses the platform separator (`\` on Windows).
        assert!(ignorer.is_ignored(&dir.path().join("assets").join("logo.png")));
        assert!(ignorer.is_ignored(&dir.path().join("src").join("secret.txt")));
        assert!(!ignorer.is_ignored(&dir.path().join("src").join("main.js")));
    }

    #[test]
    fn test_ignore_when_directory_specified_should_ignore_that_directory() {
        let dir = tempdir().unwrap();

        // Create .ignore file in temp dir
        File::create(dir.path().join(".ignore"))
            .unwrap()
            .write_all(b"ignored_dir/")
            .unwrap();

        // Create the directories and files you want to check
        let ignored_directory_path = dir.path().join("ignored_dir");
        std::fs::create_dir(&ignored_directory_path).unwrap();
        File::create(ignored_directory_path.join("some_file.txt")).unwrap();

        let other_directory_path = dir.path().join("other_dir");
        std::fs::create_dir(&other_directory_path).unwrap();
        File::create(other_directory_path.join("some_file.txt")).unwrap();

        let ignorer = Ignorer::new(dir.path()).unwrap();

        assert!(ignorer.is_ignored(&ignored_directory_path.join("some_file.txt")));
        assert!(!ignorer.is_ignored(&other_directory_path.join("some_file.txt")));
    }

    #[test]
    fn test_ignore_when_top_level_directory_ignored_should_also_ignore_nested_subdirs() {
        let dir = tempdir().unwrap();

        File::create(dir.path().join(".ignore"))
            .unwrap()
            .write_all(b"top_ignored_dir/")
            .unwrap();

        let top_ignored_directory_path = dir.path().join("top_ignored_dir");
        std::fs::create_dir(&top_ignored_directory_path).unwrap();
        File::create(top_ignored_directory_path.join("some_file.txt")).unwrap();

        let nested_subdirectory_path = top_ignored_directory_path.join("nested_subdir");
        std::fs::create_dir(&nested_subdirectory_path).unwrap();
        File::create(nested_subdirectory_path.join("nested_file.txt")).unwrap();

        let other_directory_path = dir.path().join("other_dir");
        std::fs::create_dir(&other_directory_path).unwrap();
        File::create(other_directory_path.join("some_file.txt")).unwrap();

        let ignorer = Ignorer::new(dir.path()).unwrap();

        // Check if files in top ignored directory are ignored
        assert!(ignorer.is_ignored(&top_ignored_directory_path.join("some_file.txt")));

        // Check if files in nested subdirectory of top ignored directory are ignored
        assert!(ignorer.is_ignored(&nested_subdirectory_path.join("nested_file.txt")));

        // Check if files in other directory are not ignored
        assert!(!ignorer.is_ignored(&other_directory_path.join("some_file.txt")));
    }
}
