//! The origins of 10.1's vetting and the admin `frame:` words (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_core::fuzz::origins(data);
});
