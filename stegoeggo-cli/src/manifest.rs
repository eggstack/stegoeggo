#[cfg(feature = "signatures")]
use crate::keys::resolve_key_input;
#[cfg(feature = "signatures")]
use crate::output::config_err;
#[cfg(feature = "signatures")]
use crate::protect::write_atomic;
#[cfg(feature = "signatures")]
use std::fs;
#[cfg(feature = "signatures")]
use std::path::{Path, PathBuf};

// `create_new` rejects dangling symlinks, making the write the authoritative race guard.
#[cfg(feature = "signatures")]
fn create_key_file(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents.as_bytes())
}

#[cfg(feature = "signatures")]
pub(crate) fn handle_keygen(
    output_dir: &PathBuf,
    key_id: &Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    use stegoeggo::signing::SigningKey;

    // Reject over-long key ids here rather than emitting a pair `sign` cannot load.
    if let Some(id) = key_id.as_deref() {
        if id.len() > stegoeggo::signing::MAX_KEY_ID_LENGTH {
            return Err(config_err(format!(
                "key id length {} exceeds maximum {}",
                id.len(),
                stegoeggo::signing::MAX_KEY_ID_LENGTH
            )));
        }
    }

    let private_path = output_dir.join("key_private.pem");
    let public_path = output_dir.join("key_public.pem");
    for path in [&private_path, &public_path] {
        if path.exists() {
            return Err(config_err(format!(
                "refusing to overwrite existing key {}; move or delete it before running keygen",
                path.display()
            )));
        }
    }

    let key = SigningKey::generate()?;
    let verifying_key = key.verifying_key();

    let key_id_hex = key_id
        .as_deref()
        .map(|id| id.to_string())
        .unwrap_or_else(|| hex::encode(key.key_id()));

    fs::create_dir_all(output_dir)?;

    let private_pem = format!(
        "-----BEGIN STEGOEGGO PRIVATE KEY-----\nkey_id:{}\n{}\n-----END STEGOEGGO PRIVATE KEY-----\n",
        key_id_hex,
        hex::encode(key.to_bytes())
    );
    if let Err(error) = create_key_file(&private_path, &private_pem) {
        // Only clean up a file this call created; `AlreadyExists` must not be touched.
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            let _ = fs::remove_file(&private_path);
        }
        return Err(error.into());
    }

    let public_pem = format!(
        "-----BEGIN STEGOEGGO PUBLIC KEY-----\nkey_id:{}\n{}\n-----END STEGOEGGO PUBLIC KEY-----\n",
        key_id_hex,
        hex::encode(verifying_key.as_bytes())
    );
    if let Err(error) = create_key_file(&public_path, &public_pem) {
        // Never leave a private key behind that the existence guard would refuse to overwrite.
        let _ = fs::remove_file(&private_path);
        return Err(error.into());
    }

    println!("Key pair generated:");
    println!("  Private key: {}", private_path.display());
    println!("  Public key:  {}", public_path.display());
    println!("  Key ID:      {}", key_id_hex);

    Ok(())
}

#[cfg(feature = "signatures")]
pub(crate) fn handle_sign(
    manifest_path: &PathBuf,
    key_path: &Path,
    output: &Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    use stegoeggo::detached::{DetachedManifest, PublicKeyEntry, SignatureRecord};
    use stegoeggo::resource_limits::ResourceLimits;
    use stegoeggo::signing::SigningKey;
    use zeroize::Zeroize as _;

    let mut key_bytes = crate::keys::read_key_file(key_path)?;
    let (mut key_body, key_id_line) = parse_key_material(&key_bytes, "BEGIN STEGOEGGO PRIVATE KEY");

    // The CLI is the only layer holding raw key material; clear it before continuing.
    key_bytes.zeroize();
    let mut key_bytes_vec = hex::decode(&key_body).map_err(|e| {
        config_err(format!(
            "Invalid hex key data in {}: {}",
            key_path.display(),
            e
        ))
    })?;
    if key_bytes_vec.len() != 32 {
        key_body.zeroize();
        key_bytes_vec.zeroize();
        return Err(config_err(format!(
            "Private key must be 32 bytes, got {}",
            key_bytes_vec.len()
        )));
    }
    let mut raw_key = [0u8; 32];
    raw_key.copy_from_slice(&key_bytes_vec);
    key_bytes_vec.zeroize();
    key_body.zeroize();

    // `from_bytes` takes the array by value; clear this stack copy after the call.
    let signing_result = SigningKey::from_bytes(raw_key, key_id_line.into_bytes());
    raw_key.zeroize();
    let signing_key =
        signing_result.map_err(|e| config_err(format!("Invalid signing key: {}", e)))?;

    let limits = ResourceLimits::default();
    let manifest_bytes = crate::bounded_read::read_manifest(manifest_path, &limits)?;
    let mut manifest = DetachedManifest::from_json_with_limits(&manifest_bytes, &limits)
        .map_err(|e| config_err(format!("Manifest parsing failed: {}", e)))?;

    let claim_bytes = manifest.claim.canonical_bytes();
    let signature_bytes = signing_key.sign(&claim_bytes);
    let signature_hex = hex::encode(&signature_bytes);

    let key_id = signing_key.verifying_key().key_id().to_vec();

    let sig_record = SignatureRecord {
        algorithm: "ed25519".to_string(),
        key_id,
        signature: signature_hex,
    };
    manifest = manifest.with_signature(sig_record)?;

    let public_key = signing_key.verifying_key();
    let pub_entry = PublicKeyEntry {
        key_id: public_key.key_id().to_vec(),
        algorithm: "ed25519".to_string(),
        key_bytes: hex::encode(public_key.as_bytes()),
    };
    manifest = manifest.with_public_key(pub_entry)?;

    let signed_json = serde_json::to_string_pretty(&manifest)?;
    let out_path = output.as_ref().unwrap_or(manifest_path);
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    write_atomic(out_path, signed_json.as_bytes())?;

    println!("Manifest signed: {}", out_path.display());
    Ok(())
}

