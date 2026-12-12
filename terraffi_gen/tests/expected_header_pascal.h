#ifndef TERRAFFI_TESTLIB_H
#define TERRAFFI_TESTLIB_H

#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

/** A simple struct defined in a dependency crate, used to verify that types from local dependency crates are included
 *   in the generated header.
 */
typedef struct ExampleDependencyStruct {
    int32_t foo;
} ExampleDependencyStructT;

/** A null-terminated UTF-8 string and its length.
 *
 * A null pointer represents an absent string. The struct itself does not say who owns the text: the function that makes
 *   or returns a string states whether, and how, it is freed.
 */
typedef struct CStringBuffer {
    /** Pointer to a null-terminated UTF-8 string, or NULL if absent. */
    const char* ptr;
    /** Length of the string in bytes, including the null terminator. */
    size_t len;
} CStringBufferT;

/** An opaque struct */
typedef struct OpaqueStruct OpaqueStructT;

/** Uses the borrowed string buffer, which shares `CStringBuffer`'s layout and so shares its C struct. */
typedef struct ExampleBorrowedBuffer {
    /** A borrowed null-terminated buffer. */
    CStringBufferT borrowed;
    /** The same, optional. */
    CStringBufferT maybe;
} ExampleBorrowedBufferT;

/** A self-referential structure demonstrating a node that contains a pointer to another instance of its own type, as in
 *   a singly-linked list.
 */
typedef struct ExampleSelfReferentialStructure {
    /** The value held by this node. */
    int32_t value;
    /** A pointer to the next node, or null if this is the last node. */
    struct ExampleSelfReferentialStructure* next;
} ExampleSelfReferentialStructureT;

typedef uint8_t ExampleSliceTypeT[16];

/** A simple C-compatible enum with unit variants and no explicit discriminant values. */
typedef enum ExampleEnum {
    /** Represents the absence of a value. */
    EXAMPLE_ENUM_NONE,
    /** First variant. */
    EXAMPLE_ENUM_FOO,
    /** Second variant. */
    EXAMPLE_ENUM_BAR
} ExampleEnumE;

/** A structure demonstrating various field types supported by terraffi, including primitives, enums, nullable strings,
 *   slices, and types from dependency crates.
 */
typedef struct ExampleStructure {
    /** A single-precision floating point value. */
    float float_member;
    /** A 32-bit signed integer value. */
    int32_t int_member;
    /** An enum member demonstrating enum field support. */
    ExampleEnumE enum_member;
    /** An optional owned C string pointer, nullable in the generated header. */
    const char* string_pointer_member;
    /** A slice of integers, expanded to a length + pointer pair in C. */
    int32_t* array_member;
    /** Number of elements in array_member. */
    size_t array_member_len;
    /** A struct from a dependency crate. */
    ExampleDependencyStructT struct_member;
    /** A slice member */
    uint8_t slice_member[16];
    /** A box ptr member */
    int32_t* box_ptr_member;
    /** A option box member */
    int32_t* option_box_member;
} ExampleStructureT;

typedef struct ExampleRefStructure {
    const ExampleStructureT* option_ref;
    const ExampleStructureT* ref_ptr;
    ExampleStructureT* mut_option_ref;
    ExampleStructureT* mut_ref_ptr;
} ExampleRefStructureT;

/** A C-compatible enum with explicitly assigned discriminant values, including gaps in the numbering. */
typedef enum ExampleEnumWithValues {
    /** Default variant with value 0. */
    EXAMPLE_ENUM_WITH_VALUES_NONE = 0,
    /** Variant with an explicit value of 10. */
    EXAMPLE_ENUM_WITH_VALUES_FOO = 10,
    /** Variant with an auto-incremented value. */
    EXAMPLE_ENUM_WITH_VALUES_BAR,
    /** Variant with a large explicit value. */
    EXAMPLE_ENUM_WITH_VALUES_BAZ = 2544
} ExampleEnumWithValuesE;

/** A struct only used inside a data-carrying enum variant, not referenced by any function. */
typedef struct UnionOnlyStruct {
    /** An x coordinate. */
    float x;
    /** A y coordinate. */
    float y;
} UnionOnlyStructT;

