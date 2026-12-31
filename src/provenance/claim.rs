use getrandom::getrandom;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Schema version for provenance claims.
pub const PROVENANCE_CLAIM_VERSION: u8 = 1;

/// Canonical provenance claim shared by embedded and detached evidence; `claim_id` is excluded from canonical JSON bytes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProvenanceClaim {
    /// Unique claim identifier (16 bytes random, hex-encoded).
    #[serde(
        serialize_with = "serialize_claim_id",
        deserialize_with = "deserialize_claim_id"
    )]
    pub claim_id: [u8; 16],
    /// Perceptual/content identifier (`"iscc:<hex>"` or `"local:<hex>"`).
    pub content_code: String,
    /// Unix epoch seconds when this claim was created.
    pub created_at: u64,
    /// File size in bytes.
    pub file_size: u64,
    /// Image format (`"png"`, `"jpeg"`, `"webp"`).
    pub format: String,
    /// Image height in pixels.
    pub height: u32,
    /// SHA-256 of the exact file bytes (`"sha256:<hex>"`).
    pub instance_digest: String,
    /// Base64url-encoded issuer or key identifier.
    pub issuer_id: String,
    /// SHA-256 of the normalized rights-notice text (`"sha256:<hex>"`).
    pub notice_digest: String,
    /// Base64url-encoded parent claim ID for claim chains.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_claim_id: Option<String>,
    /// Rights/data-mining policy discriminant byte.
    pub rights_policy: u8,
    /// Schema version (currently 1).
    pub schema_version: u8,
    /// Software identifier and version (e.g. `"stegoeggo/0.5.0"`).
    pub software: String,
    /// URI to an external rights statement or license.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statement_uri: Option<String>,
    /// Image width in pixels.
    pub width: u32,
}

fn serialize_claim_id<S: serde::Serializer>(
    id: &[u8; 16],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let s = hex::encode(id);
    serializer.serialize_str(&s)
}

fn deserialize_claim_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<[u8; 16], D::Error> {
    let s = String::deserialize(deserializer)?;
    let bytes = hex::decode(&s).map_err(serde::de::Error::custom)?;
    if bytes.len() != 16 {
        return Err(serde::de::Error::custom("claim_id must be 16 bytes"));
    }
    let mut id = [0u8; 16];
    id.copy_from_slice(&bytes);
    Ok(id)
}

impl ProvenanceClaim {
    /// Creates a new claim with a random claim ID.
    #[must_use]
    pub fn new(rights_policy: u8) -> Self {
        Self {
            schema_version: PROVENANCE_CLAIM_VERSION,
            claim_id: Self::random_claim_id(),
            rights_policy,
            notice_digest: String::new(),
            content_code: String::new(),
            instance_digest: String::new(),
            format: String::new(),
            width: 0,
            height: 0,
            file_size: 0,
            created_at: 0,
            issuer_id: String::new(),
            software: String::new(),
            parent_claim_id: None,
            statement_uri: None,
        }
    }

    /// Sets the notice digest by computing SHA-256 of the normalized notice text.
    #[must_use]
    pub fn with_notice_digest(mut self, notice_text: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(notice_text);
        let hash: [u8; 32] = hasher.finalize().into();
        self.notice_digest = format!("sha256:{}", hex::encode(hash));
        self
    }

    /// Sets the notice digest from a pre-formatted `"algorithm:hex"` string.
    #[must_use]
    pub fn with_notice_digest_raw(mut self, digest: String) -> Self {
        self.notice_digest = digest;
        self
    }

    /// Sets the content code (e.g. `"iscc:<hex>"` or `"local:<hex>"`).
    #[must_use]
    pub fn with_content_code(mut self, code: String) -> Self {
        self.content_code = code;
        self
    }

    /// Sets the instance digest by computing SHA-256 of the exact file bytes.
    #[must_use]
    pub fn with_instance_digest(mut self, file_bytes: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(file_bytes);
        let hash: [u8; 32] = hasher.finalize().into();
        self.instance_digest = format!("sha256:{}", hex::encode(hash));
        self
    }

    /// Sets the instance digest from a pre-formatted `"sha256:<hex>"` string.
    #[must_use]
    pub fn with_instance_digest_raw(mut self, digest: String) -> Self {
        self.instance_digest = digest;
        self
    }

    /// Sets image source facts.
    #[must_use]
    pub fn with_source_facts(
        mut self,
        format: &str,
        width: u32,
        height: u32,
        file_size: u64,
    ) -> Self {
        self.format = format.to_string();
        self.width = width;
        self.height = height;
        self.file_size = file_size;
        self
    }

    /// Sets the creation time (Unix epoch seconds).
    #[must_use]
    pub fn with_creation_time(mut self, time: u64) -> Self {
        self.created_at = time;
        self
    }

    /// Sets the issuer/key identifier (base64url-encoded).
    #[must_use]
    pub fn with_issuer_id(mut self, issuer_id: String) -> Self {
        self.issuer_id = issuer_id;
        self
    }

    /// Sets the software identifier and version.
    #[must_use]
    pub fn with_software(mut self, software: &str) -> Self {
        self.software = software.to_string();
        self
    }

    /// Sets an optional parent claim reference (base64url-encoded).
    #[must_use]
    pub fn with_parent_claim(mut self, parent_id: String) -> Self {
        self.parent_claim_id = Some(parent_id);
        self
    }

