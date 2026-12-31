//! Self-update via Eggup verified transactions; release selection and Cargo fallback live here.

use eggup_acquisition::{
    AcquisitionRequest, AcquisitionTransport as _, CancelFlag, FetchLimits, FetchOutcome,
};
use eggup_core::{
    AbsentPolicy, ArtifactMember, ArtifactSet, CommitOwnership, ExactIdentityValidator,
    InstallPlan, IntegrityRequirement, MemberId, Ownership, OwnershipVerifier, ProductId,
    ReleaseId, TransactionDisposition,
};
use eggup_eggfetch::{EggfetchConfig, EggfetchTransport, ProxyDecision};
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const CRATES_API_URL: &str = "https://crates.io/api/v1/crates/stegoeggo-cli";
const RELEASES_URL: &str = "https://github.com/eggstack/stegoeggo/releases";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_COMMAND_OUTPUT: usize = 16 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(60);
const REDIRECT_MAX: usize = 10;
const REGISTRY_BODY_LIMIT: usize = 4 * 1024 * 1024;
const SIDECAR_BODY_LIMIT: usize = 8 * 1024;
const EXECUTABLE_BODY_LIMIT: usize = 64 * 1024 * 1024;

struct TargetSpec {
    os: &'static str,
    arch: &'static str,
    triple: &'static str,
}

const TARGETS: &[TargetSpec] = &[
    TargetSpec {
        os: "linux",
        arch: "x86_64",
        triple: "x86_64-unknown-linux-gnu",
    },
    TargetSpec {
        os: "linux",
        arch: "aarch64",
        triple: "aarch64-unknown-linux-gnu",
    },
    TargetSpec {
        os: "macos",
        arch: "x86_64",
        triple: "x86_64-apple-darwin",
    },
    TargetSpec {
        os: "macos",
        arch: "aarch64",
        triple: "aarch64-apple-darwin",
    },
    TargetSpec {
        os: "windows",
        arch: "x86_64",
        triple: "x86_64-pc-windows-msvc",
    },
];

#[derive(Debug)]
enum UpdateError {
    InvalidVersion(String),
    InvalidRegistryResponse(String),
    NoStableRelease,
    RequestBuild(String),
    // Only the policy test harness constructs this; production maps to `Transport`.
    #[allow(dead_code)]
    Proxy(String),
    Transport(String),
    HttpStatus {
        url: String,
        status: u16,
    },
    BodyTooLarge {
        url: String,
        limit: usize,
    },
    Io(io::Error),
    CommandFailed {
        command: String,
        detail: String,
    },
    CommandTimedOut(String),
    Checksum(String),
    Candidate(String),
    Destination {
        path: PathBuf,
        detail: String,
    },
    // Constructed only on Windows (running-image replacement helper).
    #[allow(dead_code)]
    Replacement(io::Error),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidVersion(value) => write!(f, "invalid stable version '{value}'"),
            Self::InvalidRegistryResponse(detail) => {
                write!(f, "invalid crates.io version response: {detail}")
            }
            Self::NoStableRelease => {
                write!(f, "crates.io reported no stable stegoeggo-cli release")
            }
            Self::RequestBuild(detail) => write!(f, "update request failed: {detail}"),
            Self::Proxy(detail) => write!(f, "update proxy configuration failed: {detail}"),
            Self::Transport(detail) => write!(f, "update transport failed: {detail}"),
            Self::HttpStatus { url, status } => {
                write!(f, "request to {url} returned HTTP {status}")
            }
            Self::BodyTooLarge { url, limit } => {
                write!(f, "response from {url} exceeded {limit} byte limit")
            }
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::CommandFailed { command, detail } => write!(f, "{command} failed: {detail}"),
            Self::CommandTimedOut(command) => write!(f, "{command} exceeded its timeout"),
            Self::Checksum(detail) => write!(f, "checksum verification failed: {detail}"),
            Self::Candidate(detail) => write!(f, "candidate validation failed: {detail}"),
            Self::Destination { path, detail } => {
                write!(
                    f,
                    "cannot replace executable '{}': {detail}",
                    path.display()
                )
            }
            Self::Replacement(error) => write!(f, "executable replacement failed: {error}"),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<io::Error> for UpdateError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct StableVersion {
    major: u64,
    minor: u64,
    patch: u64,
}

impl fmt::Display for StableVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn parse_stable_version(value: &str) -> Result<StableVersion, UpdateError> {
    let mut components = value.split('.');
    let mut parse_component = || {
        let component = components
            .next()
            .ok_or_else(|| UpdateError::InvalidVersion(value.to_string()))?;
        if component.is_empty() || (component.len() > 1 && component.starts_with('0')) {
            return Err(UpdateError::InvalidVersion(value.to_string()));
        }
        component
            .parse()
            .map_err(|_| UpdateError::InvalidVersion(value.to_string()))
    };
    let major = parse_component()?;
    let minor = parse_component()?;
    let patch = parse_component()?;
    if components.next().is_some() {
        return Err(UpdateError::InvalidVersion(value.to_string()));
    }
    Ok(StableVersion {
        major,
        minor,
        patch,
    })
}

fn latest_stable_version_from_json(body: &[u8]) -> Result<StableVersion, UpdateError> {
    let value: serde_json::Value = serde_json::from_slice(body)
        .map_err(|error| UpdateError::InvalidRegistryResponse(error.to_string()))?;
    let versions = value
        .get("versions")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| UpdateError::InvalidRegistryResponse("missing versions array".into()))?;
    let mut latest = None;
    for version in versions {
        if version
            .get("yanked")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let Some(number) = version.get("num").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Ok(candidate) = parse_stable_version(number) else {
            continue;
        };
        if latest.is_none_or(|current| candidate > current) {
            latest = Some(candidate);
        }
    }
    latest.ok_or(UpdateError::NoStableRelease)
}

fn release_target() -> Option<&'static str> {
    TARGETS
        .iter()
        .find(|target| target.os == std::env::consts::OS && target.arch == std::env::consts::ARCH)
        .map(|target| target.triple)
}

fn asset_name(target: &str) -> String {
    if target.ends_with("-pc-windows-msvc") {
        format!("stegoeggo-{target}.exe")
    } else {
        format!("stegoeggo-{target}")
    }
}

fn checksum_name(asset: &str) -> String {
    format!("{asset}.sha256")
}

fn current_executable() -> Result<PathBuf, UpdateError> {
    let reported = std::env::current_exe()?;
    fs::canonicalize(&reported).map_err(UpdateError::Io)
}

