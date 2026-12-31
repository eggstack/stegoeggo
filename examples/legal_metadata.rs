//! Legal metadata injection example using the canonical byte-level request API.

use image::{DynamicImage, ImageBuffer, Rgba};
use stegoeggo::{
    encode_image, process_request_bytes, verify_legal_notice, ProtectionRequest, RightsNotice,
    RightsPolicy,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let img = DynamicImage::ImageRgba8(ImageBuffer::from_fn(128, 128, |x, y| {
        Rgba([(x * 3) as u8, (y * 5) as u8, 128, 255])
    }));
    let input_bytes = encode_image(&img, image::ImageFormat::Png)?;

    let notice = RightsNotice::new()
        .with_copyright_holder("Example Corp")
        .with_contact_email("legal@example.com")
        .with_usage_terms("All Rights Reserved. No AI training permitted.")
        .with_license_url("https://example.com/license");
    let request =
        ProtectionRequest::with_hidden_marker(notice, RightsPolicy::ProhibitedAiMlTraining)
            .with_seed(42);

    let protected_bytes = process_request_bytes(&input_bytes, &request)?;
    println!("Protected image bytes: {}", protected_bytes.len());

    let verification = verify_legal_notice(&protected_bytes, &[]);
    println!("Copyright holder: {:?}", verification.copyright_holder());
    println!("Contact: {:?}", verification.contact());
    println!("Usage terms: {:?}", verification.usage_terms());
    println!("License URL: {:?}", verification.license_url());
    println!("DMI: {:?}", verification.dmi());

    assert_eq!(verification.copyright_holder(), Some("Example Corp"));
    assert_eq!(verification.contact(), Some("legal@example.com"));
    assert_eq!(
        verification.usage_terms(),
        Some("All Rights Reserved. No AI training permitted.")
    );
    assert_eq!(
        verification.license_url(),
        Some("https://example.com/license")
    );

    Ok(())
}
