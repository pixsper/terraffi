//! Generation of C header files from Rust source.
//!
//! The generator parses a crate's source with [`syn`], collects the items that can
//! cross the FFI boundary, and renders them as a formatted, human-readable C header.
//! It is normally driven from a `build.rs` script:
//!
//! ```no_run
//! use std::path::Path;
//!
//! let crate_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
//! let header = terraffi_gen::TerraffiGeneratorBuilder::new()
//!     .build(crate_dir)
//!     .generate()
//!     .unwrap();
//! ```
//!
//! Naming is configured through [`TerraffiGeneratorBuilder`]: prefixes, suffixes and
//! a [`Case`] convention per kind of identifier. Types the header would reference but
//! not declare are rejected, so a header that will not compile is never written; see
//! [`TerraffiError::UnresolvedTypes`].
//!
//! [`syn`]: https://docs.rs/syn

#![warn(missing_docs)]
mod case;
/// Parsing of Rust doc comments and rendering them as Doxygen.
pub mod doc;
mod error;
mod items;
mod validate;

pub use error::TerraffiError;
pub use items::CMacro;
use items::*;
pub use validate::{
    UnrepresentableReason, UnrepresentableType, UnrepresentableTypesError, UnresolvedType,
    UnresolvedTypesError,
};

pub use case::Case;

use convert_case::{Boundary, Converter};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fmt::Write;
use std::path::PathBuf;

/// Configures and constructs a [`TerraffiGenerator`].
///
/// Every option is optional; anything left unset takes its default when
/// [`TerraffiGeneratorBuilder::build`] is called. [`TerraffiGeneratorBuilder::new`]
/// and [`TerraffiGeneratorBuilder::default`] are equivalent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TerraffiGeneratorBuilder {
    /// If true, dependency crates are scanned for type definitions. Defaults to `true`.
    is_scan_dependencies: Option<bool>,
    /// Crate names to exclude from dependency scanning.
    exclude_crates: Vec<String>,
    /// Type names assumed to be declared by an externally-provided header.
    assumed_declared_types: HashSet<String>,
    /// If true, unresolved types are reported as warnings instead of failing generation.
    is_allow_unresolved_types: bool,

    /// A comment placed at the top of the generated header, rendered as a block comment (`/* ... */`).
    header_comment: Option<String>,
    /// The name used for the `#ifndef`/`#define` include guard. If `None`, derived from the
    /// crate directory name (e.g. `my_crate` becomes `MY_CRATE_H`).
    header_guard: Option<String>,
    /// A macro name (e.g. `"DLL_API"`) prepended to all function declarations. When set, a
    /// platform-detection `#define` block is also emitted after the include statements to control DLL function imports.
    export_macro: Option<String>,

    /// If true, include statements for `<stdint.h>` and `<stdbool.h>` will be added to the header file. Defaults to true.
    is_add_std_includes: Option<bool>,
    /// Additional include statements to add to the header file.
    additional_includes: Vec<String>,
    /// Additional macro definitions to emit after the export macro block.
    additional_macro_definitions: Vec<CMacro>,

    /// If true, all `pub extern "C"` functions are exported. If false, only `#[terraffi_export]` functions are exported.
    is_export_public_functions: Option<bool>,
    /// If true, all `pub` types are exported. If false, only `#[terraffi_export]` types are exported.
    is_export_public_types: Option<bool>,

    /// A string prepended to struct type names in the generated header. Applied after case conversion.
    struct_prefix: Option<String>,
    /// A string prepended to enum type names in the generated header. Applied after case conversion.
    enum_prefix: Option<String>,
    /// A string prepended to all const definition names in the generated header. Applied after
    /// case conversion.
    constant_prefix: Option<String>,
    /// If true, enum member names are prefixed with the enum type name. Defaults to `true`.
    is_prefix_enum_members_with_typename: Option<bool>,

    /// Suffix appended to struct type names. Defaults to `"_t"`.
    struct_suffix: Option<String>,
    /// Suffix appended to enum type names. Defaults to `"_e"`.
    enum_suffix: Option<String>,
    /// Suffix appended to constant definition names. Defaults to `""`.
    constant_suffix: Option<String>,
    /// Suffix appended to the discriminant enum name generated for a tagged union. Defaults to `"Kind"`.
    discriminant_enum_suffix: Option<String>,

    /// The case convention applied to all type definition names. Defaults to `Case::Snake`.
    typename_case: Option<Case>,
    /// The case convention applied to function parameter names. Defaults to `Case::Snake`.
    parameter_case: Option<Case>,
    /// The case convention applied to struct field names. Defaults to `Case::Snake`.
    field_case: Option<Case>,
    /// The case convention applied to enum variant names. Defaults to `Case::UpperSnake`.
    enum_member_case: Option<Case>,
    /// The case convention applied to constant values/macros. Defaults to `Case::UpperSnake`.
    constant_case: Option<Case>,

    /// Maps raw Rust type names to custom C type names, bypassing normal name formatting.
    type_name_map: HashMap<String, String>,
}

impl TerraffiGeneratorBuilder {
    /// Creates a builder with terraffi's default configuration.
    ///
    /// Equivalent to [`TerraffiGeneratorBuilder::default`]. The defaults themselves
    /// are applied by [`TerraffiGeneratorBuilder::build`], so an unset option and
    /// one explicitly set to its default value behave identically.
    pub fn new() -> Self {
        Self::default()
    }

    /// Disables scanning of dependency crates for type definitions.
    ///
    /// Types defined in dependency crates will not be emitted. Any exported item
    /// that references such a type will still name it, so disable this only when
    /// the dependency's types are declared in a separate header.
    pub fn disable_scan_dependencies(mut self) -> Self {
        self.is_scan_dependencies = Some(false);
        self
    }

    /// Excludes a dependency crate from the scan for type definitions.
    ///
    /// Has no effect unless dependency scanning is enabled, which it is by default.
    pub fn exclude_crate(mut self, name: impl Into<String>) -> Self {
        self.exclude_crates.push(name.into());
        self
    }

    /// Treats `name` as already declared, suppressing the unresolved-type error for it.
    ///
    /// Use this for types declared in a hand-written header pulled in with
    /// [`TerraffiGeneratorBuilder::add_include`], which terraffi cannot see.
    pub fn assume_declared(mut self, name: impl Into<String>) -> Self {
        self.assumed_declared_types.insert(name.into());
        self
    }

    /// Downgrades unresolved types from an error to a warning.
    ///
    /// Generation then succeeds even though the header references types it does not
    /// declare, which will not compile unless they are supplied another way. The
    /// references are available from [`TerraffiGenerator::unresolved_types`].
    pub fn allow_unresolved_types(mut self) -> Self {
        self.is_allow_unresolved_types = true;
        self
    }

