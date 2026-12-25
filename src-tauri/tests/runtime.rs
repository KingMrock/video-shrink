use std::process::Command;

#[test]
fn headless_binary_probes_plans_encodes_and_exits() {
    let output = Command::new(env!("CARGO_BIN_EXE_VideoShrink"))
        .arg("--smoke")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let row: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(row["leaks"], 0);
    assert!(row["progress"].as_u64().unwrap() > 0);
}
