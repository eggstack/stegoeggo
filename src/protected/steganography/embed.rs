use super::*;

impl SteganographyProtector {
    fn outcome_from_report<T>(
        report: crate::stego::EmbedReport<T>,
        path: crate::stego::EmbedPath,
    ) -> crate::stego::EmbedOutcome<T> {
        if report.embedded {
            crate::stego::EmbedOutcome::Embedded {
                output: report.output,
                payload_bytes: report.payload_bytes,
                required_capacity: report.required_capacity,
                available_capacity: report.available_capacity,
                path,
            }
        } else {
            crate::stego::EmbedOutcome::SkippedCapacity {
                output: report.output,
                payload_bytes: report.payload_bytes,
                required_capacity: report.required_capacity,
                available_capacity: report.available_capacity,
                path,
            }
        }
    }

    fn progressive_fallback(
        jpeg_bytes: &[u8],
        seed: u64,
    ) -> Result<crate::stego::EmbedOutcome<Vec<u8>>> {
        match carrier_jpeg::embed_seed_hint(jpeg_bytes, seed) {
            Ok(output) => Ok(crate::stego::EmbedOutcome::UnsupportedProgressive { output }),
            Err(crate::stego::StegoError::InsufficientCapacity { .. }) => {
                Ok(crate::stego::EmbedOutcome::UnsupportedProgressive {
                    output: jpeg_bytes.to_vec(),
                })
            }
            Err(error) => Err(error.into()),
        }
    }

