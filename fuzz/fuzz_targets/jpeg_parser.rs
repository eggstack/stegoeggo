#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }

    let _ = stegoeggo::parse_jpeg_for_fuzz(data);
    let _ = stegoeggo::is_progressive_jpeg(data);
});
