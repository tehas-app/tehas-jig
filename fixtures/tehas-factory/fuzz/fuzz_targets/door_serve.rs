//! The core's served door: nothing past the run's grants reaches the
//! responder, and the day keeps its cap (#3298).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_core::fuzz::door_serve(data);
});
