//! Ed25519 signing support for provenance claims (feature `signatures`).

#[cfg(feature = "signatures")]
mod ed25519_impl;

#[cfg(feature = "signatures")]
/// Signing configuration bundling key material, key identifier, and placement preference.
pub mod config;

#[cfg(feature = "signatures")]
pub use ed25519_impl::*;

#[cfg(feature = "signatures")]
pub use config::{SignaturePlacement, SigningConfig};

/// Byte overhead for an embedded Ed25519 signature (tag + public-key + signature extensions).
#[cfg(feature = "signatures")]
pub const ED25519_OVERHEAD_BYTES: usize = 64 + 36 + 68;

/// Result of checking whether an Ed25519 signature fits within payload capacity.
#[cfg(feature = "signatures")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureCapacity {
    /// The signature fits; use embedded placement.
    FitsEmbedded,
    /// The signature does not fit; use detached placement.
    NeedsDetached,
}

/// Check whether an Ed25519 signature fits the payload capacity for the requested placement.
#[cfg(feature = "signatures")]
#[must_use]
pub fn check_signature_capacity(
    available_bytes: usize,
    key_id_len: usize,
    placement: SignaturePlacement,
) -> SignatureCapacity {
    match placement {
        SignaturePlacement::Detached => SignatureCapacity::NeedsDetached,
        SignaturePlacement::Embedded | SignaturePlacement::PreferredEmbedded => {
            let needed =
                crate::payload_v3::types::V3_CORE_SIZE + key_id_len + ED25519_OVERHEAD_BYTES;
            if available_bytes >= needed {
                SignatureCapacity::FitsEmbedded
            } else {
                SignatureCapacity::NeedsDetached
            }
        }
    }
}
