#[cfg(feature = "signatures")]
use std::fs;
use std::fs::File;
use std::io::Write;
use std::process::Command;

#[test]
fn oversized_images_are_rejected_without_output() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("image.png");
    let mut file = File::create(&image).unwrap();
    file.write_all(b"\x89PNG\r\n\x1a\n").unwrap();
    file.set_len(100 * 1024 * 1024 + 1).unwrap();
    drop(file);
    let binary = env!("CARGO_BIN_EXE_stegoeggo");
    for command in ["inspect", "verify"] {
        let output = Command::new(binary)
            .arg(command)
            .arg(&image)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(1),
            "{command}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("exceeds"));
    }
    let destination = dir.path().join("out.png");
    let output = Command::new(binary)
        .arg("protect")
        .arg(&image)
        .arg("-o")
        .arg(&destination)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!destination.exists());
}

#[cfg(feature = "signatures")]
#[test]
fn oversized_manifest_is_a_configuration_error() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("manifest.json");
    fs::write(&manifest, vec![b' '; 1024 * 1024 + 1]).unwrap();
    let image = dir.path().join("image.png");
    fs::write(&image, b"unused").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_stegoeggo"))
        .arg("verify-manifest")
        .arg("--manifest")
        .arg(&manifest)
        .arg("--image")
        .arg(&image)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("Manifest size"));
}

#[test]
fn oversized_batch_inputs_fail_in_both_worker_modes() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("image.png");
    let mut file = File::create(&image).unwrap();
    file.write_all(b"\x89PNG\r\n\x1a\n").unwrap();
    file.set_len(100 * 1024 * 1024 + 1).unwrap();
    drop(file);
    for jobs in ["1", "2"] {
        let out = dir.path().join(format!("output-{jobs}"));
        let result = Command::new(env!("CARGO_BIN_EXE_stegoeggo"))
            .arg("protect")
            .arg(dir.path())
            .arg("--jobs")
            .arg(jobs)
            .arg("--output")
            .arg(&out)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("exceeds"));
        assert!(!out.join("image_protected.png").exists());
    }
}
