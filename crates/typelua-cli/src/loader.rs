use std::fs;
use std::path::{Path, PathBuf};

use typelua_compiler::{ModuleLoader, SourceFile};

/// Finds required modules in the working directory and in `--path` folders.
pub struct FileLoader {
    roots: Vec<PathBuf>,
}

impl FileLoader {
    pub fn new(paths: &[PathBuf]) -> Self {
        // An empty root is the working directory.
        let mut roots = vec![PathBuf::new()];
        for path in paths {
            roots.push(plain(path));
        }
        Self { roots }
    }
}

impl ModuleLoader for FileLoader {
    fn load(&self, name: &str) -> Option<SourceFile> {
        // A part like `/etc` or an empty one would leave the roots.
        let is_inside = name
            .split('.')
            .all(|part| !part.is_empty() && !part.contains(['/', '\\']));
        if !is_inside {
            return None;
        }
        let base = name.replace('.', "/");
        let files = [
            format!("{base}.tlua"),
            format!("{base}.d.tlua"),
            format!("{base}/init.tlua"),
        ];
        for root in &self.roots {
            for file in &files {
                let path = root.join(file);
                if let Ok(source) = fs::read_to_string(&path) {
                    return Some(SourceFile {
                        path: path.display().to_string(),
                        source,
                    });
                }
            }
        }
        None
    }
}

/// `./a.tlua` as `a.tlua`.
pub fn plain(path: &Path) -> PathBuf {
    path.strip_prefix(".").unwrap_or(path).to_path_buf()
}

pub fn is_declaration(path: &Path) -> bool {
    path.to_string_lossy().ends_with(".d.tlua")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use typelua_compiler::ModuleLoader;

    use super::{FileLoader, is_declaration, plain};

    fn path_of(name: &str) -> Option<String> {
        let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/modules");
        let loader = FileLoader::new(&[PathBuf::from(examples)]);
        let file = loader.load(name)?;
        Some(file.path.replace('\\', "/"))
    }

    #[test]
    fn finds_a_module_in_a_path_folder() {
        let path = path_of("geometry");
        assert!(path.is_some_and(|path| path.ends_with("examples/modules/geometry.tlua")));
    }

    #[test]
    fn a_dot_is_a_folder_and_a_declaration_file_counts() {
        let path = path_of("vendor.json");
        assert!(path.is_some_and(|path| path.ends_with("modules/vendor/json.d.tlua")));
    }

    #[test]
    fn knows_a_declaration_file_by_its_name() {
        assert!(is_declaration(&PathBuf::from("vendor/json.d.tlua")));
        assert!(!is_declaration(&PathBuf::from("vendor/json.tlua")));
    }

    #[test]
    fn finds_nothing_for_a_missing_or_odd_name() {
        assert_eq!(path_of("missing"), None);
        assert_eq!(path_of(""), None);
        assert_eq!(path_of("vendor..json"), None);
        assert_eq!(path_of("/etc/passwd"), None);
    }

    #[test]
    fn a_leading_dot_folder_is_dropped() {
        assert_eq!(
            plain(&PathBuf::from("./src/a.tlua")),
            PathBuf::from("src/a.tlua")
        );
        assert_eq!(
            plain(&PathBuf::from("src/a.tlua")),
            PathBuf::from("src/a.tlua")
        );
    }
}
