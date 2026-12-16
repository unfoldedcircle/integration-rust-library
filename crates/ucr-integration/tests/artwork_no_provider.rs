//! Capability `artwork-images`: a download without a crypto provider. In a process of its own,
//! because the other tests install one.
#![cfg(feature = "artwork-download")]

mod common;

use common::Driver;
use ucr_integration::artwork::{ArtworkConfig, ArtworkError, ImageRequest};

#[tokio::test]
async fn a_download_without_a_crypto_provider_is_an_error() {
    let driver =
        Driver::start_with(|builder| builder.artwork(ArtworkConfig::new().cache_size_mb(0))).await;
    let request = ImageRequest::new("https://127.0.0.1:9/cover.jpg");
    let error = driver.handle.artwork().fetch(request).await.unwrap_err();
    assert!(
        matches!(&error, ArtworkError::Download(text) if text.contains("crypto provider")),
        "{error}"
    );
}
