//! Validation of constants whose value is not something C can compile.

use terraffi_gen::TerraffiGeneratorBuilder;

fn fixture_path() -> std::path::PathBuf {
    std::path::PathBuf::from(format!(
        "{}/tests/fixtures/non_literal_const",
        env!("CARGO_MANIFEST_DIR")
    ))
}

fn generate_err() -> String {
    TerraffiGeneratorBuilder::new()
        .disable_scan_dependencies()
        .export_public_types()
        .build(fixture_path())
        .generate()
        .expect_err("expected non-literal constants to be rejected")
        .to_string()
}

#[test]
fn a_constant_holding_a_rust_path_is_rejected() {
    let msg = generate_err();
    assert!(msg.contains("FROM_PATH"), "{msg}");
    assert!(msg.contains("SomeSet::FLAG"), "{msg}");
}

#[test]
fn a_constant_holding_a_call_is_rejected() {
    let msg = generate_err();
    assert!(msg.contains("FROM_CALL"), "{msg}");
}

#[test]
fn literal_constants_are_not_reported() {
    let msg = generate_err();
    for legal in ["PLAIN", "LIMIT", "SHIFTED"] {
        assert!(!msg.contains(legal), "{legal} was reported:\n{msg}");
    }
}

#[test]
fn the_message_explains_what_a_constant_value_may_contain() {
    let msg = generate_err();
    assert!(msg.contains("numeric literals"), "{msg}");
}
