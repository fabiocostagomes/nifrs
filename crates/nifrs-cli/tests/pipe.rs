use std::process::Command;

/// `nifrs status | head -1` fecha o stdout antes de o programa terminar.
#[test]
fn closed_stdout_ends_without_panic() {
    let dir = std::env::temp_dir().join(format!("nifrs-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("teste.sqlite");
    let conn = rusqlite::Connection::open(&path).unwrap();
    nifrs_core::schema::init_schema(&conn).unwrap();
    drop(conn);
    for args in [["status"].as_slice(), &["--json", "status"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = Command::new(env!("CARGO_BIN_EXE_nifrs"))
            .arg("--db")
            .arg(&path)
            .args(args)
            .stdout(writer)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(141), "{stderr}");
        assert!(stderr.is_empty(), "{stderr}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
