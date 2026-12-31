use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

use crate::provenance::ProvenanceClaim;
use crate::resource_limits::ResourceLimits;

/// Current detached manifest schema version.
pub const MANIFEST_SCHEMA_VERSION: u8 = 1;
/// Maximum manifest size in bytes.
pub const MAX_MANIFEST_SIZE: usize = 64 * 1024;
/// Maximum number of signature records.
pub const MAX_SIGNATURES: usize = 16;
/// Maximum number of public key entries.
pub const MAX_PUBLIC_KEYS: usize = 16;
/// Maximum key identifier length in bytes.
pub const MAX_KEY_ID_LEN: usize = 64;

/// A signed detached manifest containing a provenance claim and its signatures.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetachedManifest {
    /// Schema version.
    pub schema_version: u8,
    /// The provenance claim.
    pub claim: ProvenanceClaim,
    /// Signature records.
    pub signatures: Vec<SignatureRecord>,
    /// Public key entries for signature verification.
    pub public_keys: Vec<PublicKeyEntry>,
    /// Optional reference to an embedded payload.
    pub embedded_reference: Option<EmbeddedReference>,
    /// Optional trust metadata for certificate chains and trust policies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trust_metadata: Option<TrustMetadata>,
}

/// Informational trust metadata for certificate chains and trust policies; caller-validated.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrustMetadata {
    /// Trust model name (e.g., "local", "web-of-trust", "pki").
    pub trust_model: String,
    /// Whether the claim is trusted under the specified model.
    pub trusted: bool,
    /// Human-readable reason for the trust decision.
    pub reason: String,
    /// Optional certificate chain (DER-encoded, base64).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate_chain: Option<Vec<String>>,
}

/// A single signature record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignatureRecord {
    /// Signature algorithm name.
    pub algorithm: String,
    /// Key identifier.
    pub key_id: Vec<u8>,
    /// Hex-encoded signature bytes.
    pub signature: String,
}

/// A public key entry for signature verification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicKeyEntry {
    /// Key identifier.
    pub key_id: Vec<u8>,
    /// Key algorithm name.
    pub algorithm: String,
    /// Hex-encoded public key bytes.
    pub key_bytes: String,
}

/// Reference to an embedded stego payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddedReference {
    /// Digest of the embedded payload.
    pub payload_digest: String,
    /// Payload format version.
    pub payload_version: u8,
}

impl DetachedManifest {
    /// Create a new manifest for the given provenance claim.
    pub fn new(claim: ProvenanceClaim) -> Self {
        Self {
            schema_version: MANIFEST_SCHEMA_VERSION,
            claim,
            signatures: Vec::new(),
            public_keys: Vec::new(),
            embedded_reference: None,
            trust_metadata: None,
        }
    }

    /// Add a signature record, skipping duplicates with the same algorithm and key ID.
    #[must_use = "the updated manifest result should be handled"]
    pub fn with_signature(mut self, sig: SignatureRecord) -> crate::Result<Self> {
        let is_dup = self
            .signatures
            .iter()
            .any(|s| s.algorithm == sig.algorithm && s.key_id == sig.key_id);
        if !is_dup {
            if self.signatures.len() >= MAX_SIGNATURES {
                return Err(crate::Error::Config(format!(
                    "Signature count exceeds maximum {}",
                    MAX_SIGNATURES
                )));
            }
            self.signatures.push(sig);
        }
        Ok(self)
    }

    /// Add a public key entry, skipping duplicates with the same key ID.
    #[must_use = "the updated manifest result should be handled"]
    pub fn with_public_key(mut self, key: PublicKeyEntry) -> crate::Result<Self> {
        let is_dup = self.public_keys.iter().any(|k| k.key_id == key.key_id);
        if !is_dup {
            if self.public_keys.len() >= MAX_PUBLIC_KEYS {
                return Err(crate::Error::Config(format!(
                    "Public key count exceeds maximum {}",
                    MAX_PUBLIC_KEYS
                )));
            }
            self.public_keys.push(key);
        }
        Ok(self)
    }

