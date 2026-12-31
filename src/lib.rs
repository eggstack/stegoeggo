//! Image protection library for embedding rights-reservation metadata and optional steganographic markers.
//!
//! Visible metadata is the primary deterrence channel; steganographic payloads are best-effort redundant evidence.

//! # Quick Start
//!
//! Use [`ProtectionRequest`] with [`RightsNotice`] and [`RightsPolicy`]. The deprecated
//! [`ProtectionContext`] and [`ProtectionLevel`] builders remain as compatibility adapters.
//!
//! ```no_run
//! use stegoeggo::{process_request_bytes, ProtectionRequest, RightsNotice, RightsPolicy};
//!
//! let request = ProtectionRequest::with_hidden_marker(
//!     RightsNotice::new().with_copyright_holder("Example Corp"),
//!     RightsPolicy::ProhibitedAiMlTraining,
//! )
//! .with_seed(42);
//! let input = std::fs::read("image.png").unwrap();
//! let _protected = process_request_bytes(&input, &request).unwrap();
//! ```

//! # Legal Metadata
//!
//! Attach [`LegalMetadata`] through [`ProtectionRequest::with_legal_metadata`] to embed copyright,
//! contact, licensing, usage terms, and AI-training constraints.

//! # Feature Flags
//!
//! All features are off by default.
//!
//! - `async`: Tokio async request wrappers (`process_request_bytes_async*`)
//! - `parallel`: Rayon batch processing (`process_request_bytes_parallel*`)
//! - `signatures`: Ed25519 provenance and detached-manifest signing
//! - `detached-manifest`: Signed sidecar manifest support
//! - `iscc`: ISCC content identifiers
//! - `webp`: Still-lossless WebP carrier facade
//! - `conformance`: Conformance harness binary and manifest parsing
//! - `test-seeds`: Fallback seed guessing during verification
//! - `fuzz`: Bounded JPEG dimension inspection for fuzz harnesses

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "conformance")]
#[cfg_attr(docsrs, doc(cfg(feature = "conformance")))]
pub mod conformance;
pub mod error;
pub mod payload_v3;
pub mod provenance;
/// Resource limits for parser hardening against malformed or adversarial inputs.
pub mod resource_limits;
pub mod traits;
/// Core types: protection levels, configuration, legal metadata, and verification results.
#[allow(deprecated)]
pub mod types;
/// Structured verification report and builder for legal-notice and stego verification.
pub mod verification;

pub(crate) mod protected;
/// Generic steganography carrier APIs for arbitrary payloads.
pub mod stego {
    pub use stegoeggo_stego::error;
    pub use stegoeggo_stego::frame;
    pub use stegoeggo_stego::jpeg;
    pub use stegoeggo_stego::limits;
    pub use stegoeggo_stego::lsb;
    pub use stegoeggo_stego::pixels;
    pub use stegoeggo_stego::prepared;
    pub use stegoeggo_stego::types;
    #[cfg(feature = "webp")]
    pub use stegoeggo_stego::webp;
    pub use stegoeggo_stego::{
        CapacityReport, CarrierLimits, CarrierLimitsBuilder, EmbedOutcome, EmbedOutcomeSummary,
        EmbedPath, EmbedReport, EmbedStatus, InPlaceEmbedReport, JpegUnsupportedReason,
        PixelLayout, PixelView, PixelViewMut, PreparedJpeg, Redundancy, StegoError, StegoResult,
        TileConfig, WebpUnsupportedReason, DEFAULT_TILE_SIZE, MAX_TILED_ORIGINS,
    };
}
pub(crate) mod container_walk;
pub(crate) mod util;
pub(crate) mod webp_container;

pub(crate) mod xmp;

mod pipeline;

#[cfg(feature = "async")]
pub mod async_api;

#[cfg(feature = "signatures")]
#[cfg_attr(docsrs, doc(cfg(feature = "signatures")))]
pub mod signing;

#[cfg(feature = "detached-manifest")]
#[cfg_attr(docsrs, doc(cfg(feature = "detached-manifest")))]
pub mod detached;

pub use error::{Error, Result};
pub use resource_limits::{ResourceLimits, ResourceUsage};
pub use stego::{EmbedOutcomeSummary, EmbedPath, EmbedStatus};
pub use types::{AuthenticationMode, HiddenMarkerMode, ProcessingOptions};
#[allow(deprecated)]
pub use types::{
    DmiValue, EvidenceChannel, EvidenceProfile, EvidenceStrength, ExecutionReport,
    ImageOutputFormat, LegalMetadata, LocalizedText, MetadataUpdatePolicy, NoticeVerification,
    NoticeVerificationBuilder, ProtectionChannels, ProtectionConfig, ProtectionContext,
    ProtectionLevel, ProtectionPreset, ProtectionRequest, ProtectionWarning,
    ResolvedProtectionPlan, RightsNotice, RightsPolicy, RightsSignalKind, VerificationResult,
    VerificationStatus, WarningCategory, WarningSeverity, DEFAULT_OUTPUT_FORMAT,
    PLUS_DATA_MINING_PROPERTY, PLUS_NAMESPACE,
};

pub use traits::Protector;

#[allow(deprecated)]
pub use protected::metadata_trap::MetadataTrapProtector;
pub use protected::metadata_trap::RightsMetadataProtector;
pub use protected::passthrough::PassthroughProtector;
pub use protected::steganography::{SteganographyProtector, StegoPayload};

pub use stego::jpeg::is_progressive_jpeg;

/// Perform bounded JPEG structural inspection for fuzzing, returning only dimensions.
#[cfg(feature = "fuzz")]
pub fn parse_jpeg_for_fuzz(data: &[u8]) -> stego::StegoResult<(u32, u32)> {
    let info = stego::jpeg::inspect(data, 256, 65535)?;
    Ok((info.width, info.height))
}

pub use util::image::{
    compute_image_hash, detect_image_format, encode_image, encode_image_with_options,
    load_image_from_bytes,
};

#[cfg(feature = "iscc")]
#[cfg_attr(docsrs, doc(cfg(feature = "iscc")))]
#[allow(deprecated)]
pub use util::iscc::{
    compute_content_identifiers, compute_content_identifiers_from_bytes,
    compute_content_identifiers_from_bytes_with_metadata,
    compute_content_identifiers_with_metadata, compute_iscc, compute_iscc_from_bytes,
    compute_iscc_from_bytes_with_metadata, compute_iscc_with_metadata, ContentIdentifiers, Iscc,
};
pub use util::seed::generate_random_seed;

