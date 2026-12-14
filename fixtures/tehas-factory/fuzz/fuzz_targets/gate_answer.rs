//! The reader of a gate answer: nothing but exactly an allow answer
//! allows (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_core::fuzz::gate_answer(data);
});