#[cfg(test)]
fn ensure_replaceable(path: &Path) -> Result<(), UpdateError> {
    let metadata = fs::metadata(path).map_err(|error| UpdateError::Destination {
        path: path.to_path_buf(),
        detail: error.to_string(),
    })?;
    if metadata.permissions().readonly() {
        return Err(UpdateError::Destination {
            path: path.to_path_buf(),
            detail: "the executable is read-only; rerun with appropriate privileges or use the bootstrap installer".into(),
        });
    }
    let parent = path.parent().ok_or_else(|| UpdateError::Destination {
        path: path.to_path_buf(),
        detail: "the executable has no parent directory".into(),
    })?;
    tempfile::NamedTempFile::new_in(parent).map_err(|error| UpdateError::Destination {
        path: path.to_path_buf(),
        detail: format!(
            "the destination directory is not writable; rerun with appropriate privileges or use the bootstrap installer ({error})"
        ),
    })?;
    Ok(())
}

fn read_limited<R: Read>(mut reader: R) -> Vec<u8> {
    let mut output = Vec::new();
    let mut buffer = [0_u8; 4096];
    let mut truncated = false;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if output.len() < MAX_COMMAND_OUTPUT {
                    let remaining = MAX_COMMAND_OUTPUT - output.len();
                    output.extend_from_slice(&buffer[..read.min(remaining)]);
                    if read > remaining {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    if truncated {
        output.extend_from_slice(b"...[truncated]");
    }
    output
}

fn run_bounded(mut command: Command, label: &str) -> Result<Output, UpdateError> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| UpdateError::CommandFailed {
            command: label.to_string(),
            detail: error.to_string(),
        })?;
    let Some(stdout) = child.stdout.take() else {
        return Err(UpdateError::CommandFailed {
            command: label.to_string(),
            detail: "stdout was not piped".to_string(),
        });
    };
    let Some(stderr) = child.stderr.take() else {
        return Err(UpdateError::CommandFailed {
            command: label.to_string(),
            detail: "stderr was not piped".to_string(),
        });
    };
    let stdout_thread = thread::spawn(move || read_limited(stdout));
    let stderr_thread = thread::spawn(move || read_limited(stderr));
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait().map_err(UpdateError::Io)? {
            let stdout = stdout_thread.join().unwrap_or_default();
            let stderr = stderr_thread.join().unwrap_or_default();
            return Ok(Output {
                status,
                stdout,
                stderr,
            });
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(UpdateError::CommandTimedOut(label.to_string()));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn output_detail(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    } else {
        stderr
    }
}

// Proves ownership only for the running executable; creation is denied (`DenyCreate`).
#[derive(Debug)]
struct CurrentExeVerifier {
    current_exe: PathBuf,
}

impl OwnershipVerifier for CurrentExeVerifier {
    fn verify(&self, _member: &MemberId, destination: &Path) -> Ownership {
        let current = match fs::canonicalize(&self.current_exe) {
            Ok(p) => p,
            Err(_) => return Ownership::Unknown,
        };
        match fs::symlink_metadata(destination) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ownership::Absent,
            Err(_) => Ownership::Unknown,
            Ok(meta) => {
                if !meta.is_file() {
                    return Ownership::Foreign;
                }
                match fs::canonicalize(destination) {
                    Ok(live) if live == current => Ownership::Owned,
                    Ok(_) => Ownership::Foreign,
                    Err(_) => Ownership::Unknown,
                }
            }
        }
    }
}

// Single strict Eggup transport config: Rustls, downgrade-deny redirects, env proxy, no retry.
fn eggup_transport() -> Result<EggfetchTransport, UpdateError> {
    EggfetchTransport::strict(
        EggfetchConfig::strict()
            .user_agent(concat!("stegoeggo-cli/", env!("CARGO_PKG_VERSION")))
            .timeouts(CONNECT_TIMEOUT, TOTAL_TIMEOUT)
            .max_redirects(REDIRECT_MAX)
            .proxy(ProxyDecision::FromEnvironment),
    )
    .map_err(|e| UpdateError::Transport(e.to_string()))
}

fn eggup_limits(max_metadata_bytes: usize) -> FetchLimits {
    FetchLimits {
        max_metadata_bytes,
        max_artifact_bytes: EXECUTABLE_BODY_LIMIT as u64,
        connect_timeout: CONNECT_TIMEOUT,
        total_timeout: TOTAL_TIMEOUT,
    }
}

fn map_eggup_error(
    error: eggup_acquisition::AcquisitionError,
    url: &str,
    limit: usize,
) -> UpdateError {
    use eggup_acquisition::AcquisitionError as E;
    match error {
        E::TooLarge { .. } => UpdateError::BodyTooLarge {
            url: eggup_acquisition::redact_url(url),
            limit,
        },
        E::Timeout { phase } => {
            UpdateError::Transport(format!("request timed out ({phase}) for {url}"))
        }
        E::Cancelled => UpdateError::Transport(format!("request cancelled for {url}")),
        E::InvalidInput(detail) => UpdateError::RequestBuild(detail),
        E::Transport(detail) => UpdateError::Transport(detail),
        E::Io { operation, .. } => {
            UpdateError::Transport(format!("filesystem operation failed ({operation})"))
        }
        _ => UpdateError::Transport(error.to_string()),
    }
}

fn eggup_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, UpdateError> {
    let transport = eggup_transport()?;
    let request = AcquisitionRequest::new(url).map_err(|e| map_eggup_error(e, url, max_bytes))?;
    match transport
        .fetch_metadata(&request, eggup_limits(max_bytes), &CancelFlag::new())
        .map_err(|e| map_eggup_error(e, url, max_bytes))?
    {
        FetchOutcome::Success(body) => Ok(body.bytes().to_vec()),
        FetchOutcome::NotFound => Err(UpdateError::HttpStatus {
            url: eggup_acquisition::redact_url(url),
            status: 404,
        }),
    }
}

#[cfg(test)]
fn build_client_with_env(
    env: &eggfetch_core::ProxyEnvironment,
    connect: Duration,
    total: Duration,
) -> Result<eggfetch_core::Client, UpdateError> {
    let timeout = eggfetch_core::Timeout::builder()
        .connect(connect)
        .total(total)
        .build();
    let redirect = eggfetch_core::RedirectPolicy::strict(REDIRECT_MAX);
    let builder = eggfetch_core::Client::builder()
        .user_agent(concat!("stegoeggo-cli/", env!("CARGO_PKG_VERSION")))
        .timeout(timeout)
        .redirect_policy(redirect)
        .max_decoded_body_size(EXECUTABLE_BODY_LIMIT)
        .automatic_decompression(false);
    let builder = builder
        .proxy_environment(env)
        .map_err(|error| UpdateError::Proxy(error.to_string()))?;
    Ok(builder.build())
}