#[cfg(feature = "async")]
pub use async_api::{
    process_image_async, process_image_bytes_async, process_image_bytes_with_warnings_async,
    process_request_bytes_async, process_request_bytes_with_report_async,
    process_request_bytes_with_warnings_async, verify_image_bytes_async,
};

#[cfg(all(feature = "async", feature = "parallel"))]
pub use async_api::{
    process_images_bytes_parallel_async, process_images_parallel_async,
    process_request_bytes_parallel_async, process_request_bytes_with_report_parallel_async,
    process_request_bytes_with_warnings_parallel_async,
};

use image::DynamicImage;
use image::GenericImageView;
use std::borrow::Cow;

/// Main pipeline for applying protection to images.
#[non_exhaustive]
pub struct ProtectionPipeline {}

impl Clone for ProtectionPipeline {
    fn clone(&self) -> Self {
        Self::new()
    }
}

impl ProtectionPipeline {
    /// Create a new ProtectionPipeline with default protectors.
    pub fn new() -> Self {
        Self {}
    }

    fn validate_dimensions(img: &DynamicImage, max_dim: Option<u32>) -> Result<()> {
        if let Some(max) = max_dim {
            let (width, height) = img.dimensions();
            if width > max || height > max {
                return Err(Error::ImageDecode(format!(
                    "Image dimensions {}x{} exceed maximum allowed {}",
                    width, height, max
                )));
            }
        }
        Ok(())
    }

    /// Process an image with the specified protection level.
    pub fn process<'a>(
        &'a self,
        img: &'a DynamicImage,
        level: ProtectionLevel,
        ctx: &ProtectionContext,
    ) -> Result<Cow<'a, DynamicImage>> {
        Self::validate_dimensions(img, ctx.max_dimension())?;

        if level == ProtectionLevel::Disabled {
            return Ok(Cow::Borrowed(img));
        }

        Ok(Cow::Owned(process_image_ref(img, level, ctx)?))
    }

    /// Process image bytes with the specified protection level.
    pub fn process_bytes(
        &self,
        img_bytes: &[u8],
        level: ProtectionLevel,
        ctx: &ProtectionContext,
    ) -> Result<Vec<u8>> {
        if level == ProtectionLevel::Disabled {
            return Ok(img_bytes.to_vec());
        }
        process_image_bytes(img_bytes, level, ctx)
    }
}

impl Default for ProtectionPipeline {
    fn default() -> Self {
        Self::new()
    }
}

/// Process an image with the specified protection level.
#[must_use = "the protected image should be saved or used"]
pub fn process_image(
    img: DynamicImage,
    level: ProtectionLevel,
    ctx: &ProtectionContext,
) -> Result<DynamicImage> {
    if level == ProtectionLevel::Disabled {
        return Ok(img);
    }
    process_image_ref(&img, level, ctx)
}

fn process_image_ref(
    img: &DynamicImage,
    level: ProtectionLevel,
    ctx: &ProtectionContext,
) -> Result<DynamicImage> {
    ctx.validate()?;
    ProtectionPipeline::validate_dimensions(img, ctx.max_dimension())?;
    if level == ProtectionLevel::Disabled {
        return Ok(img.clone());
    }
    if matches!(ctx.inject_legal_claims(), Some(false))
        && ctx.legal_metadata().is_some_and(|m| m.has_content())
    {
        return Err(crate::Error::Config(
            "inject_legal_claims(false) with legal metadata is contradictory".to_string(),
        ));
    }
    let request = request_from_legacy(level, ctx);
    let format = ctx
        .output_format()
        .or_else(|| ctx.input_format())
        .unwrap_or(crate::types::DEFAULT_OUTPUT_FORMAT);
    let plan = resolve_request(&request, format)?;
    let steganography = SteganographyProtector::new();

    match plan.channels().hidden_marker {
        HiddenMarkerMode::Disabled => Ok(img.clone()),
        HiddenMarkerMode::SeedOnly => {
            if plan.output_format() == crate::types::ImageOutputFormat::Jpeg {
                let jpeg_bytes = crate::util::image::encode_image_with_options(
                    img,
                    Some(plan.output_format()),
                    plan.processing().progressive_jpeg,
                    plan.processing().jpeg_quality,
                )?;
                let with_seed = steganography.apply_qtable_seed_bytes(&jpeg_bytes, plan.seed())?;
                return image::load_from_memory(&with_seed)
                    .map_err(|e| Error::ImageDecode(e.to_string()));
            }

            let mut rgba = img.to_rgba8();
            SteganographyProtector::embed_seed_lsb_fallback_pub(&mut rgba, plan.seed());
            Ok(DynamicImage::ImageRgba8(rgba))
        }
        HiddenMarkerMode::BestEffort => {
            if plan.output_format() == crate::types::ImageOutputFormat::Jpeg {
                let jpeg_bytes = crate::util::image::encode_image_with_options(
                    img,
                    Some(plan.output_format()),
                    plan.processing().progressive_jpeg,
                    plan.processing().jpeg_quality,
                )?;
                let with_stego =
                    steganography.apply_dct_stego_bytes_from_plan(&jpeg_bytes, &plan, None)?;
                let (output, _) = with_stego.into_parts();
                return image::load_from_memory(&output)
                    .map_err(|e| Error::ImageDecode(e.to_string()));
            }
            let (processed, _summary) =
                steganography.apply_lsb_to_image_with_summary_from_plan(img, &plan, None)?;
            Ok(processed)
        }
        HiddenMarkerMode::Tiled { tile_size } => {
            if plan.output_format() == crate::types::ImageOutputFormat::Jpeg {
                let jpeg_bytes = crate::util::image::encode_image_with_options(
                    img,
                    Some(plan.output_format()),
                    plan.processing().progressive_jpeg,
                    plan.processing().jpeg_quality,
                )?;
                let with_stego = steganography.apply_dct_stego_bytes_from_plan(
                    &jpeg_bytes,
                    &plan,
                    Some(tile_size),
                )?;
                let (output, _) = with_stego.into_parts();
                return image::load_from_memory(&output)
                    .map_err(|e| Error::ImageDecode(e.to_string()));
            }
            let (processed, _summary) = steganography.apply_lsb_to_image_with_summary_from_plan(
                img,
                &plan,
                Some(tile_size),
            )?;
            Ok(processed)
        }
    }
}

/// Process multiple images in parallel with Rayon; returns the first error encountered.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected images should be saved or used"]
pub fn process_images_parallel(
    images: &[DynamicImage],
    level: ProtectionLevel,
    ctx: &ProtectionContext,
) -> Result<Vec<DynamicImage>> {
    use rayon::prelude::*;
    images
        .par_iter()
        .map(|img| process_image(img.clone(), level, ctx))
        .collect()
}