    /// Sets a comment placed at the top of the header, rendered as a block comment.
    ///
    /// Newlines in `comment` are preserved.
    pub fn header_comment(mut self, comment: impl Into<String>) -> Self {
        self.header_comment = Some(comment.into());
        self
    }

    /// Sets the name used for the `#ifndef`/`#define` include guard.
    ///
    /// Defaults to the crate directory name in upper snake case with an `_H`
    /// suffix, so `my_crate` becomes `MY_CRATE_H`.
    pub fn header_guard(mut self, guard: impl Into<String>) -> Self {
        self.header_guard = Some(guard.into());
        self
    }

    /// Sets a macro name prepended to every function declaration, such as `DLL_API`.
    ///
    /// A platform-detection `#define` block for the macro is emitted after the
    /// include statements, so the header can control DLL import and export.
    pub fn export_macro(mut self, export_macro: impl Into<String>) -> Self {
        self.export_macro = Some(export_macro.into());
        self
    }

    /// Sets whether `<stdint.h>`, `<stddef.h>` and `<stdbool.h>` are included.
    ///
    /// Defaults to `true`. Turning this off leaves the fixed-width integer types
    /// undeclared unless they are provided another way.
    pub fn add_std_includes(mut self, value: bool) -> Self {
        self.is_add_std_includes = Some(value);
        self
    }

    /// Adds an include statement to the header.
    ///
    /// Pass the file name only; the surrounding `#include "..."` is added.
    pub fn add_include(mut self, include: impl Into<String>) -> Self {
        self.additional_includes.push(include.into());
        self
    }

    /// Adds a macro definition, emitted after the export macro block.
    pub fn add_macro_definition(mut self, definition: impl Into<CMacro>) -> Self {
        self.additional_macro_definitions.push(definition.into());
        self
    }

    /// Exports every public `extern "C"` function. This is the default.
    pub fn export_public_functions(mut self) -> Self {
        self.is_export_public_functions = Some(true);
        self
    }

    /// Exports only functions annotated with `#[terraffi_export]`.
    pub fn export_only_annotated_functions(mut self) -> Self {
        self.is_export_public_functions = Some(false);
        self
    }

    /// Exports every public C-compatible type, whether or not it is referenced.
    pub fn export_public_types(mut self) -> Self {
        self.is_export_public_types = Some(true);
        self
    }

    /// Exports only types annotated with `#[terraffi_export]`, plus any type
    /// reachable from an exported item. This is the default.
    pub fn export_only_annotated_types(mut self) -> Self {
        self.is_export_public_types = Some(false);
        self
    }

    /// Sets a prefix for both struct and enum type names.
    ///
    /// Applied before case conversion. Equivalent to calling
    /// [`TerraffiGeneratorBuilder::struct_prefix`] and
    /// [`TerraffiGeneratorBuilder::enum_prefix`] with the same value.
    pub fn typename_prefix(mut self, prefix: impl Into<String>) -> Self {
        let p = prefix.into();
        self.struct_prefix = Some(p.clone());
        self.enum_prefix = Some(p);
        self
    }

    /// Sets a prefix for struct type names. Applied before case conversion.
    pub fn struct_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.struct_prefix = Some(prefix.into());
        self
    }

    /// Sets a prefix for enum type names. Applied before case conversion.
    pub fn enum_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.enum_prefix = Some(prefix.into());
        self
    }

    /// Sets a prefix for constant names. Applied before case conversion.
    pub fn constant_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.constant_prefix = Some(prefix.into());
        self
    }

    /// Sets whether enum variant names are prefixed with their enum's type name,
    /// so that `ExampleEnum::Foo` becomes `EXAMPLE_ENUM_FOO`.
    ///
    /// Defaults to `true`. C has no enum namespacing, so unprefixed variants from
    /// different enums can collide.
    pub fn prefix_enum_cases_with_typename(mut self, value: bool) -> Self {
        self.is_prefix_enum_members_with_typename = Some(value);
        self
    }

    /// Sets a suffix for both struct and enum type names.
    ///
    /// Applied before case conversion. Equivalent to calling
    /// [`TerraffiGeneratorBuilder::struct_suffix`] and
    /// [`TerraffiGeneratorBuilder::enum_suffix`] with the same value.
    pub fn typename_suffix(mut self, suffix: impl Into<String>) -> Self {
        let s = suffix.into();
        self.struct_suffix = Some(s.clone());
        self.enum_suffix = Some(s);
        self
    }

    /// Sets a suffix for struct type names. Defaults to `"_t"`.
    pub fn struct_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.struct_suffix = Some(suffix.into());
        self
    }

    /// Sets a suffix for enum type names. Defaults to `"_e"`.
    pub fn enum_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.enum_suffix = Some(suffix.into());
        self
    }

    /// Sets a suffix for constant names. Defaults to no suffix.
    pub fn constant_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.constant_suffix = Some(suffix.into());
        self
    }

    /// Sets the suffix for the discriminant enum generated alongside a tagged union.
    ///
    /// Defaults to `"Kind"`, so `ExampleUnion` gains an `ExampleUnionKind` discriminant
    /// enum. Applied before case conversion.
    pub fn discriminant_enum_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.discriminant_enum_suffix = Some(suffix.into());
        self
    }

    /// Sets the case convention for type names. Defaults to [`Case::Snake`].
    pub fn typename_case(mut self, case: Case) -> Self {
        self.typename_case = Some(case);
        self
    }

    /// Sets the case convention for function parameter names. Defaults to
    /// [`Case::Snake`].
    pub fn parameter_case(mut self, case: Case) -> Self {
        self.parameter_case = Some(case);
        self
    }

    /// Sets the case convention for struct field names. Defaults to [`Case::Snake`].
    pub fn field_case(mut self, case: Case) -> Self {
        self.field_case = Some(case);
        self
    }

    /// Sets the case convention for enum variant names. Defaults to
    /// [`Case::UpperSnake`].
    pub fn enum_member_case(mut self, case: Case) -> Self {
        self.enum_member_case = Some(case);
        self
    }

    /// Sets the case convention for constant names. Defaults to [`Case::UpperSnake`].
    pub fn constant_case(mut self, case: Case) -> Self {
        self.constant_case = Some(case);
        self
    }

    /// Renames a Rust type in the generated header.
    ///
    /// `c_name` is used verbatim: prefixes, suffixes and case conversion are all
    /// skipped for this type.
    pub fn rename_type(mut self, rust_name: impl Into<String>, c_name: impl Into<String>) -> Self {
        self.type_name_map.insert(rust_name.into(), c_name.into());
        self
    }

    /// Builds the generator, applying the default for every option left unset.
    ///
    /// `crate_dir` is the directory holding the crate's `Cargo.toml`, whose `src`
    /// subdirectory is scanned.
    pub fn build(self, crate_dir: impl Into<PathBuf>) -> TerraffiGenerator {
        let config = TerraffiConfig {
            doc_symbols: HashMap::new(),
            is_scan_dependencies: self.is_scan_dependencies.unwrap_or(true),
            exclude_crates: self.exclude_crates,
            assumed_declared_types: self.assumed_declared_types,
            is_allow_unresolved_types: self.is_allow_unresolved_types,

            header_comment: self.header_comment,
            header_guard: self.header_guard,
            export_macro: self.export_macro,

            is_add_std_includes: self.is_add_std_includes.unwrap_or(true),
            additional_includes: self.additional_includes,
            additional_macro_definitions: self.additional_macro_definitions,

            is_export_public_functions: self.is_export_public_functions.unwrap_or(true),
            is_export_public_types: self.is_export_public_types.unwrap_or(false),

            struct_prefix: self.struct_prefix.unwrap_or_default(),
            enum_prefix: self.enum_prefix.unwrap_or_default(),
            constant_prefix: self.constant_prefix.unwrap_or_default(),
            is_prefix_enum_cases_with_typename: self
                .is_prefix_enum_members_with_typename
                .unwrap_or(true),

            struct_suffix: self.struct_suffix.unwrap_or_else(|| "_t".to_string()),
            enum_suffix: self.enum_suffix.unwrap_or_else(|| "_e".to_string()),
            constant_suffix: self.constant_suffix.unwrap_or_default(),
            discriminant_enum_suffix: self
                .discriminant_enum_suffix
                .unwrap_or_else(|| "Kind".to_string()),

            type_case: self.typename_case.unwrap_or(Case::Snake),
            parameter_case: self.parameter_case.unwrap_or(Case::Snake),
            field_case: self.field_case.unwrap_or(Case::Snake),
            enum_member_case: self.enum_member_case.unwrap_or(Case::UpperSnake),
            constant_case: self.constant_case.unwrap_or(Case::UpperSnake),

            type_name_bare_map: self.type_name_map.clone(),
            type_name_map: self.type_name_map,
        };

        TerraffiGenerator::new(config, crate_dir)
    }
}