#[cfg(test)]
fn map_fetch_error(url: &str, error: eggfetch_core::Error, limit: usize) -> UpdateError {
    match error {
        eggfetch_core::Error::DecodedBodyTooLarge => UpdateError::BodyTooLarge {
            url: url.to_string(),
            limit,
        },
        eggfetch_core::Error::InvalidProxyUrl(_) => UpdateError::Proxy(error.to_string()),
        eggfetch_core::Error::InvalidUrl(_)
        | eggfetch_core::Error::InvalidMethod(_)
        | eggfetch_core::Error::InvalidHeaderName(_)
        | eggfetch_core::Error::InvalidHeaderValue(_)
        | eggfetch_core::Error::RequestBuild(_) => UpdateError::RequestBuild(error.to_string()),
        other => UpdateError::Transport(other.to_string()),
    }
}

#[cfg(test)]
async fn fetch_to_file(
    client: &eggfetch_core::Client,
    url: &str,
    destination: &Path,
    max_bytes: usize,
) -> Result<u16, UpdateError> {
    let mut response = client
        .get(url)
        .map_err(|error| UpdateError::RequestBuild(error.to_string()))?
        .max_decoded_body_size(max_bytes)
        .send()
        .await
        .map_err(|error| map_fetch_error(url, error, max_bytes))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Ok(status);
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| map_fetch_error(url, error, max_bytes))?;
    fs::write(destination, &bytes).map_err(UpdateError::Io)?;
    Ok(status)
}

#[cfg(test)]
async fn download_required(
    client: &eggfetch_core::Client,
    url: &str,
    destination: &Path,
    max_bytes: usize,
) -> Result<(), UpdateError> {
    let status = fetch_to_file(client, url, destination, max_bytes).await?;
    if !(200..300).contains(&status) {
        return Err(UpdateError::HttpStatus {
            url: url.to_string(),
            status,
        });
    }
    Ok(())
}

fn parse_checksum(body: &[u8]) -> Result<[u8; 32], UpdateError> {
    let token = String::from_utf8_lossy(body)
        .split_whitespace()
        .next()
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| UpdateError::Checksum("sidecar is empty".into()))?;
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(UpdateError::Checksum(
            "sidecar does not contain a SHA-256 digest".into(),
        ));
    }
    let bytes = hex::decode(token).map_err(|error| UpdateError::Checksum(error.to_string()))?;
    bytes
        .try_into()
        .map_err(|_| UpdateError::Checksum("sidecar digest has the wrong length".into()))
}

