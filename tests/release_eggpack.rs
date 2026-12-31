use std::collections::BTreeSet;
use std::path::PathBuf;

#[cfg(unix)]
use sha2::{Digest, Sha256};
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::process::Command;

const TARGET_TRIPLES: [&str; 5] = [
    "aarch64-apple-darwin",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
];

const TARGET_ALIASES: [&str; 5] = [
    "linux-x64",
    "linux-arm64",
    "macos-x64",
    "macos-arm64",
    "windows-x64",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).expect(name)
}

fn workflow_shape() -> serde_json::Value {
    serde_json::from_str(&read("release/eggpack/workflow-shape.json")).expect("workflow shape")
}

fn set_of(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn workflow_shape_and_validators_cover_all_targets() {
    let shape = workflow_shape();
    let mut triples: Vec<&str> = shape["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .map(|target| target["target"].as_str().expect("target triple"))
        .collect();
    triples.sort_unstable();
    assert_eq!(triples.as_slice(), TARGET_TRIPLES.as_slice());

    let aliases: BTreeSet<String> = shape["selected_aliases"]
        .as_array()
        .expect("selected_aliases")
        .iter()
        .map(|alias| alias.as_str().expect("alias").to_string())
        .collect();
    assert_eq!(aliases, set_of(&TARGET_ALIASES));

    let validators: serde_json::Value =
        serde_json::from_str(&read("release/eggpack/consumer-validators.json"))
            .expect("validators");
    let validator_targets: BTreeSet<String> = validators
        .as_object()
        .expect("validator map")
        .keys()
        .cloned()
        .collect();
    assert_eq!(validator_targets, set_of(&TARGET_TRIPLES));
    for triple in TARGET_TRIPLES {
        let entry = &validators[triple];
        assert_eq!(entry["schema_version"].as_u64(), Some(1), "{triple}");
        assert_eq!(entry["interpreter"].as_str(), Some("python3"), "{triple}");
        assert_eq!(
            entry["script"].as_str(),
            Some("scripts/smoke-release-binary.py"),
            "{triple}"
        );
    }

    let policy: serde_json::Value =
        serde_json::from_str(&read("release/eggpack/github-policy.json")).expect("policy");
    assert!(policy.get("staging").is_some(), "policy staging");
    let revision = policy["eggpack_tool"]["revision"]
        .as_str()
        .expect("revision");
    assert_eq!(revision.len(), 40);
    assert!(revision.bytes().all(|byte| byte.is_ascii_hexdigit()));
}

#[cfg(unix)]
fn toml_config(relative: &str) -> serde_json::Value {
    let output = Command::new("python3")
        .arg("-c")
        .arg(
            r#"import json, sys, tomllib
with open(sys.argv[1], "rb") as handle:
    print(json.dumps(tomllib.load(handle)))
"#,
        )
        .arg(root().join(relative))
        .current_dir(root())
        .output()
        .expect("python3");
    assert!(
        output.status.success(),
        "tomllib failed for {relative}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("toml json")
}

#[cfg(unix)]
fn combined_output(output: std::process::Output) -> (bool, String) {
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.success(), combined)
}

#[cfg(unix)]
fn run_python_script(script: &str, args: &[&str]) -> (bool, String) {
    let output = Command::new("python3")
        .arg(root().join(script))
        .args(args)
        .current_dir(root())
        .output()
        .expect("python3");
    combined_output(output)
}

#[cfg(unix)]
fn run_bash_script(script: &str, args: &[&str]) -> (bool, String) {
    let output = Command::new("bash")
        .arg(root().join(script))
        .args(args)
        .current_dir(root())
        .output()
        .expect("bash");
    combined_output(output)
}

#[cfg(unix)]
#[test]
fn eggpack_distribution_matches_workflow_shape_and_pack() {
    let distribution = toml_config("release/eggpack/distribution.toml");
    let product = distribution["product"]["id"].as_str().expect("product id");
    assert_eq!(product, "stegoeggo");
    let entries = distribution["targets"].as_array().expect("targets");
    assert_eq!(entries.len(), TARGET_TRIPLES.len());
    let mut triples: Vec<&str> = Vec::new();
    let mut aliases = BTreeSet::new();
    for entry in entries {
        let triple = entry["triple"].as_str().expect("triple");
        triples.push(triple);
        for alias in entry["aliases"].as_array().expect("aliases") {
            aliases.insert(alias.as_str().expect("alias").to_string());
        }
        let asset = entry["asset"]["asset"]
            .as_str()
            .expect("asset template")
            .replace("{product}", product)
            .replace("{target}", triple);
        let expected = if triple.ends_with("-pc-windows-msvc") {
            format!("stegoeggo-{triple}.exe")
        } else {
            format!("stegoeggo-{triple}")
        };
        assert_eq!(asset, expected, "{triple}");
        let sidecar = entry["checksum"]["sidecar"]
            .as_str()
            .expect("sidecar template")
            .replace("{asset}", &asset);
        assert_eq!(sidecar, format!("{asset}.sha256"), "{triple}");
    }
    triples.sort_unstable();
    assert_eq!(triples.as_slice(), TARGET_TRIPLES.as_slice());
    assert_eq!(aliases, set_of(&TARGET_ALIASES));

    let shape = workflow_shape();
    let shape_targets: BTreeSet<String> = shape["targets"]
        .as_array()
        .expect("shape targets")
        .iter()
        .map(|target| target["target"].as_str().expect("shape target").to_string())
        .collect();
    assert_eq!(shape_targets, set_of(&TARGET_TRIPLES));
    let shape_aliases: BTreeSet<String> = shape["selected_aliases"]
        .as_array()
        .expect("shape aliases")
        .iter()
        .map(|alias| alias.as_str().expect("shape alias").to_string())
        .collect();
    assert_eq!(shape_aliases, aliases);

    let pack = toml_config("release/eggpack/pack.toml");
    let pack_targets = pack["targets"].as_array().expect("pack targets");
    assert_eq!(pack_targets.len(), TARGET_TRIPLES.len());
    let mut pack_triples: Vec<&str> = Vec::new();
    for target in pack_targets {
        let triple = target["target"].as_str().expect("pack target");
        pack_triples.push(triple);
        assert_eq!(target["support"].as_str(), Some("required"), "{triple}");
        assert_eq!(target["qualification"].as_str(), Some("native"), "{triple}");
        if triple.ends_with("-linux-gnu") {
            assert_eq!(
                target["strategy"].as_str(),
                Some("cargo_zigbuild"),
                "{triple}"
            );
            assert_eq!(target["floor"]["kind"].as_str(), Some("glibc"), "{triple}");
            assert_eq!(target["floor"]["major"].as_u64(), Some(2), "{triple}");
            assert_eq!(target["floor"]["minor"].as_u64(), Some(17), "{triple}");
            assert_eq!(
                target["toolchain"]["zig"].as_str(),
                Some("0.14.1"),
                "{triple}"
            );
            assert_eq!(
                target["toolchain"]["cargo_zigbuild"].as_str(),
                Some("0.23.3"),
                "{triple}"
            );
        } else {
            assert_eq!(
                target["strategy"].as_str(),
                Some("native_cargo"),
                "{triple}"
            );
            assert_eq!(target["floor"]["kind"].as_str(), Some("none"), "{triple}");
        }
    }
    pack_triples.sort_unstable();
    assert_eq!(pack_triples.as_slice(), TARGET_TRIPLES.as_slice());
}

#[cfg(unix)]
#[test]
fn release_qualification_and_cli_bindings_cover_every_target() {
    let expected = set_of(&TARGET_TRIPLES);
    let qualification = toml_config("release/eggpack/qualification-bindings.toml");
    let qual_targets = qualification["targets"]
        .as_object()
        .expect("qualification targets");
    assert_eq!(
        qual_targets.keys().cloned().collect::<BTreeSet<_>>(),
        expected
    );
    for triple in TARGET_TRIPLES {
        let smoke = &qualification["targets"][triple]["smoke"];
        assert_eq!(
            smoke["selector"]["kind"].as_str(),
            Some("direct"),
            "{triple}"
        );
        let argv = smoke["argv"].as_array().expect("argv");
        assert_eq!(argv.len(), 1, "{triple}");
        assert_eq!(argv[0].as_str(), Some("version"), "{triple}");
        assert!(
            smoke["timeout_ms"].as_u64().is_some_and(|value| value > 0),
            "{triple}"
        );
    }

    let build_bindings = toml_config("release/eggpack/build-bindings.toml");
    let binding_targets = build_bindings["targets"]
        .as_object()
        .expect("binding targets");
    assert_eq!(
        binding_targets.keys().cloned().collect::<BTreeSet<_>>(),
        expected
    );
    for triple in TARGET_TRIPLES {
        let outputs = build_bindings["targets"][triple]
            .as_array()
            .expect("outputs");
        assert_eq!(outputs.len(), 1, "{triple}");
        let output = &outputs[0];
        assert_eq!(
            output["selector"]["kind"].as_str(),
            Some("direct"),
            "{triple}"
        );
        assert_eq!(
            output["package"].as_str(),
            Some("stegoeggo-cli"),
            "{triple}"
        );
        assert_eq!(output["binary"].as_str(), Some("stegoeggo"), "{triple}");
        assert!(output.get("features").is_none(), "{triple}");
    }

    let cli = toml_config("stegoeggo-cli/Cargo.toml");
    let default_features: Vec<&str> = cli["features"]["default"]
        .as_array()
        .expect("default features")
        .iter()
        .map(|feature| feature.as_str().expect("feature"))
        .collect();
    assert_eq!(default_features.len(), 1);
    assert_eq!(default_features[0], "signatures");
    let signature_features: Vec<&str> = cli["features"]["signatures"]
        .as_array()
        .expect("signatures features")
        .iter()
        .map(|feature| feature.as_str().expect("feature"))
        .collect();
    assert_eq!(signature_features.len(), 2);
    assert_eq!(signature_features[0], "stegoeggo/signatures");
    assert_eq!(signature_features[1], "stegoeggo/detached-manifest");
}

#[cfg(unix)]
#[test]
fn release_contract_and_docs_scripts_pass() {
    let (ok, output) = run_python_script("scripts/check-release-contract.py", &[]);
    assert!(ok, "{output}");
    assert!(
        output.contains("release target/asset contract passed"),
        "{output}"
    );

    let (ok, output) = run_bash_script("scripts/check-docs-contract.sh", &[]);
    assert!(ok, "{output}");
    assert!(output.contains("Documentation contracts valid"), "{output}");
}

#[cfg(unix)]
#[test]
fn workflow_contract_script_passes_when_pyyaml_is_available() {
    let probe = Command::new("python3")
        .args(["-c", "import yaml"])
        .output()
        .expect("python3");
    if !probe.status.success() {
        // PyYAML is optional for required tests.
        return;
    }
    let (ok, output) = run_python_script("scripts/check-release-workflow-contract.py", &[]);
    assert!(ok, "{output}");
    assert!(output.contains("release workflow contract ok"), "{output}");
}

#[cfg(unix)]
#[test]
fn glibc_parser_uses_real_smoke_script_with_fake_readelf() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("tempdir");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    let readelf = bin.join("readelf");
    std::fs::write(
        &readelf,
        r#"#!/bin/sh
case "$2" in
  */floor.elf) printf 'Name: GLIBC_2.2 Flags: none\nName: GLIBC_2.17 Flags: none\n' ;;
  */high.elf) printf 'Name: GLIBC_2.28 Flags: none\n' ;;
  *) printf 'Name: GLIBC_2.17 Flags: none\n' ;;