#[cfg(feature = "signatures")]
fn load_caller_verifying_keys(
    key_path: &Option<PathBuf>,
) -> Result<Vec<stegoeggo::detached::TrustedVerifyingKey>, Box<dyn std::error::Error>> {
    use stegoeggo::signing::VerifyingKey;

    let Some(key_file) = key_path else {
        return Ok(Vec::new());
    };
    let pub_key_bytes = crate::keys::read_key_file(key_file)?;
    let (hex_pub, key_id_hex) = parse_key_material(&pub_key_bytes, "BEGIN STEGOEGGO PUBLIC KEY");

    let pub_bytes_vec = hex::decode(&hex_pub)
        .map_err(|e| config_err(format!("Invalid hex in public key file: {}", e)))?;
    if pub_bytes_vec.len() != 32 {
        return Err(config_err(format!(
            "Public key must be 32 bytes, got {}",
            pub_bytes_vec.len()
        )));
    }
    let mut raw_pub = [0u8; 32];
    raw_pub.copy_from_slice(&pub_bytes_vec);
    let vk = VerifyingKey::from_bytes(raw_pub, key_id_hex.into_bytes())
        .map_err(|e| config_err(format!("Invalid public key: {e}")))?;
    Ok(vec![stegoeggo::detached::TrustedVerifyingKey {
        key_id: vk.key_id().to_vec(),
        key: vk,
    }])
}

#[cfg(feature = "signatures")]
#[derive(serde::Serialize)]
struct JsonSignatureDetail {
    key_id: String,
    cryptographically_valid: bool,
    key_id_matched: bool,
    key_material_matched: bool,
    trusted: bool,
}

#[cfg(feature = "signatures")]
#[derive(serde::Serialize)]
struct JsonManifestVerify {
    schema_version: u32,
    overall_status: &'static str,
    trust_mode: &'static str,
    instance_digest_match: bool,
    manifest_valid: bool,
    embedded_reference: &'static str,
    signatures_valid: bool,
    trusted: bool,
    evidence_strength: String,
    signatures: Vec<JsonSignatureDetail>,
}

#[cfg(feature = "signatures")]
fn overall_status_label(status: stegoeggo::detached::DetachedOverallStatus) -> &'static str {
    use stegoeggo::detached::DetachedOverallStatus;
    match status {
        DetachedOverallStatus::VerifiedTrusted => "verified_trusted",
        DetachedOverallStatus::VerifiedUntrusted => "verified_untrusted",
        DetachedOverallStatus::InvalidConfiguration => "invalid_configuration",
        DetachedOverallStatus::BindingFailure => "binding_failure",
        DetachedOverallStatus::SignatureFailure => "signature_failure",
        DetachedOverallStatus::EmbeddedReferenceFailure => "embedded_reference_failure",
        DetachedOverallStatus::KeyMaterialMismatch => "key_material_mismatch",
    }
}

