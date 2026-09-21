// Fixture for constant-value validation. Never compiled - the generator only parses
// these files as text.

/// Legal: a plain literal.
pub const PLAIN: u32 = 42;

/// Legal: an integer limit, which converts to a `<stdint.h>` macro.
pub const LIMIT: u64 = u64::MAX;

/// Legal: an expression over literals, including a typed literal suffix.
pub const SHIFTED: u64 = (1u64 << 24) - 1;

/// Illegal: an associated constant, which would emit a Rust path into the header.
pub const FROM_PATH: u32 = SomeSet::FLAG;

/// Illegal: a call, which would emit a Rust function call into the header.
pub const FROM_CALL: u32 = compute_default();