esac
"#,
    )
    .expect("fake readelf");
    std::fs::set_permissions(&readelf, std::fs::Permissions::from_mode(0o755)).expect("chmod");

    let floor = dir.path().join("floor.elf");
    let high = dir.path().join("high.elf");
    let plain = dir.path().join("plain.bin");
    std::fs::write(&floor, b"\x7fELFfloor").expect("floor");
    std::fs::write(&high, b"\x7fELFhigh").expect("high");
    std::fs::write(&plain, b"not-elf").expect("plain");

    let snippet = r#"import importlib.util
import pathlib
import sys

spec = importlib.util.spec_from_file_location("smoke_release_binary", sys.argv[1])
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

floor = pathlib.Path(sys.argv[2])
high = pathlib.Path(sys.argv[3])
plain = pathlib.Path(sys.argv[4])
assert module.glibc_ceiling(floor) == (2, 17)
assert not module.glibc_floor_exceeded((2, 17))
assert module.glibc_ceiling(high) == (2, 28)
assert module.glibc_floor_exceeded((2, 28))
assert module.glibc_ceiling(plain) is None
assert not module.glibc_floor_exceeded(None)
assert not module.glibc_floor_exceeded((2, 2))
assert module.glibc_floor_exceeded((3, 0))
print("glibc parser ok")
"#;
    let mut paths = vec![bin];
    if let Some(path) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&path));
    }
    let joined = std::env::join_paths(paths).expect("PATH");
    let output = Command::new("python3")
        .arg("-c")
        .arg(snippet)
        .arg(root().join("scripts/smoke-release-binary.py"))
        .arg(&floor)
        .arg(&high)
        .arg(&plain)
        .env("PATH", joined)
        .current_dir(root())
        .output()
        .expect("python3");
    assert!(
        output.status.success(),
        "glibc parser test failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("glibc parser ok"));
}