/** Identifies which kind of @ref ExampleDataEnumT a value holds. */
typedef enum ExampleDataEnumKind {
    /** Empty variant with no associated data. */
    EXAMPLE_DATA_ENUM_KIND_NONE,
    /** Variant carrying a single unsigned 32-bit integer. */
    EXAMPLE_DATA_ENUM_KIND_FOO,
    /** Variant carrying an enum value. */
    EXAMPLE_DATA_ENUM_KIND_BAR,
    /** Variant carrying a full structure. */
    EXAMPLE_DATA_ENUM_KIND_BAZ,
    /** Variant carrying a struct only used in this enum. */
    EXAMPLE_DATA_ENUM_KIND_QUX
} ExampleDataEnumKindE;

/** An enum with data-carrying variants, emitted as a tagged union in C.
 *
 * The `DiscriminantEnum` derive generates a companion `ExampleDataEnumKind` enum containing only the discriminant tags.
 */
typedef struct ExampleDataEnum {
    /** Which member of the union holds the value. Only that member may be read. */
    ExampleDataEnumKindE kind;
    union {
        /** The payload of @ref EXAMPLE_DATA_ENUM_KIND_FOO. */
        uint32_t foo;
        /** The payload of @ref EXAMPLE_DATA_ENUM_KIND_BAR. */
        ExampleEnumE bar;
        /** The payload of @ref EXAMPLE_DATA_ENUM_KIND_BAZ. */
        ExampleStructureT baz;
        /** The payload of @ref EXAMPLE_DATA_ENUM_KIND_QUX. */
        UnionOnlyStructT qux;
    };
} ExampleDataEnumT;

/** An enum with data-carrying variants, explicit discriminant values, and a fixed `u32` tag width. Demonstrates that
 *   variant values are preserved in the generated C discriminant enum.
 */
typedef struct ExampleDataEnumWithValues {
    /** Which member of the union holds the value. Only that member may be read. */
    ExampleDataEnumKindE kind;
    union {
        /** The payload of @ref EXAMPLE_DATA_ENUM_KIND_FOO. */
        uint32_t foo;
        /** The payload of @ref EXAMPLE_DATA_ENUM_KIND_BAR. */
        ExampleEnumE bar;
        /** The payload of @ref EXAMPLE_DATA_ENUM_KIND_BAZ. */
        ExampleStructureT baz;
    };
} ExampleDataEnumWithValuesT;

/** A kind of array a value carries. */
typedef enum ExampleSliceEnumKind {
    /** Variant carrying an unnamed array. */
    EXAMPLE_SLICE_ENUM_KIND_VALUES = 0,
    /** Variant carrying a named array. */
    EXAMPLE_SLICE_ENUM_KIND_NAMED = 1
} ExampleSliceEnumKindE;

/** A tagged union whose variants each carry one array: a tuple variant, whose C field takes the variant's name, and a
 *   named field, whose C field keeps the field's name and doc.
 */
typedef struct ExampleSliceEnum {
    /** Which member of the union holds the value. Only that member may be read. */
    ExampleSliceEnumKindE kind;
    union {
        /** The payload of @ref EXAMPLE_SLICE_ENUM_KIND_VALUES. */
        struct {
            int32_t* values;
            /** Number of elements in values. */
            size_t values_len;
        } values;
        /** The payload of @ref EXAMPLE_SLICE_ENUM_KIND_NAMED. */
        struct {
            /** The items in the array. */
            int32_t* items;
            /** Number of elements in items. */
            size_t items_len;
        } named;
    };
} ExampleSliceEnumT;

/** Sentinel meaning "no maximum" — non-ASCII text like § must survive generation intact, and the value must emit as
 *   a C `<stdint.h>` macro.
 */
#define EXAMPLE_NO_MAX ((uint64_t)UINT64_MAX)

/** Sentinel meaning "no minimum". */
#define EXAMPLE_NO_MIN ((int32_t)INT32_MIN)

/** A set of bitflags demonstrating `bitflags!` macro support in terraffi.
 *
 * Emitted as a typedef with `#define` constants in the generated C header.
 */
typedef uint32_t ExampleFlagsT;
/** First flag (bit 0). */
#define EXAMPLE_FLAGS_FOO ((ExampleFlagsT)0x1)
/** Second flag (bit 1). */
#define EXAMPLE_FLAGS_BAR ((ExampleFlagsT)0x2)
/** Third flag (bit 2). */
#define EXAMPLE_FLAGS_BAZ ((ExampleFlagsT)0x4)

