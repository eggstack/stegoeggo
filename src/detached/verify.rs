use sha2::{Digest, Sha256};

use crate::detached::manifest::{DetachedManifest, SignatureRecord};
use crate::payload_v3::{AuthAlgorithm, V3_CORE_SIZE, V3_MAGIC, V3_PAYLOAD_VERSION};
use crate::resource_limits::ResourceLimits;
use crate::verification::report::{
    BindingVerification, FieldSource, SignatureVerification, TrustEvaluation, VerificationReport,
};
use crate::verification::VerificationReportBuilder;

/// Callback deciding whether a key identifier is trusted.
pub type TrustCallbackFn = dyn Fn(&[u8]) -> bool + Send + Sync;

/// Caller-owned verifying key that binds a key ID to exact Ed25519 public key bytes.
#[cfg(feature = "signatures")]
#[derive(Clone)]
pub struct TrustedVerifyingKey {
    /// Key identifier used to match signature records.
    pub key_id: Vec<u8>,
    /// Caller-owned Ed25519 verifying key.
    pub key: crate::signing::VerifyingKey,
}

#[cfg(feature = "signatures")]
impl std::fmt::Debug for TrustedVerifyingKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrustedVerifyingKey")
            .field("key_id", &hex::encode(&self.key_id))
            .finish_non_exhaustive()
    }
}

/// Caller-owned trust policy for detached manifest signatures.
pub enum TrustPolicy {
    /// Never trust any key; signature validity is still reported.
    TrustNone,
    /// Trust an exact set of key identifiers only; does not bind key material.
    TrustKeys(Vec<Vec<u8>>),
    /// Trust keys for which the callback returns `true`.
    TrustCallback(Box<TrustCallbackFn>),
}

impl std::fmt::Debug for TrustPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrustPolicy::TrustNone => write!(f, "TrustNone"),
            TrustPolicy::TrustKeys(keys) => f.debug_tuple("TrustKeys").field(keys).finish(),
            TrustPolicy::TrustCallback(_) => write!(f, "TrustCallback(<function>)"),
        }
    }
}

/// Options for detached verification with caller-owned key support.
#[derive(Debug, Default)]
pub struct DetachedVerificationOptions<'a> {
    /// Trust policy; `None` uses [`TrustPolicy::TrustNone`].
    pub trust_policy: Option<&'a TrustPolicy>,
    /// Caller-owned verifying keys that bind key IDs to exact public key bytes.
    #[cfg(feature = "signatures")]
    pub caller_verifying_keys: &'a [TrustedVerifyingKey],
    /// Optional HMAC key for embedded payload verification.
    pub payload_mac_key: Option<&'a [u8]>,
    /// Optional resource limits.
    pub limits: Option<&'a ResourceLimits>,
}

/// Status of the embedded payload reference declared by a manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedReferenceStatus {
    /// The manifest does not declare an embedded reference.
    NotProvided,
    /// No stego payload found; only detached evidence remains.
    Stripped,
    /// Found payload version differs from the declared version.
    VersionMismatch,
    /// Found payload digest differs from the declared digest.
    DigestMismatch,
    /// Found payload is malformed, corrupted, or failed authentication.
    Malformed,
    /// The manifest declares a reference and a valid stego payload was found in the image.
    #[deprecated(note = "use PresentValid")]
    Present,
    /// The manifest declares a reference and a valid stego payload was found in the image.
    PresentValid,
    /// The manifest declares an HMAC-protected reference but no MAC key is available.
    AuthenticationKeyMissing,
    /// The manifest declares an HMAC-protected reference and verification failed.
    AuthenticationFailed,
    /// The manifest declares a reference but the payload version is not supported.
    UnsupportedVersion,
}

/// Overall status of detached manifest verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetachedOverallStatus {
    /// Binding and a signature from a caller-trusted key are valid.
    VerifiedTrusted,
    /// Binding and a signature are valid but no caller-trusted key matched.
    VerifiedUntrusted,
    /// Manifest failed to parse or resource limits were exceeded.
    InvalidConfiguration,
    /// Image instance digest does not match the claim.
    BindingFailure,
    /// No signature was cryptographically valid.
    SignatureFailure,
    /// Embedded reference check failed.
    EmbeddedReferenceFailure,
    /// Caller key ID matched but manifest key bytes differ from the caller key.
    KeyMaterialMismatch,
}