#[cfg(unix)]
fn write_fake_candidate(dir: &Path, version: &str, mode: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join("fake-candidate");
    let template = r#"#!/usr/bin/env bash
mode="__MODE__"
if [[ "${1:-}" == version ]]; then
    if [[ "$mode" == "wrong-version" ]]; then
        echo "stegoeggo 0.0.0"
    else
        echo "stegoeggo __VERSION__"
    fi
    exit 0
fi
if [[ "${1:-}" == --help ]]; then
    if [[ "$mode" == "help-fails" ]]; then
        exit 3
    fi
    echo help
    exit 0
fi
if [[ "${1:-}" == protect ]]; then
    if [[ "$mode" == "protect-fails" ]]; then
        exit 2
    fi
    if [[ "$mode" == "protect-no-output" ]]; then
        exit 0
    fi
    output=""
    have_policy=false
    have_preset=false
    previous=""
    for arg in "$@"; do
        if [[ "$previous" == "--output" ]]; then
            output="$arg"
        fi
        if [[ "$previous" == "--rights-policy" && "$arg" == "prohibited-ai-ml-training" ]]; then
            have_policy=true
        fi
        if [[ "$previous" == "--preset" && "$arg" == "legal-notice" ]]; then
            have_preset=true
        fi
        previous="$arg"
    done
    if [[ -n "$output" ]]; then
        touch "$output"
    fi
    if [[ "$mode" == "happy" ]]; then
        if [[ "$have_policy" != true || "$have_preset" != true ]]; then
            exit 4
        fi
    fi
    exit 0
fi
if [[ "${1:-}" == inspect ]]; then
    if [[ "$mode" == "inspect-missing-policy" ]]; then
        echo "Allowed"
    else
        echo "ProhibitedAiMlTraining"
    fi
    exit 0
fi
if [[ "${1:-}" == verify ]]; then
    if [[ "$mode" == "verify-fails" ]]; then
        exit 3
    fi
    exit 0
fi
exit 1
"#;
    let script = template
        .replace("__MODE__", mode)
        .replace("__VERSION__", version);
    std::fs::write(&path, script).expect("fake candidate");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

#[cfg(unix)]
fn run_validator(candidate: &Path) -> (bool, String) {
    run_validator_with_temp_root(candidate, None)
}

#[cfg(unix)]
fn run_validator_with_temp_root(candidate: &Path, temp_root: Option<&Path>) -> (bool, String) {
    let mut command = Command::new("python3");
    command
        .arg(root().join("scripts/smoke-release-binary.py"))
        .arg(candidate)
        .current_dir(root());
    if let Some(temp_root) = temp_root {
        command
            .env("TMPDIR", temp_root)
            .env("TEMP", temp_root)
            .env("TMP", temp_root);
    }
    combined_output(command.output().expect("python3"))
}

#[cfg(unix)]
fn run_validator_mode(mode: &str) -> (bool, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let candidate = write_fake_candidate(dir.path(), env!("CARGO_PKG_VERSION"), mode);
    run_validator(&candidate)
}

#[cfg(unix)]
fn smoke_temp_entries(root: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(root)
        .expect("scratch")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("stegoeggo-release-smoke-"))
        })
        .collect()
}

