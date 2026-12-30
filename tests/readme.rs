//! The README quotes `examples/basic.rs` verbatim and states the install
//! version; keep both honest.

#[test]
fn readme_quotes_basic_example_verbatim() {
    let readme = include_str!("../README.md");
    let basic = include_str!("../examples/basic.rs");
    assert!(
        readme.contains(basic.trim_end()),
        "README.md must quote examples/basic.rs verbatim"
    );
}

#[test]
fn readme_quotes_guarded_example_verbatim() {
    let readme = include_str!("../README.md");
    let guarded = include_str!("../examples/guarded.rs");
    assert!(
        readme.contains(guarded.trim_end()),
        "README.md must quote examples/guarded.rs verbatim"
    );
}

#[test]
fn readme_install_snippet_matches_manifest_version() {
    let readme = include_str!("../README.md");
    let snippet = format!("fleet-evidence = \"{}\"", env!("CARGO_PKG_VERSION"));
    assert!(
        readme.contains(&snippet),
        "missing `{snippet}` in README.md"
    );
}
