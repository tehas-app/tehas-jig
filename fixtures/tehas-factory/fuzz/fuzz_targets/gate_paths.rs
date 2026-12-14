//! The plugins' gate request path: normalise, route, back and query
//! (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_plugin::fuzz::gate_paths(data);
});