#[cfg(unix)]
#[test]
fn validator_happy_path_with_fake_candidate() {
    let (ok, output) = run_validator_mode("happy");
    assert!(ok, "{output}");
    assert!(
        output.contains(&format!(
            "release smoke passed: stegoeggo {}",
            env!("CARGO_PKG_VERSION")
        )),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn validator_wrong_version_fails() {
    let (ok, output) = run_validator_mode("wrong-version");
    assert!(!ok, "wrong version must fail: {output}");
    assert!(output.contains("version identity mismatch"), "{output}");
}

#[cfg(unix)]
#[test]
fn validator_help_failure_fails() {
    let (ok, output) = run_validator_mode("help-fails");
    assert!(!ok, "help failure must fail: {output}");
    assert!(
        output.contains("candidate --help exited nonzero"),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn validator_protect_failure_fails() {
    let (ok, output) = run_validator_mode("protect-fails");
    assert!(!ok, "protect failure must fail: {output}");
    assert!(
        output.contains("candidate protect exited nonzero"),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn validator_missing_output_fails() {
    let (ok, output) = run_validator_mode("protect-no-output");
    assert!(!ok, "missing output must fail: {output}");
    assert!(
        output.contains("protect did not produce the expected output file"),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn validator_missing_rights_policy_fails() {
    let (ok, output) = run_validator_mode("inspect-missing-policy");
    assert!(!ok, "missing rights policy must fail: {output}");
    assert!(
        output.contains("inspect output is missing the expected rights policy"),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn validator_verify_failure_fails() {
    let (ok, output) = run_validator_mode("verify-fails");
    assert!(!ok, "verify failure must fail: {output}");
    assert!(
        output.contains("candidate verify exited nonzero"),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn validator_temp_state_is_cleaned() {
    let dir = tempfile::tempdir().expect("tempdir");
    let scratch = dir.path().join("scratch");
    std::fs::create_dir_all(&scratch).expect("scratch");
    let candidate = write_fake_candidate(dir.path(), env!("CARGO_PKG_VERSION"), "happy");
    let (ok, output) = run_validator_with_temp_root(&candidate, Some(&scratch));
    assert!(ok, "{output}");
    let after = smoke_temp_entries(&scratch);
    assert!(
        after.is_empty(),
        "temporary state was not cleaned: {after:?}"
    );
}

#[cfg(unix)]
#[test]
fn bounded_subprocess_timeout_pattern() {
    let start = std::time::Instant::now();
    let result = std::process::Command::new("python3")
        .args([
            "-c",
            "import subprocess,sys; subprocess.run([sys.executable,'-c','import time; time.sleep(10)'], timeout=1)",
        ])
        .output()
        .expect("python3");
    assert!(!result.status.success());
    assert!(start.elapsed() < std::time::Duration::from_secs(10));
}

#[cfg(unix)]
fn release_asset_names() -> Vec<String> {
    let distribution = toml_config("release/eggpack/distribution.toml");
    let product = distribution["product"]["id"].as_str().expect("product id");
    distribution["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .map(|target| {
            let triple = target["triple"].as_str().expect("triple");
            target["asset"]["asset"]
                .as_str()
                .expect("asset")
                .replace("{product}", product)
                .replace("{target}", triple)
        })
        .collect()
}

#[cfg(unix)]
fn write_asset_fixture(assets: &[String]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for asset in assets {
        let contents = format!("binary {asset}\n");
        std::fs::write(dir.path().join(asset), contents.as_bytes()).expect("binary");
        let digest = hex::encode(Sha256::digest(contents.as_bytes()));
        std::fs::write(
            dir.path().join(format!("{asset}.sha256")),
            format!("{digest}  {asset}\n"),
        )
        .expect("sidecar");
    }
    for staging in [
        "install.sh",
        "install.ps1",
        "install-exact.sh",
        "install-exact.ps1",
        "release-manifest.json",
    ] {
        std::fs::write(dir.path().join(staging), b"staging\n").expect("staging");
    }
    dir
}

#[cfg(unix)]
fn asset_audit(dir: &Path) -> (bool, String) {
    let dir_arg = format!("--dir={}", dir.display());
    let output = Command::new("bash")
        .arg(root().join("scripts/release-check-assets.sh"))
        .arg(dir_arg)
        .current_dir(root())
        .output()
        .expect("bash");
    combined_output(output)
}

#[cfg(unix)]
#[test]
fn release_asset_audit_accepts_five_assets_and_staging_set() {
    let assets = release_asset_names();
    assert_eq!(assets.len(), 5);
    let dir = write_asset_fixture(&assets);
    assert_eq!(std::fs::read_dir(dir.path()).expect("read").count(), 15);
    let (ok, output) = asset_audit(dir.path());
    assert!(ok, "{output}");
    assert!(
        output.contains(
            "Release assets valid: 5 binaries with SHA-256 sidecars plus Eggpack staging set"
        ),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn release_asset_audit_rejects_extra_or_missing_files() {
    let assets = release_asset_names();

    let extra = write_asset_fixture(&assets);
    std::fs::write(extra.path().join("extra.txt"), b"extra\n").expect("extra");
    let (ok, output) = asset_audit(extra.path());
    assert!(!ok, "extra file must fail: {output}");
    assert!(
        output.contains("unexpected release asset: extra.txt"),
        "{output}"
    );

    let missing_staging = write_asset_fixture(&assets);
    std::fs::remove_file(missing_staging.path().join("install-exact.sh")).expect("remove staging");
    let (ok, output) = asset_audit(missing_staging.path());
    assert!(!ok, "missing staging file must fail: {output}");
    assert!(output.contains("missing install-exact.sh"), "{output}");

    let missing_asset = write_asset_fixture(&assets);
    std::fs::remove_file(missing_asset.path().join(&assets[0])).expect("remove asset");
    let (ok, output) = asset_audit(missing_asset.path());
    assert!(!ok, "missing asset must fail: {output}");
    assert!(output.contains("missing binary asset:"), "{output}");
}

#[cfg(unix)]
#[test]
fn release_asset_audit_rejects_checksum_and_name_issues() {
    let assets = release_asset_names();
    let asset = &assets[0];

    let bad_digest = write_asset_fixture(&assets);
    std::fs::write(
        bad_digest.path().join(format!("{asset}.sha256")),
        format!("{}  {asset}\n", "0".repeat(64)),
    )
    .expect("bad digest");
    let (ok, output) = asset_audit(bad_digest.path());
    assert!(!ok, "checksum mismatch must fail: {output}");
    assert!(
        output.contains(&format!("checksum mismatch: {asset}")),
        "{output}"
    );

    let bad_format = write_asset_fixture(&assets);
    std::fs::write(
        bad_format.path().join(format!("{asset}.sha256")),
        format!("not-a-digest  {asset}\n"),
    )
    .expect("bad sidecar");
    let (ok, output) = asset_audit(bad_format.path());
    assert!(!ok, "invalid sidecar must fail: {output}");
    assert!(
        output.contains(&format!("invalid checksum sidecar: {asset}.sha256")),
        "{output}"
    );

    let bad_name = write_asset_fixture(&assets);
    let contents = std::fs::read(bad_name.path().join(asset)).expect("read asset");
    let digest = hex::encode(Sha256::digest(&contents));
    std::fs::write(
        bad_name.path().join(format!("{asset}.sha256")),
        format!("{digest}  wrong-asset\n"),
    )
    .expect("wrong name sidecar");
    let (ok, output) = asset_audit(bad_name.path());
    assert!(!ok, "wrong sidecar asset name must fail: {output}");
    assert!(
        output.contains(&format!(
            "checksum sidecar names 'wrong-asset', expected '{asset}'"
        )),
        "{output}"
    );
}
