use crate::{Compiler, ModuleLoader, SourceFile};

struct OneFile(&'static str);

impl ModuleLoader for OneFile {
    fn load(&self, name: &str) -> Option<SourceFile> {
        (name == "util").then(|| SourceFile {
            path: "util.tlua".to_string(),
            source: self.0.to_string(),
        })
    }
}

const MAIN: &str = "local util = require(\"util\")\nlocal n: number = util.size\n";

#[test]
fn compiles_a_file_that_requires_another() {
    let mut compiler = Compiler::new(Box::new(OneFile("return { size = 1 }")));
    let lua = compiler.compile(MAIN, "main.tlua");
    assert_eq!(
        lua.ok().as_deref(),
        Some("local util = require(\"util\")\nlocal n = util.size\n")
    );
    assert!(compiler.take_module_errors().is_empty());
}

#[test]
fn a_broken_module_stops_the_file_that_requires_it() {
    let mut compiler = Compiler::new(Box::new(OneFile("return { size = 1 + nil }")));
    let errors = compiler.compile(MAIN, "main.tlua");
    assert!(errors.is_err_and(|errors| errors.is_empty()));
    let modules = compiler.take_module_errors();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].path, "util.tlua");
    assert_eq!(modules[0].diagnostics.len(), 1);
}

#[test]
fn syntax_errors_of_a_module_are_its_own() {
    let mut compiler = Compiler::new(Box::new(OneFile("return {")));
    assert!(compiler.compile(MAIN, "main.tlua").is_err());
    let modules = compiler.take_module_errors();
    assert_eq!(modules.len(), 1);
    assert!(!modules[0].diagnostics.is_empty());
}
