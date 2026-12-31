#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = stegoeggo::payload_v3::parse_payload(data);
});
