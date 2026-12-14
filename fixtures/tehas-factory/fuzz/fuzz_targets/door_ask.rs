//! The door's ask reader: no bytes make it panic, and every ask it
//! accepts writes back as the same ask (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::door_ask(data);
});
