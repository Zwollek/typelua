//! Files of required modules.

use std::fs;
use std::path::{Path, PathBuf};

use typelua_compiler::{ModuleLoader, SourceFile};

/// Finds required modules in the working directory and in `--path` folders.
pub struct FileLoader {
    roots: Vec<PathBuf>,
}

impl FileLoader {
    /// A loader for the working directory and `paths`.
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

/// Whether the path names a `.d.tlua` file.
pub fn is_declaration(path: &Path) -> bool {
    path.to_string_lossy().ends_with(".d.tlua")
}
