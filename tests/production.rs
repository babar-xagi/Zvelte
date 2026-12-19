#![cfg(feature = "server")]

#[test]
fn production_cli_end_to_end() {
    let status = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["tests/production.py", env!("CARGO_BIN_EXE_zvelte")])
        .status()
        .expect("run production integration tests");
    assert!(status.success());
}

#[test]
fn secure_orders_end_to_end() {
    let status = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["tests/secure.py", env!("CARGO_BIN_EXE_zvelte")])
        .status()
        .expect("run HTTPS and database integration tests");
    assert!(status.success());
}
