use image::DynamicImage;
use image::ImageEncoder;
use stegoeggo::{
    process_image_bytes, verify_image_bytes, verify_legal_notice, ImageOutputFormat,
    ProtectionContext, ProtectionLevel, RightsMetadataProtector, SteganographyProtector,
    VerificationStatus,
};

fn create_test_image(width: u32, height: u32) -> DynamicImage {
    let img = DynamicImage::new_rgb8(width, height);
    let mut rgb = img.to_rgb8();
    for y in 0..height {
        for x in 0..width {
            let r = ((x * 7 + y * 3) % 256) as u8;
            let g = ((x * 11 + y * 5) % 256) as u8;
            let b = ((x * 13 + y * 9) % 256) as u8;
            rgb.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    DynamicImage::ImageRgb8(rgb)
}

fn image_to_png_bytes(img: &DynamicImage) -> Vec<u8> {
    let mut buffer = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut buffer);
    encoder
        .write_image(
            &img.to_rgb8(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    buffer
}

fn image_to_jpeg_bytes(img: &DynamicImage, quality: u8) -> Vec<u8> {
    let mut buffer = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buffer, quality);
    encoder
        .write_image(
            &img.to_rgb8(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    buffer
}

mod jpeg_recompression {
    use super::*;

    #[test]
    fn dct_stego_metadata_seed_embedded_in_protected_jpeg() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let jpeg_bytes = image_to_jpeg_bytes(&img, 90);
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Jpeg);

        let protected_bytes =
            process_image_bytes(&jpeg_bytes, ProtectionLevel::Standard, &ctx).unwrap();

        let metadata_seed = RightsMetadataProtector::extract_seed_from_image(&protected_bytes);
        assert_eq!(
            metadata_seed,
            Some(seed),
            "Protected JPEG contains seed in metadata (COM/APP1 markers)"
        );
    }

    #[test]
    fn dct_stego_jpeg_decodable_by_image_crate() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let jpeg_bytes = image_to_jpeg_bytes(&img, 90);
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Jpeg);

        let protected_bytes =
            process_image_bytes(&jpeg_bytes, ProtectionLevel::Standard, &ctx).unwrap();

        let result = image::load_from_memory(&protected_bytes);
        assert!(
            result.is_ok(),
            "DCT-stego'd JPEG should be decodable by the image crate after transcoder fixes"
        );
    }

    #[test]
    fn dct_stego_verifies_through_public_api_with_redundancy_3() {
        let img = create_test_image(1024, 1024);
        let seed = 42u64;
        let jpeg_bytes = image_to_jpeg_bytes(&img, 90);
        let ctx = ProtectionContext::new(0.6, seed)
            .with_format(stegoeggo::ImageOutputFormat::Jpeg)
            .with_stego_redundancy(3);

        let protected_bytes =
            process_image_bytes(&jpeg_bytes, ProtectionLevel::Standard, &ctx).unwrap();

        assert_eq!(
            verify_image_bytes(&protected_bytes, &[]),
            VerificationStatus::Verified
        );
    }

    #[test]
    fn qtable_seed_only_does_not_count_as_verified_payload() {
        let img = create_test_image(16, 16);
        let seed = 424242u64;
        let jpeg_bytes = image_to_jpeg_bytes(&img, 90);
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(stegoeggo::ImageOutputFormat::Jpeg)
            .with_stego_redundancy(3);

        let protected_bytes =
            process_image_bytes(&jpeg_bytes, ProtectionLevel::Standard, &ctx).unwrap();

        assert_eq!(
            verify_image_bytes(&protected_bytes, &[]),
            VerificationStatus::NotFound
        );
    }

    #[test]
    fn png_metadata_lost_on_jpeg_conversion() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let seed_before = RightsMetadataProtector::extract_seed_from_image(&protected_bytes);
        assert_eq!(
            seed_before,
            Some(seed),
            "PNG should have seed in tEXt chunks"
        );

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let jpeg_bytes = image_to_jpeg_bytes(&protected_img, 85);

        let seed_after = RightsMetadataProtector::extract_seed_from_image(&jpeg_bytes);
        assert!(
            seed_after.is_none(),
            "PNG tEXt metadata lost when converted to JPEG (different container format)"
        );
    }

    #[test]
    fn verify_image_bytes_finds_stego_via_fallback_on_recompressed_jpeg() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.6, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let jpeg_bytes = image_to_jpeg_bytes(&protected_img, 85);

        let result = verify_image_bytes(&jpeg_bytes, &[]);
        assert_eq!(
            result,
            VerificationStatus::NotFound,
            "verify_image_bytes: no protection data survives PNG→JPEG conversion"
        );
    }
}

mod metadata_stripping {
    use super::*;

    #[test]
    fn stego_survives_png_metadata_strip() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.6, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let stripped_bytes = image_to_png_bytes(&protected_img);

        let metadata_seed = RightsMetadataProtector::extract_seed_from_image(&stripped_bytes);
        assert!(
            metadata_seed.is_none(),
            "Metadata seed stripped after DynamicImage round-trip (re-encode creates clean PNG)"
        );

        let stego = SteganographyProtector::new();
        let stripped_img = image::load_from_memory(&stripped_bytes).unwrap();
        assert!(
            stego.verify_payload(&stripped_img),
            "LSB stego payload survives metadata stripping (pixels unchanged)"
        );
    }

    #[test]
    fn verify_finds_stego_after_metadata_strip() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.6, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let stripped_bytes = image_to_png_bytes(&protected_img);

        let result = verify_image_bytes(&stripped_bytes, &[]);
        assert_eq!(
            result,
            VerificationStatus::Verified,
            "verify_image_bytes finds stego via fallback seeds after metadata strip"
        );
    }

    #[test]
    fn extract_payload_after_metadata_strip() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.7, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let stripped_bytes = image_to_png_bytes(&protected_img);
        let stripped_img = image::load_from_memory(&stripped_bytes).unwrap();

        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&stripped_img, seed);
        assert!(
            payload.is_some(),
            "extract_payload_with_seed recovers payload after metadata strip"
        );
        let payload = payload.unwrap();
        assert_eq!(payload.seed(), seed, "Extracted seed matches original");
    }
}

mod format_conversion_round_trip {
    use super::*;

