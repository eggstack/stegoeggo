//! Save-and-verify example: verify protection from encoded image bytes.

use image::{DynamicImage, ImageBuffer, Rgba};
use stegoeggo::{
    encode_image, process_request_bytes, verify_image_bytes, ProtectionRequest, RightsNotice,
    RightsPolicy, VerificationStatus,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let img = DynamicImage::ImageRgba8(ImageBuffer::from_fn(100, 100, |_x, _y| {
        Rgba([128, 128, 128, 255])
    }));
    let input_bytes = encode_image(&img, image::ImageFormat::Png)?;

    let request =
        ProtectionRequest::with_hidden_marker(RightsNotice::new(), RightsPolicy::Unspecified)
            .with_seed(42);

    println!("Embedding stego...");
    let protected_bytes = process_request_bytes(&input_bytes, &request)?;

    println!("Verifying stego...");
    let status = verify_image_bytes(&protected_bytes, &[]);
    assert_eq!(status, VerificationStatus::Verified);
    println!("✓ Stego verified!");

    Ok(())
}
