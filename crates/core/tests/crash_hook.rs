//! End-to-end check of the crash-log panic hook. Lives in its own test binary
//! because the panic hook is process-global.

#[test]
fn panic_writes_crash_log() {
    let dir = std::env::temp_dir().join(format!("engine-crash-hook-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    engine_core::crash::install_panic_hook(dir.clone(), "crash-test", "0.0.0");

    let result = std::thread::Builder::new()
        .name("doomed".into())
        .spawn(|| panic!("the boiler exploded"))
        .unwrap()
        .join();
    assert!(result.is_err());

    let logs: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(logs.len(), 1, "expected exactly one crash log");
    let text = std::fs::read_to_string(logs[0].path()).unwrap();
    assert!(text.contains("crash-test 0.0.0 crashed"));
    assert!(text.contains("message: the boiler exploded"));
    assert!(text.contains("thread: doomed"));
    assert!(text.contains("crash_hook.rs"));
    std::fs::remove_dir_all(&dir).unwrap();
}