/// Process multiple image byte buffers in parallel with Rayon; returns the first error encountered.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes should be saved or used"]
pub fn process_images_bytes_parallel(
    images: &[Vec<u8>],
    level: ProtectionLevel,
    ctx: &ProtectionContext,
) -> Result<Vec<Vec<u8>>> {
    use rayon::prelude::*;
    images
        .par_iter()
        .map(|img_bytes| process_image_bytes(img_bytes, level, ctx))
        .collect()
}

/// Process multiple image byte buffers in parallel using one shared [`ProtectionRequest`]; returns the first error.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes should be saved or used"]
pub fn process_request_bytes_parallel(
    images: &[Vec<u8>],
    request: &ProtectionRequest,
) -> Result<Vec<Vec<u8>>> {
    use rayon::prelude::*;
    images
        .par_iter()
        .map(|img_bytes| process_request_bytes(img_bytes, request))
        .collect()
}

/// Process multiple image byte buffers in parallel using one shared request, with warnings.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes and warnings should be used"]
pub fn process_request_bytes_with_warnings_parallel(
    images: &[Vec<u8>],
    request: &ProtectionRequest,
) -> Result<Vec<(Vec<u8>, Vec<ProtectionWarning>)>> {
    use rayon::prelude::*;
    images
        .par_iter()
        .map(|img_bytes| process_request_bytes_with_warnings(img_bytes, request))
        .collect()
}

/// Process multiple image byte buffers in parallel using one shared request, with reports.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes and reports should be used"]
pub fn process_request_bytes_with_report_parallel(
    images: &[Vec<u8>],
    request: &ProtectionRequest,
) -> Result<Vec<(Vec<u8>, ExecutionReport)>> {
    use rayon::prelude::*;
    images
        .par_iter()
        .map(|img_bytes| process_request_bytes_with_report(img_bytes, request))
        .collect()
}

/// Resolve a [`ProtectionRequest`] into an immutable execution plan.
pub fn resolve_request(
    request: &ProtectionRequest,
    input_format: ImageOutputFormat,
) -> Result<ResolvedProtectionPlan> {
    protected::resolve::resolve_request(request, input_format)
}