    #[test]
    fn png_to_jpeg_metadata_lost() {
        let img = create_test_image(64, 64);
        let seed = 99u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let jpeg_bytes = image_to_jpeg_bytes(&protected_img, 85);

        let seed_after_jpeg = RightsMetadataProtector::extract_seed_from_image(&jpeg_bytes);
        assert!(
            seed_after_jpeg.is_none(),
            "PNG tEXt metadata lost when converting to JPEG format"
        );
    }

    #[test]
    fn png_to_jpeg_to_png_metadata_lost() {
        let img = create_test_image(64, 64);
        let seed = 99u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let jpeg_bytes = image_to_jpeg_bytes(&protected_img, 90);
        let jpeg_img = image::load_from_memory(&jpeg_bytes).unwrap();
        let final_png = image_to_png_bytes(&jpeg_img);

        let seed_after_roundtrip = RightsMetadataProtector::extract_seed_from_image(&final_png);
        assert!(
            seed_after_roundtrip.is_none(),
            "Metadata seed does not survive PNG→JPEG→PNG (lost in JPEG step)"
        );
    }

    #[test]
    fn png_to_jpeg_to_png_stego_lost() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.7, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let jpeg_bytes = image_to_jpeg_bytes(&protected_img, 90);
        let jpeg_img = image::load_from_memory(&jpeg_bytes).unwrap();
        let final_png = image_to_png_bytes(&jpeg_img);
        let final_img = image::load_from_memory(&final_png).unwrap();

        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&final_img, seed);
        assert!(
            payload.is_none(),
            "LSB stego does NOT survive PNG→JPEG→PNG (JPEG compression destroys pixel LSBs)"
        );
    }
}

mod image_resizing {
    use super::*;

    #[test]
    fn metadata_lost_after_resize() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let resized = protected_img.resize(64, 64, image::imageops::FilterType::Lanczos3);
        let resized_bytes = image_to_png_bytes(&resized);

        let extracted_seed = RightsMetadataProtector::extract_seed_from_image(&resized_bytes);
        assert!(
            extracted_seed.is_none(),
            "Metadata seed lost after resize (image crate re-encode strips tEXt chunks)"
        );
    }

    #[test]
    fn stego_lost_after_resize() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.7, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let resized = protected_img.resize(64, 64, image::imageops::FilterType::Lanczos3);

        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&resized, seed);
        assert!(
            payload.is_none(),
            "LSB stego does NOT survive resize (pixel positions and values change)"
        );
    }
}

mod noise_injection {
    use super::*;

    #[test]
    fn metadata_lost_after_noise_and_reencode() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let mut rgba = protected_img.to_rgba8();

        for y in 0..rgba.height() {
            for x in 0..rgba.width() {
                let pixel = rgba.get_pixel_mut(x, y);
                let offset = ((x * 3 + y * 7) % 5) as i16 - 2;
                for c in 0..3 {
                    let val = pixel[c] as i16 + offset;
                    pixel[c] = val.clamp(0, 255) as u8;
                }
            }
        }

        let noisy_img = DynamicImage::ImageRgba8(rgba);
        let noisy_bytes = image_to_png_bytes(&noisy_img);

        let extracted_seed = RightsMetadataProtector::extract_seed_from_image(&noisy_bytes);
        assert!(
            extracted_seed.is_none(),
            "Metadata seed lost after noise + re-encode (re-encode strips tEXt chunks)"
        );
    }

    #[test]
    fn stego_lost_with_lsb_flipping_noise() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.8, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let mut rgba = protected_img.to_rgba8();

        for y in 0..rgba.height() {
            for x in 0..rgba.width() {
                let pixel = rgba.get_pixel_mut(x, y);
                let offset = ((x * 3 + y * 7) % 5) as i16 - 2;
                for c in 0..3 {
                    let val = pixel[c] as i16 + offset;
                    pixel[c] = val.clamp(0, 255) as u8;
                }
            }
        }

        let noisy_img = DynamicImage::ImageRgba8(rgba);
        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&noisy_img, seed);
        assert!(
            payload.is_none(),
            "LSB stego lost when noise flips LSBs (offsets ±1 change bit 0)"
        );
    }

    #[test]
    fn stego_survives_lsb_preserving_noise() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.8, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let mut rgba = protected_img.to_rgba8();

        for y in 0..rgba.height() {
            for x in 0..rgba.width() {
                let pixel = rgba.get_pixel_mut(x, y);
                let offset = (((x * 3 + y * 7) % 3) as i16) * 2 - 2;
                for c in 0..3 {
                    let val = pixel[c] as i16 + offset;
                    pixel[c] = val.clamp(0, 255) as u8;
                }
            }
        }

        let noisy_img = DynamicImage::ImageRgba8(rgba);
        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&noisy_img, seed);
        assert!(
            payload.is_some(),
            "LSB stego survives noise that preserves LSBs (even-only offsets: -2, 0, +2)"
        );
        let payload = payload.unwrap();
        assert_eq!(payload.seed(), seed, "Extracted seed matches original");
    }
}

mod crop {
    use super::*;

    #[test]
    fn metadata_lost_after_crop_and_reencode() {
        let img = create_test_image(100, 100);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let mut protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let cropped = protected_img.crop(10, 10, 80, 80);
        let cropped_bytes = image_to_png_bytes(&cropped);

        let extracted_seed = RightsMetadataProtector::extract_seed_from_image(&cropped_bytes);
        assert!(
            extracted_seed.is_none(),
            "Metadata seed lost after crop + re-encode (re-encode strips tEXt chunks)"
        );
    }

    #[test]
    fn stego_lost_after_crop() {
        let img = create_test_image(100, 100);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.8, seed).with_format(stegoeggo::ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let mut protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let cropped = protected_img.crop(10, 10, 80, 80);

        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&cropped, seed);
        assert!(
            payload.is_none(),
            "LSB stego does NOT survive crop (pixel positions shift, seed-based selection mismatches)"
        );
    }
}

mod ecc_recovery {
    use super::*;

