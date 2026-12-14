//! The core's day of model tokens: a run's day never passes its cap of
//! fifty grants (#3298).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_core::fuzz::day_book(data);
});