fn request_from_legacy(level: ProtectionLevel, ctx: &ProtectionContext) -> ProtectionRequest {
    let rights_metadata = ctx.effective_metadata_injection();

    let channels = match level {
        ProtectionLevel::Disabled => ProtectionChannels {
            rights_metadata: false,
            hidden_marker: HiddenMarkerMode::Disabled,
            authentication: AuthenticationMode::None,
        },
        ProtectionLevel::Light | ProtectionLevel::Standard => {
            let authentication = if ctx.mac_key().is_some() {
                AuthenticationMode::Hmac
            } else {
                AuthenticationMode::None
            };
            let hidden_marker = match level {
                ProtectionLevel::Light => HiddenMarkerMode::SeedOnly,
                ProtectionLevel::Standard => ctx
                    .tile_size()
                    .filter(|&s| s > 0)
                    .map_or(HiddenMarkerMode::BestEffort, |tile_size| {
                        HiddenMarkerMode::Tiled { tile_size }
                    }),
                ProtectionLevel::Disabled => {
                    debug_assert!(
                        false,
                        "Disabled is handled by the outer match; unreachable here"
                    );
                    HiddenMarkerMode::SeedOnly
                }
            };
            ProtectionChannels {
                rights_metadata,
                hidden_marker,
                authentication,
            }
        }
    };

    let policy = if !rights_metadata {
        RightsPolicy::Unspecified
    } else {
        ctx.dmi_value()
            .map(RightsPolicy::from)
            .unwrap_or_else(|| level.default_policy())
    };

    let mut notice = RightsNotice::default();
    let effective_dmi = if rights_metadata {
        ctx.dmi_value().unwrap_or_else(|| DmiValue::from(policy))
    } else {
        DmiValue::Unspecified
    };
    notice = notice.with_dmi(effective_dmi);
    notice = notice.with_seed(ctx.seed());

    let legal_claims_decision = legal_claims_decision(ctx);

    let output_format = ctx.output_format();
    let mut request = ProtectionRequest::new(notice, policy, channels)
        .with_seed(ctx.seed())
        .with_intensity(ctx.intensity())
        .with_jpeg_quality(ctx.jpeg_quality());

    if let Some(fmt) = output_format {
        request = request.with_output_format(fmt);
    }
    if ctx.progressive_jpeg() {
        request = request.with_progressive_jpeg();
    }
    if legal_claims_decision == LegalClaimsDecision::Include {
        if let Some(meta) = ctx.legal_metadata() {
            request = request.with_legal_metadata(meta.clone());
        }
    }
    if let Some(key) = ctx.mac_key() {
        request = request.with_mac_key(key.to_vec());
    }
    request = request.with_resource_limits(ctx.resource_limits());

    let mut processing = request.processing().clone();
    if let Some(max_dim) = ctx.max_dimension() {
        processing.max_dimension = Some(max_dim);
    }
    processing.metadata_update_policy = ctx.metadata_update_policy();
    if let Some(r) = ctx.stego_redundancy_field() {
        processing.stego_redundancy = Some(r);
    }
    if let Some(hash) = ctx.content_hash() {
        processing.content_hash = Some(hash);
    }
    if let Some(ts) = ctx.timestamp_override() {
        processing.timestamp_override = Some(ts.to_string());
    }
    request = request.with_processing(processing);

    request
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LegalClaimsDecision {
    Include,
    Exclude,
}

fn legal_claims_decision(ctx: &ProtectionContext) -> LegalClaimsDecision {
    match ctx.inject_legal_claims() {
        Some(false) => LegalClaimsDecision::Exclude,
        Some(true) | None => LegalClaimsDecision::Include,
    }
}

/// Process image bytes with the specified protection level, returning a processing error on failure.
#[must_use = "the protected image bytes should be saved or used"]
pub fn process_image_bytes(
    img_bytes: &[u8],
    level: ProtectionLevel,
    ctx: &ProtectionContext,
) -> Result<Vec<u8>> {
    if level == ProtectionLevel::Disabled {
        return Ok(img_bytes.to_vec());
    }
    ctx.validate()?;
    if let Some(meta) = ctx.legal_metadata() {
        meta.validate()?;
    }
    if matches!(ctx.inject_legal_claims(), Some(false))
        && ctx.legal_metadata().is_some_and(|m| m.has_content())
    {
        return Err(crate::Error::Config(
            "inject_legal_claims(false) with legal metadata is contradictory".to_string(),
        ));
    }
    let request = request_from_legacy(level, ctx);
    process_request_bytes(img_bytes, &request)
}

/// Process image bytes and return an optional protection warning, or an error on unknown format or failure.
pub fn process_image_bytes_with_info(
    img_bytes: &[u8],
    level: ProtectionLevel,
    ctx: &ProtectionContext,
) -> Result<(Vec<u8>, Option<ProtectionWarning>)> {
    let (bytes, warnings) = process_image_bytes_with_warnings(img_bytes, level, ctx)?;
    let warning = warnings.into_iter().next();
    Ok((bytes, warning))
}

/// Process image bytes and return all protection warnings.
#[allow(deprecated)]
pub fn process_image_bytes_with_warnings(
    img_bytes: &[u8],
    level: ProtectionLevel,
    ctx: &ProtectionContext,
) -> Result<(Vec<u8>, Vec<ProtectionWarning>)> {
    if level == ProtectionLevel::Disabled {
        return Ok((img_bytes.to_vec(), Vec::new()));
    }

    ctx.validate()?;
    if let Some(meta) = ctx.legal_metadata() {
        meta.validate()?;
    }
    if matches!(ctx.inject_legal_claims(), Some(false))
        && ctx.legal_metadata().is_some_and(|m| m.has_content())
    {
        return Err(crate::Error::Config(
            "inject_legal_claims(false) with legal metadata is contradictory".to_string(),
        ));
    }

    let request = request_from_legacy(level, ctx);
    let (bytes, canonical_warnings) = process_request_bytes_with_warnings(img_bytes, &request)?;

    let mut compat = Vec::new();
    if ctx.mac_key().is_none()
        && matches!(
            ctx.evidence_profile(),
            EvidenceProfile::AuthenticatedProvenance | EvidenceProfile::Maximal
        )
    {
        compat.push(ProtectionWarning::MissingMacKey);
    }
    if ImageOutputFormat::is_jpeg(&bytes) {
        compat.push(ProtectionWarning::JpegReencodeFragile);
    }

    let mut warnings = Vec::with_capacity(compat.len() + canonical_warnings.len());
    for w in compat.into_iter().chain(canonical_warnings) {
        if !warnings.contains(&w) {
            warnings.push(w);
        }
    }

    Ok((bytes, warnings))
}

#[inline]
fn execute_request_bytes(
    img_bytes: &[u8],
    request: &ProtectionRequest,
) -> Result<(
    ResolvedProtectionPlan,
    pipeline::PipelineResult,
    crate::resource_limits::OperationObserver,
)> {
    request
        .resource_limits()
        .cloned()
        .unwrap_or_default()
        .check_input_size(img_bytes.len())?;
    let input_format = ImageOutputFormat::from_magic_bytes(img_bytes)
        .ok_or_else(|| Error::InvalidFormat("Unrecognized image format".to_string()))?;
    let plan = resolve_request(request, input_format)?;
    if let Some(meta) = plan.legal_metadata() {
        meta.validate()?;
    }
    let mut budget =
        crate::resource_limits::OperationObserver::new(plan.resource_limits(), img_bytes.len());
    let result = pipeline::process_plan_bytes(img_bytes, &plan, &mut budget)?;
    Ok((plan, result, budget))
}

/// Process image bytes using a [`ProtectionRequest`].
pub fn process_request_bytes(img_bytes: &[u8], request: &ProtectionRequest) -> Result<Vec<u8>> {
    let (_, result, _) = execute_request_bytes(img_bytes, request)?;
    Ok(result.bytes)
}

/// Process image bytes using a [`ProtectionRequest`], returning warnings.
pub fn process_request_bytes_with_warnings(
    img_bytes: &[u8],
    request: &ProtectionRequest,
) -> Result<(Vec<u8>, Vec<ProtectionWarning>)> {
    let (plan, pipeline_result, _) = execute_request_bytes(img_bytes, request)?;
    let mut all_warnings = plan.warnings().to_vec();

    if let Some(ref summary) = pipeline_result.embed_summary {
        let runtime = pipeline::warnings_from_embed_outcome(summary);
        for w in runtime {
            if !all_warnings.contains(&w) {
                all_warnings.push(w);
            }
        }
    }

    Ok((pipeline_result.bytes, all_warnings))
}

/// Process image bytes using a [`ProtectionRequest`], returning an execution report.
pub fn process_request_bytes_with_report(
    img_bytes: &[u8],
    request: &ProtectionRequest,
) -> Result<(Vec<u8>, ExecutionReport)> {
    let (plan, pipeline_result, mut budget) = execute_request_bytes(img_bytes, request)?;
    let mut warnings = plan.warnings().to_vec();
    let output_format = plan.output_format();
    let format_transcoded = plan.input_format() != output_format;

    let result = pipeline_result.bytes;

    let stego_attempted = plan.channels().has_stego();

    let (stego_succeeded, embed_summary) = if stego_attempted {
        match pipeline_result.embed_summary {
            Some(summary) => {
                let runtime = pipeline::warnings_from_embed_outcome(&summary);
                for w in runtime {
                    if !warnings.contains(&w) {
                        warnings.push(w);
                    }
                }
                let succeeded = summary.is_embedded();
                (succeeded, Some(summary))
            }
            None => (false, None),
        }
    } else {
        (false, None)
    };

    let metadata_injected = if plan.channels().rights_metadata {
        protected::metadata_trap::RightsMetadataProtector::new()
            .has_stego_owned_metadata(&result, output_format)
    } else {
        false
    };

    budget.observe_alloc(result.len());
    let resource_usage = budget.finish(result.len());

    let report = ExecutionReport {
        effective_policy: plan.effective_policy(),
        effective_dmi: plan.effective_dmi(),
        metadata_injected,
        stego_attempted,
        stego_succeeded,
        format_transcoded,
        warnings,
        resource_usage: Some(resource_usage),
        embed_summary,
    };

    Ok((result, report))
}

/// Verify that image bytes contain a protection payload whose integrity can be proved.
pub fn verify_image_bytes(img_bytes: &[u8], mac_key: &[u8]) -> VerificationStatus {
    let facts = crate::verification::canonical::verify_canonical(img_bytes, mac_key);
    crate::verification::canonical::project_status_from_canonical(&facts)
}

/// Verify protection with custom resource limits.
pub fn verify_image_bytes_with_limits(
    img_bytes: &[u8],
    mac_key: &[u8],
    limits: &ResourceLimits,
) -> VerificationStatus {
    let facts =
        crate::verification::canonical::verify_canonical_with_limits(img_bytes, mac_key, limits);
    crate::verification::canonical::project_status_from_canonical(&facts)
}

/// Verify protection with detailed results.
pub fn verify_image_bytes_detailed(img_bytes: &[u8], mac_key: &[u8]) -> VerificationResult {
    let facts = crate::verification::canonical::verify_canonical(img_bytes, mac_key);
    crate::verification::canonical::project_result_from_canonical(&facts)
}

/// Verify protection with detailed results and custom resource limits.
pub fn verify_image_bytes_detailed_with_limits(
    img_bytes: &[u8],
    mac_key: &[u8],
    limits: &ResourceLimits,
) -> VerificationResult {
    let facts =
        crate::verification::canonical::verify_canonical_with_limits(img_bytes, mac_key, limits);
    crate::verification::canonical::project_result_from_canonical(&facts)
}

/// Verify legal-notice metadata and steganographic status in a protected image.
pub fn verify_legal_notice(img_bytes: &[u8], mac_key: &[u8]) -> NoticeVerification {
    let facts = crate::verification::canonical::verify_canonical(img_bytes, mac_key);
    crate::verification::canonical::project_notice_from_canonical(&facts)
}

/// Verify legal-notice metadata with custom resource limits.
pub fn verify_legal_notice_with_limits(
    img_bytes: &[u8],
    mac_key: &[u8],
    limits: &ResourceLimits,
) -> NoticeVerification {
    let facts =
        crate::verification::canonical::verify_canonical_with_limits(img_bytes, mac_key, limits);
    crate::verification::canonical::project_notice_from_canonical(&facts)
}

/// Verify image bytes and return the canonical structured verification report.
pub fn verify_image_bytes_report(
    img_bytes: &[u8],
    mac_key: &[u8],
) -> crate::verification::VerificationReport {
    let facts = crate::verification::canonical::verify_canonical(img_bytes, mac_key);
    crate::verification::canonical::project_report_from_canonical(&facts)
}

/// Verify image bytes with custom resource limits, returning the canonical report.
pub fn verify_image_bytes_report_with_limits(
    img_bytes: &[u8],
    mac_key: &[u8],
    limits: &ResourceLimits,
) -> crate::verification::VerificationReport {
    let facts =
        crate::verification::canonical::verify_canonical_with_limits(img_bytes, mac_key, limits);
    crate::verification::canonical::project_report_from_canonical(&facts)
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_disabled() {
        let pipeline = ProtectionPipeline::new();
        let img = DynamicImage::new_rgb8(10, 10);

        let result = pipeline.process(
            &img,
            ProtectionLevel::Disabled,
            &ProtectionContext::default().with_seed(42),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_pipeline_all_levels() {
        let pipeline = ProtectionPipeline::new();
        let img = DynamicImage::new_rgb8(10, 10);

        for level in &[
            ProtectionLevel::Disabled,
            ProtectionLevel::Light,
            ProtectionLevel::Standard,
        ] {
            let result =
                pipeline.process(&img, *level, &ProtectionContext::default().with_seed(42));
            assert!(result.is_ok(), "Failed for level: {:?}", level);
        }
    }

    #[test]
    fn test_process_image_bytes() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(10, 10);
        let mut buffer = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut buffer);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 10, 10, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let result = process_image_bytes(
            &buffer,
            ProtectionLevel::Standard,
            &ProtectionContext::default().with_seed(42),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn disabled_process_image_bytes_is_byte_for_byte_noop() {
        let input = b"not an image";
        let ctx = ProtectionContext::default().with_seed(42);

        let result = process_image_bytes(input, ProtectionLevel::Disabled, &ctx).unwrap();

        assert_eq!(result, input);
    }

    #[test]
    fn disabled_process_image_bytes_with_warnings_is_byte_for_byte_noop() {
        let input = b"not an image";
        let ctx = ProtectionContext::default()
            .with_seed(42)
            .with_metadata_injection(false);

        let (result, warnings) =
            process_image_bytes_with_warnings(input, ProtectionLevel::Disabled, &ctx).unwrap();

        assert_eq!(result, input);
        assert!(warnings.is_empty());
    }

    #[test]
    fn test_end_to_end_protection_verification() {
        let pipeline = ProtectionPipeline::new();
        let img = DynamicImage::new_rgb8(64, 64);

        let ctx = ProtectionContext::default()
            .with_seed(42)
            .with_intensity(0.5);

        let protected = pipeline
            .process(&img, ProtectionLevel::Standard, &ctx)
            .unwrap();

        let stego = SteganographyProtector::new();
        let verified = stego.verify_payload(&protected);

        assert!(verified, "Payload should be verified after protection");
    }

    #[test]
    fn test_process_bytes_and_verify() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(32, 32);
        let mut input_bytes = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut input_bytes);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 32, 32, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let ctx = ProtectionContext::default()
            .with_seed(12345)
            .with_intensity(0.7);

        let protected_bytes =
            process_image_bytes(&input_bytes, ProtectionLevel::Standard, &ctx).unwrap();

        assert!(!protected_bytes.is_empty());
        assert!(
            protected_bytes.len() != input_bytes.len() || ctx.intensity() == 0.0,
            "Protected bytes should differ from input at intensity {}",
            ctx.intensity()
        );
    }

    #[test]
    fn test_different_seeds_different_output() {
        let pipeline = ProtectionPipeline::new();
        let img = DynamicImage::new_rgb8(32, 32);

        let ctx1 = ProtectionContext::default().with_seed(42);
        let ctx2 = ProtectionContext::default().with_seed(99);

        let result1 = pipeline
            .process(&img, ProtectionLevel::Standard, &ctx1)
            .unwrap();
        let result2 = pipeline
            .process(&img, ProtectionLevel::Standard, &ctx2)
            .unwrap();

        let rgba1 = result1.to_rgba8();
        let rgba2 = result2.to_rgba8();

        assert_ne!(
            rgba1.as_raw(),
            rgba2.as_raw(),
            "Different seeds should produce different output"
        );
    }

    #[cfg(feature = "parallel")]
    #[test]
    fn test_parallel_processing() {
        let images: Vec<DynamicImage> = (0..4).map(|_| DynamicImage::new_rgb8(16, 16)).collect();

        let ctx = ProtectionContext::default().with_seed(42);

        let results = process_images_parallel(&images, ProtectionLevel::Standard, &ctx).unwrap();

        assert_eq!(results.len(), 4);
    }

    #[test]
    fn test_metadata_extraction() {
        let img = DynamicImage::new_rgb8(32, 32);

        let ctx = ProtectionContext::default()
            .with_seed(42)
            .with_format(ImageOutputFormat::Png);

        let metadata_protector = RightsMetadataProtector::new();
        let encoded = crate::util::image::encode_image(&img, image::ImageFormat::Png).unwrap();

        let protected_bytes = metadata_protector.apply_bytes(&encoded, &ctx).unwrap();

        let seed = RightsMetadataProtector::extract_seed_from_image(&protected_bytes);

        assert!(
            seed.is_some(),
            "Seed should be extractable from protected image"
        );
    }

    #[test]
    fn test_intensity_zero_no_change() {
        let pipeline = ProtectionPipeline::new();
        let img = DynamicImage::new_rgb8(16, 16);

        let ctx = ProtectionContext::default()
            .with_seed(42)
            .with_intensity(0.0);

        let result = pipeline
            .process(&img, ProtectionLevel::Disabled, &ctx)
            .unwrap();

        let original_bytes = img.to_rgba8();
        let result_bytes = result.to_rgba8();

        assert_eq!(original_bytes.as_raw(), result_bytes.as_raw());
    }

    #[test]
    fn test_max_dimension_validation() {
        let pipeline = ProtectionPipeline::new();
        let img = DynamicImage::new_rgb8(1000, 1000);

        let ctx = ProtectionContext::default()
            .with_seed(42)
            .with_max_dimension(512);

        let result = pipeline.process(&img, ProtectionLevel::Standard, &ctx);

        assert!(
            result.is_err(),
            "Should fail when image exceeds max dimension"
        );
    }

    #[test]
    fn test_max_dimension_validation_process_bytes() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(1000, 1000);
        let mut buffer = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut buffer);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 1000, 1000, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let ctx = ProtectionContext::default()
            .with_seed(42)
            .with_max_dimension(512);

        let result = process_image_bytes(&buffer, ProtectionLevel::Standard, &ctx);

        assert!(
            result.is_err(),
            "Should fail when image exceeds max dimension via process_bytes"
        );
    }

    #[test]
    fn pipeline_process_bytes_preserves_detected_jpeg_format() {
        let pipeline = ProtectionPipeline::new();
        let img = DynamicImage::new_rgb8(64, 64);
        let jpeg_bytes = crate::util::image::encode_image(&img, image::ImageFormat::Jpeg).unwrap();

        let ctx = ProtectionContext::new(0.5, 42);
        let protected = pipeline
            .process_bytes(&jpeg_bytes, ProtectionLevel::Standard, &ctx)
            .unwrap();

        assert!(
            protected.starts_with(&[0xFF, 0xD8, 0xFF]),
            "direct byte pipeline should preserve detected JPEG output format"
        );
    }

    #[test]
    fn light_process_bytes_validates_max_dimension() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(1000, 1000);
        let mut buffer = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut buffer);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 1000, 1000, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let ctx = ProtectionContext::default()
            .with_seed(42)
            .with_max_dimension(512);
        let result = process_image_bytes(&buffer, ProtectionLevel::Light, &ctx);

        assert!(
            result.is_err(),
            "Light byte processing should enforce max_dimension"
        );
    }

    #[test]
    fn light_process_bytes_can_convert_png_to_jpeg() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(64, 64);
        let mut png_bytes = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 64, 64, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let ctx = ProtectionContext::new(0.5, 42).with_format(ImageOutputFormat::Jpeg);
        let protected = process_image_bytes(&png_bytes, ProtectionLevel::Light, &ctx).unwrap();

        assert!(
            protected.starts_with(&[0xFF, 0xD8, 0xFF]),
            "Light byte processing should convert PNG input to requested JPEG output"
        );
    }

    #[test]
    fn process_request_metadata_only_png() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(64, 64);
        let mut png_bytes = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 64, 64, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let notice = RightsNotice::default();
        let request = ProtectionRequest::metadata_only(notice, RightsPolicy::Unspecified);
        let result = process_request_bytes(&png_bytes, &request);
        assert!(
            result.is_ok(),
            "Metadata-only PNG processing should succeed"
        );

        let output = result.unwrap();
        assert!(
            output.starts_with(&[0x89, 0x50, 0x4E, 0x47]),
            "Output should be PNG"
        );
    }

    #[test]
    fn process_request_metadata_only_jpeg() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(64, 64);
        let mut jpeg_bytes = Vec::new();
        {
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_bytes, 90);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 64, 64, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let notice = RightsNotice::default();
        let request = ProtectionRequest::metadata_only(notice, RightsPolicy::Unspecified);
        let result = process_request_bytes(&jpeg_bytes, &request);
        assert!(
            result.is_ok(),
            "Metadata-only JPEG processing should succeed"
        );

        let output = result.unwrap();
        assert!(
            output.starts_with(&[0xFF, 0xD8, 0xFF]),
            "Output should be JPEG"
        );
    }

    #[test]
    fn process_request_rejects_hmac_without_key() {
        let notice = RightsNotice::default();
        let request = ProtectionRequest::new(
            notice,
            RightsPolicy::ProhibitedAiMlTraining,
            ProtectionChannels::authenticated(),
        );
        let input_format = ImageOutputFormat::Png;
        let result = resolve_request(&request, input_format);
        assert!(result.is_err(), "HMAC without key should fail resolution");
    }

    #[test]
    fn process_request_rejects_hmac_with_disabled_marker() {
        let notice = RightsNotice::default();
        let request = ProtectionRequest::new(
            notice,
            RightsPolicy::ProhibitedAiMlTraining,
            ProtectionChannels {
                rights_metadata: true,
                hidden_marker: HiddenMarkerMode::Disabled,
                authentication: AuthenticationMode::Hmac,
            },
        )
        .with_mac_key(b"test-key".to_vec());

        let input_format = ImageOutputFormat::Png;
        let result = resolve_request(&request, input_format);
        assert!(result.is_err(), "HMAC with disabled marker should fail");
    }

    #[test]
    fn process_request_preserves_png_format() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(32, 32);
        let mut png_bytes = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 32, 32, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let notice = RightsNotice::default();
        let request = ProtectionRequest::metadata_only(notice, RightsPolicy::Unspecified);
        let output = process_request_bytes(&png_bytes, &request).unwrap();
        assert!(output.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
        assert!(output.len() >= png_bytes.len());
    }

    #[test]
    fn preset_legal_notice_is_metadata_only() {
        let preset = ProtectionPreset::LegalNotice;
        let channels = preset.to_channels();
        assert!(!channels.has_stego());
        assert!(channels.rights_metadata);
        assert!(!preset.requires_mac_key());
    }

    #[test]
    fn preset_legal_notice_with_stego_has_marker() {
        let preset = ProtectionPreset::LegalNoticeWithStego;
        let channels = preset.to_channels();
        assert!(channels.has_stego());
        assert!(channels.rights_metadata);
        assert!(!preset.requires_mac_key());
    }

    #[test]
    fn preset_authenticated_requires_mac() {
        let preset = ProtectionPreset::AuthenticatedProvenance;
        assert!(preset.requires_mac_key());
        let channels = preset.to_channels();
        assert!(channels.has_stego());
        assert!(matches!(channels.authentication, AuthenticationMode::Hmac));
    }

    #[test]
    fn preset_maximal_requires_mac() {
        let preset = ProtectionPreset::Maximal;
        assert!(preset.requires_mac_key());
        let channels = preset.to_channels();
        assert!(channels.has_stego());
        assert!(matches!(channels.authentication, AuthenticationMode::Hmac));
    }

    #[test]
    fn from_preset_sets_channels() {
        let notice = RightsNotice::default();
        let req = ProtectionRequest::from_preset(
            ProtectionPreset::LegalNotice,
            notice,
            RightsPolicy::ProhibitedAiMlTraining,
        );
        assert!(!req.channels().has_stego());
        assert!(req.channels().rights_metadata);
    }

    #[test]
    fn process_request_with_report_metadata_only() {
        use image::ImageEncoder;

        let img = DynamicImage::new_rgb8(32, 32);
        let mut png_bytes = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            let rgb = img.to_rgb8();
            encoder
                .write_image(&rgb, 32, 32, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let notice = RightsNotice::default();
        let request =
            ProtectionRequest::metadata_only(notice, RightsPolicy::ProhibitedAiMlTraining);
        let (output, report) = process_request_bytes_with_report(&png_bytes, &request).unwrap();

        assert!(report.metadata_injected);
        assert!(!report.stego_attempted);
        assert!(!report.format_transcoded);
        assert!(report.effective_dmi.is_some());
        assert!(output.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
    }

    #[test]
    fn rights_policy_dmi_roundtrip() {
        let policies = [
            RightsPolicy::Unspecified,
            RightsPolicy::Allowed,
            RightsPolicy::ProhibitedAiMlTraining,
            RightsPolicy::ProhibitedGenerativeAiTraining,
            RightsPolicy::ProhibitedExceptSearchIndexing,
            RightsPolicy::ProhibitedAllDataMining,
            RightsPolicy::ProhibitedSeeConstraints,
        ];
        for policy in &policies {
            let dmi = DmiValue::from(*policy);
            let back = RightsPolicy::from_dmi_value(dmi);
            assert_eq!(&back, policy, "Roundtrip failed for {:?}", policy);
        }
    }

    #[test]
    fn rights_policy_to_dmi_unspecified_is_none() {
        assert!(RightsPolicy::Unspecified.to_dmi_value().is_none());
    }

    #[test]
    fn rights_policy_to_dmi_allowed_is_some() {
        assert_eq!(
            RightsPolicy::Allowed.to_dmi_value(),
            Some(DmiValue::Allowed)
        );
    }

    #[test]
    fn protection_level_to_request_disabled() {
        let notice = RightsNotice::default();
        let req = ProtectionLevel::Disabled.to_request(notice, RightsPolicy::Unspecified);
        assert!(!req.channels().rights_metadata);
        assert!(!req.channels().has_stego());
    }

    #[test]
    fn protection_level_to_request_light() {
        let notice = RightsNotice::default();
        let req = ProtectionLevel::Light.to_request(notice, RightsPolicy::ProhibitedAiMlTraining);
        assert!(req.channels().rights_metadata);
        assert!(req.channels().has_stego());
    }

    #[test]
    fn protection_level_to_request_standard() {
        let notice = RightsNotice::default();
        let req = ProtectionLevel::Standard.to_request(notice, RightsPolicy::Allowed);
        assert!(req.channels().rights_metadata);
        assert!(req.channels().has_stego());
    }

    #[test]
    fn request_from_legacy_light_default_policy_is_unspecified() {
        let ctx = ProtectionContext::new(0.5, 42);
        let request = request_from_legacy(ProtectionLevel::Light, &ctx);
        assert_eq!(request.policy(), RightsPolicy::Unspecified);
        assert!(matches!(
            request.channels().hidden_marker,
            HiddenMarkerMode::SeedOnly
        ));
    }

    #[test]
    fn request_from_legacy_light_with_tile_size_is_seed_only() {
        let ctx = ProtectionContext::new(0.5, 42).with_tile_size(64);
        let request = request_from_legacy(ProtectionLevel::Light, &ctx);
        assert!(matches!(
            request.channels().hidden_marker,
            HiddenMarkerMode::SeedOnly
        ));
    }

    #[test]
    fn request_from_legacy_standard_with_tile_size_is_tiled() {
        let ctx = ProtectionContext::new(0.5, 42).with_tile_size(64);
        let request = request_from_legacy(ProtectionLevel::Standard, &ctx);
        assert!(matches!(
            request.channels().hidden_marker,
            HiddenMarkerMode::Tiled { tile_size: 64 }
        ));
    }

    #[test]
    #[allow(deprecated)]
    fn request_from_legacy_explicit_dmi_overrides_default() {
        let ctx = ProtectionContext::new(0.5, 42).with_dmi(DmiValue::Allowed);
        let request = request_from_legacy(ProtectionLevel::Light, &ctx);
        assert_eq!(request.policy(), RightsPolicy::Allowed);
        assert_eq!(request.notice().dmi(), Some(DmiValue::Allowed));
    }

    #[test]
    fn request_from_legacy_explicit_redundancy_preserved() {
        let ctx = ProtectionContext::new(0.5, 42).with_stego_redundancy(7);
        let request = request_from_legacy(ProtectionLevel::Standard, &ctx);
        let plan = resolve_request(&request, ImageOutputFormat::Png).unwrap();
        assert_eq!(plan.effective_redundancy(), 7);
    }

    #[test]
    fn request_from_legacy_content_hash_preserved() {
        let hash = [0xDE, 0xAD, 0xBE, 0xEF];
        let ctx = ProtectionContext::new(0.5, 42).with_content_hash(hash);
        let request = request_from_legacy(ProtectionLevel::Standard, &ctx);
        assert_eq!(request.processing().content_hash, Some(hash));
        let plan = resolve_request(&request, ImageOutputFormat::Png).unwrap();
        assert_eq!(plan.processing().content_hash, Some(hash));
    }

    #[test]
    fn request_from_legacy_timestamp_override_preserved() {
        let timestamp = "2025-06-15T10:00:00Z";
        let ctx = ProtectionContext::new(0.5, 42)
            .with_legal_metadata(LegalMetadata::new().with_copyright_holder("Owner"))
            .with_timestamp_override(timestamp);
        let request = request_from_legacy(ProtectionLevel::Standard, &ctx);
        assert_eq!(request.timestamp_override(), Some(timestamp));
        let plan = resolve_request(&request, ImageOutputFormat::Png).unwrap();
        assert_eq!(plan.effective_notice().notice_applied_at(), Some(timestamp));
    }

    #[test]
    fn request_from_legacy_legal_claims_none_auto_includes_supplied_metadata() {
        let ctx = ProtectionContext::new(0.5, 42)
            .with_legal_metadata(LegalMetadata::new().with_copyright_holder("Owner"));
        let request = request_from_legacy(ProtectionLevel::Standard, &ctx);
        let plan = resolve_request(&request, ImageOutputFormat::Png).unwrap();
        assert_eq!(plan.effective_notice().copyright_holder(), Some("Owner"));
        assert!(plan.legal_metadata().is_some());
    }

    #[test]
    #[allow(deprecated)]
    fn request_from_legacy_legal_claims_false_excludes_claims() {
        let ctx = ProtectionContext::new(0.5, 42)
            .with_legal_metadata(LegalMetadata::new().with_copyright_holder("Owner"))
            .with_legal_claims(false);
        let request = request_from_legacy(ProtectionLevel::Standard, &ctx);
        let plan = resolve_request(&request, ImageOutputFormat::Png).unwrap();
        assert_eq!(plan.effective_notice().copyright_holder(), None);
        assert!(plan.legal_metadata().is_none());
    }

    #[test]
    fn request_from_legacy_resource_limits_preserved() {
        let limits = ResourceLimits::builder()
            .max_payload_bytes(111)
            .max_tile_extraction_origins(3)
            .build();
        let ctx = ProtectionContext::new(0.5, 42).with_resource_limits(limits.clone());
        let request = request_from_legacy(ProtectionLevel::Standard, &ctx);
        let request_limits = request
            .resource_limits()
            .expect("legacy limits should be present");
        assert_eq!(
            request_limits.max_payload_bytes(),
            limits.max_payload_bytes()
        );
        assert_eq!(
            request_limits.max_tile_extraction_origins(),
            limits.max_tile_extraction_origins()
        );
        let plan = resolve_request(&request, ImageOutputFormat::Png).unwrap();
        assert_eq!(plan.resource_limits().max_payload_bytes(), 111);
        assert_eq!(plan.resource_limits().max_tile_extraction_origins(), 3);
    }

    #[test]
    fn preset_to_channels_metadata_only() {
        let channels = ProtectionPreset::LegalNotice.to_channels();
        assert!(!channels.has_stego());
        assert!(channels.rights_metadata);
    }

    #[test]
    fn preset_to_channels_with_stego() {
        let channels = ProtectionPreset::LegalNoticeWithStego.to_channels();
        assert!(channels.has_stego());
    }

    #[test]
    fn preset_to_channels_authenticated() {
        let channels = ProtectionPreset::AuthenticatedProvenance.to_channels();
        assert!(channels.has_stego());
        assert!(matches!(channels.authentication, AuthenticationMode::Hmac));
    }

    fn plan078_textured_png_bytes(size: u32) -> Vec<u8> {
        use image::ImageEncoder;
        let img = image::DynamicImage::new_rgb8(size, size);
        let mut buffer = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut buffer);
        let rgb = img.to_rgb8();
        encoder
            .write_image(&rgb, size, size, image::ExtendedColorType::Rgb8)
            .unwrap();
        buffer
    }

    fn plan078_hidden_marker_request() -> ProtectionRequest {
        let notice = RightsNotice::new().with_copyright_holder("Plan 078");
        ProtectionRequest::with_hidden_marker(notice, RightsPolicy::ProhibitedAiMlTraining)
            .with_seed(42)
            .with_intensity(0.5)
    }

    #[test]
    fn plan078_png_marker_performs_single_pixel_decode() {
        let png_bytes = plan078_textured_png_bytes(128);
        crate::util::image::reset_load_decode_count();
        let output = process_request_bytes(&png_bytes, &plan078_hidden_marker_request());
        assert!(output.is_ok());
        assert_eq!(crate::util::image::load_decode_count(), 1);
    }

    #[test]
    fn plan078_metadata_only_png_performs_no_pixel_decode() {
        let png_bytes = plan078_textured_png_bytes(128);
        let notice = RightsNotice::new().with_copyright_holder("Plan 078");
        let request =
            ProtectionRequest::metadata_only(notice, RightsPolicy::ProhibitedAiMlTraining);
        crate::util::image::reset_load_decode_count();
        let output = process_request_bytes(&png_bytes, &request);
        assert!(output.is_ok());
        assert_eq!(crate::util::image::load_decode_count(), 0);
    }

    #[test]
    fn plan078_tiled_png_request_verifies_with_single_decode() {
        let png_bytes = plan078_textured_png_bytes(256);
        let notice = RightsNotice::new().with_copyright_holder("Plan 078");
        let channels = ProtectionChannels {
            rights_metadata: true,
            hidden_marker: HiddenMarkerMode::Tiled { tile_size: 64 },
            authentication: AuthenticationMode::None,
        };
        let request =
            ProtectionRequest::new(notice, RightsPolicy::ProhibitedAiMlTraining, channels)
                .with_seed(42)
                .with_intensity(0.5);
        crate::util::image::reset_load_decode_count();
        let output = process_request_bytes(&png_bytes, &request);
        assert!(output.is_ok());
        let protected = output.unwrap();
        assert_eq!(crate::util::image::load_decode_count(), 1);
        assert_eq!(
            verify_image_bytes(&protected, &[]),
            VerificationStatus::Verified
        );
    }

    #[test]
    fn plan078_malformed_input_still_fails_closed() {
        let garbage = b"not an image at all";
        crate::util::image::reset_load_decode_count();
        assert!(process_request_bytes(garbage, &plan078_hidden_marker_request()).is_err());
        let notice = RightsNotice::new().with_copyright_holder("Plan 078");
        let request =
            ProtectionRequest::metadata_only(notice, RightsPolicy::ProhibitedAiMlTraining);
        assert!(process_request_bytes(garbage, &request).is_err());
    }
}