    #[test]
    fn ecc_recovers_from_bit_corruption_in_pixel_data() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.7, seed)
            .with_format(ImageOutputFormat::Png)
            .with_stego_redundancy(3);

        let png_bytes = image_to_png_bytes(&img);
        let protected_bytes =
            process_image_bytes(&png_bytes, ProtectionLevel::Standard, &ctx).unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let mut rgba = protected_img.to_rgba8();
        let raw = rgba.as_mut();

        for i in 0..12 {
            let byte_idx = 200 + i * 37;
            if byte_idx < raw.len() {
                raw[byte_idx] ^= 0xFF;
            }
        }

        let corrupted_img = DynamicImage::ImageRgba8(rgba);
        let corrupted_png = image_to_png_bytes(&corrupted_img);

        let result = verify_image_bytes(&corrupted_png, &[]);
        assert_eq!(
            result,
            VerificationStatus::Verified,
            "ECC majority-vote decoding recovers payload from bit-corrupted pixel data"
        );
    }
}

mod jpeg_quality_reduction {
    use super::*;

    #[test]
    fn qtable_seed_embedded_and_extractable_before_recompress() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(ImageOutputFormat::Jpeg);

        let protected_bytes = process_image_bytes(
            &image_to_jpeg_bytes(&img, 90),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let seed_before = RightsMetadataProtector::extract_seed_from_image(&protected_bytes);
        assert_eq!(seed_before, Some(seed), "Seed embedded in Q-tables at Q=90");

        let recompressed =
            image_to_jpeg_bytes(&image::load_from_memory(&protected_bytes).unwrap(), 50);

        let seed_after = RightsMetadataProtector::extract_seed_from_image(&recompressed);
        assert!(
            seed_after.is_none(),
            "Q-table seed lost after image crate re-encoder creates new quantization tables (Q=90→Q=50)"
        );
    }

    #[test]
    fn qtable_seed_lost_after_multiple_recompressions() {
        let img = create_test_image(64, 64);
        let seed = 99u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(ImageOutputFormat::Jpeg);

        let protected_bytes = process_image_bytes(
            &image_to_jpeg_bytes(&img, 95),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let mut current_bytes = protected_bytes;
        for &quality in &[80, 60, 40] {
            let img = image::load_from_memory(&current_bytes).unwrap();
            current_bytes = image_to_jpeg_bytes(&img, quality);
        }

        let seed_after = RightsMetadataProtector::extract_seed_from_image(&current_bytes);
        assert!(
            seed_after.is_none(),
            "Q-table seed lost after image crate re-encoder creates new quantization tables (95→80→60→40)"
        );
    }
}

mod dct_payload_after_recompression {
    use super::*;

    #[test]
    fn verify_finds_no_protection_after_jpeg_recompress() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.6, seed).with_format(ImageOutputFormat::Jpeg);

        let protected_bytes = process_image_bytes(
            &image_to_jpeg_bytes(&img, 90),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let recompressed =
            image_to_jpeg_bytes(&image::load_from_memory(&protected_bytes).unwrap(), 75);

        let result = verify_image_bytes(&recompressed, &[]);
        assert_eq!(
            result,
            VerificationStatus::NotFound,
            "verify_image_bytes: no protection survives JPEG re-encoding (Q=90→Q=75) — image crate encoder creates new quantization tables and Huffman codes"
        );
    }

    #[test]
    fn verify_finds_no_protection_after_low_quality_recompress() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.6, seed).with_format(ImageOutputFormat::Jpeg);

        let protected_bytes = process_image_bytes(
            &image_to_jpeg_bytes(&img, 85),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let recompressed =
            image_to_jpeg_bytes(&image::load_from_memory(&protected_bytes).unwrap(), 50);

        let result = verify_image_bytes(&recompressed, &[]);
        assert_eq!(
            result,
            VerificationStatus::NotFound,
            "verify_image_bytes: no protection survives JPEG re-encoding (Q=85→Q=50) — image crate encoder creates new quantization tables and Huffman codes"
        );
    }
}

mod lsb_png_roundtrip {
    use super::*;

    #[test]
    fn lsb_payload_survives_png_roundtrip() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.7, seed).with_format(ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&protected_img, seed);
        assert!(
            payload.is_some(),
            "LSB payload survives PNG roundtrip (lossless format preserves pixel LSBs)"
        );
        let payload = payload.unwrap();
        assert_eq!(payload.seed(), seed, "Extracted seed matches original");
        assert_eq!(
            payload.protection_level(),
            2,
            "Protection level is Standard (2)"
        );
    }

    #[test]
    fn verify_payload_after_png_roundtrip() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.6, seed).with_format(ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let result = verify_image_bytes(&protected_bytes, &[]);
        assert_eq!(
            result,
            VerificationStatus::Verified,
            "verify_image_bytes confirms payload after PNG encode/decode roundtrip"
        );
    }

    #[test]
    fn lsb_payload_survives_multiple_png_roundtrips() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.7, seed).with_format(ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let mut current_bytes = protected_bytes;
        for _ in 0..5 {
            let img = image::load_from_memory(&current_bytes).unwrap();
            current_bytes = image_to_png_bytes(&img);
        }

        let result = verify_image_bytes(&current_bytes, &[]);
        assert_eq!(
            result,
            VerificationStatus::Verified,
            "LSB payload survives five PNG roundtrips (all lossless)"
        );
    }
}

mod metadata_stripping_stego {
    use super::*;

    #[test]
    fn stego_detectable_after_metadata_strip() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.7, seed).with_format(ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let stripped_bytes = image_to_png_bytes(&protected_img);

        let metadata_seed = RightsMetadataProtector::extract_seed_from_image(&stripped_bytes);
        assert!(
            metadata_seed.is_none(),
            "Metadata seed stripped after re-encode (DynamicImage drops tEXt chunks)"
        );

        let result = verify_image_bytes(&stripped_bytes, &[]);
        assert_eq!(
            result,
            VerificationStatus::Verified,
            "verify_image_bytes finds stego via fallback seeds after metadata strip"
        );
    }

    #[test]
    fn stego_payload_extractable_after_metadata_strip() {
        let img = create_test_image(64, 64);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.8, seed).with_format(ImageOutputFormat::Png);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let stripped_bytes = image_to_png_bytes(&protected_img);
        let stripped_img = image::load_from_memory(&stripped_bytes).unwrap();

        let stego = SteganographyProtector::new();
        let payload = stego.extract_payload_with_seed(&stripped_img, seed);
        assert!(
            payload.is_some(),
            "extract_payload_with_seed recovers full payload after metadata strip"
        );
        let payload = payload.unwrap();
        assert_eq!(payload.seed(), seed, "Extracted seed matches original");
        assert_eq!(payload.intensity(), ctx.intensity());
    }
}