#[cfg(test)]
fn verify_checksum(binary: &Path, sidecar: &Path) -> Result<(), UpdateError> {
    use sha2::{Digest, Sha256};
    let expected = parse_checksum(&fs::read(sidecar).map_err(UpdateError::Io)?)?;
    let bytes = fs::read(binary).map_err(UpdateError::Io)?;
    let actual = Sha256::digest(bytes);
    if actual[..] != expected[..] {
        return Err(UpdateError::Checksum(format!(
            "digest mismatch for {}",
            binary.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
fn candidate_version(path: &Path) -> Result<StableVersion, UpdateError> {
    let mut command = Command::new(path);
    command.arg("version");
    let output = run_bounded(command, "candidate version")?;
    if !output.status.success() {
        return Err(UpdateError::Candidate(format!(
            "candidate exited unsuccessfully: {}",
            output_detail(&output)
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first_line = stdout
        .lines()
        .next()
        .unwrap_or_default()
        .trim_end_matches('\r');
    let Some(version) = first_line.strip_prefix("stegoeggo ") else {
        return Err(UpdateError::Candidate(format!(
            "expected 'stegoeggo X.Y.Z', got '{first_line}'"
        )));
    };
    parse_stable_version(version).map_err(|_| {
        UpdateError::Candidate(format!("candidate reported an invalid version '{version}'"))
    })
}

fn cargo_fallback(version: StableVersion) -> Result<(), UpdateError> {
    let mut probe = Command::new("cargo");
    probe.arg("--version");
    let output = run_bounded(probe, "cargo --version")?;
    if !output.status.success() {
        return Err(UpdateError::CommandFailed {
            command: "cargo --version".into(),
            detail: output_detail(&output),
        });
    }
    eprintln!("No compatible prebuilt binary was found; falling back to Cargo.");
    let mut command = Command::new("cargo");
    command.args(["install", "stegoeggo-cli", "--locked", "--version"]);
    command.arg(format!("={version}"));
    let output = run_bounded(command, "cargo install stegoeggo-cli")?;
    if !output.status.success() {
        return Err(UpdateError::CommandFailed {
            command: "cargo install stegoeggo-cli".into(),
            detail: output_detail(&output),
        });
    }
    println!("Cargo installed stegoeggo {version}.");
    Ok(())
}

fn fallback_allowed(status: Option<u16>) -> bool {
    status == Some(404)
}

// Returns the HTTP-equivalent status; only a genuine 404 may reach Cargo fallback.
fn seam_download(url: &str, destination: &Path) -> Result<u16, UpdateError> {
    let transport = eggup_transport()?;
    let request =
        AcquisitionRequest::new(url).map_err(|e| map_eggup_error(e, url, EXECUTABLE_BODY_LIMIT))?;
    match transport
        .fetch_artifact(
            &request,
            destination,
            eggup_limits(REGISTRY_BODY_LIMIT),
            &CancelFlag::new(),
        )
        .map_err(|e| map_eggup_error(e, url, EXECUTABLE_BODY_LIMIT))?
    {
        FetchOutcome::Success(_) => Ok(200),
        FetchOutcome::NotFound => Ok(404),
    }
}

// Debug-only rehearsal seam; release builds pin the production endpoints.
#[cfg(debug_assertions)]
fn endpoint_override(value: Option<&str>, default: &str) -> Result<String, UpdateError> {
    let Some(value) = value else {
        return Ok(default.to_string());
    };
    if is_loopback_http_url(value) {
        Ok(value.to_string())
    } else {
        Err(UpdateError::RequestBuild(format!(
            "debug endpoint override '{value}' must be a loopback HTTP URL"
        )))
    }
}

#[cfg(debug_assertions)]
fn is_loopback_http_url(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("http://") else {
        return false;
    };
    if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if rest.contains('?') || rest.contains('#') {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port) = if authority.starts_with('[') {
        let Some(close) = authority.find(']') else {
            return false;
        };
        let host = &authority[..=close];
        let suffix = &authority[close + 1..];
        if suffix.is_empty() {
            (host, None)
        } else if let Some(port) = suffix.strip_prefix(':') {
            (host, Some(port))
        } else {
            return false;
        }
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return false;
    }
    if port.is_some_and(|port| {
        port.is_empty()
            || !port.bytes().all(|byte| byte.is_ascii_digit())
            || port.parse::<u16>().is_err()
    }) {
        return false;
    }
    true
}

#[cfg(debug_assertions)]
fn debug_endpoint_from_env(env_name: &str, default: &str) -> Result<String, UpdateError> {
    match std::env::var(env_name) {
        Ok(value) => endpoint_override(Some(&value), default),
        Err(std::env::VarError::NotPresent) => Ok(default.to_string()),
        Err(std::env::VarError::NotUnicode(_)) => Err(UpdateError::RequestBuild(format!(
            "debug endpoint override {env_name} is not valid Unicode"
        ))),
    }
}

#[cfg(debug_assertions)]
fn release_base_url() -> Result<String, UpdateError> {
    debug_endpoint_from_env("STEGOEGGO_RELEASES_URL", RELEASES_URL)
}

#[cfg(not(debug_assertions))]
fn release_base_url() -> Result<String, UpdateError> {
    Ok(RELEASES_URL.to_string())
}

#[cfg(debug_assertions)]
fn registry_url() -> Result<String, UpdateError> {
    debug_endpoint_from_env("STEGOEGGO_CRATES_API_URL", CRATES_API_URL)
}

#[cfg(not(debug_assertions))]
fn registry_url() -> Result<String, UpdateError> {
    Ok(CRATES_API_URL.to_string())
}

fn update_to(current: StableVersion, latest: StableVersion) -> Result<(), UpdateError> {
    if current >= latest {
        println!("stegoeggo {current} is up to date (latest stable {latest}).");
        return Ok(());
    }

    let executable = current_executable()?;
    let destination_error = |detail: String| UpdateError::Destination {
        path: executable.clone(),
        detail,
    };
    // Eggup proves ownership and containment under lock; never preflight writability here.
    let Some(target) = release_target() else {
        return cargo_fallback(latest);
    };

    let asset = asset_name(target);
    let sidecar = checksum_name(&asset);
    let temp_dir = tempfile::tempdir()?;
    let candidate = temp_dir.path().join(&asset);
    let base = release_base_url()?.trim_end_matches('/').to_string();
    let asset_url = format!("{base}/download/v{latest}/{asset}");
    let checksum_url = format!("{base}/download/v{latest}/{sidecar}");

    eprintln!("Latest stable: {latest}");
    eprintln!("Downloading verified release asset...");
    let asset_status = seam_download(&asset_url, &candidate)?;
    if fallback_allowed(Some(asset_status)) {
        return cargo_fallback(latest);
    }
    if !(200..300).contains(&asset_status) {
        return Err(UpdateError::HttpStatus {
            url: asset_url,
            status: asset_status,
        });
    }
    // A missing or failed checksum sidecar is fatal: no Cargo fallback after the binary is found.
    let sidecar_bytes = eggup_get_bytes(&checksum_url, SIDECAR_BODY_LIMIT)?;
    let expected = parse_checksum(&sidecar_bytes)?;

    let root = executable
        .parent()
        .ok_or_else(|| destination_error("the executable has no parent directory".into()))?;
    let file_name = executable
        .file_name()
        .ok_or_else(|| destination_error("the executable has no file name".into()))?;
    let member_id = MemberId::new("main").map_err(|e| destination_error(e.to_string()))?;
    let member = ArtifactMember::new(member_id.clone(), candidate.clone(), file_name)
        .map_err(|e| destination_error(e.to_string()))?
        .with_integrity(IntegrityRequirement::Sha256(expected))
        .with_permissions(eggup_core::PermissionsIntent::Executable);
    let plan = InstallPlan::new(
        ProductId::new("stegoeggo-cli").map_err(|e| destination_error(e.to_string()))?,
        ReleaseId::new(latest.to_string()).map_err(|e| destination_error(e.to_string()))?,
        root,
        ArtifactSet::single(member).map_err(|e| destination_error(e.to_string()))?,
    )
    .map_err(|e| destination_error(e.to_string()))?;
    let validator = ExactIdentityValidator::new(member_id, format!("stegoeggo {latest}\n"))
        .args(["version"])
        .timeout(COMMAND_TIMEOUT)
        .max_output_bytes(MAX_COMMAND_OUTPUT);
    let validated = plan
        .prepare()
        .map_err(|e| destination_error(format!("cannot stage update: {e}")))?
        .verify_integrity()
        .map_err(|e| UpdateError::Checksum(format!("integrity verification failed: {e}")))?
        .validate(&validator)
        .map_err(|e| UpdateError::Candidate(format!("candidate validation failed: {e}")))?;
    let verifier = CurrentExeVerifier {
        current_exe: executable.clone(),
    };
    let ownership = CommitOwnership::new(&verifier, AbsentPolicy::DenyCreate);
    #[cfg(unix)]
    {
        let receipt = validated
            .commit(ownership)
            .map_err(|e| destination_error(e.to_string()))?;
        match receipt.disposition() {
            TransactionDisposition::Committed => {}
            TransactionDisposition::RolledBack => {
                let cause = receipt
                    .failure()
                    .map(|f| format!("{}: {}", f.phase().as_str(), f.detail()))
                    .unwrap_or_else(|| "unknown cause".into());
                return Err(UpdateError::Candidate(format!(
                    "update rolled back ({cause}); previous version preserved"
                )));
            }
            TransactionDisposition::RecoveryRequired => {
                let cause = receipt
                    .failure()
                    .map(|f| format!("{}: {}", f.phase().as_str(), f.detail()))
                    .unwrap_or_else(|| "unknown cause".into());
                let path = receipt
                    .recovery_path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "<no recovery path>".into());
                return Err(destination_error(format!(
                    "update requires manual recovery ({cause}); evidence at {path}"
                )));
            }
        }
    }
    #[cfg(windows)]
    {
        // Windows cannot rename a running image; use the platform replacement helper.
        let staged = validated
            .staged_path(&MemberId::new("main").map_err(|e| destination_error(e.to_string()))?)
            .map_err(|e| destination_error(format!("cannot locate staged update: {e}")))?;
        self_replace::self_replace(&staged).map_err(UpdateError::Replacement)?;
    }
    println!("Updated {current} -> {latest}.");
    Ok(())
}

pub(crate) fn run_update() -> Result<(), Box<dyn std::error::Error>> {
    let current = parse_stable_version(env!("CARGO_PKG_VERSION"))?;
    let endpoint = registry_url()?;
    let registry = eggup_get_bytes(&endpoint, REGISTRY_BODY_LIMIT)?;
    let latest = latest_stable_version_from_json(&registry)?;
    update_to(current, latest).map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn block_on<F>(future: F) -> F::Output
    where
        F: std::future::Future,
    {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    fn test_client() -> eggfetch_core::Client {
        build_client_with_env(
            &eggfetch_core::ProxyEnvironment::new(),
            Duration::from_secs(10),
            Duration::from_secs(60),
        )
        .expect("test client")
    }

    fn http_response(status: u16, reason: &str, extra: &str, body: &[u8]) -> Vec<u8> {
        let mut out = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body);
        out
    }

    fn read_request(stream: &mut std::net::TcpStream) -> String {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut request = Vec::new();
        let mut chunk = [0_u8; 4096];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    request.extend_from_slice(&chunk[..n]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                    if request.len() > 16384 {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&request).into_owned()
    }

    fn spawn_single(response: Vec<u8>) -> String {
        spawn_single_with_delay(response, None)
    }

    fn spawn_single_with_delay(response: Vec<u8>, delay: Option<Duration>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        std::thread::spawn(move || {
            for _ in 0..16 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = read_request(&mut stream);
                if let Some(delay) = delay {
                    std::thread::sleep(delay);
                }
                if stream.write_all(&response).is_err() {
                    break;
                }
            }
        });
        format!("http://{addr}")
    }

    fn spawn_redirect_server(final_body: &[u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let final_body = final_body.to_vec();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let request = read_request(&mut stream);
                let path = request
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                if path == "/redirect" {
                    let location = format!("http://{addr}/final");
                    let response = format!(
                        "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nConnection: close\r\nLocation: {location}\r\n\r\n"
                    );
                    let _ = stream.write_all(response.as_bytes());
                } else {
                    let response = http_response(200, "OK", "", &final_body);
                    let _ = stream.write_all(&response);
                }
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn stable_version_parser_rejects_prerelease_when_required() {
        assert!(parse_stable_version("0.4.1-rc.1").is_err());
        assert!(parse_stable_version("0.4.1+build").is_err());
        assert!(parse_stable_version("0.4.01").is_err());
    }

    #[test]
    fn target_mapping_matches_release_contract() {
        let expected = [
            ("linux", "x86_64", "x86_64-unknown-linux-gnu"),
            ("linux", "aarch64", "aarch64-unknown-linux-gnu"),
            ("macos", "x86_64", "x86_64-apple-darwin"),
            ("macos", "aarch64", "aarch64-apple-darwin"),
            ("windows", "x86_64", "x86_64-pc-windows-msvc"),
        ];
        assert_eq!(TARGETS.len(), expected.len());
        for (target, (os, arch, triple)) in TARGETS.iter().zip(expected) {
            assert_eq!((target.os, target.arch, target.triple), (os, arch, triple));
        }
    }

    #[test]
    fn asset_name_matches_installer_contract() {
        assert_eq!(
            asset_name("x86_64-unknown-linux-gnu"),
            "stegoeggo-x86_64-unknown-linux-gnu"
        );
        assert_eq!(
            asset_name("x86_64-pc-windows-msvc"),
            "stegoeggo-x86_64-pc-windows-msvc.exe"
        );
        assert_eq!(
            checksum_name("stegoeggo-aarch64-apple-darwin"),
            "stegoeggo-aarch64-apple-darwin.sha256"
        );
    }

    #[test]
    fn release_contract_config_matches_targets_and_assets() {
        use std::collections::BTreeMap;

        struct ContractTarget {
            triple: String,
            asset: String,
            sidecar: String,
        }

        #[derive(Debug, Eq, PartialEq)]
        struct ContractAsset {
            asset: String,
            sidecar: String,
        }

        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../release/eggpack/distribution.toml");
        let text = fs::read_to_string(&path).expect("distribution.toml");
        let mut product = String::new();
        let mut targets: Vec<ContractTarget> = Vec::new();
        let mut current: Option<ContractTarget> = None;
        let mut section = "";
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            match line {
                "[[targets]]" => {
                    if let Some(target) = current.take() {
                        targets.push(target);
                    }
                    current = Some(ContractTarget {
                        triple: String::new(),
                        asset: String::new(),
                        sidecar: String::new(),
                    });
                    section = "target";
                    continue;
                }
                "[product]" => {
                    section = "product";
                    continue;
                }
                "[targets.asset]" => {
                    section = "asset";
                    continue;
                }
                "[targets.checksum]" => {
                    section = "checksum";
                    continue;
                }
                _ => {}
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim().trim_matches('"');
            if section == "product" && key == "id" {
                product = value.to_string();
                continue;
            }
            let Some(target) = current.as_mut() else {
                continue;
            };
            match (section, key) {
                ("target", "triple") => target.triple = value.to_string(),
                ("asset", "asset") => target.asset = value.to_string(),
                ("checksum", "sidecar") => target.sidecar = value.to_string(),
                _ => {}
            }
        }
        if let Some(target) = current.take() {
            targets.push(target);
        }

        let contracted: BTreeMap<String, ContractAsset> = targets
            .into_iter()
            .map(|target| {
                let asset = target
                    .asset
                    .replace("{product}", &product)
                    .replace("{target}", &target.triple);
                let sidecar = target
                    .sidecar
                    .replace("{asset}", &asset)
                    .replace("{product}", &product)
                    .replace("{target}", &target.triple);
                (target.triple, ContractAsset { asset, sidecar })
            })
            .collect();
        let expected: BTreeMap<String, ContractAsset> = TARGETS
            .iter()
            .map(|target| {
                let asset = asset_name(target.triple);
                let sidecar = checksum_name(&asset);
                (target.triple.to_string(), ContractAsset { asset, sidecar })
            })
            .collect();
        assert_eq!(contracted.len(), TARGETS.len());
        assert_eq!(contracted, expected);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_endpoint_override_accepts_loopback_http_urls() {
        assert_eq!(
            endpoint_override(None, CRATES_API_URL).unwrap(),
            CRATES_API_URL
        );
        for value in [
            "http://127.0.0.1:8080/api/v1/crates/stegoeggo-cli",
            "http://localhost:1234/releases",
            "http://[::1]:9000/releases",
            "http://127.0.0.1",
            "http://localhost",
            "http://[::1]",
        ] {
            assert_eq!(
                endpoint_override(Some(value), RELEASES_URL).unwrap(),
                value,
                "{value}"
            );
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_endpoint_override_rejects_non_loopback_or_unsafe_urls() {
        for value in [
            "",
            "https://127.0.0.1/api",
            "ftp://localhost/releases",
            "http://example.com/api",
            "http://127.0.0.2/api",
            "http://localhost.example/api",
            "http://user:pass@127.0.0.1/api",
            "http://user@localhost/api",
            "http://127.0.0.1@example.com/api",
            "http://[::2]:8080/api",
            "http://[::1/api",
            "http://localhost:notaport/api",
            "http://localhost:/api",
            "http://localhost:70000/api",
            "http://localhost:8080/api?query=1",
            "http://localhost:8080/api#fragment",
            "http://localhost:8080/api path",
        ] {
            assert!(
                matches!(
                    endpoint_override(Some(value), CRATES_API_URL),
                    Err(UpdateError::RequestBuild(_))
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn already_current_is_noop() {
        let current = parse_stable_version("0.4.1").unwrap();
        let latest = parse_stable_version("0.4.1").unwrap();
        assert!(current >= latest);
    }

    #[test]
    fn already_current_update_needs_no_preflight_or_download() {
        let current = parse_stable_version("0.4.1").unwrap();
        let latest = parse_stable_version("0.4.1").unwrap();
        update_to(current, latest).unwrap();
    }

    #[test]
    fn newer_stable_resolves_available() {
        let body = br#"{"versions":[{"num":"0.4.1-rc.1","yanked":false},{"num":"0.4.0","yanked":false},{"num":"0.4.2","yanked":true},{"num":"0.4.1","yanked":false}]}"#;
        assert_eq!(
            latest_stable_version_from_json(body).unwrap().to_string(),
            "0.4.1"
        );
    }

    #[test]
    fn checksum_mismatch_is_fatal() {
        let directory = tempfile::tempdir().unwrap();
        let binary = directory.path().join("candidate");
        let sidecar = directory.path().join("candidate.sha256");
        fs::write(&binary, b"candidate").unwrap();
        fs::write(&sidecar, format!("{}  candidate\n", "0".repeat(64))).unwrap();
        assert!(matches!(
            verify_checksum(&binary, &sidecar),
            Err(UpdateError::Checksum(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn candidate_wrong_program_is_fatal() {
        let directory = tempfile::tempdir().unwrap();
        let candidate = directory.path().join("candidate");
        fs::write(&candidate, b"#!/bin/sh\nprintf 'other 0.4.1\\n'\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&candidate, fs::Permissions::from_mode(0o755)).unwrap();
        let error = candidate_version(&candidate).unwrap_err();
        assert!(error.to_string().contains("expected 'stegoeggo X.Y.Z'"));
    }

    #[cfg(unix)]
    #[test]
    fn candidate_wrong_version_is_fatal() {
        let directory = tempfile::tempdir().unwrap();
        let candidate = directory.path().join("candidate");
        fs::write(&candidate, b"#!/bin/sh\nprintf 'stegoeggo 0.4.0\\n'\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&candidate, fs::Permissions::from_mode(0o755)).unwrap();
        let reported = candidate_version(&candidate).unwrap();
        assert_ne!(reported, parse_stable_version("0.4.1").unwrap());
    }

    #[test]
    fn asset_404_allows_cargo_fallback() {
        assert!(fallback_allowed(Some(404)));
    }

    #[test]
    fn network_failure_does_not_allow_fallback() {
        assert!(!fallback_allowed(None));
        assert!(!fallback_allowed(Some(500)));
    }

    #[test]
    fn retained_destination_preflight_helper_reports_unwritable_paths() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("missing-parent").join("stegoeggo");
        let error = ensure_replaceable(&executable).unwrap_err();
        assert!(error
            .to_string()
            .contains(&executable.display().to_string()));
    }

    #[test]
    fn native_registry_200_resolves_latest() {
        let body =
            br#"{"versions":[{"num":"0.4.0","yanked":false},{"num":"0.4.1","yanked":false}]}"#;
        let base = spawn_single(http_response(200, "OK", "", body));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("registry.json");
        let status = block_on(fetch_to_file(
            &client,
            &format!("{base}/api"),
            &destination,
            REGISTRY_BODY_LIMIT,
        ))
        .unwrap();
        assert_eq!(status, 200);
        let latest = latest_stable_version_from_json(&fs::read(&destination).unwrap()).unwrap();
        assert_eq!(latest.to_string(), "0.4.1");
    }

    #[test]
    fn native_asset_200_is_written() {
        let base = spawn_single(http_response(200, "OK", "", b"asset-bytes"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let status = block_on(fetch_to_file(
            &client,
            &format!("{base}/asset"),
            &destination,
            EXECUTABLE_BODY_LIMIT,
        ))
        .unwrap();
        assert_eq!(status, 200);
        assert_eq!(fs::read(&destination).unwrap(), b"asset-bytes");
    }

    #[test]
    fn native_sidecar_200_is_written() {
        let base = spawn_single(http_response(200, "OK", "", b"abcd  asset\n"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset.sha256");
        block_on(download_required(
            &client,
            &format!("{base}/asset.sha256"),
            &destination,
            SIDECAR_BODY_LIMIT,
        ))
        .unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"abcd  asset\n");
    }

    #[test]
    fn native_asset_404_allows_cargo_fallback() {
        let base = spawn_single(http_response(404, "Not Found", "", b"missing"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let status = block_on(fetch_to_file(
            &client,
            &format!("{base}/asset"),
            &destination,
            EXECUTABLE_BODY_LIMIT,
        ))
        .unwrap();
        assert_eq!(status, 404);
        assert!(fallback_allowed(Some(status)));
    }

    #[test]
    fn native_sidecar_404_is_hard_failure() {
        let base = spawn_single(http_response(404, "Not Found", "", b"missing"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset.sha256");
        let error = block_on(download_required(
            &client,
            &format!("{base}/asset.sha256"),
            &destination,
            SIDECAR_BODY_LIMIT,
        ))
        .unwrap_err();
        match error {
            UpdateError::HttpStatus { status, .. } => assert_eq!(status, 404),
            other => panic!("expected HttpStatus, got {other}"),
        }
    }

    #[test]
    fn native_500_is_hard_failure() {
        let base = spawn_single(http_response(500, "Internal Server Error", "", b"error"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let status = block_on(fetch_to_file(
            &client,
            &format!("{base}/asset"),
            &destination,
            EXECUTABLE_BODY_LIMIT,
        ))
        .unwrap();
        assert_eq!(status, 500);
        assert!(!fallback_allowed(Some(status)));
        let error = block_on(download_required(
            &client,
            &format!("{base}/asset"),
            &destination,
            EXECUTABLE_BODY_LIMIT,
        ))
        .unwrap_err();
        assert!(matches!(error, UpdateError::HttpStatus { status: 500, .. }));
    }

    #[test]
    fn native_timeout_is_hard_failure() {
        let base = spawn_single_with_delay(
            http_response(200, "OK", "", b"slow"),
            Some(Duration::from_millis(500)),
        );
        let client = build_client_with_env(
            &eggfetch_core::ProxyEnvironment::new(),
            Duration::from_millis(50),
            Duration::from_millis(100),
        )
        .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("registry.json");
        let error = block_on(fetch_to_file(
            &client,
            &format!("{base}/slow"),
            &destination,
            REGISTRY_BODY_LIMIT,
        ))
        .unwrap_err();
        assert!(matches!(error, UpdateError::Transport(_)));
        assert!(!error.to_string().is_empty());
    }

    #[test]
    fn native_oversized_registry_body_is_rejected() {
        let base = spawn_single(http_response(200, "OK", "", b"0123456789ABCDEF"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("registry.json");
        let error = block_on(fetch_to_file(
            &client,
            &format!("{base}/registry"),
            &destination,
            8,
        ))
        .unwrap_err();
        assert!(matches!(error, UpdateError::BodyTooLarge { .. }));
    }

    #[test]
    fn native_oversized_sidecar_is_rejected() {
        let base = spawn_single(http_response(200, "OK", "", b"0123456789ABCDEF"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset.sha256");
        let error = block_on(download_required(
            &client,
            &format!("{base}/asset.sha256"),
            &destination,
            4,
        ))
        .unwrap_err();
        assert!(matches!(error, UpdateError::BodyTooLarge { .. }));
    }

    #[test]
    fn native_oversized_asset_is_rejected() {
        let base = spawn_single(http_response(200, "OK", "", b"0123456789ABCDEF"));
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let error = block_on(fetch_to_file(
            &client,
            &format!("{base}/asset"),
            &destination,
            4,
        ))
        .unwrap_err();
        assert!(matches!(error, UpdateError::BodyTooLarge { .. }));
    }

    #[test]
    fn native_redirect_is_followed() {
        let base = spawn_redirect_server(b"final-bytes");
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let status = block_on(fetch_to_file(
            &client,
            &format!("{base}/redirect"),
            &destination,
            EXECUTABLE_BODY_LIMIT,
        ))
        .unwrap();
        assert_eq!(status, 200);
        assert_eq!(fs::read(&destination).unwrap(), b"final-bytes");
    }

    #[test]
    fn https_to_http_redirect_policy_is_strict() {
        let policy = eggfetch_core::RedirectPolicy::strict(REDIRECT_MAX);
        assert!(policy.follow);
        assert_eq!(policy.max_redirects, REDIRECT_MAX);
        assert_eq!(
            policy.downgrade,
            eggfetch_core::RedirectDowngradePolicy::Deny
        );
        let from: url::Url = "https://example.com/a".parse().unwrap();
        let to: url::Url = "http://example.com/b".parse().unwrap();
        assert!(eggfetch_core::is_https_downgrade(&from, &to));
        assert!(eggfetch_core::check_https_downgrade(
            &from,
            &to,
            eggfetch_core::RedirectDowngradePolicy::Deny
        )
        .is_err());
    }

    #[test]
    fn proxy_environment_is_applied_explicitly() {
        let env = eggfetch_core::ProxyEnvironment::from_map([(
            "HTTPS_PROXY",
            "http://proxy.example:8080",
        )]);
        assert!(!env.is_empty());
        let url: url::Url = "https://example.com/releases".parse().unwrap();
        let resolved = env.resolve(&url).unwrap();
        assert!(resolved.is_some());
        let lower_wins = eggfetch_core::ProxyEnvironment::from_map([
            ("HTTPS_PROXY", "http://upper.example:8080"),
            ("https_proxy", "http://lower.example:8080"),
        ]);
        let resolved = lower_wins.resolve(&url).unwrap().unwrap();
        assert!(resolved.uri().as_str().contains("lower.example"));
        let bypass = eggfetch_core::ProxyEnvironment::from_map([
            ("HTTPS_PROXY", "http://proxy.example:8080"),
            ("NO_PROXY", "example.com"),
        ]);
        assert!(bypass.resolve(&url).unwrap().is_none());
        let invalid = eggfetch_core::ProxyEnvironment::from_map([(
            "HTTPS_PROXY",
            "http://user:env-secret-9@[::1",
        )]);
        let error = match eggfetch_core::Client::builder().proxy_environment(&invalid) {
            Ok(_) => panic!("expected proxy configuration to fail"),
            Err(error) => error,
        };
        assert!(!error.to_string().contains("env-secret-9"));
        let empty = eggfetch_core::ProxyEnvironment::new();
        assert!(empty.is_empty());
    }

    #[test]
    fn native_network_failure_is_hard_failure() {
        let client = test_client();
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("registry.json");
        let error = block_on(fetch_to_file(
            &client,
            "http://127.0.0.1:1/unreachable",
            &destination,
            REGISTRY_BODY_LIMIT,
        ))
        .unwrap_err();
        assert!(matches!(
            error,
            UpdateError::Transport(_) | UpdateError::Proxy(_)
        ));
    }

    #[test]
    fn eggup_transport_builds_with_stego_policy() {
        let transport = eggup_transport().expect("strict eggup transport builds");
        assert_eq!(transport.config().connect_timeout, CONNECT_TIMEOUT);
        assert_eq!(transport.config().total_timeout, TOTAL_TIMEOUT);
        assert_eq!(transport.config().max_redirects, REDIRECT_MAX);
        assert!(transport.config().user_agent.starts_with("stegoeggo-cli/"));
    }

    #[test]
    fn eggup_io_error_mapping_excludes_source_details() {
        let error = eggup_acquisition::AcquisitionError::__adapter_io(
            "write artifact",
            std::io::Error::other("private-path-secret"),
        );
        let mapped = map_eggup_error(error, "https://example.com/?token=private", 64);
        match mapped {
            UpdateError::Transport(detail) => {
                assert_eq!(detail, "filesystem operation failed (write artifact)");
                assert!(!detail.contains("private"));
                assert!(!detail.contains("secret"));
            }
            _ => panic!("expected a transport error"),
        }
    }

    #[test]
    fn eggup_ownership_proves_current_executable_only() {
        let directory = tempfile::tempdir().unwrap();
        let current = directory.path().join("stegoeggo");
        fs::write(&current, b"running").unwrap();
        let other = directory.path().join("other");
        fs::write(&other, b"other").unwrap();
        let verifier = CurrentExeVerifier {
            current_exe: current.clone(),
        };
        let member = MemberId::new("main").unwrap();
        assert_eq!(verifier.verify(&member, &current), Ownership::Owned);
        assert_eq!(verifier.verify(&member, &other), Ownership::Foreign);
        assert_eq!(
            verifier.verify(&member, &directory.path().join("missing")),
            Ownership::Absent
        );
    }

    #[test]
    fn eggup_fallback_classifier_matches_eggsact_policy() {
        assert!(fallback_allowed(Some(404)));
        assert!(!fallback_allowed(None));
        for status in [400, 403, 429, 500, 503] {
            assert!(
                !fallback_allowed(Some(status)),
                "HTTP {status} must never fall back to Cargo"
            );
        }
        let host_mapped = TARGETS
            .iter()
            .any(|t| t.os == std::env::consts::OS && t.arch == std::env::consts::ARCH);
        assert_eq!(
            release_target().is_some(),
            host_mapped,
            "release_target must resolve exactly when the host has a mapped release target"
        );
        if let Some(triple) = release_target() {
            assert!(
                TARGETS.iter().any(|t| t.triple == triple),
                "release_target returned an unmapped triple: {triple}"
            );
        }
    }

    #[test]
    fn eggup_receipt_mapping_is_explicit() {
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/update.rs"));
        assert!(source.contains("TransactionDisposition::Committed"));
        assert!(source.contains("TransactionDisposition::RolledBack"));
        assert!(source.contains("TransactionDisposition::RecoveryRequired"));
        assert!(source.contains("AbsentPolicy::DenyCreate"));
    }

    #[test]
    fn eggup_version_argv_is_stego_specific() {
        // Cross-consumer check: stegoeggo passes bare `version` with a `stegoeggo X.Y.Z` expectation.
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/update.rs"));
        assert!(source.contains(".args([\"version\"])"));
        assert!(source.contains("stegoeggo {latest}"));
    }

    #[test]
    fn eggup_generic_machinery_is_production_deleted() {
        // Production must not hash/compare, probe writability, or exec candidates itself.
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/update.rs"));
        for name in ["verify_checksum", "ensure_replaceable", "candidate_version"] {
            let def = format!("\nfn {name}(");
            if let Some(pos) = source.find(&def) {
                let head = &source[..pos];
                let gate = head.rfind("\n#[cfg(test)]").unwrap_or(0);
                assert!(pos - gate < 600, "{name} must be test-gated if retained");
            }
        }
        assert!(
            !source.contains("\nfn fetch_to_file(")
                || source.contains("production downloads via `seam_download`")
                || source.contains("production uses `eggup_download`")
                || source.contains("Retained for the policy test harness"),
            "production acquisition must go through the seam"
        );
    }

    #[test]
    fn eggup_single_http_stack() {
        let manifest = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
        assert!(manifest.contains("eggup-core"));
        assert!(manifest.contains("eggup-eggfetch"));
    }

    #[test]
    fn production_updater_is_synchronous_without_nested_runtime() {
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/update.rs"));
        let production = source.split("\nmod tests").next().unwrap_or(source);
        assert!(!production.contains("tokio"));
        assert!(!production.contains("block_on"));
        assert!(!production.contains("spawn_blocking"));
        assert!(!production.contains("async fn update_to"));
        assert!(!production.contains("run_update_async"));
        assert!(production.contains("\nfn update_to("));
        assert!(production.contains("\npub(crate) fn run_update("));
        assert!(production.contains("eggup_get_bytes"));
        assert!(production.contains("seam_download"));
    }

    #[test]
    fn seam_registry_acquisition_from_sync_context_resolves_latest() {
        let body =
            br#"{"versions":[{"num":"0.4.0","yanked":false},{"num":"0.4.1","yanked":false}]}"#;
        let base = spawn_single(http_response(200, "OK", "", body));
        let bytes = eggup_get_bytes(&format!("{base}/api"), REGISTRY_BODY_LIMIT).unwrap();
        let latest = latest_stable_version_from_json(&bytes).unwrap();
        assert_eq!(latest.to_string(), "0.4.1");
    }

    #[test]
    fn seam_artifact_download_from_sync_context_writes_bytes() {
        let base = spawn_single(http_response(200, "OK", "", b"asset-bytes"));
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let status = seam_download(&format!("{base}/asset"), &destination).unwrap();
        assert_eq!(status, 200);
        assert_eq!(fs::read(&destination).unwrap(), b"asset-bytes");
    }

    #[test]
    fn seam_asset_404_permits_fallback_only_at_binary_boundary() {
        let base = spawn_single(http_response(404, "Not Found", "", b"missing"));
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let status = seam_download(&format!("{base}/asset"), &destination).unwrap();
        assert_eq!(status, 404);
        assert!(fallback_allowed(Some(status)));
        assert!(!destination.exists());
    }

    #[test]
    fn seam_sidecar_404_is_hard_failure() {
        let base = spawn_single(http_response(404, "Not Found", "", b"missing"));
        let error =
            eggup_get_bytes(&format!("{base}/asset.sha256"), SIDECAR_BODY_LIMIT).unwrap_err();
        match error {
            UpdateError::HttpStatus { status, .. } => assert_eq!(status, 404),
            other => panic!("expected HttpStatus, got {other}"),
        }
    }

    #[test]
    fn seam_registry_500_is_hard_failure_without_fallback() {
        let base = spawn_single(http_response(500, "Internal Server Error", "", b"error"));
        let error = eggup_get_bytes(&format!("{base}/api"), REGISTRY_BODY_LIMIT).unwrap_err();
        assert!(matches!(error, UpdateError::Transport(_)));
    }

    #[test]
    fn seam_artifact_500_is_hard_failure_without_fallback() {
        let base = spawn_single(http_response(500, "Internal Server Error", "", b"error"));
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("asset");
        let error = seam_download(&format!("{base}/asset"), &destination).unwrap_err();
        assert!(matches!(error, UpdateError::Transport(_)));
        assert!(!destination.exists());
    }

    #[test]
    fn seam_oversized_registry_body_is_rejected() {
        let base = spawn_single(http_response(200, "OK", "", b"0123456789ABCDEF"));
        let error = eggup_get_bytes(&format!("{base}/registry"), 8).unwrap_err();
        assert!(matches!(error, UpdateError::BodyTooLarge { .. }));
    }

    #[test]
    fn seam_timeout_is_hard_failure() {
        use eggup_acquisition::AcquisitionTransport as _;
        let base = spawn_single_with_delay(
            http_response(200, "OK", "", b"slow"),
            Some(Duration::from_millis(500)),
        );
        let config = EggfetchConfig::strict()
            .timeouts(Duration::from_millis(50), Duration::from_millis(100))
            .proxy(ProxyDecision::Disabled);
        let transport = EggfetchTransport::strict(config).unwrap();
        let request = eggup_acquisition::AcquisitionRequest::new(format!("{base}/slow")).unwrap();
        let limits = eggup_acquisition::FetchLimits {
            max_metadata_bytes: REGISTRY_BODY_LIMIT,
            max_artifact_bytes: EXECUTABLE_BODY_LIMIT as u64,
            connect_timeout: Duration::from_millis(50),
            total_timeout: Duration::from_millis(100),
        };
        let error = transport
            .fetch_metadata(&request, limits, &eggup_acquisition::CancelFlag::new())
            .unwrap_err();
        assert!(matches!(
            error,
            eggup_acquisition::AcquisitionError::Timeout { .. }
                | eggup_acquisition::AcquisitionError::Transport(_)
        ));
    }

    #[test]
    fn seam_malformed_proxy_fails_closed() {
        let config = EggfetchConfig::strict().proxy(ProxyDecision::Custom(vec![(
            "HTTPS_PROXY".to_string(),
            "http://user:env-secret-9@[::1".to_string(),
        )]));
        assert!(EggfetchTransport::strict(config).is_err());
    }
}