impl DetachedOverallStatus {
    /// Map this status to a CLI exit code.
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::VerifiedTrusted => 0,
            Self::VerifiedUntrusted => 4,
            Self::InvalidConfiguration => 2,
            Self::BindingFailure
            | Self::SignatureFailure
            | Self::EmbeddedReferenceFailure
            | Self::KeyMaterialMismatch => 3,
        }
    }
}

/// Result of verifying a detached manifest against an image.
#[derive(Debug, Clone)]
pub struct ManifestVerification {
    /// The aggregated verification report.
    pub report: VerificationReport,
    /// Whether the image instance digest matches the claim.
    pub instance_digest_match: bool,
    /// Whether the manifest was deserialized successfully.
    pub manifest_valid: bool,
    /// Status of the embedded payload reference.
    pub embedded_reference_status: EmbeddedReferenceStatus,
}

impl ManifestVerification {
    /// Compute the overall status; priority is configuration, binding, key mismatch, signature, embedded reference, verified.
    #[must_use]
    pub fn overall_status(&self) -> DetachedOverallStatus {
        if !self.manifest_valid {
            return DetachedOverallStatus::InvalidConfiguration;
        }
        if !self.instance_digest_match {
            return DetachedOverallStatus::BindingFailure;
        }
        // Key-material mismatch outranks signature failure regardless of signature validity.
        let has_key_material_mismatch = self
            .report
            .signatures()
            .iter()
            .any(|s| s.key_id_matched() && !s.key_material_matched());
        if has_key_material_mismatch {
            return DetachedOverallStatus::KeyMaterialMismatch;
        }
        if !self
            .report
            .signatures()
            .iter()
            .any(|s| s.cryptographically_valid())
        {
            return DetachedOverallStatus::SignatureFailure;
        }
        match self.embedded_reference_status {
            #[allow(deprecated)]
            EmbeddedReferenceStatus::NotProvided
            | EmbeddedReferenceStatus::Present
            | EmbeddedReferenceStatus::PresentValid => {
                if self.report.trust().trusted() {
                    DetachedOverallStatus::VerifiedTrusted
                } else {
                    DetachedOverallStatus::VerifiedUntrusted
                }
            }
            _ => DetachedOverallStatus::EmbeddedReferenceFailure,
        }
    }
}

/// Verify a detached manifest against image bytes using a trust policy.
#[must_use]
pub fn verify_detached_manifest(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    trust: &TrustPolicy,
) -> ManifestVerification {
    let limits = ResourceLimits::default();
    verify_detached_manifest_with_limits(image_bytes, manifest, trust, Some(&limits))
}

/// Verify a detached manifest, enforcing [`ResourceLimits`] before hashing.
#[must_use]
pub fn verify_detached_manifest_with_limits(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    trust: &TrustPolicy,
    limits: Option<&ResourceLimits>,
) -> ManifestVerification {
    verify_detached_manifest_with_limits_and_mac(image_bytes, manifest, trust, limits, None)
}

/// Verify a detached manifest with limits and an optional HMAC key for embedded references.
#[must_use]
pub fn verify_detached_manifest_with_limits_and_mac(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    trust: &TrustPolicy,
    limits: Option<&ResourceLimits>,
    payload_mac_key: Option<&[u8]>,
) -> ManifestVerification {
    if let Some(limits) = limits {
        if limits.check_input_size(image_bytes.len()).is_err() {
            let mut builder = VerificationReport::builder();
            builder = builder.with_bindings(
                crate::verification::report::BindingVerification::builder()
                    .instance_digest_present(false)
                    .instance_digest_valid(false)
                    .build(),
            );
            return ManifestVerification {
                report: builder.build(),
                instance_digest_match: false,
                manifest_valid: false,
                embedded_reference_status: EmbeddedReferenceStatus::NotProvided,
            };
        }
    }

    let effective_limits = limits.cloned().unwrap_or_default();
    verify_detached_manifest_inner(
        image_bytes,
        manifest,
        trust,
        payload_mac_key,
        &[],
        &effective_limits,
    )
}

fn image_dimensions_within_limits(
    image_bytes: &[u8],
    limits: &ResourceLimits,
) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(image_bytes))
        .with_guessed_format()
        .ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    limits.check_dimensions(width, height).ok()?;
    Some((width, height))
}