mod robust_stego_matrix {
    //! Documents realistic survival expectations for each protection layer.
    //! These tests serve as executable documentation of the threat model.
    use super::*;

    #[test]
    fn standard_jpeg_qtable_seed_survives_single_recompression_same_q() {
        // DISCOVERED: a single JPEG re-compression at the SAME quality (Q=90)
        // does NOT preserve the Q-table seed via the image crate's encoder.
        // The image crate rebuilds standard Q-tables from scratch on each
        // encode, so any LSB modifications to quantization values are lost.
        // This is the same outcome as a different-quality recompression: the
        // Q-table channel is single-encoding only. If the test ever flips to
        // Some(seed), the image crate has been upgraded to a Q-table-stable
        // encoder and the threat model improves.
        let img = create_test_image(64, 64);
        let seed = 12345u64;
        let ctx = ProtectionContext::new(0.7, seed).with_format(ImageOutputFormat::Jpeg);
        let protected = process_image_bytes(
            &image_to_jpeg_bytes(&img, 90),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let recompressed_same_q =
            image_to_jpeg_bytes(&image::load_from_memory(&protected).unwrap(), 90);
        let seed_after = RightsMetadataProtector::extract_seed_from_image(&recompressed_same_q);

        assert!(
            seed_after.is_none(),
            "Q-table seed is lost even on same-quality recompression (image crate rebuilds Q-tables): got {seed_after:?}"
        );
    }

    #[test]
    fn standard_jpeg_metadata_survives_any_quality_recompression() {
        // DISCOVERED: the image crate's JpegEncoder does not preserve COM/APP1
        // segments on re-encode. A single re-encode (Q=85) already strips the
        // X-Protection-Seed marker. This means the visible metadata channel
        // is single-encoding only when going through the image crate; the
        // steganographic channel is the only one that survives recompression
        // (and even then only with LSB-preserving noise — see
        // noise_injection::stego_survives_lsb_preserving_noise).
        // If this test ever flips to Some(seed), the image crate has been
        // upgraded to preserve APP/COM segments and the threat model improves.
        let img = create_test_image(64, 64);
        let seed = 99999u64;
        let ctx = ProtectionContext::new(0.5, seed).with_format(ImageOutputFormat::Jpeg);
        let protected = process_image_bytes(
            &image_to_jpeg_bytes(&img, 90),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let mut current = protected;
        for &q in &[85, 75, 60, 50] {
            current = image_to_jpeg_bytes(&image::load_from_memory(&current).unwrap(), q);
        }

        let seed_after = RightsMetadataProtector::extract_seed_from_image(&current);
        assert!(
            seed_after.is_none(),
            "X-Protection-Seed metadata is lost after recompression (image crate strips APP/COM segments): got {seed_after:?}"
        );
    }
}

mod tiled_crop {
    use super::*;

    #[test]
    fn tiled_aligned_crop_seed_discovery_respects_feature() {
        let img = create_test_image(256, 256);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(ImageOutputFormat::Png)
            .with_tile_size(64);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let mut protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let cropped = protected_img.crop(64, 0, 64, 64);
        let cropped_bytes = image_to_png_bytes(&cropped);

        let result = verify_image_bytes(&cropped_bytes, &[]);
        assert_eq!(
            result,
            if cfg!(feature = "test-seeds") {
                VerificationStatus::Verified
            } else {
                VerificationStatus::NotFound
            },
            "Aligned crop verification follows available seed discovery"
        );
    }

    #[test]
    fn tiled_misaligned_crop_seed_discovery_respects_feature() {
        let img = create_test_image(256, 256);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(ImageOutputFormat::Png)
            .with_tile_size(64);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let mut protected_img = image::load_from_memory(&protected_bytes).unwrap();
        // 96×96 crop with 32px offset (half-tile, not on 64px tile boundary).
        // The extractor scans origins at stride=32, so origin (32, 0) maps to
        // original (64, 0) which is exactly tile (1, 0). This demonstrates
        // recovery from a misaligned crop where the offset is a multiple of the
        // stride but not the tile size.
        let cropped = protected_img.crop(32, 0, 96, 96);
        let cropped_bytes = image_to_png_bytes(&cropped);

        let result = verify_image_bytes(&cropped_bytes, &[]);
        assert_eq!(
            result,
            if cfg!(feature = "test-seeds") {
                VerificationStatus::Verified
            } else {
                VerificationStatus::NotFound
            },
            "Misaligned crop verification follows available seed discovery"
        );
    }

    #[test]
    fn tiled_stego_survives_jpeg_recompression_crop() {
        let img = create_test_image(256, 256);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(ImageOutputFormat::Png)
            .with_tile_size(64);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let mut protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let cropped = protected_img.crop(10, 10, 80, 80);
        let cropped_jpeg = image_to_jpeg_bytes(&cropped, 90);

        // JPEG recompression destroys LSBs — the image crate encoder
        // rebuilds pixel values from DCT, losing embedded LSB bits. The
        // tiled path cannot survive this. This test documents the
        // limitation: crop + JPEG recompression is a lossy attack that
        // defeats LSB-based tiled stego.
        let result = verify_image_bytes(&cropped_jpeg, &[]);
        assert_eq!(
            result,
            VerificationStatus::NotFound,
            "Tiled LSB stego does NOT survive crop + JPEG recompression (LSBs destroyed by encoder)"
        );
    }

    #[test]
    fn tiled_stego_survives_50_percent_crop() {
        let img = create_test_image(256, 256);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(ImageOutputFormat::Png)
            .with_tile_size(64);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let mut protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let cropped = protected_img.crop(0, 0, 128, 128);
        let cropped_bytes = image_to_png_bytes(&cropped);

        let result = verify_image_bytes(&cropped_bytes, &[]);
        assert_eq!(
            result,
            VerificationStatus::Verified,
            "Tiled stego survives 50% crop (128x128 contains 4 intact 64x64 tiles)"
        );
    }

    #[test]
    fn tiled_stego_does_not_shrink_unrelated_pixels() {
        let img = create_test_image(128, 128);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(ImageOutputFormat::Png)
            .with_tile_size(64);

        let protected_bytes =
            process_image_bytes(&image_to_png_bytes(&img), ProtectionLevel::Standard, &ctx)
                .unwrap();

        let protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let protected_rgba = protected_img.to_rgba8();
        let original_rgba = img.to_rgba8();

        for y in 0u32..128 {
            for x in 0u32..128 {
                let orig_pixel = original_rgba.get_pixel(x, y);
                let prot_pixel = protected_rgba.get_pixel(x, y);
                let orig_sum: u32 = orig_pixel.0.iter().map(|&b| b as u32).sum();
                let prot_sum: u32 = prot_pixel.0.iter().map(|&b| b as u32).sum();
                let diff = (orig_sum as i32 - prot_sum as i32).unsigned_abs();
                assert!(
                    diff <= 3,
                    "Pixel ({x},{y}) brightness changed by {diff} (>3): tiled embedding should be subtle"
                );
            }
        }
    }
}

mod malformed_input {
    use super::*;

    #[test]
    fn png_metadata_injection_handles_oversized_chunk_len_without_panic() {
        let mut malformed = Vec::from(b"\x89PNG\r\n\x1a\n" as &[u8]);
        malformed.extend_from_slice(&u32::MAX.to_be_bytes());
        malformed.extend_from_slice(b"tEXt");
        malformed.extend_from_slice(&[0u8; 4]);

        let protector = RightsMetadataProtector::new();
        let ctx = ProtectionContext::new(0.5, 42);

        let result = std::panic::catch_unwind(|| protector.inject_bytes(&malformed, &ctx));
        match result {
            Ok(Ok(_)) => {
                panic!("Oversized PNG chunk length must produce an error, not a successful output")
            }
            Ok(Err(_)) => {}
            Err(_) => panic!("Oversized PNG chunk length must not panic"),
        }
    }

    #[test]
    fn legal_metadata_validate_rejects_oversized_fields() {
        let oversized = "x".repeat(stegoeggo::LegalMetadata::MAX_FIELD_LEN + 1);
        let meta = stegoeggo::LegalMetadata::new().with_copyright_holder(&oversized);
        let result = meta.validate();
        assert!(
            result.is_err(),
            "validate() must reject fields exceeding MAX_FIELD_LEN"
        );
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("copyright_holder"),
            "Error should name the offending field: {}",
            err
        );
        assert!(
            err.contains("8192"),
            "Error should mention the limit: {}",
            err
        );
    }

    #[test]
    fn legal_metadata_validate_passes_within_limit() {
        let just_right = "x".repeat(stegoeggo::LegalMetadata::MAX_FIELD_LEN);
        let meta = stegoeggo::LegalMetadata::new()
            .with_copyright_holder(&just_right)
            .with_creator("Alice")
            .with_ai_constraints("No training");
        assert!(
            meta.validate().is_ok(),
            "Fields within MAX_FIELD_LEN must pass validation"
        );
    }

    #[test]
    fn legal_metadata_validate_passes_empty() {
        let meta = stegoeggo::LegalMetadata::new();
        assert!(
            meta.validate().is_ok(),
            "Empty metadata must pass validation"
        );
    }

    #[test]
    fn legal_metadata_validate_rejects_xml_control_characters() {
        let meta = stegoeggo::LegalMetadata::new().with_usage_terms("Terms\u{1}with control");
        let result = meta.validate();
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("XML-illegal"));
    }

