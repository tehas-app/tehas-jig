//! The world's call arguments: RunPath, RepoPath, Rev, Sha, EntryPath and
//! Name parse, the first byte choosing the parser (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_plugin_api::fuzz::grant_paths(data);
});