fn classify_invalid_embedded_payload(raw: &[u8], mac_key: &[u8]) -> EmbeddedReferenceStatus {
    if raw.len() < V3_CORE_SIZE || !raw.starts_with(&V3_MAGIC) || raw[2] != V3_PAYLOAD_VERSION {
        return EmbeddedReferenceStatus::Malformed;
    }
    match AuthAlgorithm::from_byte(raw[29]) {
        Some(AuthAlgorithm::HmacSha256Truncated) if mac_key.is_empty() => {
            EmbeddedReferenceStatus::AuthenticationKeyMissing
        }
        Some(AuthAlgorithm::HmacSha256Truncated) => EmbeddedReferenceStatus::AuthenticationFailed,
        _ => EmbeddedReferenceStatus::Malformed,
    }
}

#[cfg_attr(not(feature = "signatures"), allow(unused_variables))]
fn verify_detached_manifest_inner(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    trust: &TrustPolicy,
    payload_mac_key: Option<&[u8]>,
    #[cfg(feature = "signatures")] caller_verifying_keys: &[TrustedVerifyingKey],
    #[cfg(not(feature = "signatures"))] caller_verifying_keys: &[()],
    limits: &ResourceLimits,
) -> ManifestVerification {
    let builder = VerificationReport::builder();

    // Reject conflicting key records before hashing, verifying, decoding, or extracting.
    let manifest_valid = manifest.validate().is_ok();
    if !manifest_valid {
        let report = builder.build();
        return ManifestVerification {
            report,
            instance_digest_match: false,
            manifest_valid: false,
            embedded_reference_status: EmbeddedReferenceStatus::NotProvided,
        };
    }

    let instance_digest_match = image_digest_matches_claim(image_bytes, manifest);
    let (mut builder, any_signature_trusted) =
        verify_signature_records(builder, manifest, trust, caller_verifying_keys);

    // Trust comes only from the caller policy; manifest trust_metadata is informational.
    if let Some(trust_evaluation) = evaluate_trust(manifest, any_signature_trusted) {
        builder = builder.with_trust(trust_evaluation);
    }

    let bindings = evaluate_bindings(image_bytes, manifest, limits, instance_digest_match);
    let report = builder.with_bindings(bindings).build();

    let embedded_reference_status =
        check_embedded_reference(image_bytes, manifest, payload_mac_key, limits);
    if embedded_reference_status == EmbeddedReferenceStatus::VersionMismatch {
        return ManifestVerification {
            report,
            instance_digest_match,
            manifest_valid: true,
            embedded_reference_status,
        };
    }

    ManifestVerification {
        report,
        instance_digest_match,
        manifest_valid,
        embedded_reference_status,
    }
}

fn image_digest_matches_claim(image_bytes: &[u8], manifest: &DetachedManifest) -> bool {
    let mut hasher = Sha256::new();
    hasher.update(image_bytes);
    let image_hash = hasher.finalize();
    let image_digest = format!("sha256:{}", hex::encode(image_hash));
    image_digest == manifest.claim.instance_digest
}

fn verify_signature_records(
    mut builder: VerificationReportBuilder,
    manifest: &DetachedManifest,
    trust: &TrustPolicy,
    #[cfg(feature = "signatures")] caller_verifying_keys: &[TrustedVerifyingKey],
    #[cfg(not(feature = "signatures"))] caller_verifying_keys: &[()],
) -> (VerificationReportBuilder, bool) {
    let mut any_signature_trusted = false;
    for sig_record in &manifest.signatures {
        let (verification, sig_trusted) =
            verify_signature_record(manifest, sig_record, trust, caller_verifying_keys);
        any_signature_trusted = any_signature_trusted || sig_trusted;
        builder = builder.add_signature(verification);
    }
    (builder, any_signature_trusted)
}

#[cfg_attr(not(feature = "signatures"), allow(unused_variables))]
fn verify_signature_record(
    manifest: &DetachedManifest,
    sig_record: &SignatureRecord,
    trust: &TrustPolicy,
    #[cfg(feature = "signatures")] caller_verifying_keys: &[TrustedVerifyingKey],
    #[cfg(not(feature = "signatures"))] caller_verifying_keys: &[()],
) -> (SignatureVerification, bool) {
    if sig_record.algorithm != "ed25519" {
        return (
            SignatureVerification::builder()
                .present(true)
                .structurally_valid(false)
                .source(FieldSource::DetachedManifest)
                .build(),
            false,
        );
    }

    let sig_bytes = match hex::decode(&sig_record.signature) {
        Ok(b) => b,
        Err(_) => {
            return (
                SignatureVerification::builder()
                    .present(true)
                    .structurally_valid(false)
                    .source(FieldSource::DetachedManifest)
                    .build(),
                false,
            );
        }
    };

    #[cfg(feature = "signatures")]
    {
        verify_signature_with_keys(
            manifest,
            sig_record,
            trust,
            &sig_bytes,
            caller_verifying_keys,
        )
    }
    #[cfg(not(feature = "signatures"))]
    {
        (
            SignatureVerification::builder()
                .present(true)
                .structurally_valid(true)
                .cryptographically_valid(false)
                .source(FieldSource::DetachedManifest)
                .build(),
            false,
        )
    }
}