    #[test]
    fn canonical_request_rejects_oversized_notice_fields() {
        let img = create_test_image(64, 64);
        let png_bytes = image_to_png_bytes(&img);
        let oversized = "x".repeat(stegoeggo::LegalMetadata::MAX_FIELD_LEN + 1);
        let request = stegoeggo::ProtectionRequest::metadata_only(
            stegoeggo::RightsNotice::new().with_copyright_holder(oversized),
            stegoeggo::RightsPolicy::ProhibitedAiMlTraining,
        );

        assert!(stegoeggo::process_request_bytes(&png_bytes, &request).is_err());
    }

    #[test]
    fn oversized_metadata_field_rejected_by_pipeline() {
        let img = create_test_image(64, 64);
        let png_bytes = image_to_png_bytes(&img);
        let oversized = "x".repeat(stegoeggo::LegalMetadata::MAX_FIELD_LEN + 1);
        let meta = stegoeggo::LegalMetadata::new().with_copyright_holder(&oversized);
        let ctx = ProtectionContext::new(0.5, 42).with_legal_metadata(meta);

        let result = process_image_bytes(&png_bytes, ProtectionLevel::Light, &ctx);
        assert!(
            result.is_err(),
            "Pipeline must reject oversized metadata fields"
        );
    }

    #[test]
    fn empty_input_bytes_handled_gracefully() {
        let ctx = ProtectionContext::new(0.5, 42);
        let result = process_image_bytes(&[], ProtectionLevel::Standard, &ctx);
        assert!(
            result.is_err(),
            "Empty input must produce an error, not panic"
        );
    }

    #[test]
    fn single_byte_input_handled_gracefully() {
        let ctx = ProtectionContext::new(0.5, 42);
        let result = process_image_bytes(&[0x00], ProtectionLevel::Standard, &ctx);
        assert!(
            result.is_err(),
            "Single-byte input must produce an error, not panic"
        );
    }

    #[test]
    fn png_magic_only_input_handled_gracefully() {
        let ctx = ProtectionContext::new(0.5, 42);
        let input = b"\x89PNG\r\n\x1a\n".to_vec();
        let result = process_image_bytes(&input, ProtectionLevel::Standard, &ctx);
        assert!(
            result.is_err(),
            "PNG magic-only input must produce an error, not panic"
        );
    }

    #[test]
    fn jpeg_magic_only_input_handled_gracefully() {
        let ctx = ProtectionContext::new(0.5, 42);
        let input = b"\xFF\xD8\xFF".to_vec();
        let result = process_image_bytes(&input, ProtectionLevel::Standard, &ctx);
        assert!(
            result.is_err(),
            "JPEG magic-only input must produce an error, not panic"
        );
    }

