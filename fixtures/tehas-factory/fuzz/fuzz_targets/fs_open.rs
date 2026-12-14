//! The run's no-follow opens: a decoded tree program and one op at a
//! decoded path, and the sentinel outside the root never comes back
//! (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::fs_open(data);
});