    fn embed_dct_payload(
        jpeg_bytes: &[u8],
        payload: &[u8],
        seed: u64,
        redundancy: usize,
    ) -> Result<crate::stego::EmbedOutcome<Vec<u8>>> {
        let config = carrier_jpeg::JpegConfig::try_new(seed, redundancy)?;
        match carrier_jpeg::embed(jpeg_bytes, payload, &config) {
            Ok(report) => Ok(Self::outcome_from_report(
                report,
                crate::stego::EmbedPath::DctF5,
            )),
            Err(crate::stego::StegoError::UnsupportedJpeg(_)) => {
                Self::progressive_fallback(jpeg_bytes, seed)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn embed_dct_tiled_payload(
        jpeg_bytes: &[u8],
        payload: &[u8],
        seed: u64,
        tile_size: u32,
    ) -> Result<crate::stego::EmbedOutcome<Vec<u8>>> {
        let config = crate::stego::TileConfig::try_new(seed, tile_size)?;
        match carrier_jpeg::embed_tiled(jpeg_bytes, payload, &config) {
            Ok(report) => Ok(Self::outcome_from_report(
                report,
                crate::stego::EmbedPath::DctF5Tiled,
            )),
            Err(crate::stego::StegoError::UnsupportedJpeg(_)) => {
                Self::progressive_fallback(jpeg_bytes, seed)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn inplace_summary(
        report: crate::stego::InPlaceEmbedReport,
        path: crate::stego::EmbedPath,
    ) -> crate::stego::EmbedOutcomeSummary {
        crate::stego::EmbedOutcomeSummary {
            status: if report.embedded {
                crate::stego::EmbedStatus::Embedded
            } else {
                crate::stego::EmbedStatus::SkippedCapacity
            },
            path,
            payload_bytes: report.payload_bytes,
            required_capacity: report.required_capacity,
            available_capacity: report.available_capacity,
        }
    }

    fn embed_raster_with_seed_fallback(
        &self,
        rgba: &mut RgbaImage,
        payload: &[u8],
        seed: u64,
        redundancy: usize,
        tile_size: Option<u32>,
    ) -> Result<crate::stego::EmbedOutcomeSummary> {
        let summary = match tile_size.filter(|&s| s > 0) {
            Some(ts) => {
                let report = self.embed_lsb_tiled_in_place(rgba, payload, seed, ts)?;
                Self::inplace_summary(report, crate::stego::EmbedPath::LsbTiled)
            }
            None => {
                let report = self.embed_lsb_v2_in_place(rgba, payload, seed, redundancy)?;
                Self::inplace_summary(report, crate::stego::EmbedPath::Lsb)
            }
        };
        if summary.is_embedded() {
            Self::embed_seed_lsb_fallback(rgba, seed);
        }
        Ok(summary)
    }

    pub(crate) fn apply_dct_stego_bytes(
        &self,
        jpeg_bytes: &[u8],
        ctx: &ProtectionContext,
    ) -> Result<crate::stego::EmbedOutcome<Vec<u8>>> {
        if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
            return Err(Error::Steganography("Not a valid JPEG".to_string()));
        }

        if let Some(tile_size) = ctx.tile_size().filter(|&s| s > 0) {
            return self.apply_dct_stego_bytes_tiled(jpeg_bytes, ctx, tile_size);
        }

        let payload = self.generate_payload(
            &crate::types::PayloadEmissionContext::from_plan_for_context(
                ctx,
                crate::stego::EmbedPath::DctF5,
            ),
            ctx,
        )?;
        Self::embed_dct_payload(jpeg_bytes, &payload, ctx.seed(), ctx.effective_redundancy())
    }

    pub(crate) fn apply_qtable_seed_bytes(&self, jpeg_bytes: &[u8], seed: u64) -> Result<Vec<u8>> {
        if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
            return Err(Error::Steganography("Not a valid JPEG".to_string()));
        }

        carrier_jpeg::embed_seed_hint(jpeg_bytes, seed).map_err(Into::into)
    }

    pub(crate) fn apply_dct_stego_bytes_tiled(
        &self,
        jpeg_bytes: &[u8],
        ctx: &ProtectionContext,
        tile_size: u32,
    ) -> Result<crate::stego::EmbedOutcome<Vec<u8>>> {
        if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
            return Err(Error::Steganography("Not a valid JPEG".to_string()));
        }
        let payload = self.generate_payload(
            &crate::types::PayloadEmissionContext::from_plan_for_context(
                ctx,
                crate::stego::EmbedPath::DctF5Tiled,
            ),
            ctx,
        )?;
        Self::embed_dct_tiled_payload(jpeg_bytes, &payload, ctx.seed(), tile_size)
    }

    pub(crate) fn effective_redundancy_for_plan(
        plan: &crate::types::ResolvedProtectionPlan,
    ) -> usize {
        plan.effective_redundancy()
    }

    #[allow(dead_code)]
    pub(crate) fn lsb_pixels_needed_from_plan(
        plan: &crate::types::ResolvedProtectionPlan,
    ) -> usize {
        let payload_bits = if plan.mac_key().is_some() {
            V3_HMAC_PAYLOAD_BITS
        } else {
            V3_CRC_PAYLOAD_BITS
        };
        carrier_support::legacy_lsb_required_slots(payload_bits)
    }

    pub(crate) fn apply_dct_stego_bytes_from_plan(
        &self,
        jpeg_bytes: &[u8],
        plan: &crate::types::ResolvedProtectionPlan,
        tile_size: Option<u32>,
    ) -> Result<crate::stego::EmbedOutcome<Vec<u8>>> {
        if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
            return Err(Error::Steganography("Not a valid JPEG".to_string()));
        }
        let path = if tile_size.filter(|&size| size > 0).is_some() {
            crate::stego::EmbedPath::DctF5Tiled
        } else {
            crate::stego::EmbedPath::DctF5
        };
        let emission = PayloadEmissionContext::from_plan(plan, path);
        let payload = self.generate_payload_for_plan(&emission, plan)?;
        match tile_size.filter(|&size| size > 0) {
            Some(size) => Self::embed_dct_tiled_payload(jpeg_bytes, &payload, plan.seed(), size),
            None => Self::embed_dct_payload(
                jpeg_bytes,
                &payload,
                plan.seed(),
                Self::effective_redundancy_for_plan(plan),
            ),
        }
    }

    pub(crate) fn apply_lsb_to_image_with_summary_from_plan(
        &self,
        img: &DynamicImage,
        plan: &crate::types::ResolvedProtectionPlan,
        tile_size: Option<u32>,
    ) -> Result<(DynamicImage, Option<crate::stego::EmbedOutcomeSummary>)> {
        let is_tiled = tile_size.filter(|&s| s > 0).is_some();
        let embed_path = if is_tiled {
            crate::stego::EmbedPath::LsbTiled
        } else {
            crate::stego::EmbedPath::Lsb
        };

        let emission = PayloadEmissionContext::from_plan(plan, embed_path);
        let payload = self.generate_payload_for_plan(&emission, plan)?;
        let mut rgba = img.to_rgba8();
        let summary = self.embed_raster_with_seed_fallback(
            &mut rgba,
            &payload,
            plan.seed(),
            Self::effective_redundancy_for_plan(plan),
            tile_size,
        )?;
        Ok((DynamicImage::ImageRgba8(rgba), Some(summary)))
    }

    // V2 mapping is byte-stable for compatibility; full-domain injectivity is assumed, not proven.
    #[allow(dead_code)]
    pub(crate) fn embed_lsb_v2(
        &self,
        img: &RgbaImage,
        payload: &[u8],
        seed: u64,
        redundancy: usize,
    ) -> crate::stego::EmbedOutcome<RgbaImage> {
        let config = match carrier_lsb::LsbConfig::try_new(seed, redundancy) {
            Ok(config) => config,
            Err(_) => {
                return crate::stego::EmbedOutcome::SkippedCapacity {
                    output: img.clone(),
                    payload_bytes: payload.len(),
                    required_capacity: usize::MAX,
                    available_capacity: 0,
                    path: crate::stego::EmbedPath::Lsb,
                };
            }
        };
        match carrier_lsb::embed(img, payload, &config) {
            Ok(report) => Self::outcome_from_report(report, crate::stego::EmbedPath::Lsb),
            Err(_) => crate::stego::EmbedOutcome::SkippedCapacity {
                output: img.clone(),
                payload_bytes: payload.len(),
                required_capacity: usize::MAX,
                available_capacity: 0,
                path: crate::stego::EmbedPath::Lsb,
            },
        }
    }

    pub(crate) fn embed_lsb_v2_in_place(
        &self,
        img: &mut RgbaImage,
        payload: &[u8],
        seed: u64,
        redundancy: usize,
    ) -> Result<crate::stego::InPlaceEmbedReport> {
        let config = carrier_lsb::LsbConfig::try_new(seed, redundancy)?;
        carrier_lsb::embed_in_place(img, payload, &config).map_err(Into::into)
    }

    pub(crate) fn embed_seed_lsb_fallback(img: &mut RgbaImage, seed: u64) {
        carrier_support::seed_fallback_embed(img, seed);
    }

    pub(crate) fn embed_seed_lsb_fallback_pub(img: &mut RgbaImage, seed: u64) {
        Self::embed_seed_lsb_fallback(img, seed);
    }

    // tile_size == 0 leaves the image unchanged; callers route to the non-tiled path.
    pub(crate) fn embed_lsb_tiled_in_place(
        &self,
        img: &mut RgbaImage,
        payload: &[u8],
        master_seed: u64,
        tile_size: u32,
    ) -> Result<crate::stego::InPlaceEmbedReport> {
        let config = crate::stego::TileConfig::try_new(master_seed, tile_size)?;
        carrier_lsb::embed_tiled_in_place(img, payload, &config).map_err(Into::into)
    }

    pub(crate) fn apply_to_image_owned(
        &self,
        img: &DynamicImage,
        ctx: &ProtectionContext,
    ) -> Result<DynamicImage> {
        let (image, _summary) = self.apply_to_image_with_summary(img, ctx)?;
        Ok(image)
    }

    pub(crate) fn apply_to_image_with_summary(
        &self,
        img: &DynamicImage,
        ctx: &ProtectionContext,
    ) -> Result<(DynamicImage, Option<crate::stego::EmbedOutcomeSummary>)> {
        let format = ctx
            .input_format()
            .unwrap_or(crate::types::DEFAULT_OUTPUT_FORMAT);

        let is_tiled = ctx.tile_size().filter(|&s| s > 0).is_some();
        let embed_path = match format {
            crate::types::ImageOutputFormat::Jpeg => {
                if is_tiled {
                    crate::stego::EmbedPath::DctF5Tiled
                } else {
                    crate::stego::EmbedPath::DctF5
                }
            }
            _ => {
                if is_tiled {
                    crate::stego::EmbedPath::LsbTiled
                } else {
                    crate::stego::EmbedPath::Lsb
                }
            }
        };

        let emission = crate::types::PayloadEmissionContext::from_plan_for_context(ctx, embed_path);
        let payload = self.generate_payload(&emission, ctx)?;

        let redundancy = ctx.effective_redundancy();

        match format {
            crate::types::ImageOutputFormat::Jpeg => {
                let jpeg_bytes = crate::util::image::encode_image_with_options(
                    img,
                    Some(crate::types::ImageOutputFormat::Jpeg),
                    ctx.progressive_jpeg(),
                    ctx.jpeg_quality(),
                )?;
                let with_stego = self.apply_dct_stego_bytes(&jpeg_bytes, ctx)?;
                let (output, summary) = with_stego.into_parts();
                Ok((image::load_from_memory(&output)?, Some(summary)))
            }
            _ => {
                let mut rgba = img.to_rgba8();
                let summary = self.embed_raster_with_seed_fallback(
                    &mut rgba,
                    &payload,
                    ctx.seed(),
                    redundancy,
                    ctx.tile_size(),
                )?;
                Ok((DynamicImage::ImageRgba8(rgba), Some(summary)))
            }
        }
    }
}

#[cfg(test)]
mod embed_helper_tests {
    use super::*;

    #[test]
    fn outcome_from_report_maps_embedded_and_skipped() {
        let embedded = crate::stego::EmbedReport {
            embedded: true,
            output: vec![1u8, 2, 3],
            payload_bytes: 3,
            required_capacity: 10,
            available_capacity: 20,
            actual_redundancy: 2,
        };
        let (output, summary) =
            SteganographyProtector::outcome_from_report(embedded, crate::stego::EmbedPath::Lsb)
                .into_parts();
        assert_eq!(output, vec![1u8, 2, 3]);
        assert!(summary.is_embedded());
        assert_eq!(summary.path, crate::stego::EmbedPath::Lsb);
        assert_eq!(summary.payload_bytes, 3);

        let skipped = crate::stego::EmbedReport {
            embedded: false,
            output: vec![9u8],
            payload_bytes: 1,
            required_capacity: 100,
            available_capacity: 5,
            actual_redundancy: 0,
        };
        let (output, summary) =
            SteganographyProtector::outcome_from_report(skipped, crate::stego::EmbedPath::DctF5)
                .into_parts();
        assert_eq!(output, vec![9u8]);
        assert!(!summary.is_embedded());
        assert_eq!(summary.path, crate::stego::EmbedPath::DctF5);
        assert_eq!(summary.required_capacity, 100);
    }

    #[test]
    fn inplace_summary_maps_status_and_path() {
        let report = crate::stego::InPlaceEmbedReport {
            embedded: true,
            payload_bytes: 36,
            required_capacity: 1440,
            available_capacity: 12288,
            actual_redundancy: 1,
        };
        let summary =
            SteganographyProtector::inplace_summary(report, crate::stego::EmbedPath::LsbTiled);
        assert!(summary.is_embedded());
        assert_eq!(summary.path, crate::stego::EmbedPath::LsbTiled);

        let report = crate::stego::InPlaceEmbedReport {
            embedded: false,
            payload_bytes: 36,
            required_capacity: 99999,
            available_capacity: 10,
            actual_redundancy: 0,
        };
        let summary = SteganographyProtector::inplace_summary(report, crate::stego::EmbedPath::Lsb);
        assert!(!summary.is_embedded());
        assert_eq!(summary.path, crate::stego::EmbedPath::Lsb);
    }

    #[test]
    fn raster_helper_embeds_plain_and_tiled_paths() {
        let protector = SteganographyProtector::new();
        let payload = vec![0xA5u8; 36];
        let mut plain = RgbaImage::from_fn(64, 64, |x, y| {
            image::Rgba([
                (x as u8).wrapping_mul(3),
                (y as u8).wrapping_mul(5),
                128,
                255,
            ])
        });
        let summary = protector
            .embed_raster_with_seed_fallback(&mut plain, &payload, 42, 1, None)
            .unwrap();
        assert!(summary.is_embedded());
        assert_eq!(summary.path, crate::stego::EmbedPath::Lsb);

        let mut tiled = RgbaImage::from_fn(64, 64, |x, y| {
            image::Rgba([
                (x as u8).wrapping_mul(3),
                (y as u8).wrapping_mul(5),
                128,
                255,
            ])
        });
        let summary = protector
            .embed_raster_with_seed_fallback(&mut tiled, &payload, 42, 1, Some(32))
            .unwrap();
        assert_eq!(summary.path, crate::stego::EmbedPath::LsbTiled);
    }
}
