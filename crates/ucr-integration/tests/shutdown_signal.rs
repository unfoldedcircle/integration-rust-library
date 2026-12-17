//! The stop signal of a driver. In a test binary of its own: it sends SIGTERM to the process.

#![cfg(unix)]

use std::time::Duration;

use ucr_integration::ShutdownSignal;

/// A SIGTERM that comes before the driver waits for it, as during a long start, is kept: the
/// wait ends at once, and the process is not ended by the signal.
#[tokio::test]
async fn a_signal_during_the_start_is_kept() {
    let signal = ShutdownSignal::new();
    let pid = std::process::id().to_string();
    let sent = std::process::Command::new("kill")
        .args(["-TERM", &pid])
        .status()
        .expect("kill runs");
    assert!(sent.success());
    // The start of the driver.
    tokio::time::sleep(Duration::from_millis(100)).await;
    tokio::time::timeout(Duration::from_secs(5), signal)
        .await
        .expect("the signal was kept");
}