    /// Sets an optional external statement URI.
    #[must_use]
    pub fn with_statement_uri(mut self, uri: &str) -> Self {
        self.statement_uri = Some(uri.to_string());
        self
    }

    pub(crate) fn canonical_json_value(&self, include_claim_id: bool) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        if include_claim_id {
            map.insert(
                "claim_id".into(),
                serde_json::Value::String(hex::encode(self.claim_id)),
            );
        }
        map.insert(
            "content_code".into(),
            serde_json::Value::String(self.content_code.clone()),
        );
        map.insert(
            "created_at".into(),
            serde_json::Value::Number(self.created_at.into()),
        );
        map.insert(
            "file_size".into(),
            serde_json::Value::Number(self.file_size.into()),
        );
        map.insert(
            "format".into(),
            serde_json::Value::String(self.format.clone()),
        );
        map.insert(
            "height".into(),
            serde_json::Value::Number(self.height.into()),
        );
        map.insert(
            "instance_digest".into(),
            serde_json::Value::String(self.instance_digest.clone()),
        );
        map.insert(
            "issuer_id".into(),
            serde_json::Value::String(self.issuer_id.clone()),
        );
        map.insert(
            "notice_digest".into(),
            serde_json::Value::String(self.notice_digest.clone()),
        );
        if let Some(ref parent) = self.parent_claim_id {
            map.insert(
                "parent_claim_id".into(),
                serde_json::Value::String(parent.clone()),
            );
        }
        map.insert(
            "rights_policy".into(),
            serde_json::Value::Number(self.rights_policy.into()),
        );
        map.insert(
            "schema_version".into(),
            serde_json::Value::Number(self.schema_version.into()),
        );
        map.insert(
            "software".into(),
            serde_json::Value::String(self.software.clone()),
        );
        if let Some(ref uri) = self.statement_uri {
            map.insert(
                "statement_uri".into(),
                serde_json::Value::String(uri.clone()),
            );
        }
        map.insert("width".into(), serde_json::Value::Number(self.width.into()));
        serde_json::Value::Object(map)
    }

    /// Compute canonical JSON bytes for hashing and signing; `claim_id` is excluded and unsigned.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        serde_json::to_string(&self.canonical_json_value(false))
            .unwrap_or_else(|_| "{}".to_string())
            .into_bytes()
    }

    /// Compute SHA-256 digest of canonical bytes.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(self.canonical_bytes());
        hasher.finalize().into()
    }

    /// Create a claim ID from OS randomness, returning the `getrandom` error if unavailable.
    pub fn try_random_claim_id() -> Result<[u8; 16], getrandom::Error> {
        let mut id = [0u8; 16];
        getrandom(&mut id)?;
        Ok(id)
    }

    /// Create a claim ID from random bytes, with fallback on failure.
    #[must_use]
    pub fn random_claim_id() -> [u8; 16] {
        if let Ok(id) = Self::try_random_claim_id() {
            return id;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let s = now.as_secs();
        let ns = now.subsec_nanos() as u64;
        let mut x = s ^ (ns.wrapping_mul(0x9E3779B97F4A7C15));
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58476D1CE4E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D049BB133111EB);
        x ^= x >> 31;
        let mut id = [0u8; 16];
        id[..8].copy_from_slice(&x.to_le_bytes());
        id[8..].copy_from_slice(&x.wrapping_mul(0x9E3779B97F4A7C15).to_le_bytes());
        if id == [0u8; 16] {
            id[0] = 42;
        }
        id
    }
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

    #[test]
    fn canonical_bytes_golden_without_claim_id() {
        let claim = fixed_claim();
        let expected = concat!(
            r#"{"content_code":"iscc:test","created_at":1000,"file_size":1024,"#,
            r#""format":"jpeg","height":480,"instance_digest":"sha256:abc","#,
            r#""issuer_id":"issuer","notice_digest":"sha256:def","#,
            r#""parent_claim_id":"parent","rights_policy":1,"schema_version":1,"#,
            r#""software":"test/1.0","statement_uri":"https://example.com/license","#,
            r#""width":640}"#
        );
        assert_eq!(
            String::from_utf8(claim.canonical_bytes()).unwrap(),
            expected
        );
        assert_eq!(
            claim.canonical_json_value(false),
            serde_json::from_str::<serde_json::Value>(expected).unwrap()
        );
    }

    #[test]
    fn canonical_json_value_controls_claim_id() {
        let claim = fixed_claim();
        let with_id = claim.canonical_json_value(true);
        assert_eq!(with_id["claim_id"], "ab".repeat(16));
        let without_id = claim.canonical_json_value(false);
        assert!(without_id.get("claim_id").is_none());
        assert_eq!(
            with_id.as_object().unwrap().len(),
            without_id.as_object().unwrap().len() + 1
        );
    }

    #[test]
    fn canonical_bytes_omits_absent_optional_fields() {
        let mut claim = ProvenanceClaim::new(0);
        claim.claim_id = [0u8; 16];
        assert_eq!(
            String::from_utf8(claim.canonical_bytes()).unwrap(),
            r#"{"content_code":"","created_at":0,"file_size":0,"format":"","height":0,"instance_digest":"","issuer_id":"","notice_digest":"","rights_policy":0,"schema_version":1,"software":"","width":0}"#
        );
    }
}