    /// Set the embedded payload reference.
    #[must_use]
    pub fn with_embedded_reference(mut self, reference: EmbeddedReference) -> Self {
        self.embedded_reference = Some(reference);
        self
    }

    /// Set the trust metadata.
    #[must_use]
    pub fn with_trust_metadata(mut self, trust: TrustMetadata) -> Self {
        self.trust_metadata = Some(trust);
        self
    }

    /// Validate manifest structure, returning all detected errors.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();

        if self.public_keys.len() > MAX_PUBLIC_KEYS {
            errors.push(format!(
                "Public key count {} exceeds maximum {}",
                self.public_keys.len(),
                MAX_PUBLIC_KEYS
            ));
        }
        if self.signatures.len() > MAX_SIGNATURES {
            errors.push(format!(
                "Signature count {} exceeds maximum {}",
                self.signatures.len(),
                MAX_SIGNATURES
            ));
        }

        for (i, key) in self.public_keys.iter().enumerate() {
            if key.key_id.is_empty() {
                errors.push(format!("Public key {} has empty key ID", i));
            }
            match hex::decode(&key.key_bytes) {
                Ok(bytes) => {
                    if bytes.len() != 32 {
                        errors.push(format!(
                            "Public key {} has invalid byte length {} (expected 32)",
                            i,
                            bytes.len()
                        ));
                    }
                }
                Err(e) => {
                    errors.push(format!("Public key {} has invalid hex: {}", i, e));
                }
            }
        }

        let mut seen_key_ids = HashSet::new();
        for key in &self.public_keys {
            if !seen_key_ids.insert(&key.key_id) {
                errors.push(format!(
                    "Duplicate public key ID: {:?}",
                    String::from_utf8_lossy(&key.key_id)
                ));
            }
        }

        for (i, sig) in self.signatures.iter().enumerate() {
            if sig.key_id.is_empty() {
                errors.push(format!("Signature {} has empty key ID", i));
            }
            match hex::decode(&sig.signature) {
                Ok(bytes) => {
                    if bytes.len() != 64 {
                        errors.push(format!(
                            "Signature {} has invalid byte length {} (expected 64 for ed25519)",
                            i,
                            bytes.len()
                        ));
                    }
                }
                Err(e) => {
                    errors.push(format!("Signature {} has invalid hex: {}", i, e));
                }
            }
            if !self.public_keys.iter().any(|k| k.key_id == sig.key_id) {
                errors.push(format!(
                    "Signature {} references unknown key ID {:?}",
                    i,
                    String::from_utf8_lossy(&sig.key_id)
                ));
            }
        }