#[cfg(feature = "signatures")]
fn verify_signature_with_keys(
    manifest: &DetachedManifest,
    sig_record: &SignatureRecord,
    trust: &TrustPolicy,
    sig_bytes: &[u8],
    caller_verifying_keys: &[TrustedVerifyingKey],
) -> (SignatureVerification, bool) {
    let matching_key = manifest
        .public_keys
        .iter()
        .find(|k| k.key_id == sig_record.key_id);

    // Caller-owned key bytes take precedence and must match manifest key bytes when present.
    let trusted_vk: Option<&crate::signing::VerifyingKey> = caller_verifying_keys
        .iter()
        .find(|t| t.key_id == sig_record.key_id)
        .map(|t| &t.key);

    let (verify_key_bytes, key_material_matched) = resolve_verify_key(trusted_vk, matching_key);

    if let Some(raw_pub) = verify_key_bytes {
        let vk = match crate::signing::VerifyingKey::from_bytes(raw_pub, sig_record.key_id.clone())
        {
            Ok(vk) => vk,
            Err(_) => {
                return (
                    SignatureVerification::builder()
                        .present(true)
                        .structurally_valid(false)
                        .key_material_matched(key_material_matched)
                        .source(FieldSource::DetachedManifest)
                        .build(),
                    false,
                );
            }
        };

        let claim_bytes = manifest.claim.canonical_bytes();
        let result = vk.verify(&claim_bytes, sig_bytes);

        let is_valid = result == crate::signing::SignatureResult::Valid;
        let key_id_matched = signature_key_id_matched(trust, sig_record, caller_verifying_keys);

        // Trust requires key-ID match, valid signature, and key-material binding.
        let sig_trusted = key_id_matched && is_valid && key_material_matched;
        (
            SignatureVerification::builder()
                .present(true)
                .structurally_valid(true)
                .cryptographically_valid(is_valid)
                .public_key_id(sig_record.key_id.clone())
                .key_id_matched(key_id_matched)
                .key_material_matched(key_material_matched)
                .trusted(sig_trusted)
                .source(FieldSource::DetachedManifest)
                .build(),
            sig_trusted,
        )
    } else {
        (
            SignatureVerification::builder()
                .present(true)
                .structurally_valid(false)
                .key_material_matched(key_material_matched)
                .source(FieldSource::DetachedManifest)
                .build(),
            false,
        )
    }
}

#[cfg(feature = "signatures")]
fn resolve_verify_key(
    trusted_vk: Option<&crate::signing::VerifyingKey>,
    matching_key: Option<&crate::detached::manifest::PublicKeyEntry>,
) -> (Option<[u8; 32]>, bool) {
    if let Some(vk) = trusted_vk {
        let caller_bytes = *vk.as_bytes();
        let matched = if let Some(entry) = matching_key {
            if entry.algorithm != "ed25519" {
                false
            } else if let Ok(manifest_bytes) = hex::decode(&entry.key_bytes) {
                manifest_bytes.as_slice() == caller_bytes.as_slice()
            } else {
                false
            }
        } else {
            true
        };
        (Some(caller_bytes), matched)
    } else if let Some(entry) = matching_key {
        if entry.algorithm != "ed25519" {
            (None, true)
        } else if let Ok(pub_bytes_vec) = hex::decode(&entry.key_bytes) {
            if pub_bytes_vec.len() == 32 {
                let mut raw = [0u8; 32];
                raw.copy_from_slice(&pub_bytes_vec);
                (Some(raw), true)
            } else {
                (None, true)
            }
        } else {
            (None, true)
        }
    } else {
        (None, true)
    }
}

#[cfg(feature = "signatures")]
fn signature_key_id_matched(
    trust: &TrustPolicy,
    sig_record: &SignatureRecord,
    caller_verifying_keys: &[TrustedVerifyingKey],
) -> bool {
    (match trust {
        TrustPolicy::TrustNone => false,
        TrustPolicy::TrustKeys(keys) => keys.iter().any(|t| t == &sig_record.key_id),
        TrustPolicy::TrustCallback(f) => f(&sig_record.key_id),
    }) || caller_verifying_keys
        .iter()
        .any(|t| t.key_id == sig_record.key_id)
}

