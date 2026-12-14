//! The page reader of vetting and the JavaScript reader of dist/: bounded
//! work, no panic (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_core::fuzz::page_js(data);
});
