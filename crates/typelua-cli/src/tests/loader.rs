use std::path::PathBuf;

use typelua_compiler::ModuleLoader;

use crate::loader::{FileLoader, is_declaration, plain};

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