fn evaluate_trust(manifest: &DetachedManifest, overall_trusted: bool) -> Option<TrustEvaluation> {
    if let Some(ref trust) = manifest.trust_metadata {
        Some(
            TrustEvaluation::builder()
                .trust_model(&trust.trust_model)
                .trusted(overall_trusted)
                .reason(if overall_trusted {
                    "caller-trusted key produced valid signature"
                } else {
                    "trust_metadata from manifest is informational only; no caller-trusted key produced a valid signature"
                })
                .build(),
        )
    } else if overall_trusted {
        Some(
            TrustEvaluation::builder()
                .trust_model("caller")
                .trusted(true)
                .reason("caller-trusted key produced valid signature")
                .build(),
        )
    } else {
        None
    }
}

fn evaluate_bindings(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    limits: &ResourceLimits,
    instance_digest_match: bool,
) -> BindingVerification {
    let actual_format = crate::types::ImageOutputFormat::from_magic_bytes(image_bytes)
        .map(|f| format!("{:?}", f).to_lowercase())
        .unwrap_or_default();
    let format_valid = actual_format == manifest.claim.format;

    // Read header dimensions only; over-limit images fail the binding check rather than report (0, 0).
    let (actual_width, actual_height) =
        image_dimensions_within_limits(image_bytes, limits).unwrap_or_default();
    let dimensions_valid =
        actual_width == manifest.claim.width && actual_height == manifest.claim.height;

    let file_size_valid = (image_bytes.len() as u64) == manifest.claim.file_size;

    BindingVerification::builder()
        .instance_digest_present(!manifest.claim.instance_digest.is_empty())
        .instance_digest_valid(instance_digest_match)
        .format_valid(format_valid)
        .dimensions_valid(dimensions_valid)
        .file_size_valid(file_size_valid)
        .build()
}

fn check_embedded_reference(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    payload_mac_key: Option<&[u8]>,
    limits: &ResourceLimits,
) -> EmbeddedReferenceStatus {
    let Some(reference) = &manifest.embedded_reference else {
        return EmbeddedReferenceStatus::NotProvided;
    };
    let extractor = crate::protected::steganography::SteganographyProtector::with_resource_limits(
        limits.clone(),
    );
    let mac_key = payload_mac_key.unwrap_or(&[]);
    let (status, raw_bytes) = extractor.verify_and_extract_raw_for_detailed(image_bytes, mac_key);

    match status {
        crate::VerificationStatus::Verified => {
            if let Some(payload) = raw_bytes.as_ref().and_then(|raw| {
                crate::protected::steganography::SteganographyProtector::parse_verified_payload(raw)
            }) {
                if payload.version() != reference.payload_version {
                    return EmbeddedReferenceStatus::VersionMismatch;
                }
                match payload.raw_payload() {
                    Some(raw) => {
                        let mut hasher = Sha256::new();
                        hasher.update(raw);
                        let actual_digest = format!("sha256:{}", hex::encode(hasher.finalize()));
                        if actual_digest != reference.payload_digest {
                            EmbeddedReferenceStatus::DigestMismatch
                        } else {
                            EmbeddedReferenceStatus::PresentValid
                        }
                    }
                    None => EmbeddedReferenceStatus::Malformed,
                }
            } else {
                EmbeddedReferenceStatus::Malformed
            }
        }
        crate::VerificationStatus::Invalid => match raw_bytes {
            Some(raw) => classify_invalid_embedded_payload(&raw, mac_key),
            None => EmbeddedReferenceStatus::Stripped,
        },
        crate::VerificationStatus::NotFound => EmbeddedReferenceStatus::Stripped,
    }
}

/// Verify a detached manifest using a legacy flat set of trusted key IDs.
#[must_use]
pub fn verify_detached_manifest_with_keys(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    expected_keys: Option<&[Vec<u8>]>,
) -> ManifestVerification {
    verify_detached_manifest_with_keys_and_mac(image_bytes, manifest, expected_keys, None)
}

/// Like [`verify_detached_manifest_with_keys`], with an optional HMAC key for embedded references.
#[must_use]
pub fn verify_detached_manifest_with_keys_and_mac(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    expected_keys: Option<&[Vec<u8>]>,
    payload_mac_key: Option<&[u8]>,
) -> ManifestVerification {
    let policy = match expected_keys {
        Some(keys) => TrustPolicy::TrustKeys(keys.to_vec()),
        None => TrustPolicy::TrustNone,
    };
    let limits = ResourceLimits::default();
    verify_detached_manifest_with_limits_and_mac(
        image_bytes,
        manifest,
        &policy,
        Some(&limits),
        payload_mac_key,
    )
}

