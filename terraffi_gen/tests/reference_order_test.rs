//! Definition order of the generated types: each type is defined after every type it holds by
//! value, however pointers between them form cycles.

use terraffi_gen::TerraffiGeneratorBuilder;

fn header() -> String {
    let fixture = std::path::PathBuf::from(format!(
        "{}/tests/fixtures/pointer_cycle",
        env!("CARGO_MANIFEST_DIR")
    ));
    TerraffiGeneratorBuilder::new()
        .disable_scan_dependencies()
        .export_public_types()
        .build(fixture)
        .generate()
        .expect("the fixture generates")
}

/// The line on which the type whose typedef alias is `alias` is completed.
fn definition_line(header: &str, alias: &str) -> usize {
    header
        .lines()
        .position(|line| line == format!("}} {alias};"))
        .unwrap_or_else(|| panic!("`{alias}` is not defined in:\n{header}"))
}

#[test]
fn by_value_dependencies_come_first_across_a_pointer_cycle() {
    let header = header();
    let inner = definition_line(&header, "inner_t");
    let holder = definition_line(&header, "holder_t");
    let node = definition_line(&header, "node_t");
    assert!(inner < holder, "Inner must precede Holder:\n{header}");
    assert!(holder < node, "Holder must precede Node:\n{header}");
}

#[test]
fn a_pointer_to_a_struct_defined_later_goes_through_its_tag() {
    let header = header();
    let holder = definition_line(&header, "holder_t");
    let holder_body = header.lines().take(holder).collect::<Vec<_>>().join("\n");
    assert!(
        holder_body.contains("struct node*"),
        "Holder's pointer to Node must name the struct tag:\n{header}"
    );
}

#[test]
fn a_pointer_to_an_enum_orders_like_a_value() {
    let header = header();
    let mode = definition_line(&header, "mode_e");
    let mode_ref = definition_line(&header, "mode_ref_t");
    assert!(mode < mode_ref, "Mode must precede ModeRef:\n{header}");
}
