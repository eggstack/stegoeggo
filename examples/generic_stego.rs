/// Generic carrier API example: embed and extract arbitrary bytes.
use image::{ImageBuffer, Rgb, RgbaImage};
use stegoeggo_stego::{
    jpeg::{self, JpegConfig},
    lsb::{self, LsbConfig},
    pixels::{PixelLayout, PixelViewMut},
    prepared::PreparedJpeg,
    CarrierLimits, Redundancy, TileConfig,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secret = b"hello from stegoeggo generic carrier API";
    let seed: u64 = 42;

    let img = make_lsb_image(128, 128);

    let config = LsbConfig::new(seed);
    let capacity = lsb::capacity(&img, secret.len(), &config)?;
    println!(
        "LSB capacity: {} available, {} required",
        capacity.available, capacity.required
    );

    let report = lsb::embed(&img, secret, &config)?;
    println!(
        "LSB embedded: {} ({} bytes)",
        report.embedded, report.payload_bytes
    );

    let recovered = lsb::extract(&report.output, secret.len(), &config)?;
    println!("LSB extracted: {:?}", String::from_utf8_lossy(&recovered));

    let mut img_in_place = make_lsb_image(128, 128);
    let in_place_report = lsb::embed_in_place(&mut img_in_place, secret, &config)?;
    println!(
        "LSB in-place embedded: {} ({} bytes)",
        in_place_report.embedded, in_place_report.payload_bytes
    );

    let recovered_in_place = lsb::extract(&img_in_place, secret.len(), &config)?;
    println!(
        "LSB in-place extracted: {:?}",
        String::from_utf8_lossy(&recovered_in_place)
    );

    let runtime_redundancy: usize = 3;
    let trusted_config =
        LsbConfig::from_redundancy(seed, Redundancy::from_usize(runtime_redundancy)?);
    println!(
        "LSB config from runtime: redundancy {}",
        trusted_config.redundancy()
    );

    let mut rgb_bytes = vec![0x7Fu8; 128 * 128 * 3];
    let mut rgb_view = PixelViewMut::new(&mut rgb_bytes, 128, 128, PixelLayout::Rgb8, 128 * 3)?;
    let view_report = rgb_view.embed_framed(secret, &trusted_config)?;
    println!("RGB view framed embedded: {}", view_report.embedded);
    let view_recovered = rgb_view.as_view().extract_framed(&trusted_config)?;
    println!(
        "RGB view extracted: {:?}",
        String::from_utf8_lossy(&view_recovered)
    );

    let jpeg_bytes = make_test_jpeg(128, 128);
    let jpeg_config = JpegConfig::new(seed).with_redundancy(2);

    match jpeg::probe_support(&jpeg_bytes)? {
        jpeg::JpegSupport::Supported => {
            // Explicit best-effort choice: may lower redundancy and report it.
            let report = jpeg::embed_best_effort(&jpeg_bytes, secret, &jpeg_config)?;
            println!(
                "JPEG embedded: {} (actual redundancy: {})",
                report.embedded, report.actual_redundancy
            );

            let recovered = jpeg::extract(
                &report.output,
                secret.len(),
                &jpeg_config,
                report.actual_redundancy,
            )?;
            println!("JPEG extracted: {:?}", String::from_utf8_lossy(&recovered));
        }
        jpeg::JpegSupport::Unsupported(reason) => {
            println!("JPEG DCT not supported for this image: {reason:?}");
        }
    }

    let img2 = make_lsb_image(128, 128);
    let lsb_config = LsbConfig::new(seed);
    let report = lsb::embed_framed(&img2, secret, &lsb_config)?;

    let recovered = lsb::extract_framed(&report.output, &lsb_config)?;
    println!(
        "Framed LSB extracted: {:?}",
        String::from_utf8_lossy(&recovered)
    );

    let jpeg_framed = make_test_jpeg(128, 128);
    let jpeg_framed_config = JpegConfig::new(seed).with_redundancy(3);
    if jpeg::probe_support(&jpeg_framed)? == jpeg::JpegSupport::Supported {
        let report = jpeg::embed_framed_best_effort(&jpeg_framed, secret, &jpeg_framed_config)?;
        let recovered = jpeg::extract_framed(&report.output, &jpeg_framed_config)?;
        println!(
            "Framed JPEG extracted: {:?}",
            String::from_utf8_lossy(&recovered)
        );

        match jpeg::embed_strict(&jpeg_framed, secret, &jpeg_framed_config) {
            Ok(strict) => {
                println!(
                    "Strict JPEG embedded at redundancy {}",
                    strict.actual_redundancy
                );
                let prepared = PreparedJpeg::new(&strict.output)?;
                let capacity = prepared.capacity(secret.len(), &jpeg_framed_config)?;
                println!(
                    "Prepared capacity: {} available, {} required",
                    capacity.available, capacity.required
                );
                let reread = prepared.extract(
                    secret.len(),
                    &jpeg_framed_config,
                    strict.actual_redundancy,
                )?;
                println!(
                    "Prepared JPEG extracted: {:?}",
                    String::from_utf8_lossy(&reread)
                );
            }
            Err(stegoeggo_stego::StegoError::InsufficientCapacity {
                required,
                available,
            }) => {
                println!("Strict JPEG skipped: need {required}, have {available}");
            }
            Err(other) => return Err(other.into()),
        }
    }

    let tile = TileConfig::try_new(seed, 64)?;
    let tiled_img = make_lsb_image(128, 128);
    let tiled_report = lsb::embed_tiled(&tiled_img, secret, &tile)?;
    println!(
        "Tiled LSB embedded: {} ({} bytes)",
        tiled_report.embedded, tiled_report.payload_bytes
    );
    let tiled_recovered = lsb::extract_tiled(&tiled_report.output, secret.len(), &tile, 64)?;
    println!(
        "Tiled LSB extracted: {:?}",
        String::from_utf8_lossy(&tiled_recovered)
    );

    let framed_tiled = lsb::embed_tiled_framed(&tiled_img, secret, &tile)?;
    let framed_recovered = lsb::extract_tiled_framed(&framed_tiled.output, &tile, 64)?;
    println!(
        "Framed tiled LSB extracted: {:?}",
        String::from_utf8_lossy(&framed_recovered)
    );

    let limits = CarrierLimits::builder()
        .max_input_bytes(10 * 1024 * 1024)
        .build();
    let bounded_capacity =
        jpeg::capacity_with_limits(&jpeg_bytes, secret.len(), &jpeg_config, &limits)?;
    println!(
        "Bounded JPEG capacity: {} available, {} required",
        bounded_capacity.available, bounded_capacity.required
    );
    let bounded_prepared = PreparedJpeg::new_with_limits(&jpeg_bytes, &limits)?;
    let tiled_report = bounded_prepared.embed_tiled(secret, &tile)?;
    println!(
        "Prepared tiled embedded: {} (actual redundancy: {})",
        tiled_report.embedded, tiled_report.actual_redundancy
    );

    let jpeg_tiled_bytes = make_textured_jpeg(256, 256);
    if jpeg::probe_support(&jpeg_tiled_bytes)? == jpeg::JpegSupport::Supported {
        let report = jpeg::embed_tiled_framed(&jpeg_tiled_bytes, secret, &tile)?;
        println!(
            "Tiled JPEG embedded: {} (actual redundancy: {})",
            report.embedded, report.actual_redundancy
        );
        if report.embedded {
            let recovered = jpeg::extract_tiled_framed(&report.output, &tile, 64)?;
            println!(
                "Tiled JPEG extracted: {:?}",
                String::from_utf8_lossy(&recovered)
            );
        } else {
            println!("Tiled JPEG skipped: insufficient per-tile capacity");
        }
    }

    Ok(())
}

fn make_lsb_image(w: u32, h: u32) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let r = ((x * 7 + y * 13) % 256) as u8;
            let g = ((x * 11 + y * 3) % 256) as u8;
            let b = ((x * 5 + y * 17) % 256) as u8;
            img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
        }
    }
    img
}

fn make_test_jpeg(w: u32, h: u32) -> Vec<u8> {
    let img = ImageBuffer::<Rgb<u8>, _>::from_fn(w, h, |x, y| Rgb([x as u8, y as u8, 128]));
    let mut buf = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
    image::DynamicImage::ImageRgb8(img)
        .write_with_encoder(encoder)
        .unwrap();
    buf
}

fn make_textured_jpeg(w: u32, h: u32) -> Vec<u8> {
    let img = ImageBuffer::<Rgb<u8>, _>::from_fn(w, h, |x, y| {
        Rgb([
            ((x * 7 + y * 13) % 256) as u8,
            ((x * 11 + y * 3) % 256) as u8,
            ((x * 5 + y * 17) % 256) as u8,
        ])
    });
    let mut buf = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
    image::DynamicImage::ImageRgb8(img)
        .write_with_encoder(encoder)
        .unwrap();
    buf
}
