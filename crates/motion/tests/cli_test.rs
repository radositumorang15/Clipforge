use std::fs::File;
use std::io::Write;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_cli_audit_with_mock_list() {
    let dir = tempdir().expect("Failed to create tempdir");
    let mock_list_path = dir.path().join("models_list.json");

    // 1. Mock list yang memiliki semua model aktif di models.toml
    let valid_models = serde_json::json!([
        "gemini-3.8-flash",
        "gemini-3.6-flash",
        "gemini-3.5-flash-lite",
        "gemini-3.1-flash-lite",
        "gemini-4-argon",
        "gemma-4",
        "gemini-future-new-candidate"
    ]);

    let mut file = File::create(&mock_list_path).unwrap();
    write!(file, "{}", valid_models).unwrap();

    let exe = env!("CARGO_BIN_EXE_clipforge-models");
    let output = Command::new(exe)
        .args([
            "--config",
            "../../config/models.toml",
            "audit",
            "--mock-list",
            mock_list_path.to_str().unwrap(),
        ])
        .output()
        .expect("Failed to execute clipforge-models");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "Audit harus lulus dengan mock list lengkap: {}", stdout);
    assert!(stdout.contains("Kandidat model baru terdeteksi di API: 'gemini-future-new-candidate'"));

    // 2. Mock list yang kehilangan model penting (mis. gemini-3.8-flash) -> Harus exit 1 (Gagal)
    let incomplete_models = serde_json::json!([
        "gemini-3.6-flash",
        "gemma-4"
    ]);
    let mut file2 = File::create(&mock_list_path).unwrap();
    write!(file2, "{}", incomplete_models).unwrap();

    let output2 = Command::new(exe)
        .args([
            "--config",
            "../../config/models.toml",
            "audit",
            "--mock-list",
            mock_list_path.to_str().unwrap(),
        ])
        .output()
        .expect("Failed to execute clipforge-models");

    let stderr2 = String::from_utf8_lossy(&output2.stderr);
    assert!(!output2.status.success(), "Audit harus gagal jika model hilang dari API");
    assert!(stderr2.contains("[FAIL] Model 'gemini-3.8-flash' di models.toml TIDAK DITEMUKAN"));
}
