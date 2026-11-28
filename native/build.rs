fn main() {
    println!("cargo:rerun-if-changed=grammar/src/parser.c");
    println!("cargo:rerun-if-changed=grammar/src/scanner.c");
    cc::Build::new()
        .include("grammar/src")
        .file("grammar/src/parser.c")
        .file("grammar/src/scanner.c")
        .compile("tree-sitter-monapad");
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=src/bin/launch-installed.cpp");
        cc::Build::new()
            .cpp(true)
            .file("src/bin/launch-installed.cpp")
            .compile("installer-shell");
        for library in ["ole32", "oleaut32", "uuid"] {
            println!("cargo:rustc-link-lib={library}");
        }
        println!("cargo:rerun-if-changed=monapad.rc");
        println!("cargo:rerun-if-changed=monapad.ico");
        let version = format!("MONAPAD_VERSION={}", env!("CARGO_PKG_VERSION"));
        let numeric = format!("MONAPAD_NUMERIC={},{},{},0",
            env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"),
            env!("CARGO_PKG_VERSION_PATCH"));
        embed_resource::compile("monapad.rc", embed_resource::ParamsMacros([version, numeric]))
            .manifest_optional()
            .expect("compile Monapad application icon");
    }
}