#[cfg(feature = "signatures")]
fn embedded_reference_label(
    status: stegoeggo::detached::verify::EmbeddedReferenceStatus,
) -> &'static str {
    use stegoeggo::detached::verify::EmbeddedReferenceStatus;
    match status {
        EmbeddedReferenceStatus::NotProvided => "not_provided",
        EmbeddedReferenceStatus::Stripped => "stripped",
        EmbeddedReferenceStatus::VersionMismatch => "version_mismatch",
        EmbeddedReferenceStatus::DigestMismatch => "digest_mismatch",
        EmbeddedReferenceStatus::Malformed => "malformed",
        #[allow(deprecated)]
        EmbeddedReferenceStatus::Present => "present",
        EmbeddedReferenceStatus::PresentValid => "present_valid",
        EmbeddedReferenceStatus::AuthenticationKeyMissing => "authentication_key_missing",
        EmbeddedReferenceStatus::AuthenticationFailed => "authentication_failed",
        EmbeddedReferenceStatus::UnsupportedVersion => "unsupported_version",
    }
}

#[cfg(feature = "signatures")]
fn render_manifest_verification_json(
    manifest: &stegoeggo::detached::DetachedManifest,
    result: &stegoeggo::detached::verify::ManifestVerification,
    overall: stegoeggo::detached::DetachedOverallStatus,
    trust_mode: &'static str,
) -> Result<(), serde_json::Error> {
    let status_str = overall_status_label(overall);
    let embedded_ref = embedded_reference_label(result.embedded_reference_status);
    let sigs_valid = result
        .report
        .signatures()
        .iter()
        .any(|s| s.cryptographically_valid());
    let trusted = result.report.trust().trusted();
    let sig_details: Vec<JsonSignatureDetail> = result
        .report
        .signatures()
        .iter()
        .map(|s| JsonSignatureDetail {
            key_id: hex::encode(s.public_key_id().unwrap_or(&[])),
            cryptographically_valid: s.cryptographically_valid(),
            key_id_matched: s.key_id_matched(),
            key_material_matched: s.key_material_matched(),
            trusted: s.trusted(),
        })
        .collect();

    let json = JsonManifestVerify {
        schema_version: manifest.schema_version as u32,
        overall_status: status_str,
        trust_mode,
        instance_digest_match: result.instance_digest_match,
        manifest_valid: result.manifest_valid,
        embedded_reference: embedded_ref,
        signatures_valid: sigs_valid,
        trusted,
        evidence_strength: format!("{:?}", result.report.evidence_strength()),
        signatures: sig_details,
    };
    println!("{}", serde_json::to_string_pretty(&json)?);
    Ok(())
}

#[cfg(feature = "signatures")]
fn render_manifest_verification_text(
    manifest: &stegoeggo::detached::DetachedManifest,
    result: &stegoeggo::detached::verify::ManifestVerification,
    overall: stegoeggo::detached::DetachedOverallStatus,
    trust_mode: &'static str,
) {
    println!("Manifest schema version: {}", manifest.schema_version);
    println!(
        "Claim ID (unsigned label, not covered by the signature): {}",
        hex::encode(manifest.claim.claim_id)
    );
    println!("Instance digest: {}", manifest.claim.instance_digest);
    println!("Format: {}", manifest.claim.format);
    println!(
        "Dimensions: {}x{}",
        manifest.claim.width, manifest.claim.height
    );
    println!("File size: {} bytes", manifest.claim.file_size);
    println!("Rights policy: {}", manifest.claim.rights_policy);
    println!("Software: {}", manifest.claim.software);

    if result.instance_digest_match {
        println!("\nImage digest: MATCH");
    } else {
        println!("\nImage digest: MISMATCH");
    }

    println!(
        "\nManifest valid: {}",
        if result.manifest_valid { "YES" } else { "NO" }
    );

    if manifest.signatures.is_empty() {
        println!("Signatures: None");
    } else {
        println!("Signatures: {} total", manifest.signatures.len());
        for (i, sig) in result.report.signatures().iter().enumerate() {
            println!("  [{}] algorithm: ed25519", i);
            println!(
                "      key_id: {}",
                hex::encode(sig.public_key_id().unwrap_or(&[]))
            );
            println!(
                "      cryptographically_valid: {}",
                sig.cryptographically_valid()
            );
            println!("      key_id_matched: {}", sig.key_id_matched());
            println!("      key_material_matched: {}", sig.key_material_matched());
            println!("      trusted: {}", sig.trusted());
        }
    }

    println!(
        "\nEmbedded reference: {:?}",
        result.embedded_reference_status
    );
    println!(
        "Trust: {} (mode: {})",
        if result.report.trust().trusted() {
            "TRUSTED"
        } else {
            "UNTRUSTED"
        },
        trust_mode
    );
    println!("Evidence strength: {:?}", result.report.evidence_strength());
    println!("Overall status: {:?}", overall);

    for diag in result.report.diagnostics() {
        println!("  [{:?}] {}", diag.level(), diag.message());
    }
}