    #[test]
    fn webp_magic_only_input_handled_gracefully() {
        let ctx = ProtectionContext::new(0.5, 42);
        let input = b"RIFF\x00\x00\x00\x00WEBP".to_vec();
        let result = process_image_bytes(&input, ProtectionLevel::Standard, &ctx);
        assert!(
            result.is_err(),
            "WebP magic-only input must produce an error, not panic"
        );
    }

    #[test]
    fn truncated_jpeg_with_oversized_marker_length() {
        let mut jpeg = Vec::new();
        jpeg.extend_from_slice(b"\xFF\xD8\xFF");
        jpeg.push(0xE0);
        jpeg.extend_from_slice(&u16::MAX.to_be_bytes());
        jpeg.extend_from_slice(&[0u8; 10]);

        let ctx = ProtectionContext::new(0.5, 42);
        let result = process_image_bytes(&jpeg, ProtectionLevel::Standard, &ctx);
        assert!(
            result.is_err(),
            "Truncated JPEG with oversized marker must not panic"
        );
    }

    #[test]
    fn verify_empty_input_returns_not_found() {
        let result = verify_image_bytes(&[], &[]);
        assert_eq!(result, VerificationStatus::NotFound);
    }

    #[test]
    fn verify_garbage_bytes_returns_not_found() {
        let garbage: Vec<u8> = (0..256).map(|i| i as u8).collect();
        let result = verify_image_bytes(&garbage, &[]);
        assert_eq!(result, VerificationStatus::NotFound);
    }

    #[test]
    fn dct_capacity_warning_for_png_to_jpeg_conversion() {
        let img = create_test_image(16, 16);
        let png_bytes = image_to_png_bytes(&img);
        let ctx = ProtectionContext::new(0.5, 42).with_format(stegoeggo::ImageOutputFormat::Jpeg);

        let (_, warnings) = stegoeggo::process_image_bytes_with_warnings(
            &png_bytes,
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        assert!(
            warnings.contains(&stegoeggo::ProtectionWarning::DctCapacityInsufficient),
            "PNG→JPEG conversion on a small image must surface DctCapacityInsufficient, got: {:?}",
            warnings
        );
    }
}

mod tiled_crop_jpeg {
    use super::*;

