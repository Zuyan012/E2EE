//! `open` dan `open_list` dengan byte sembarang dari relay. Tanpa kunci siapa pun, tidak ada yang
//! boleh diterima.

#![no_main]

#[path = "../src_common.rs"]
#[allow(dead_code)]
mod common;

use clip_core::item::open;
use clip_core::list::open_list;
use common::{LIST, ME};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    assert!(open(&ME.keys, ME.id, &LIST, None, data).is_err());
    assert!(open_list(&ME.keys, ME.id, &LIST, data).is_err());
});