#[cfg(feature = "signatures")]
pub(crate) fn handle_verify_manifest(
    manifest_path: &Path,
    image_path: &Path,
    key_path: &Option<PathBuf>,
    payload_key: Option<String>,
    json_output: bool,
) -> Result<i32, Box<dyn std::error::Error>> {
    use stegoeggo::detached::verify::{
        verify_detached_manifest_with_options, DetachedVerificationOptions,
    };
    use stegoeggo::detached::DetachedManifest;
    use stegoeggo::resource_limits::ResourceLimits;

    let limits = ResourceLimits::default();
    let manifest_bytes = crate::bounded_read::read_manifest(manifest_path, &limits)?;
    let manifest = DetachedManifest::from_json_with_limits(&manifest_bytes, &limits)
        .map_err(|e| config_err(format!("Manifest parsing failed: {}", e)))?;

    let image_bytes = crate::bounded_read::read_image(image_path, &limits)?;

    let caller_keys = load_caller_verifying_keys(key_path)?;
    let payload_mac_key = resolve_key_input(&payload_key, "")?;

    let options = DetachedVerificationOptions {
        trust_policy: None,
        caller_verifying_keys: &caller_keys,
        payload_mac_key: payload_mac_key.as_deref(),
        limits: Some(&limits),
    };
    let result = verify_detached_manifest_with_options(&image_bytes, &manifest, &options);
    let overall = result.overall_status();
    let trust_mode = if caller_keys.is_empty() {
        "none"
    } else {
        "caller_verifying_key"
    };

    if json_output {
        render_manifest_verification_json(&manifest, &result, overall, trust_mode)?;
    } else {
        render_manifest_verification_text(&manifest, &result, overall, trust_mode);
    }

    Ok(overall.exit_code())
}

#[cfg(feature = "signatures")]
fn parse_key_material(key_bytes: &[u8], begin_tag: &str) -> (String, String) {
    let key_text = String::from_utf8_lossy(key_bytes);
    extract_pem_field(&key_text, begin_tag)
        .and_then(|block| {
            let key_id = block
                .lines()
                .find(|l| l.starts_with("key_id:"))
                .map(|l| l.strip_prefix("key_id:").unwrap_or("").to_string());
            let key_hex: String = block
                .lines()
                .filter(|l| !l.starts_with("key_id:"))
                .collect::<Vec<_>>()
                .join("")
                .trim()
                .to_string();
            if key_hex.is_empty() {
                None
            } else {
                Some((key_hex, key_id.unwrap_or_default()))
            }
        })
        .unwrap_or_else(|| (key_text.trim().to_string(), String::new()))
}

#[cfg(feature = "signatures")]
pub(crate) fn extract_pem_field(pem_str: &str, begin_tag: &str) -> Option<String> {
    let start_marker = format!("-----{}-----", begin_tag);
    let end_marker = start_marker.replacen("BEGIN", "END", 1);

    let start = pem_str.find(&start_marker)? + start_marker.len();
    let end = pem_str[start..].find(&end_marker)? + start;
    Some(pem_str[start..end].trim().to_string())
}

#[cfg(all(test, feature = "signatures"))]
mod tests {
    use super::*;

    #[test]
    fn test_extract_pem_field_end_before_begin_returns_none() {
        let pem = "-----END STEGOEGGO PRIVATE KEY-----\nabc\n";
        assert_eq!(extract_pem_field(pem, "BEGIN STEGOEGGO PRIVATE KEY"), None);
    }

    #[test]
    fn test_extract_pem_field_normal_block() {
        let pem = "-----BEGIN STEGOEGGO PRIVATE KEY-----\nkey_id:abcd\n1234\n-----END STEGOEGGO PRIVATE KEY-----\n";
        assert_eq!(
            extract_pem_field(pem, "BEGIN STEGOEGGO PRIVATE KEY"),
            Some("key_id:abcd\n1234".to_string())
        );
    }

    #[test]
    fn parse_key_material_extracts_pem_block() {
        let pem = b"-----BEGIN STEGOEGGO PUBLIC KEY-----\nkey_id:abcd\n1234\n-----END STEGOEGGO PUBLIC KEY-----\n";
        assert_eq!(
            parse_key_material(pem, "BEGIN STEGOEGGO PUBLIC KEY"),
            ("1234".to_string(), "abcd".to_string())
        );
    }

    #[test]
    fn parse_key_material_falls_back_to_trimmed_raw_text() {
        assert_eq!(
            parse_key_material(b"  1234  \n", "BEGIN STEGOEGGO PUBLIC KEY"),
            ("1234".to_string(), String::new())
        );
    }
}