        let mut seen_sigs = HashSet::new();
        for sig in &self.signatures {
            let identity = (sig.algorithm.clone(), sig.key_id.clone());
            if !seen_sigs.insert(identity) {
                errors.push(format!(
                    "Duplicate signature for ({}, {:?})",
                    sig.algorithm,
                    String::from_utf8_lossy(&sig.key_id)
                ));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Serialize to canonical JSON bytes for digesting; signing uses claim canonical bytes.
    pub fn canonical_bytes(&self) -> crate::Result<Vec<u8>> {
        let mut map = serde_json::Map::new();
        map.insert("claim".into(), self.claim.canonical_json_value(true));
        map.insert(
            "embedded_reference".into(),
            match &self.embedded_reference {
                Some(r) => {
                    let mut m = serde_json::Map::new();
                    m.insert(
                        "payload_digest".into(),
                        serde_json::Value::String(r.payload_digest.clone()),
                    );
                    m.insert(
                        "payload_version".into(),
                        serde_json::Value::Number(r.payload_version.into()),
                    );
                    serde_json::Value::Object(m)
                }
                None => serde_json::Value::Null,
            },
        );
        let mut public_keys = self.public_keys.clone();
        public_keys.sort_by(|a, b| {
            a.key_id
                .cmp(&b.key_id)
                .then_with(|| a.algorithm.cmp(&b.algorithm))
                .then_with(|| a.key_bytes.cmp(&b.key_bytes))
        });
        map.insert(
            "public_keys".into(),
            serde_json::json!(public_keys
                .iter()
                .map(|k| {
                    let mut m = serde_json::Map::new();
                    m.insert(
                        "algorithm".into(),
                        serde_json::Value::String(k.algorithm.clone()),
                    );
                    m.insert(
                        "key_bytes".into(),
                        serde_json::Value::String(k.key_bytes.clone()),
                    );
                    m.insert("key_id".into(), serde_json::json!(k.key_id));
                    serde_json::Value::Object(m)
                })
                .collect::<Vec<_>>()),
        );
        map.insert(
            "schema_version".into(),
            serde_json::Value::Number(self.schema_version.into()),
        );
        let mut signatures = self.signatures.clone();
        signatures.sort_by(|a, b| {
            a.key_id
                .cmp(&b.key_id)
                .then_with(|| a.algorithm.cmp(&b.algorithm))
                .then_with(|| a.signature.cmp(&b.signature))
        });
        map.insert(
            "signatures".into(),
            serde_json::json!(signatures
                .iter()
                .map(|s| {
                    let mut m = serde_json::Map::new();
                    m.insert(
                        "algorithm".into(),
                        serde_json::Value::String(s.algorithm.clone()),
                    );
                    m.insert("key_id".into(), serde_json::json!(s.key_id));
                    m.insert(
                        "signature".into(),
                        serde_json::Value::String(s.signature.clone()),
                    );
                    serde_json::Value::Object(m)
                })
                .collect::<Vec<_>>()),
        );
        if let Some(ref trust) = self.trust_metadata {
            let mut trust_map = serde_json::Map::new();
            trust_map.insert(
                "trust_model".into(),
                serde_json::Value::String(trust.trust_model.clone()),
            );
            trust_map.insert("trusted".into(), serde_json::Value::Bool(trust.trusted));
            trust_map.insert(
                "reason".into(),
                serde_json::Value::String(trust.reason.clone()),
            );
            if let Some(ref chain) = trust.certificate_chain {
                trust_map.insert("certificate_chain".into(), serde_json::json!(chain));
            }
            map.insert(
                "trust_metadata".into(),
                serde_json::Value::Object(trust_map),
            );
        }
        let canonical = serde_json::Value::Object(map);
        Ok(serde_json::to_vec(&canonical)?)
    }

    /// Compute SHA-256 digest of the canonical bytes.
    pub fn digest(&self) -> crate::Result<[u8; 32]> {
        let mut hasher = Sha256::new();
        hasher.update(self.canonical_bytes()?);
        Ok(hasher.finalize().into())
    }

    /// Deserialize and validate a manifest from JSON bytes.
    pub fn from_json(bytes: &[u8]) -> Result<Self, crate::Error> {
        if bytes.len() > MAX_MANIFEST_SIZE {
            return Err(crate::Error::Config(format!(
                "Manifest size {} exceeds maximum {}",
                bytes.len(),
                MAX_MANIFEST_SIZE
            )));
        }

        let manifest: Self = serde_json::from_slice(bytes)?;
        validate_loaded_manifest(manifest)
    }

    /// Deserialize and validate a manifest using explicit resource limits.
    pub fn from_json_with_limits(
        bytes: &[u8],
        limits: &ResourceLimits,
    ) -> Result<Self, crate::Error> {
        if bytes.len() > limits.max_detached_manifest_bytes() {
            return Err(crate::Error::Config(format!(
                "Manifest size {} exceeds maximum {}",
                bytes.len(),
                limits.max_detached_manifest_bytes()
            )));
        }

        let manifest: Self = serde_json::from_slice(bytes)?;
        validate_loaded_manifest(manifest)
    }
}

fn validate_loaded_manifest(manifest: DetachedManifest) -> Result<DetachedManifest, crate::Error> {
    if manifest.schema_version != MANIFEST_SCHEMA_VERSION {
        return Err(crate::Error::Config(format!(
            "Unsupported manifest schema version {} (expected {})",
            manifest.schema_version, MANIFEST_SCHEMA_VERSION
        )));
    }

    if manifest.signatures.len() > MAX_SIGNATURES {
        return Err(crate::Error::Config(format!(
            "Signature count {} exceeds maximum {}",
            manifest.signatures.len(),
            MAX_SIGNATURES
        )));
    }

    if manifest.public_keys.len() > MAX_PUBLIC_KEYS {
        return Err(crate::Error::Config(format!(
            "Public key count {} exceeds maximum {}",
            manifest.public_keys.len(),
            MAX_PUBLIC_KEYS
        )));
    }

    for key in &manifest.public_keys {
        if key.key_id.len() > MAX_KEY_ID_LEN {
            return Err(crate::Error::Config(format!(
                "Key ID length {} exceeds maximum {}",
                key.key_id.len(),
                MAX_KEY_ID_LEN
            )));
        }
    }

    for sig in &manifest.signatures {
        if sig.key_id.len() > MAX_KEY_ID_LEN {
            return Err(crate::Error::Config(format!(
                "Signature key ID length {} exceeds maximum {}",
                sig.key_id.len(),
                MAX_KEY_ID_LEN
            )));
        }
    }

    manifest.validate().map_err(|errors| {
        crate::Error::Config(format!("Manifest validation failed: {}", errors.join("; ")))
    })?;

    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_claim() -> ProvenanceClaim {
        let mut claim = ProvenanceClaim::new(1)
            .with_content_code("iscc:test".to_string())
            .with_creation_time(1000)
            .with_source_facts("jpeg", 640, 480, 1024)
            .with_issuer_id("issuer".to_string())
            .with_notice_digest_raw("sha256:def".to_string())
            .with_instance_digest_raw("sha256:abc".to_string())
            .with_software("test/1.0")
            .with_parent_claim("parent".to_string())
            .with_statement_uri("https://example.com/license");
        claim.claim_id = [0xAB; 16];
        claim
    }

    fn fixed_manifest() -> DetachedManifest {
        DetachedManifest::new(fixed_claim())
    }

    fn assert_rejected_by_both(json: &[u8], expected: &str) {
        let err = DetachedManifest::from_json(json).unwrap_err();
        assert!(
            err.to_string().contains(expected),
            "from_json error did not contain {expected:?}: {err}"
        );
        let limits = ResourceLimits::default();
        let err = DetachedManifest::from_json_with_limits(json, &limits).unwrap_err();
        assert!(
            err.to_string().contains(expected),
            "from_json_with_limits error did not contain {expected:?}: {err}"
        );
    }

    #[test]
    fn canonical_bytes_golden_includes_hex_claim_id() {
        let manifest = fixed_manifest();
        let expected = concat!(
            r#"{"claim":{"claim_id":"abababababababababababababababab","#,
            r#""content_code":"iscc:test","created_at":1000,"file_size":1024,"#,
            r#""format":"jpeg","height":480,"instance_digest":"sha256:abc","#,
            r#""issuer_id":"issuer","notice_digest":"sha256:def","#,
            r#""parent_claim_id":"parent","rights_policy":1,"schema_version":1,"#,
            r#""software":"test/1.0","statement_uri":"https://example.com/license","#,
            r#""width":640},"embedded_reference":null,"public_keys":[],"#,
            r#""schema_version":1,"signatures":[]}"#
        );
        assert_eq!(
            String::from_utf8(manifest.canonical_bytes().unwrap()).unwrap(),
            expected
        );
        let parsed = DetachedManifest::from_json(expected.as_bytes()).unwrap();
        assert_eq!(
            parsed.claim.canonical_bytes(),
            manifest.claim.canonical_bytes()
        );
    }

    #[cfg(feature = "signatures")]
    #[test]
    fn manifest_signature_roundtrip_verifies_claim_canonical_bytes() {
        use crate::signing::{SignatureResult, SigningKey};

        let signing_key = SigningKey::generate().unwrap();
        let claim = fixed_claim();
        let signature = signing_key.sign(&claim.canonical_bytes());
        let vk = signing_key.verifying_key();
        let manifest = DetachedManifest::new(claim)
            .with_signature(SignatureRecord {
                algorithm: "ed25519".to_string(),
                key_id: vk.key_id().to_vec(),
                signature: hex::encode(&signature),
            })
            .unwrap()
            .with_public_key(PublicKeyEntry {
                key_id: vk.key_id().to_vec(),
                algorithm: "ed25519".to_string(),
                key_bytes: hex::encode(vk.as_bytes()),
            })
            .unwrap();

        manifest.validate().unwrap();
        let parsed = DetachedManifest::from_json(&manifest.canonical_bytes().unwrap()).unwrap();
        let sig_bytes = hex::decode(&parsed.signatures[0].signature).unwrap();
        assert_eq!(
            vk.verify(&parsed.claim.canonical_bytes(), &sig_bytes),
            SignatureResult::Valid
        );
        assert_ne!(
            parsed.claim.canonical_json_value(false),
            parsed.claim.canonical_json_value(true)
        );
    }

    #[test]
    fn malformed_json_rejected_by_both_entry_points() {
        let bytes = b"{\"schema_version\":";
        assert!(DetachedManifest::from_json(bytes).is_err());
        let limits = ResourceLimits::default();
        assert!(DetachedManifest::from_json_with_limits(bytes, &limits).is_err());
    }

    #[test]
    fn unsupported_schema_rejected_by_both_entry_points() {
        let mut manifest = fixed_manifest();
        manifest.schema_version = 2;
        let json = serde_json::to_vec(&manifest).unwrap();
        assert_rejected_by_both(&json, "Unsupported manifest schema version 2 (expected 1)");
    }

    #[test]
    fn too_many_signatures_rejected_by_both_entry_points() {
        let mut manifest = fixed_manifest();
        for i in 0..=MAX_SIGNATURES {
            manifest.signatures.push(SignatureRecord {
                algorithm: "ed25519".to_string(),
                key_id: vec![i as u8],
                signature: "00".repeat(64),
            });
        }
        let json = serde_json::to_vec(&manifest).unwrap();
        assert_rejected_by_both(&json, "Signature count 17 exceeds maximum 16");
    }

    #[test]
    fn too_many_public_keys_rejected_by_both_entry_points() {
        let mut manifest = fixed_manifest();
        for i in 0..=MAX_PUBLIC_KEYS {
            manifest.public_keys.push(PublicKeyEntry {
                key_id: vec![i as u8],
                algorithm: "ed25519".to_string(),
                key_bytes: "00".repeat(32),
            });
        }
        let json = serde_json::to_vec(&manifest).unwrap();
        assert_rejected_by_both(&json, "Public key count 17 exceeds maximum 16");
    }

    #[test]
    fn oversized_public_key_id_rejected_by_both_entry_points() {
        let mut manifest = fixed_manifest();
        manifest.public_keys.push(PublicKeyEntry {
            key_id: vec![0xAA; MAX_KEY_ID_LEN + 1],
            algorithm: "ed25519".to_string(),
            key_bytes: "00".repeat(32),
        });
        let json = serde_json::to_vec(&manifest).unwrap();
        assert_rejected_by_both(&json, "Key ID length 65 exceeds maximum 64");
    }

    #[test]
    fn oversized_signature_key_id_rejected_by_both_entry_points() {
        let mut manifest = fixed_manifest();
        manifest.signatures.push(SignatureRecord {
            algorithm: "ed25519".to_string(),
            key_id: vec![0xAA; MAX_KEY_ID_LEN + 1],
            signature: "00".repeat(64),
        });
        let json = serde_json::to_vec(&manifest).unwrap();
        assert_rejected_by_both(&json, "Signature key ID length 65 exceeds maximum 64");
    }
}
