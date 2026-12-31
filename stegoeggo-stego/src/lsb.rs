//! Public pixel-domain LSB carrier; capacity is in RGB slots and alpha is never a carrier.

pub use crate::lsb_internal::{capacity, embed, extract, LsbConfig, DEFAULT_TILE_SIZE};
pub use crate::types::{InPlaceEmbedReport, TileConfig};

/// Embed arbitrary bytes into an RGBA image in place using V2 corrected LSB. Insufficient capacity leaves the image unchanged and sets `embedded == false`.
pub fn embed_in_place(
    img: &mut image::RgbaImage,
    payload: &[u8],
    config: &LsbConfig,
) -> Result<InPlaceEmbedReport, super::StegoError> {
    crate::lsb_internal::embed_in_place(img, payload, config)
}

/// Embed a self-describing framed payload into an RGBA image; `payload_bytes` includes frame overhead.
pub fn embed_framed(
    img: &image::RgbaImage,
    payload: &[u8],
    config: &LsbConfig,
) -> Result<super::EmbedReport<image::RgbaImage>, super::StegoError> {
    let framed = crate::frame::encode(payload)?;
    embed(img, &framed, config)
}

/// Extract and validate a self-describing framed payload from an RGBA image. Validates the declared frame length before full extraction and returns only payload bytes.
pub fn extract_framed(
    img: &image::RgbaImage,
    config: &LsbConfig,
) -> Result<Vec<u8>, super::StegoError> {
    let prefix_capacity = capacity(img, crate::frame::FRAME_HEADER_SIZE, config)?;
    if !prefix_capacity.is_sufficient() {
        return Err(super::StegoError::InsufficientCapacity {
            required: prefix_capacity.required,
            available: prefix_capacity.available,
        });
    }

    let prefix = extract(img, crate::frame::FRAME_HEADER_SIZE, config)?;
    let (_, total_len) = crate::frame::decode_prefix(&prefix)?;
    let frame_capacity = capacity(img, total_len, config)?;
    if !frame_capacity.is_sufficient() {
        return Err(super::StegoError::InsufficientCapacity {
            required: frame_capacity.required,
            available: frame_capacity.available,
        });
    }

    let framed = extract(img, total_len, config)?;
    let (_, payload) = crate::frame::decode(&framed)?;
    Ok(payload)
}

/// Embed arbitrary bytes once per tile for crop resistance; partial edge tiles are skipped. Returns [`super::StegoError::EmptyCarrier`] for a zero-size image.
pub fn embed_tiled(
    img: &image::RgbaImage,
    payload: &[u8],
    config: &TileConfig,
) -> Result<super::EmbedReport<image::RgbaImage>, super::StegoError> {
    if img.width() == 0 || img.height() == 0 {
        return Err(super::StegoError::EmptyCarrier);
    }
    let outcome =
        crate::lsb_internal::embed_lsb_tiled(img, payload, config.seed(), config.tile_size());
    let (output, payload_bytes, required_capacity, available_capacity, embedded) = match outcome {
        crate::types::EmbedOutcome::Embedded {
            output,
            payload_bytes,
            required_capacity,
            available_capacity,
            ..
        } => (
            output,
            payload_bytes,
            required_capacity,
            available_capacity,
            true,
        ),
        crate::types::EmbedOutcome::SkippedCapacity {
            output,
            payload_bytes,
            required_capacity,
            available_capacity,
            ..
        } => (
            output,
            payload_bytes,
            required_capacity,
            available_capacity,
            false,
        ),
        crate::types::EmbedOutcome::UnsupportedProgressive { output } => {
            return Ok(super::EmbedReport {
                embedded: false,
                output,
                payload_bytes: payload.len(),
                required_capacity: 0,
                available_capacity: 0,
                actual_redundancy: 0,
            });
        }
    };
    Ok(super::EmbedReport {
        embedded,
        output,
        payload_bytes,
        required_capacity,
        available_capacity,
        actual_redundancy: if embedded {
            crate::lsb_internal::TILED_REDUNDANCY
        } else {
            0
        },
    })
}

/// Embed arbitrary bytes once per tile in place without cloning the image. Capacity is checked before mutation; zero-size images return `EmptyCarrier`.
pub fn embed_tiled_in_place(
    img: &mut image::RgbaImage,
    payload: &[u8],
    config: &TileConfig,
) -> Result<InPlaceEmbedReport, super::StegoError> {
    if img.width() == 0 || img.height() == 0 {
        return Err(super::StegoError::EmptyCarrier);
    }
    Ok(crate::lsb_internal::embed_lsb_tiled_in_place(
        img,
        payload,
        config.seed(),
        config.tile_size(),
    ))
}

/// Extract tiled payload bytes when the payload length is known (unchecked). Prefer [`extract_tiled_framed`]; raw mode cannot detect misaligned crops, and `max_origins` must be `1..=MAX_TILED_ORIGINS`.
pub fn extract_tiled(
    img: &image::RgbaImage,
    payload_len: usize,
    config: &TileConfig,
    max_origins: u32,
) -> Result<Vec<u8>, super::StegoError> {
    crate::lsb_internal::extract_tiled_carrier(
        img,
        payload_len,
        config.seed(),
        config.tile_size(),
        max_origins,
    )
}

