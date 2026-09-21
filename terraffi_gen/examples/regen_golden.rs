//! Regenerates the golden headers used by `tests/export_test.rs`.
use terraffi_gen::{Case, TerraffiGeneratorBuilder};

fn main() {
    let dir = format!("{}/../terraffi_testlib", env!("CARGO_MANIFEST_DIR"));
    let out = format!("{}/tests", env!("CARGO_MANIFEST_DIR"));
    let write = |name: &str, header: String| {
        std::fs::write(format!("{out}/{name}"), header).unwrap();
    };
    write(
        "expected_header.h",
        TerraffiGeneratorBuilder::new()
            .build(&dir)
            .generate()
            .unwrap(),
    );
    write(
        "expected_header_prefixed.h",
        TerraffiGeneratorBuilder::new()
            .typename_prefix("test_")
            .build(&dir)
            .generate()
            .unwrap(),
    );
    write(
        "expected_header_export_macro.h",
        TerraffiGeneratorBuilder::new()
            .export_macro("DLL_API")
            .build(&dir)
            .generate()
            .unwrap(),
    );
    write(
        "expected_header_comment.h",
        TerraffiGeneratorBuilder::new()
            .header_comment("This file is auto-generated.\nDo not edit manually.")
            .build(&dir)
            .generate()
            .unwrap(),
    );
    write(
        "expected_header_pascal.h",
        TerraffiGeneratorBuilder::new()
            .typename_case(Case::Pascal)
            .build(&dir)
            .generate()
            .unwrap(),
    );
}