/** Exercises every shape of Rust doc link, which the generator rewrites to name the items this header declares: @ref
 *   ExampleStructureT.
 *
 * A module-qualified path resolves the same way: @ref ExampleEnumE. A link whose text is prose keeps the prose and
 *   appends the reference: the example enum (@ref ExampleEnumE). A link to something the header does not declare is
 *   written as its plain text: NotExported. Brackets that form no link at all are left alone, as in `float x[4]`.
 */
typedef struct DocLinkExamples {
    /** A variant of a plain enum resolves to its C constant: @ref EXAMPLE_ENUM_FOO. */
    int32_t enum_variant;
    /** A variant of a data-carrying enum resolves to its discriminant constant: @ref EXAMPLE_DATA_ENUM_KIND_BAZ. */
    int32_t union_variant;
    /** A struct field resolves to the field of the generated type: @ref ExampleStructureT::int_member. */
    int32_t struct_field;
    /** A bitflags constant resolves to its `#define`: @ref EXAMPLE_FLAGS_BAR. */
    uint32_t flag;
    /** A constant resolves to its `#define`: @ref EXAMPLE_NO_MAX. */
    uint64_t constant;
    /** A function keeps the name it is exported under: @ref param_enum. */
    int32_t function;
} DocLinkExamplesT;

/** One half of a mutually referential pair. Neither type's typedef can be complete before the other is named, so the
 *   first one emitted refers to its peer through the struct tag.
 */
typedef struct ExampleMutualA {
    /** A value held by this node. */
    int32_t value;
    /** A pointer to the peer, or null. */
    struct ExampleMutualB* peer;
} ExampleMutualAT;

/** The other half of the mutually referential pair. By the time this is emitted its peer is declared, so it uses the
 *   plain typedef name.
 */
typedef struct ExampleMutualB {
    /** A value held by this node. */
    int32_t value;
    /** A pointer to the peer, or null. */
    ExampleMutualAT* peer;
} ExampleMutualBT;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/** Accepts an enum by value.
 *
 * @param v The enum value to process.
 */
void param_enum(ExampleEnumWithValuesE v);

/** Accepts a const pointer to a structure.
 *
 * @param p A non-null const pointer to an @ref ExampleStructureT.
 */
void param_pointer(const ExampleStructureT* p);

/** Accepts a mutable pointer to a structure.
 *
 * @param p A non-null mutable pointer to an @ref ExampleStructureT.
 */
void param_pointer_mut(ExampleStructureT* p);

/** Accepts an optional immutable reference, emitted as a nullable const pointer in C.
 *
 * @param p An optional reference to an @ref ExampleStructureT, or `None` for null.
 */
void param_option(const ExampleStructureT* p);

/** Accepts an optional mutable reference, emitted as a nullable pointer in C.
 *
 * @param p An optional mutable reference to an @ref ExampleStructureT, or `None` for null.
 */
void param_option_mut(ExampleStructureT* p);

/** Accepts an optional owned C string, emitted as a nullable `char*` in C.
 *
 * @param p An optional owned C string pointer, or `None` for null.
 */
void param_string(const char* p);

/** Accepts a const pointer to a tagged union.
 *
 * @param p A non-null const pointer to an @ref ExampleDataEnumWithValuesT.
 *
 * @return A 32-bit integer status code. Returns `0` on success.
 */
int32_t param_tagged_union(const ExampleDataEnumWithValuesT* p);

/** Accepts a const pointer to a tagged union whose variants carry arrays.
 *
 * @param p A non-null const pointer to an @ref ExampleSliceEnumT.
 */
void param_slice_tagged_union(const ExampleSliceEnumT* p);

/** Accepts a bitflags value by copy.
 *
 * @param f A set of @ref ExampleFlagsT bitflags.
 */
void param_flags(ExampleFlagsT f);

/** Accepts an opaque struct by pointer
 */
void param_opaque_struct_pointer(const OpaqueStructT* f);

/** Creates an owned string
 */
CStringBufferT string_new(void);

/** Frees an owned string
 */
void string_free(CStringBufferT* str);


#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif
