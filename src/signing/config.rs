use super::ed25519_impl::{SigningKey, VerifyingKey};

/// Where a signature should be placed relative to the protected image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignaturePlacement {
    /// Embed the signature in the image payload (when capacity permits).
    Embedded,
    /// Store the signature in a detached manifest only.
    Detached,
    /// Embed when capacity permits, otherwise fall back to detached.
    PreferredEmbedded,
}

/// Ed25519 signing key, key ID, and placement preference; contains secret key material and is not serializable.
pub struct SigningConfig {
    signing_key: SigningKey,
    placement: SignaturePlacement,
}

impl std::fmt::Debug for SigningConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SigningConfig")
            .field("key_id", &hex::encode(self.signing_key.key_id()))
            .field("placement", &self.placement)
            .finish_non_exhaustive()
    }
}

impl SigningConfig {
    /// Create a new signing configuration from a signing key.
    #[must_use]
    pub fn new(signing_key: SigningKey, placement: SignaturePlacement) -> Self {
        Self {
            signing_key,
            placement,
        }
    }

    /// Create a signing configuration with preferred-embedded placement.
    #[must_use]
    pub fn with_key(signing_key: SigningKey) -> Self {
        Self {
            signing_key,
            placement: SignaturePlacement::PreferredEmbedded,
        }
    }

    /// Get a reference to the signing key.
    #[must_use]
    pub fn signing_key(&self) -> &SigningKey {
        &self.signing_key
    }

    /// Get the key identifier.
    #[must_use]
    pub fn key_id(&self) -> &[u8] {
        self.signing_key.key_id()
    }

    /// Get the corresponding verifying key.
    #[must_use]
    pub fn verifying_key(&self) -> VerifyingKey {
        self.signing_key.verifying_key()
    }

    /// Get the signature placement preference.
    #[must_use]
    pub fn placement(&self) -> SignaturePlacement {
        self.placement
    }

    /// Set the signature placement preference.
    #[must_use]
    pub fn with_placement(mut self, placement: SignaturePlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Check whether the signature fits the payload capacity using this config's key ID and placement.
    #[must_use]
    pub fn check_capacity(&self, available_bytes: usize) -> super::SignatureCapacity {
        super::check_signature_capacity(available_bytes, self.key_id().len(), self.placement)
    }
}