/// Configuration for terraffi C header generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerraffiConfig {
    /// If true, dependency crates are scanned for type definitions. Defaults to `true`.
    is_scan_dependencies: bool,
    /// Crate names to exclude from dependency scanning.
    exclude_crates: Vec<String>,
    /// Type names assumed to be declared by an externally-provided header.
    assumed_declared_types: HashSet<String>,
    /// If true, unresolved types are reported as warnings instead of failing generation.
    is_allow_unresolved_types: bool,

    /// A comment placed at the top of the generated header, rendered as a block comment (`/* ... */`).
    header_comment: Option<String>,
    /// The name used for the `#ifndef`/`#define` include guard. If `None`, derived from the
    /// crate directory name (e.g. `my_crate` becomes `MY_CRATE_H`).
    header_guard: Option<String>,
    /// A macro name (e.g. `"DLL_API"`) prepended to all function declarations. When set, a
    /// platform-detection `#define` block is also emitted after the include statements to control DLL function imports.
    export_macro: Option<String>,

    /// If true, include statements for `<stdint.h>` and `<stdbool.h>` will be added to the header file. Defaults to true.
    is_add_std_includes: bool,
    /// Additional include statements to add to the header file.
    additional_includes: Vec<String>,
    /// Additional macro definitions to emit after the export macro block.
    additional_macro_definitions: Vec<CMacro>,

    /// If true, all `pub extern "C"` functions are exported. If false, only functions annotated with `#[terraffi_export]` are exported.
    is_export_public_functions: bool,
    /// If true, all `pub` types are exported. If false, only types annotated with `#[terraffi_export]` are exported.
    is_export_public_types: bool,

    /// A string prepended to struct type names in the generated header. Applied after case conversion. Defaults to `""`.
    struct_prefix: String,
    /// A string prepended to enum type names in the generated header. Applied after case conversion. Defaults to `""`.
    enum_prefix: String,
    /// A string prepended to all const definition names in the generated header. Applied after
    /// case conversion. Defaults to `""`.
    constant_prefix: String,
    /// If true, enum variant names are prefixed with the enum type name. Defaults to `true`.
    is_prefix_enum_cases_with_typename: bool,

    /// Suffix appended to struct type names. Applied after case conversion. Defaults to `"_t"`.
    struct_suffix: String,
    /// Suffix appended to enum type names. Applied after case conversion. Defaults to `"_e"`.
    enum_suffix: String,
    /// Suffix appended to constant definition names. Applied after case conversion. Defaults to `""`.
    constant_suffix: String,
    /// Suffix appended to the discriminant enum name generated for a tagged union. Defaults to `"Kind"`.
    discriminant_enum_suffix: String,

    /// The case convention applied to all type definition names. Defaults to `Case::Snake`.
    type_case: Case,
    /// The case convention applied to function parameter names. Defaults to `Case::Snake`.
    parameter_case: Case,
    /// The case convention applied to struct field names. Defaults to `Case::Snake`.
    field_case: Case,
    /// The case convention applied to enum variant names. Defaults to `Case::UpperSnake`.
    enum_member_case: Case,
    /// The case convention applied to constant values/macros. Defaults to `Case::UpperSnake`.
    constant_case: Case,

    /// Maps raw type names to their fully-formatted C names. Seeded with user renames, then
    /// populated during generation with computed names for all discovered types.
    type_name_map: HashMap<String, String>,
    /// Maps raw type names to their formatted C names without suffix, populated during generation.
    type_name_bare_map: HashMap<String, String>,
    /// Maps each Rust item name to how it is spelled in the header, populated during generation.
    /// Used to rewrite Rust doc links into references a C reader can follow.
    doc_symbols: HashMap<String, DocSymbol>,
}

/// How one Rust item is spelled in the generated header.
///
/// Doc comments are written against Rust names, which mean nothing to a C reader, so every
/// generated item records the name it is emitted under and the names of its members.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DocSymbol {
    /// The name the item itself is emitted under.
    c_name: String,
    /// Maps each member's Rust name to the complete reference naming it in C: an enum variant
    /// becomes its standalone constant, a struct field becomes `type::field`.
    members: HashMap<String, String>,
}

impl TerraffiConfig {
    fn format_struct_name(&self, raw_name: &str) -> String {
        convert_case(
            &format!("{}{raw_name}{}", self.struct_prefix, self.struct_suffix),
            self.type_case,
        )
    }

    fn format_struct_name_bare(&self, raw_name: &str) -> String {
        convert_case(&format!("{}{raw_name}", self.struct_prefix), self.type_case)
    }

    fn format_enum_name(&self, raw_name: &str) -> String {
        convert_case(
            &format!("{}{raw_name}{}", self.enum_prefix, self.enum_suffix),
            self.type_case,
        )
    }