/// Verify a detached manifest with caller-owned keys, optional MAC key, and limits.
#[must_use]
pub fn verify_detached_manifest_with_options(
    image_bytes: &[u8],
    manifest: &DetachedManifest,
    options: &DetachedVerificationOptions<'_>,
) -> ManifestVerification {
    let default_limits = ResourceLimits::default();
    let limits = options.limits.unwrap_or(&default_limits);

    if limits.check_input_size(image_bytes.len()).is_err() {
        let mut builder = VerificationReport::builder();
        builder = builder.with_bindings(
            crate::verification::report::BindingVerification::builder()
                .instance_digest_present(false)
                .instance_digest_valid(false)
                .build(),
        );
        return ManifestVerification {
            report: builder.build(),
            instance_digest_match: false,
            manifest_valid: false,
            embedded_reference_status: EmbeddedReferenceStatus::NotProvided,
        };
    }

    let default_policy = TrustPolicy::TrustNone;
    let trust = options.trust_policy.unwrap_or(&default_policy);

    #[cfg(feature = "signatures")]
    {
        verify_detached_manifest_inner(
            image_bytes,
            manifest,
            trust,
            options.payload_mac_key,
            options.caller_verifying_keys,
            limits,
        )
    }
    #[cfg(not(feature = "signatures"))]
    {
        verify_detached_manifest_inner(
            image_bytes,
            manifest,
            trust,
            options.payload_mac_key,
            &[],
            limits,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v3_header_with_auth(auth: u8) -> Vec<u8> {
        let mut raw = vec![0u8; V3_CORE_SIZE];
        raw[0..2].copy_from_slice(&V3_MAGIC);
        raw[2] = V3_PAYLOAD_VERSION;
        raw[29] = auth;
        raw
    }

    #[test]
    fn truncated_payload_is_malformed() {
        let raw = v3_header_with_auth(AuthAlgorithm::HmacSha256Truncated as u8);
        assert_eq!(
            classify_invalid_embedded_payload(&raw[..V3_CORE_SIZE - 1], &[]),
            EmbeddedReferenceStatus::Malformed
        );
    }

    #[test]
    fn hmac_payload_distinguishes_missing_key_from_auth_failure() {
        let raw = v3_header_with_auth(AuthAlgorithm::HmacSha256Truncated as u8);
        assert_eq!(
            classify_invalid_embedded_payload(&raw, &[]),
            EmbeddedReferenceStatus::AuthenticationKeyMissing
        );
        assert_eq!(
            classify_invalid_embedded_payload(&raw, b"secret"),
            EmbeddedReferenceStatus::AuthenticationFailed
        );
    }

    #[test]
    fn non_hmac_payloads_are_malformed() {
        for auth in [
            AuthAlgorithm::None,
            AuthAlgorithm::Crc32,
            AuthAlgorithm::Ed25519,
        ] {
            let raw = v3_header_with_auth(auth as u8);
            assert_eq!(
                classify_invalid_embedded_payload(&raw, b"secret"),
                EmbeddedReferenceStatus::Malformed
            );
            assert_eq!(
                classify_invalid_embedded_payload(&raw, &[]),
                EmbeddedReferenceStatus::Malformed
            );
        }
    }

    #[test]
    fn wrong_magic_or_version_is_malformed() {
        let mut raw = v3_header_with_auth(AuthAlgorithm::HmacSha256Truncated as u8);
        raw[0] = 0;
        assert_eq!(
            classify_invalid_embedded_payload(&raw, &[]),
            EmbeddedReferenceStatus::Malformed
        );

        let mut raw = v3_header_with_auth(AuthAlgorithm::HmacSha256Truncated as u8);
        raw[2] = V3_PAYLOAD_VERSION + 1;
        assert_eq!(
            classify_invalid_embedded_payload(&raw, &[]),
            EmbeddedReferenceStatus::Malformed
        );
    }

    #[test]
    fn unknown_auth_algorithm_is_malformed() {
        let raw = v3_header_with_auth(0xFF);
        assert_eq!(
            classify_invalid_embedded_payload(&raw, &[]),
            EmbeddedReferenceStatus::Malformed
        );
    }
}
