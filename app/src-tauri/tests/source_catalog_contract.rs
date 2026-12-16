//! Shared contract test for the builtin Mail Source Type catalog.
//!
//! Per-adapter contract tests assert their own Source Type; the complete
//! eight-type order, labels, prefixes, availability, and Network Source flags
//! live in the shared fixture/helper in `support/mod.rs`.

mod support;

use support::assert_source_type_catalog_contract;

#[test]
fn builtin_source_type_catalog_lists_all_eight_in_order_with_prefixes_and_network_flags() {
    assert_source_type_catalog_contract();
}