    fn format_enum_name_bare(&self, raw_name: &str) -> String {
        convert_case(&format!("{}{raw_name}", self.enum_prefix), self.type_case)
    }

    /// Looks up the fully-formatted C name for a raw type name.
    pub fn format_type_name(&self, raw_name: &str) -> String {
        if let Some(name) = self.type_name_map.get(raw_name) {
            return name.clone();
        }
        convert_case(raw_name, self.type_case)
    }

    /// Like `format_type_name` but without the struct/enum suffix.
    /// Used for deriving enum member prefixes where the suffix should not appear.
    pub fn format_type_name_bare(&self, raw_name: &str) -> String {
        if let Some(name) = self.type_name_bare_map.get(raw_name) {
            return name.clone();
        }
        convert_case(raw_name, self.type_case)
    }

    /// Resolves the target of a Rust doc link to the name it is emitted under in the header,
    /// or `None` when the header declares no such item.
    ///
    /// Accepts the paths doc links are written with: a bare name, a member path
    /// (`Type::member`), and either qualified by a module path (`crate::atoms::Type`) or
    /// suffixed with call parentheses.
    pub(crate) fn lookup_doc_symbol(&self, path: &str) -> Option<String> {
        let path = path.trim().trim_end_matches("()");
        let segments: Vec<&str> = path.split("::").filter(|s| !s.is_empty()).collect();
        let (last, leading) = segments.split_last()?;

        // `Type::member` resolves against the type, which the member must belong to. A path
        // whose second-to-last segment is a module (`atoms::Type`) finds nothing here and
        // falls through to the plain lookup below.
        if let Some(owner) = leading.last()
            && let Some(symbol) = self.doc_symbols.get(*owner)
            && let Some(member) = symbol.members.get(*last)
        {
            return Some(member.clone());
        }

        self.doc_symbols.get(*last).map(|s| s.c_name.clone())
    }
}

/// Generates a C header from the source of a single crate.
///
/// Build one with [`TerraffiGeneratorBuilder`], then call
/// [`TerraffiGenerator::generate`].
pub struct TerraffiGenerator {
    /// The resolved configuration, with every default applied.
    pub config: TerraffiConfig,
    /// The directory holding the crate's `Cargo.toml`.
    pub crate_dir: PathBuf,
    header_guard: String,
    referenced_types: HashSet<String>,
    unresolved_types: Vec<UnresolvedType>,
}

struct DependencySource {
    #[allow(dead_code)]
    pub name: String,
    pub src_dir: PathBuf,
}

impl TerraffiGenerator {
    /// Creates a generator from an already-resolved configuration.
    ///
    /// Prefer [`TerraffiGeneratorBuilder`], which applies the defaults for you.
    pub fn new(config: TerraffiConfig, crate_dir: impl Into<PathBuf>) -> Self {
        let crate_dir = crate_dir.into();
        let header_guard = config.header_guard.clone().unwrap_or_else(|| {
            let name = crate_dir
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "".to_string())
                .replace(".", "_")
                .to_uppercase();

            format!("{}_H", name).to_string()
        });

        Self {
            config,
            crate_dir,
            header_guard,
            referenced_types: HashSet::new(),
            unresolved_types: Vec::new(),
        }
    }

    fn discover_dependency_sources(&self) -> Result<Vec<DependencySource>, TerraffiError> {
        let manifest_path = self.crate_dir.join("Cargo.toml");
        let metadata = cargo_metadata::MetadataCommand::new()
            .manifest_path(&manifest_path)
            .exec()
            .map_err(|e| TerraffiError::CargoMetadata {
                manifest_path: manifest_path.clone(),
                message: e.to_string(),
            })?;

        // Find the root package
        let root_package = metadata
            .root_package()
            .ok_or_else(|| TerraffiError::NoRootPackage(manifest_path.clone()))?;

        // Collect direct dependency names in Cargo.toml declaration order
        let direct_dep_names: Vec<&str> = root_package
            .dependencies
            .iter()
            .filter_map(|d| match d.name.as_str() {
                "terraffi" | "terraffi_ctypes" | "terraffi_gen" | "terraffi_helpers"
                | "terraffi_macro" => None,
                _ => Some(d.name.as_str()),
            })
            .collect();

        // Build a lookup from package name to its metadata
        let package_map: std::collections::HashMap<&str, &cargo_metadata::Package> = metadata
            .packages
            .iter()
            .filter(|p| p.id != root_package.id)
            .map(|p| (p.name.as_str(), p))
            .collect();

        let mut sources = Vec::new();

        // Iterate in Cargo.toml declaration order
        for dep_name in &direct_dep_names {
            let package = match package_map.get(dep_name) {
                Some(p) => p,
                None => continue,
            };

            // Skip excluded crates
            if self.config.exclude_crates.contains(&package.name) {
                continue;
            }

            // Skip registry/git crates (only include local/path crates)
            if package.source.is_some() {
                continue;
            }

            // Derive the src directory from the manifest path
            let manifest_dir =
                package
                    .manifest_path
                    .parent()
                    .ok_or_else(|| TerraffiError::CargoMetadata {
                        manifest_path: PathBuf::from(package.manifest_path.clone()),
                        message: "manifest path has no parent directory".to_string(),
                    })?;
            let src_dir = manifest_dir.join("src");
            let src_dir_std: PathBuf = src_dir.into();

            if src_dir_std.is_dir() {
                sources.push(DependencySource {
                    name: package.name.as_str().to_string(),
                    src_dir: src_dir_std,
                });
            }
        }

        Ok(sources)
    }

    /// Returns true if the item should be directly exported based on its export status
    /// and the current configuration.
    fn is_item_exported(&self, item: &CItem) -> bool {
        match item.export_status() {
            TerraffiExportStatus::ExplicitlyIgnored => false,
            TerraffiExportStatus::ExplicitlyExported => true,
            TerraffiExportStatus::Public => match item {
                CItem::Function(_) => self.config.is_export_public_functions,
                _ => self.config.is_export_public_types,
            },
            TerraffiExportStatus::None => false,
        }
    }

    /// Types the last [`TerraffiGenerator::generate`] call referenced but did not declare.
    ///
    /// Always empty unless
    /// [`TerraffiGeneratorBuilder::allow_unresolved_types`] was set, since otherwise
    /// generation fails instead.
    pub fn unresolved_types(&self) -> &[UnresolvedType] {
        &self.unresolved_types
    }

    /// Generates the header, returning it as a string.
    ///
    /// # Errors
    ///
    /// Returns [`TerraffiError::UnresolvedTypes`] if the header would reference a
    /// type it does not declare, unless
    /// [`TerraffiGeneratorBuilder::allow_unresolved_types`] was set. Also fails if
    /// the crate directory cannot be read or its source cannot be parsed.
    pub fn generate(&mut self) -> Result<String, TerraffiError> {
        if !self.crate_dir.is_dir() {
            return Err(TerraffiError::CrateDirNotFound(self.crate_dir.clone()));
        }

        self.unresolved_types.clear();

        let mut source_order: usize = 0;
        let mut items = Vec::new();

        if self.config.is_scan_dependencies {
            let dep_sources = self.discover_dependency_sources()?;
            for dep in &dep_sources {
                let mut dep_items =
                    scan_source_dir(&dep.src_dir, &mut source_order, false, &self.config)?;
                items.append(&mut dep_items);
            }
        }

        // Scan the root crate
        let src_dir = self.crate_dir.join("src");
        let mut root_items = scan_source_dir(&src_dir, &mut source_order, true, &self.config)?;
        items.append(&mut root_items);

        // Remove duplicated enums
        let real_enums: HashSet<_> = items
            .iter()
            .filter_map(|item| match item {
                CItem::Enum(e) if !e.is_synthesised_from_tagged_union => Some(e.name.clone()),
                _ => None,
            })
            .collect();

        items.retain(|item| match item {
            CItem::Enum(e) if e.is_synthesised_from_tagged_union => !real_enums.contains(&e.name),
            _ => true,
        });

        // Seed referenced types from directly exported items
        for item in &items {
            if self.is_item_exported(item) {
                item.collect_referenced_type_names(&mut self.referenced_types);
            }
        }

        // Transitive closure: types referenced by referenced types
        loop {
            let prev_len = self.referenced_types.len();
            for item in &items {
                if item.export_status() == TerraffiExportStatus::ExplicitlyIgnored {
                    continue;
                }
                match item {
                    CItem::Struct(s) if self.referenced_types.contains(&s.name) => {
                        s.collect_referenced_type_names(&mut self.referenced_types);
                    }
                    CItem::TaggedUnion(du) if self.referenced_types.contains(&du.name) => {
                        du.collect_referenced_type_names(&mut self.referenced_types);
                    }
                    _ => {}
                }
            }
            if self.referenced_types.len() == prev_len {
                break;
            }
        }

        // Filter to exported functions and referenced/exported types
        let mut relevant_items: Vec<_> = items
            .into_iter()
            .filter(|i| {
                if i.export_status() == TerraffiExportStatus::ExplicitlyIgnored {
                    return false;
                }
                match i {
                    CItem::Function(_) => self.is_item_exported(i),
                    _ => self.is_item_exported(i) || self.referenced_types.contains(i.name()),
                }
            })
            .collect();

        // Deduplicate types by name. When the same type name appears multiple times
        // (e.g. from both a dependency scan and as a referenced type in the root crate),
        // keep only the first full definition, or the first opaque typedef if no full
        // definition exists. Functions are never deduplicated.
        {
            let mut seen: HashMap<String, usize> = HashMap::new();
            let mut to_remove = Vec::new();
            for (idx, item) in relevant_items.iter().enumerate() {
                if matches!(item, CItem::Function(_)) {
                    continue;
                }
                let name = item.name().to_string();
                let is_opaque = matches!(item, CItem::Typedef(t) if t.inner_type.is_none());
                if let Some(&prev_idx) = seen.get(&name) {
                    let prev_is_opaque = matches!(
                        &relevant_items[prev_idx],
                        CItem::Typedef(t) if t.inner_type.is_none()
                    );
                    if prev_is_opaque && !is_opaque {
                        // Replace opaque with full definition
                        to_remove.push(prev_idx);
                        seen.insert(name, idx);
                    } else {
                        // Keep the earlier entry
                        to_remove.push(idx);
                    }
                } else {
                    seen.insert(name, idx);
                }
            }
            // Remove in reverse order to preserve indices
            to_remove.sort_unstable();
            for idx in to_remove.into_iter().rev() {
                relevant_items.remove(idx);
            }
        }

        // Populate type name maps for name resolution (preserving user renames)
        for item in &relevant_items {
            match item {
                CItem::Struct(s) => {
                    let formatted = self.config.format_struct_name(&s.name);
                    let bare = self.config.format_struct_name_bare(&s.name);
                    self.config
                        .type_name_map
                        .entry(s.name.clone())
                        .or_insert(formatted);
                    self.config
                        .type_name_bare_map
                        .entry(s.name.clone())
                        .or_insert(bare);
                }
                CItem::Enum(e) => {
                    let formatted = self.config.format_enum_name(&e.name);
                    let bare = self.config.format_enum_name_bare(&e.name);
                    self.config
                        .type_name_map
                        .entry(e.name.clone())
                        .or_insert(formatted);
                    self.config
                        .type_name_bare_map
                        .entry(e.name.clone())
                        .or_insert(bare);
                }
                CItem::TaggedUnion(du) => {
                    let formatted = self.config.format_struct_name(&du.name);
                    let bare = self.config.format_struct_name_bare(&du.name);
                    self.config
                        .type_name_map
                        .entry(du.name.clone())
                        .or_insert(formatted);
                    self.config
                        .type_name_bare_map
                        .entry(du.name.clone())
                        .or_insert(bare);
                }
                CItem::Bitflags(b) => {
                    let formatted = self.config.format_struct_name(&b.name);
                    let bare = self.config.format_struct_name_bare(&b.name);
                    self.config
                        .type_name_map
                        .entry(b.name.clone())
                        .or_insert(formatted);
                    self.config
                        .type_name_bare_map
                        .entry(b.name.clone())
                        .or_insert(bare);
                }
                CItem::Typedef(t) => {
                    let formatted = self.config.format_struct_name(&t.name);
                    let bare = self.config.format_struct_name_bare(&t.name);
                    self.config
                        .type_name_map
                        .entry(t.name.clone())
                        .or_insert(formatted);
                    self.config
                        .type_name_bare_map
                        .entry(t.name.clone())
                        .or_insert(bare);
                }
                _ => {}
            }
        }

        // Add builtin ctypes definitions for referenced types not defined in scanned items
        let defined_names: HashSet<&str> = relevant_items
            .iter()
            .filter(|i| !matches!(i, CItem::Function(_)))
            .map(|i| i.name())
            .collect();
        let mut builtin_names: Vec<&String> = self
            .referenced_types
            .iter()
            .filter(|name| !defined_names.contains(name.as_str()))
            .collect();
        builtin_names.sort();
        for name in builtin_names {
            let formatted = self.config.format_struct_name(name);
            let bare = self.config.format_struct_name_bare(name);
            self.config
                .type_name_map
                .entry(name.clone())
                .or_insert(formatted);
            self.config
                .type_name_bare_map
                .entry(name.clone())
                .or_insert(bare);

            if let Some(builtin) = builtin_ctypes_item(name) {
                relevant_items.push(builtin);
            }
        }

        // Record how every item is spelled in C, so doc links written against Rust names can
        // be rewritten as the header is emitted.
        self.collect_doc_symbols(&relevant_items);

        // Slices and vectors have no single C spelling in a signature, so emitting
        // one would silently drop the length and mismatch the ABI.
        let unrepresentable = validate::find_unrepresentable(&relevant_items);
        if !unrepresentable.is_empty() {
            return Err(UnrepresentableTypesError { unrepresentable }.into());
        }

        // Reject references to types this header will not declare. Without this the
        // generator names them verbatim and the breakage only surfaces when the
        // consumer compiles their C.
        let unresolved =
            validate::find_unresolved(&relevant_items, &self.config.assumed_declared_types);
        if !unresolved.is_empty() {
            if !self.config.is_allow_unresolved_types {
                return Err(UnresolvedTypesError { unresolved }.into());
            }
            self.unresolved_types = unresolved;
        }

        sort_items_in_reference_order(&mut relevant_items);

        let mut out = String::new();
        match self.emit_header(&mut out, &relevant_items) {
            Ok(_) => Ok(out),
            Err(e) => Err(e.into()),
        }
    }

    /// Records the C spelling of every item and member in `items`, so that doc links written
    /// against Rust names resolve to something a C reader can follow.
    ///
    /// The names built here must match the ones the emit paths write; the member spellings in
    /// particular repeat the prefixing and case conversion applied when each item is emitted.
    fn collect_doc_symbols(&mut self, items: &[CItem]) {
        let mut symbols: HashMap<String, DocSymbol> = HashMap::new();

        for item in items {
            match item {
                CItem::Enum(e) => {
                    let c_name = self.config.format_type_name(&e.name);
                    let prefix = if self.config.is_prefix_enum_cases_with_typename {
                        format!("{}_", self.config.format_type_name_bare(&e.name))
                    } else {
                        String::new()
                    };
                    let members = e
                        .variants
                        .iter()
                        .map(|v| {
                            let constant = convert_case(
                                &format!("{prefix}{}", v.name),
                                self.config.enum_member_case,
                            );
                            (v.name.clone(), constant)
                        })
                        .collect();
                    symbols.insert(e.name.clone(), DocSymbol { c_name, members });
                }
                CItem::Struct(s) => {
                    let c_name = self.config.format_type_name(&s.name);
                    let members = s
                        .fields
                        .iter()
                        .map(|f| (f.name.clone(), format!("{c_name}::{}", f.name)))
                        .collect();
                    symbols.insert(s.name.clone(), DocSymbol { c_name, members });
                }
                CItem::TaggedUnion(du) => {
                    // A variant names a case of the union, which a C caller selects through the
                    // discriminant enum rather than through the payload field.
                    let c_name = self.config.format_type_name(&du.name);
                    let prefix = if self.config.is_prefix_enum_cases_with_typename {
                        format!(
                            "{}_",
                            self.config
                                .format_type_name_bare(&du.discriminant_enum_name)
                        )
                    } else {
                        String::new()
                    };
                    let members = du
                        .variants
                        .iter()
                        .map(|v| {
                            let constant = convert_case(
                                &format!("{prefix}{}", v.name),
                                self.config.enum_member_case,
                            );
                            (v.name.clone(), constant)
                        })
                        .collect();
                    symbols.insert(du.name.clone(), DocSymbol { c_name, members });
                }
                CItem::Bitflags(b) => {
                    let c_name = self.config.format_type_name(&b.name);
                    let prefix = if self.config.is_prefix_enum_cases_with_typename {
                        format!("{}_", self.config.format_type_name_bare(&b.name))
                    } else {
                        String::new()
                    };
                    let members = b
                        .constants
                        .iter()
                        .map(|c| {
                            let constant = convert_case(
                                &format!("{prefix}{}", c.name),
                                self.config.constant_case,
                            );
                            (c.name.clone(), constant)
                        })
                        .collect();
                    symbols.insert(b.name.clone(), DocSymbol { c_name, members });
                }
                CItem::Typedef(t) => {
                    let c_name = self.config.format_type_name(&t.name);
                    symbols.insert(
                        t.name.clone(),
                        DocSymbol {
                            c_name,
                            members: HashMap::new(),
                        },
                    );
                }
                CItem::Const(c) => {
                    let c_name = convert_case(
                        &format!(
                            "{}{}{}",
                            self.config.constant_prefix, c.name, self.config.constant_suffix
                        ),
                        self.config.constant_case,
                    );
                    symbols.insert(
                        c.name.clone(),
                        DocSymbol {
                            c_name,
                            members: HashMap::new(),
                        },
                    );
                }
                CItem::Function(f) => {
                    symbols.insert(
                        f.name.clone(),
                        DocSymbol {
                            c_name: f.name.clone(),
                            members: HashMap::new(),
                        },
                    );
                }
                CItem::Macro(_) => {}
            }
        }

        self.config.doc_symbols = symbols;
    }

    fn emit_header(&mut self, w: &mut impl Write, items: &[CItem]) -> fmt::Result {
        if let Some(comment) = &self.config.header_comment {
            w.write_str("/*\n")?;
            for line in comment.lines() {
                writeln!(w, " * {line}")?;
            }
            w.write_str(" */\n\n")?;
        }

        writeln!(w, "#ifndef {0}\n#define {0}\n", self.header_guard)?;

        if self.config.is_add_std_includes {
            w.write_str("#include <stdint.h>\n")?;
            w.write_str("#include <stddef.h>\n")?;
            w.write_str("#include <stdbool.h>\n")?;
        }
        for include in &self.config.additional_includes {
            let mut include = include.clone();
            if !include.starts_with("#include ") {
                if !(include.starts_with("<") || include.starts_with("\"")) {
                    include.insert(0, '"');
                }
                if !(include.ends_with(">") || include.ends_with("\"")) {
                    include.insert(include.len() - 1, '"');
                }
                include.insert_str(0, "#include ");
            }

            w.write_str(&include)?;
        }

        if let Some(macro_name) = &self.config.export_macro {
            write!(
                w,
                "\n#if defined _WIN32 || defined __CYGWIN__\n    \
             #define {0} __declspec(dllimport)\n\
             #elif __GNUC__ >= 4\n    \
             #define {0} __attribute__ ((visibility (\"default\")))\n\
             #else\n    \
             #define {0}\n\
             #endif\n",
                macro_name
            )?;
        }

        for def in &self.config.additional_macro_definitions {
            w.write_char('\n')?;
            def.emit(w, &self.config)?;
        }

        let mut functions = Vec::new();
        // Names declared so far. A pointer to a type not yet in here is written
        // through its struct tag, which doubles as a forward declaration.
        let mut declared: HashSet<String> = HashSet::new();

        for item in items {
            if let CItem::Function(f) = item {
                functions.push(f);
                continue;
            }
            w.write_char('\n')?;

            item.emit(w, &mut self.config, &declared)?;
            declared.insert(item.name().to_string());
        }

        if !functions.is_empty() {
            w.write_str("\n#ifdef __cplusplus\nextern \"C\" {\n#endif // __cplusplus\n\n")?;

            for func in functions {
                func.emit(w, &self.config)?;
                w.write_str("\n")?;
            }

            w.write_str("\n#ifdef __cplusplus\n}  // extern \"C\"\n#endif  // __cplusplus\n")?;
        }

        w.write_str("\n#endif\n")
    }
}

