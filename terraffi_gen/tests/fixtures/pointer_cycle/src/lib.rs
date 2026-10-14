// Fixture for definition order across a pointer cycle. Never compiled - the generator only
// parses these files as text.

use terraffi_ctypes::{CSlice, CVec};

/// Declared first, but holds `Holder` by value, so its definition must follow `Holder`'s.
#[repr(C)]
pub struct Node {
    pub children: CSlice<Node>,
    pub holder: Holder,
}

/// Reaches `Node` only through a pointer — which, with `Node` holding it, closes a cycle —
/// and holds `Inner` by value.
#[repr(C)]
pub struct Holder {
    pub parents: CVec<Node>,
    pub inner: Inner,
}

/// Declared last, held by value by `Holder`.
#[repr(C)]
pub struct Inner {
    pub value: u32,
    pub mode: Mode,
}

/// A pointer to an enum orders like a value: no tag can stand in for it.
#[repr(C)]
pub struct ModeRef {
    pub mode: *const Mode,
}

#[repr(C)]
pub enum Mode {
    A = 0,
    B = 1,
}