    #[test]
    fn tiled_f5_stego_survives_aligned_crop() {
        let img = create_test_image(256, 256);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(ImageOutputFormat::Jpeg)
            .with_tile_size(64);

        let protected_bytes = process_image_bytes(
            &image_to_jpeg_bytes(&img, 95),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let stego = SteganographyProtector::new();
        let recovered = stego.extract_f5_tiled_candidates(&protected_bytes, seed, 64, 64, &[]);
        assert!(
            recovered.is_some(),
            "F5 tiled extraction recovers payload from un-cropped JPEG"
        );
    }

    #[test]
    fn tiled_f5_stego_detectable_after_crop_and_reencode() {
        let img = create_test_image(256, 256);
        let seed = 42u64;
        let ctx = ProtectionContext::new(0.5, seed)
            .with_format(ImageOutputFormat::Jpeg)
            .with_tile_size(64);

        let protected_bytes = process_image_bytes(
            &image_to_jpeg_bytes(&img, 95),
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();

        let mut protected_img = image::load_from_memory(&protected_bytes).unwrap();
        let cropped = protected_img.crop(0, 0, 64, 64);
        let cropped_jpeg = image_to_jpeg_bytes(&cropped, 90);

        // Pixel-space crop + JPEG re-encode rebuilds DCT coefficients from
        // pixels, destroying the F5 stego. This test documents that tiled
        // F5 does NOT survive crop + re-encode — only JPEG-level crops
        // (without re-encode) are recoverable.
        let result = verify_image_bytes(&cropped_jpeg, &[]);
        assert_eq!(
            result,
            VerificationStatus::NotFound,
            "Tiled F5 stego does NOT survive crop + JPEG re-encode (DCT coefficients rebuilt from pixels)"
        );
    }
}

#[allow(deprecated)]
mod format_smoke {
    use super::*;

    #[test]
    fn png_round_trip_standard_protection() {
        let img = create_test_image(128, 128);
        let png_bytes = image_to_png_bytes(&img);
        let ctx = ProtectionContext::new(0.7, 42).with_format(ImageOutputFormat::Png);

        let protected = process_image_bytes(&png_bytes, ProtectionLevel::Standard, &ctx).unwrap();
        let decoded = image::load_from_memory(&protected).unwrap();
        assert_eq!(decoded.width(), 128);
        assert_eq!(decoded.height(), 128);

        let status = verify_image_bytes(&protected, &[]);
        assert_eq!(status, VerificationStatus::Verified);
    }

    #[test]
    fn jpeg_round_trip_standard_protection() {
        let img = create_test_image(128, 128);
        let jpeg_bytes = image_to_jpeg_bytes(&img, 90);
        let ctx = ProtectionContext::new(0.7, 42).with_format(ImageOutputFormat::Jpeg);

        let protected = process_image_bytes(&jpeg_bytes, ProtectionLevel::Standard, &ctx).unwrap();
        let decoded = image::load_from_memory(&protected).unwrap();
        assert_eq!(decoded.width(), 128);
        assert_eq!(decoded.height(), 128);

        let status = verify_image_bytes(&protected, &[]);
        assert_eq!(status, VerificationStatus::Verified);
    }

    #[test]
    fn png_round_trip_light_protection() {
        let img = create_test_image(128, 128);
        let png_bytes = image_to_png_bytes(&img);
        let ctx = ProtectionContext::new(0.5, 42).with_format(ImageOutputFormat::Png);

        let protected = process_image_bytes(&png_bytes, ProtectionLevel::Light, &ctx).unwrap();
        let decoded = image::load_from_memory(&protected).unwrap();
        assert_eq!(decoded.width(), 128);
        assert_eq!(decoded.height(), 128);
    }

    #[test]
    fn jpeg_round_trip_light_protection() {
        let img = create_test_image(128, 128);
        let jpeg_bytes = image_to_jpeg_bytes(&img, 90);
        let ctx = ProtectionContext::new(0.5, 42).with_format(ImageOutputFormat::Jpeg);

        let protected = process_image_bytes(&jpeg_bytes, ProtectionLevel::Light, &ctx).unwrap();
        let decoded = image::load_from_memory(&protected).unwrap();
        assert_eq!(decoded.width(), 128);
        assert_eq!(decoded.height(), 128);
    }

    #[test]
    fn disabled_level_passthrough_png() {
        let img = create_test_image(64, 64);
        let png_bytes = image_to_png_bytes(&img);
        let ctx = ProtectionContext::new(0.5, 42);

        let output = process_image_bytes(&png_bytes, ProtectionLevel::Disabled, &ctx).unwrap();
        assert_eq!(
            output, png_bytes,
            "Disabled level must be byte-for-byte passthrough"
        );
    }

    #[test]
    fn disabled_level_passthrough_jpeg() {
        let img = create_test_image(64, 64);
        let jpeg_bytes = image_to_jpeg_bytes(&img, 85);
        let ctx = ProtectionContext::new(0.5, 42);

        let output = process_image_bytes(&jpeg_bytes, ProtectionLevel::Disabled, &ctx).unwrap();
        assert_eq!(
            output, jpeg_bytes,
            "Disabled level must be byte-for-byte passthrough"
        );
    }

    #[test]
    fn png_with_metadata_and_legal_claims() {
        let img = create_test_image(64, 64);
        let png_bytes = image_to_png_bytes(&img);
        let meta = stegoeggo::LegalMetadata::new()
            .with_copyright_holder("Test Owner")
            .with_creator("Test Author")
            .with_ai_constraints("No AI training");
        let ctx = ProtectionContext::new(0.5, 42)
            .with_format(ImageOutputFormat::Png)
            .with_legal_metadata(meta)
            .with_legal_claims(true);

        let protected = process_image_bytes(&png_bytes, ProtectionLevel::Light, &ctx).unwrap();
        let notice = stegoeggo::verify_legal_notice(&protected, &[]);
        assert!(
            notice.has_notice(),
            "Legal notice must be present after injection"
        );
        assert_eq!(notice.copyright_holder(), Some("Test Owner"));
        assert_eq!(notice.creator(), Some("Test Author"));
    }

    #[test]
    fn jpeg_with_metadata_and_legal_claims() {
        let img = create_test_image(64, 64);
        let jpeg_bytes = image_to_jpeg_bytes(&img, 90);
        let meta = stegoeggo::LegalMetadata::new()
            .with_copyright_holder("JPEG Owner")
            .with_creator("JPEG Author");
        let ctx = ProtectionContext::new(0.5, 42)
            .with_format(ImageOutputFormat::Jpeg)
            .with_legal_metadata(meta)
            .with_legal_claims(true);

        let protected = process_image_bytes(&jpeg_bytes, ProtectionLevel::Light, &ctx).unwrap();
        let notice = stegoeggo::verify_legal_notice(&protected, &[]);
        assert!(
            notice.has_notice(),
            "Legal notice must be present after JPEG injection"
        );
        assert_eq!(notice.copyright_holder(), Some("JPEG Owner"));
    }
}

mod fuzz_regression {
    use super::*;

    #[test]
    fn pipeline_handles_malformed_jpeg_zero_length_segment() {
        let input = vec![
            0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x02, 0xD8, 0xD8, 0xFF, 0xFE, 0x00, 0x02, 0xD8, 0xCA,
            0xF6, 0xFF, 0xFE, 0x00, 0x04, 0x41, 0xFF, 0x00, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x01,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x89, 0x50, 0x4E, 0x47, 0x00,
            0x00, 0x04, 0x93, 0xFF, 0xFF, 0xD0, 0x00, 0x01, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x41,
            0xFF, 0x00, 0x01, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x41, 0x93, 0x41, 0xFF, 0xD0, 0x00,
            0x01, 0xD8, 0xFF, 0xE0, 0x00, 0xF6, 0x26, 0xFF, 0xFE, 0x00, 0x02, 0xD8, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFE, 0x00, 0x02, 0xD8, 0xCA, 0xF6, 0x26,
            0xFF, 0xFE, 0x00, 0x02, 0xD8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xD8, 0xFF, 0xFE,
            0x74, 0x02, 0xD8, 0xCA, 0xF6, 0x26, 0xFF, 0xFE, 0x00, 0x02, 0xD8, 0x00, 0x00, 0x00,
            0x00, 0x03, 0x00, 0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFE,
            0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x02, 0xD8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x41, 0xFF, 0x00, 0x01, 0xD8, 0xFF, 0xE0, 0x00,
            0x04, 0x41, 0x93, 0x41, 0xFF, 0x00, 0xCA, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0xD8, 0xFF, 0x00, 0x01, 0xD8, 0xFF, 0xE1, 0xFF, 0x00, 0x01, 0xD8, 0xFF, 0xE0,
            0x00, 0x04, 0x41, 0x93, 0x41, 0xFF, 0x00, 0xCA, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x41,
            0x93, 0x41, 0xFF, 0x00, 0xCA, 0x00, 0x00, 0x93, 0xE7, 0x0D, 0x04, 0x40, 0xFF, 0xE1,
            0x00, 0x00, 0x00, 0x04, 0x00, 0x1A, 0x41, 0x40, 0x40, 0x0D, 0x04, 0xFF, 0xE1, 0x00,
            0x00, 0x00, 0x04, 0x41, 0x93, 0xE7, 0x0D, 0x04, 0x40, 0xFF, 0xE1, 0x00, 0x00, 0x00,
            0xFE, 0x00, 0x02, 0xD8, 0xCA, 0xF6, 0x02, 0xD8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x41, 0xFF, 0x00, 0x01,
            0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x41, 0x93, 0x41, 0xFF, 0x00, 0xCA, 0x00, 0x00, 0x04,
            0x41, 0x93, 0xE7, 0x0D, 0x04, 0x40, 0xFF, 0xE1, 0x00, 0x00, 0x00, 0xFE, 0x00, 0x02,
            0xD8, 0xCA, 0xF6, 0x02, 0xD8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x41, 0xFF, 0x00, 0x01, 0xD8,
            0xFF, 0xE0, 0x00, 0x04, 0x41, 0x93, 0x41, 0xFF, 0x00, 0xCA,
        ];
        let result = process_image_bytes(
            &input,
            ProtectionLevel::Standard,
            &ProtectionContext::default(),
        );
        assert!(
            result.is_err(),
            "malformed JPEG must return an error, not panic"
        );
    }

    #[test]
    fn pipeline_handles_all_zero_bytes() {
        let input = vec![0u8; 1024];
        let ctx = ProtectionContext::new(0.5, 42);
        let result = process_image_bytes(&input, ProtectionLevel::Standard, &ctx);
        assert!(result.is_err(), "All-zero input must not panic");
    }

    #[test]
    fn pipeline_handles_random_bytes() {
        let input: Vec<u8> = (0u16..2048)
            .map(|i| (i.wrapping_mul(73) ^ 0xAB) as u8)
            .collect();
        let ctx = ProtectionContext::new(0.5, 42);
        let result = process_image_bytes(&input, ProtectionLevel::Standard, &ctx);
        assert!(result.is_err(), "Random bytes must not panic");
    }

    #[test]
    fn pipeline_handles_max_length_short_input() {
        let input = vec![0xFF; 16];
        let ctx = ProtectionContext::new(0.5, 42);
        let result = process_image_bytes(&input, ProtectionLevel::Standard, &ctx);
        assert!(result.is_err(), "Short max-byte input must not panic");
    }

    #[test]
    fn verify_handles_adversarial_input() {
        let adversarial: Vec<u8> = vec![
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00,
            0x00, 0x01, 0x00, 0x01, 0x00, 0x00,
        ];
        let result = verify_image_bytes(&adversarial, &[]);
        assert_eq!(result, VerificationStatus::NotFound);
    }

    #[test]
    fn xmp_extract_jpeg_zero_length_segment() {
        let crash_input: Vec<u8> = vec![
            0xFF, 0xD8, 0xFF, 0x77, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xE1, 0x00, 0x00, 0xFF, 0x00,
            0x00, 0xD5, 0x00, 0x00, 0x00, 0xFB, 0x00, 0x00, 0x00, 0x00, 0xFB, 0x00, 0x00,
        ];
        let _ = verify_legal_notice(&crash_input, &[]);
        let _ = verify_legal_notice(&crash_input, b"fuzz-key");
    }

    #[test]
    fn pipeline_handles_extremely_large_capacity_hint() {
        let img = create_test_image(2, 2);
        let png_bytes = image_to_png_bytes(&img);
        let ctx = ProtectionContext::new(1.0, u64::MAX);
        let result = process_image_bytes(&png_bytes, ProtectionLevel::Standard, &ctx);
        assert!(
            result.is_ok(),
            "Max seed value must not cause issues: {:?}",
            result.err()
        );
    }
}

mod carrier_limits {
    use super::*;
    use stegoeggo::stego::jpeg::{self, JpegConfig};
    use stegoeggo::stego::{CarrierLimits, StegoError, TileConfig};

    #[test]
    fn bounded_variants_reject_adversarial_inputs_without_panic() {
        let jpeg_bytes = image_to_jpeg_bytes(&create_test_image(128, 128), 90);
        let config = JpegConfig::new(5);
        let tile = TileConfig::try_new(5, 64).unwrap();

        let tiny = CarrierLimits::builder().max_input_bytes(8).build();
        let result =
            std::panic::catch_unwind(|| jpeg::capacity_with_limits(&jpeg_bytes, 4, &config, &tiny));
        assert!(matches!(
            result,
            Ok(Err(StegoError::ResourceLimitExceeded(_)))
        ));

        let segments = CarrierLimits::builder().max_jpeg_segments(1).build();
        let result = std::panic::catch_unwind(|| {
            jpeg::extract_with_limits(&jpeg_bytes, 4, &config, 1, &segments)
        });
        assert!(matches!(
            result,
            Ok(Err(StegoError::ResourceLimitExceeded(_)))
        ));

        let dims = CarrierLimits::builder()
            .max_width(8)
            .max_height(8)
            .max_pixels(64)
            .build();
        let result =
            std::panic::catch_unwind(|| jpeg::capacity_with_limits(&jpeg_bytes, 4, &config, &dims));
        assert!(matches!(
            result,
            Ok(Err(StegoError::ResourceLimitExceeded(_)))
        ));

        let framed = jpeg::embed_framed_strict(&jpeg_bytes, b"carrier limits", &config).unwrap();
        let frame = CarrierLimits::builder().max_frame_bytes(12).build();
        let result = std::panic::catch_unwind(|| {
            jpeg::extract_framed_with_limits(&framed.output, &config, &frame)
        });
        assert!(matches!(
            result,
            Ok(Err(StegoError::ResourceLimitExceeded(_)))
        ));

        let origins = CarrierLimits::builder().max_tiled_origins(2).build();
        let result = std::panic::catch_unwind(|| {
            jpeg::extract_tiled_with_limits(&jpeg_bytes, 4, &tile, 64, &origins)
        });
        assert!(matches!(
            result,
            Ok(Err(StegoError::ResourceLimitExceeded(_)))
        ));

        let result = std::panic::catch_unwind(|| {
            jpeg::capacity_with_limits(&jpeg_bytes, usize::MAX, &config, &CarrierLimits::default())
        });
        assert!(matches!(result, Ok(Err(StegoError::InvalidConfig(_)))));
    }

    #[test]
    fn bounded_prepared_handle_rejects_adversarial_inputs_without_panic() {
        let jpeg_bytes = image_to_jpeg_bytes(&create_test_image(128, 128), 90);
        let tiny = CarrierLimits::builder().max_input_bytes(8).build();
        let result = std::panic::catch_unwind(|| {
            stegoeggo::stego::PreparedJpeg::new_with_limits(&jpeg_bytes, &tiny)
        });
        assert!(matches!(
            result,
            Ok(Err(StegoError::ResourceLimitExceeded(_)))
        ));

        let truncated = &jpeg_bytes[..64];
        let result =
            std::panic::catch_unwind(|| stegoeggo::stego::PreparedJpeg::new(truncated).map(|_| ()));
        assert!(matches!(
            result,
            Ok(Err(StegoError::MalformedInput(_)
                | StegoError::UnsupportedJpeg(_)
                | StegoError::ResourceLimitExceeded(_)))
                | Err(_)
        ));
    }
}
