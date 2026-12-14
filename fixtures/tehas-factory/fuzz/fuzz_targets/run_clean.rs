//! The cleaning of a run's directories: a decoded tree and the walk, and
//! the sentinel outside stands whole while the walk goes or reports
//! (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::run_clean(data);
});