/// Scans a crate's `src/` directory for `.rs` files and extracts `CItem`s,
/// following `mod` declaration order starting from `lib.rs` (or `main.rs`).
///
/// If `include_functions` is false, `CItem::Function` variants are filtered out.
/// This is used when scanning dependency crates (we only want their type definitions,
/// not their exported functions).
fn scan_source_dir(
    src_dir: &std::path::Path,
    source_order: &mut usize,
    include_functions: bool,
    config: &TerraffiConfig,
) -> Result<Vec<CItem>, TerraffiError> {
    if !src_dir.is_dir() {
        return Ok(Vec::new());
    }

    let entry_point = if src_dir.join("lib.rs").exists() {
        src_dir.join("lib.rs")
    } else if src_dir.join("main.rs").exists() {
        src_dir.join("main.rs")
    } else {
        return Ok(Vec::new());
    };

    let mut items = Vec::new();
    scan_file(
        &entry_point,
        src_dir,
        source_order,
        include_functions,
        config,
        &mut items,
    )?;
    Ok(items)
}

/// Parses a single `.rs` file, extracts `CItem`s from it, then recursively
/// follows any `mod` declarations in the order they appear in the source.
fn scan_file(
    path: &std::path::Path,
    src_dir: &std::path::Path,
    source_order: &mut usize,
    include_functions: bool,
    config: &TerraffiConfig,
    items: &mut Vec<CItem>,
) -> Result<(), TerraffiError> {
    let source = std::fs::read_to_string(path).map_err(|e| TerraffiError::ReadSource {
        path: path.to_path_buf(),
        source: e,
    })?;
    let file = syn::parse_file(&source).map_err(|e| TerraffiError::ParseSource {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;

    for item in &file.items {
        // If this is a `mod foo;` declaration (no body), recurse into that module's file
        if let syn::Item::Mod(m) = item
            && m.content.is_none()
        {
            let mod_name = m.ident.to_string();
            if let Some(mod_path) = resolve_mod_path(path, src_dir, &mod_name) {
                scan_file(
                    &mod_path,
                    src_dir,
                    source_order,
                    include_functions,
                    config,
                    items,
                )?;
            }
            continue;
        }

        for i in
            CItem::from_item(item, source_order, config).map_err(TerraffiError::UnsupportedItem)?
        {
            if include_functions || !matches!(i, CItem::Function(_)) {
                items.push(i);
            }
        }
        *source_order += 1;
    }

    Ok(())
}

/// Resolves the file path for a `mod foo;` declaration.
///
/// Checks for `foo.rs` next to the parent file first, then `foo/mod.rs`.
/// For the crate entry point (`lib.rs`/`main.rs`), modules are looked up
/// directly in `src/`. For other files, modules are looked up in a sibling
/// directory named after the parent module.
fn resolve_mod_path(
    parent_file: &std::path::Path,
    _src_dir: &std::path::Path,
    mod_name: &str,
) -> Option<PathBuf> {
    let parent_dir = if is_crate_entry_or_mod_rs(parent_file) {
        // lib.rs, main.rs, or mod.rs: modules live in the same directory
        parent_file.parent()?
    } else {
        // foo.rs: modules live in foo/
        let stem = parent_file.file_stem()?.to_str()?;
        &parent_file.parent()?.join(stem)
    };

    // Try foo.rs first, then foo/mod.rs
    let direct = parent_dir.join(format!("{mod_name}.rs"));
    if direct.is_file() {
        return Some(direct);
    }

    let nested = parent_dir.join(mod_name).join("mod.rs");
    if nested.is_file() {
        return Some(nested);
    }

    None
}

/// Returns true if the file is a crate entry point or a `mod.rs`.
fn is_crate_entry_or_mod_rs(path: &std::path::Path) -> bool {
    matches!(
        path.file_name().and_then(|f| f.to_str()),
        Some("lib.rs") | Some("main.rs") | Some("mod.rs")
    )
}

/// Returns a synthetic `CItem` for well-known `terraffi_ctypes` types that
/// should be emitted as full struct definitions rather than opaque typedefs.
fn builtin_ctypes_item(name: &str) -> Option<CItem> {
    match name {
        "CStringBuffer" => Some(CItem::Struct(CStruct {
            name: "CStringBuffer".to_string(),
            doc: doc::CDoc {
                brief: Some("A null-terminated UTF-8 string and its length.".to_string()),
                description: Some("A null pointer represents an absent string. The struct itself does not say who owns the text: the function that makes or returns a string states whether, and how, it is freed.".to_string()),
            },
            export_status: TerraffiExportStatus::Public,
            source_order: 0,
            fields: vec![
                CStructField {
                    name: "ptr".to_string(),
                    doc: doc::CDoc {
                        brief: Some("Pointer to a null-terminated UTF-8 string, or NULL if absent.".to_string()),
                        description: None,
                    },
                    ty: CType::Pointer {
                        is_const: true,

                        inner: Box::new(CType::Char),
                    },
                },
                CStructField {
                    name: "len".to_string(),
                    doc: doc::CDoc {
                        brief: Some("Length of the string in bytes, including the null terminator.".to_string()),
                        description: None,
                    },
                    ty: CType::USize,
                },
            ],
        })),
        _ => None,
    }
}

fn sort_items_in_reference_order(items: &mut Vec<CItem>) {
    // Separate functions from type items
    let mut functions = Vec::new();
    let mut type_items = Vec::new();
    for item in items.drain(..) {
        if matches!(item, CItem::Function(_)) {
            functions.push(item);
        } else {
            type_items.push(item);
        }
    }

    if type_items.is_empty() {
        *items = functions;
        return;
    }

    // Build name → index map and adjacency (dependencies)
    let name_to_idx: HashMap<String, usize> = type_items
        .iter()
        .enumerate()
        .map(|(i, item)| (item.name().to_string(), i))
        .collect();

    let n = type_items.len();
    // deps[i] = set of indices that item i depends on (must come before i)
    let mut deps: Vec<HashSet<usize>> = vec![HashSet::new(); n];
    // in_degree[i] = number of items that must come before i
    let mut in_degree: Vec<usize> = vec![0; n];

    // Every reference orders: an item follows what it names. Only some of those are hard — the
    // items it holds by value, and anything not a struct it points to. A pointer to a struct is
    // soft: the emitter writes a pointer to a struct not yet declared through its tag, an
    // incomplete type C accepts. Soft references break the cycles pointers form (a struct
    // reaching itself through a slice).
    let mut hard_deps: Vec<HashSet<usize>> = vec![HashSet::new(); n];
    for (i, item) in type_items.iter().enumerate() {
        let mut referenced = HashSet::new();
        item.collect_referenced_type_names(&mut referenced);
        for ref_name in &referenced {
            if let Some(&j) = name_to_idx.get(ref_name)
                && j != i
                && deps[i].insert(j)
            {
                in_degree[i] += 1;
            }
        }
        let mut by_value = HashSet::new();
        let mut behind_pointer = HashSet::new();
        item.collect_ordering_references(&mut by_value, &mut behind_pointer);
        let hard = by_value.iter().chain(behind_pointer.iter().filter(|name| {
            name_to_idx
                .get(*name)
                .is_none_or(|&j| !type_items[j].is_struct_like())
        }));
        for ref_name in hard {
            if let Some(&j) = name_to_idx.get(ref_name)
                && j != i
            {
                hard_deps[i].insert(j);
            }
        }
    }

    let mut sorted = Vec::with_capacity(n);
    let mut is_sorted = vec![false; n];
    let mut ready: Vec<usize> = (0..n).filter(|&i| in_degree[i] == 0).collect();
    ready.sort_by_key(|&i| type_items[i].source_order());

    loop {
        let next = if ready.is_empty() {
            // Every remaining item waits on another: a cycle. Take the earliest item whose hard
            // references are all emitted — its soft ones are pointers to structs, written
            // through their tags — so by-value order survives the cycle.
            let Some(next) = (0..n)
                .filter(|&i| !is_sorted[i] && hard_deps[i].iter().all(|&j| is_sorted[j]))
                .min_by_key(|&i| type_items[i].source_order())
            else {
                break;
            };
            next
        } else {
            ready.remove(0)
        };
        sorted.push(next);
        is_sorted[next] = true;

        // For each item that depends on `next`, decrease its in-degree
        for i in 0..n {
            if !is_sorted[i] && deps[i].contains(&next) {
                in_degree[i] -= 1;
                if in_degree[i] == 0 {
                    // Insert in sorted position by source_order
                    let order = type_items[i].source_order();
                    let pos = ready.partition_point(|&r| type_items[r].source_order() < order);
                    ready.insert(pos, i);
                }
            }
        }
    }

    // A cycle of by-value references is not expressible in C; append what remains in
    // source_order and let the compiler report it.
    if sorted.len() < n {
        let mut remaining: Vec<usize> = (0..n).filter(|&i| !is_sorted[i]).collect();
        remaining.sort_by_key(|&i| type_items[i].source_order());
        sorted.extend(remaining);
    }

    // Rebuild items in sorted order, then append functions
    let mut sorted_type_items: Vec<CItem> = Vec::with_capacity(n);
    // Use indices to move items out (replace with placeholder to avoid clone)
    let mut type_items_opt: Vec<Option<CItem>> = type_items.into_iter().map(Some).collect();
    for idx in sorted {
        if let Some(item) = type_items_opt[idx].take() {
            sorted_type_items.push(item);
        }
    }

    *items = sorted_type_items;
    items.append(&mut functions);
}

/// Converts a string to the given case, using custom word boundaries that
/// prevent splitting between 'v'/'V' and a digit (e.g. "V6" stays as one word).
pub(crate) fn convert_case(s: &str, case: Case) -> String {
    Converter::new()
        .remove_boundaries(&[
            Boundary::LowerDigit,
            Boundary::UpperDigit,
            Boundary::DigitUpper,
        ])
        // A digit followed by a capitalised word starts a new word (`V1Kind` is `V1` `Kind`),
        // but one followed by a run of capitals does not, so a unit stays whole (`100NS`).
        .add_boundary(Boundary::Custom {
            condition: |gs| {
                gs.first()
                    .is_some_and(|g| g.chars().all(|c| c.is_ascii_digit()))
                    && gs
                        .get(1)
                        .is_some_and(|g| g.chars().all(|c| c.is_uppercase()))
                    && gs
                        .get(2)
                        .is_some_and(|g| g.chars().all(|c| c.is_lowercase()))
            },
            start: 1,
            len: 0,
        })
        // A number stays with the letters before it (`U8`, `Float32`, `Ipv6`, `V1`), unless a
        // unit follows it (`Time100NS` is `Time` `100NS`).
        .add_boundary(Boundary::Custom {
            condition: |gs| {
                let is_letter = |g: &&str| g.chars().all(char::is_alphabetic);
                let is_digit = |g: &&str| g.chars().all(|c| c.is_ascii_digit());
                if !(gs.first().is_some_and(is_letter) && gs.get(1).is_some_and(is_digit)) {
                    return false;
                }
                let after = gs[1..].iter().position(|g| !is_digit(g)).map(|i| i + 1);
                let Some(after) = after else {
                    return false;
                };
                gs[after].chars().all(char::is_uppercase)
                    && !gs
                        .get(after + 1)
                        .is_some_and(|g| g.chars().all(char::is_lowercase))
            },
            start: 1,
            len: 0,
        })
        .to_case(case.to_convert_case())
        .convert(s)
}

#[cfg(test)]
mod convert_case_tests {
    use super::{Case, convert_case};

    #[test]
    fn a_unit_after_a_number_stays_one_word() {
        assert_eq!(
            convert_case("DEFAULT_MAX_CLIENT_LATENCY_100NS", Case::UpperSnake),
            "DEFAULT_MAX_CLIENT_LATENCY_100NS"
        );
        assert_eq!(convert_case("Time100NS", Case::UpperSnake), "TIME_100NS");
    }

    #[test]
    fn a_word_after_a_number_starts_a_new_word() {
        assert_eq!(
            convert_case("NetworkAddressV1Kind", Case::Snake),
            "network_address_v1_kind"
        );
        assert_eq!(convert_case("Ipv6Address", Case::Snake), "ipv6_address");
    }

    #[test]
    fn a_number_stays_with_the_letters_before_it() {
        assert_eq!(convert_case("U8", Case::UpperSnake), "U8");
        assert_eq!(convert_case("Float32", Case::UpperSnake), "FLOAT32");
        assert_eq!(convert_case("Uint16", Case::UpperSnake), "UINT16");
        assert_eq!(convert_case("Utf16String", Case::Snake), "utf16_string");
        assert_eq!(
            convert_case("StandardStructureV1", Case::UpperSnake),
            "STANDARD_STRUCTURE_V1"
        );
    }
}
