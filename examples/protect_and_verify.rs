//! Full pipeline example: protect an image and verify the hidden marker.

use image::{DynamicImage, ImageBuffer, Rgba};
use stegoeggo::{
    encode_image, process_request_bytes, verify_image_bytes_report, ProtectionRequest,
    RightsNotice, RightsPolicy, VerificationStatus,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let img = DynamicImage::ImageRgba8(ImageBuffer::from_fn(256, 256, |x, y| {
        Rgba([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8, 255])
    }));
    let input_bytes = encode_image(&img, image::ImageFormat::Png)?;

    let request =
        ProtectionRequest::with_hidden_marker(RightsNotice::new(), RightsPolicy::Unspecified)
            .with_seed(42);

    let protected_bytes = process_request_bytes(&input_bytes, &request)?;
    println!("Protected bytes: {} bytes", protected_bytes.len());

    let report = verify_image_bytes_report(&protected_bytes, &[]);
    let marker = report.hidden_marker();
    println!("Hidden marker status: {:?}", marker.status());
    if marker.status() == VerificationStatus::Verified {
        println!("  Version:   {:?}", marker.payload_version());
        println!("  Seed:      {:?}", marker.seed());
        println!("  Intensity: {:?}", marker.intensity());
    }

    Ok(())
}