/// Embed a self-describing framed payload once per tile; `payload_bytes` includes frame overhead.
pub fn embed_tiled_framed(
    img: &image::RgbaImage,
    payload: &[u8],
    config: &TileConfig,
) -> Result<super::EmbedReport<image::RgbaImage>, super::StegoError> {
    let framed = crate::frame::encode(payload)?;
    embed_tiled(img, &framed, config)
}

/// Extract and validate a framed tiled payload without a caller-known length. Validates the declared length against per-tile capacity, then recovers and checks the frame CRC32.
pub fn extract_tiled_framed(
    img: &image::RgbaImage,
    config: &TileConfig,
    max_origins: u32,
) -> Result<Vec<u8>, super::StegoError> {
    crate::lsb_internal::extract_tiled_framed_carrier(
        img,
        config.seed(),
        config.tile_size(),
        max_origins,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniform_image(width: u32, height: u32) -> image::RgbaImage {
        image::RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([
                ((x * 7 + y * 13) % 256) as u8,
                ((x * 11 + y * 3) % 256) as u8,
                ((x * 5 + y * 17) % 256) as u8,
                255,
            ])
        })
    }

    #[test]
    fn tile_config_rejects_zero_size() {
        assert!(TileConfig::try_new(42, 0).is_err());
        let config = TileConfig::try_new(42, 64).unwrap();
        assert_eq!(config.seed(), 42);
        assert_eq!(config.tile_size(), 64);
    }

    #[test]
    fn tiled_raw_roundtrip() {
        let img = uniform_image(128, 128);
        let payload = vec![0xA5; 36];
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled(&img, &payload, &config).unwrap();
        assert!(report.embedded);
        let recovered = extract_tiled(&report.output, payload.len(), &config, 64).unwrap();
        assert_eq!(recovered, payload);
    }

    #[test]
    fn tiled_actual_redundancy_tracks_the_tiled_constant() {
        let img = uniform_image(128, 128);
        let payload = vec![0xA5; 36];
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled(&img, &payload, &config).unwrap();
        assert_eq!(
            report.actual_redundancy,
            crate::lsb_internal::TILED_REDUNDANCY
        );
        assert!(crate::Redundancy::try_from(report.actual_redundancy).is_ok());
    }

    #[test]
    fn actual_redundancy_is_zero_when_nothing_was_embedded() {
        let img = uniform_image(16, 16);
        let payload = vec![0xA5; 36];
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled(&img, &payload, &config).unwrap();
        assert!(!report.embedded);
        assert_eq!(report.actual_redundancy, 0);
    }

    #[test]
    fn tiled_in_place_roundtrip_matches_cloning() {
        let img = uniform_image(128, 128);
        let payload = vec![0x3C; 24];
        let config = TileConfig::try_new(7, 64).unwrap();
        let cloned = embed_tiled(&img, &payload, &config).unwrap();
        let mut inplace = img.clone();
        let report = embed_tiled_in_place(&mut inplace, &payload, &config).unwrap();
        assert!(report.embedded);
        assert_eq!(inplace, cloned.output);
        let recovered = extract_tiled(&inplace, payload.len(), &config, 64).unwrap();
        assert_eq!(recovered, payload);
    }

    #[test]
    fn tiled_in_place_leaves_carrier_unchanged_on_insufficient_capacity() {
        let tiny = uniform_image(40, 40);
        let mut untouched = tiny.clone();
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled_in_place(&mut untouched, &[0xA5; 36], &config).unwrap();
        assert!(!report.embedded);
        assert_eq!(untouched, tiny);
    }

    #[test]
    fn tiled_in_place_exact_fit_embeds_and_roundtrips() {
        let img = uniform_image(64, 64);
        let payload = vec![0xA5; 307];
        let config = TileConfig::try_new(42, 64).unwrap();
        let cloned = embed_tiled(&img, &payload, &config).unwrap();
        assert!(cloned.embedded);
        let mut inplace = img.clone();
        let report = embed_tiled_in_place(&mut inplace, &payload, &config).unwrap();
        assert!(report.embedded);
        assert_eq!(inplace, cloned.output);
        let recovered = extract_tiled(&inplace, payload.len(), &config, 64).unwrap();
        assert_eq!(recovered, payload);
    }

    #[test]
    fn tiled_framed_recovers_without_length() {
        let img = uniform_image(128, 128);
        let payload = b"framed tiled recovery";
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled_framed(&img, payload, &config).unwrap();
        assert!(report.embedded);
        let recovered = extract_tiled_framed(&report.output, &config, 64).unwrap();
        assert_eq!(&recovered, payload);
    }

    #[test]
    fn tiled_framed_survives_aligned_crop() {
        let img = uniform_image(128, 128);
        let payload = b"crop survival";
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled_framed(&img, payload, &config).unwrap();
        assert!(report.embedded);
        let cropped = crate::lsb_internal::crop_rgba(&report.output, 64, 0, 64, 64);
        let recovered = extract_tiled_framed(&cropped, &config, 64).unwrap();
        assert_eq!(&recovered, payload);
    }

    #[test]
    fn tiled_extraction_rejects_zero_origins() {
        let img = uniform_image(128, 128);
        let config = TileConfig::try_new(42, 64).unwrap();
        assert!(extract_tiled(&img, 4, &config, 0).is_err());
        assert!(extract_tiled_framed(&img, &config, 0).is_err());
    }
}
