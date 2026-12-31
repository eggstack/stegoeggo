//! Async wrappers for WAF/CDN edge integration using `tokio::task::spawn_blocking`.

use crate::error::{Error, Result};
use crate::types::{
    ExecutionReport, ProtectionContext, ProtectionLevel, ProtectionRequest, ProtectionWarning,
    VerificationStatus,
};
use image::DynamicImage;

fn join_err(e: tokio::task::JoinError) -> Error {
    if e.is_cancelled() {
        Error::Task(format!("cancelled: {e}"))
    } else if e.is_panic() {
        Error::Task(format!("panicked: {e}"))
    } else {
        Error::Task(format!("{e}"))
    }
}

/// Process a single image asynchronously on a blocking thread.
#[must_use = "the protected image should be saved or used"]
pub async fn process_image_async(
    img: DynamicImage,
    level: ProtectionLevel,
    ctx: ProtectionContext,
) -> Result<DynamicImage> {
    tokio::task::spawn_blocking(move || crate::process_image(img, level, &ctx))
        .await
        .map_err(join_err)?
}

/// Process image bytes asynchronously, detecting the input format.
#[must_use = "the protected image bytes should be saved or used"]
pub async fn process_image_bytes_async(
    img_bytes: Vec<u8>,
    level: ProtectionLevel,
    ctx: ProtectionContext,
) -> Result<Vec<u8>> {
    tokio::task::spawn_blocking(move || crate::process_image_bytes(&img_bytes, level, &ctx))
        .await
        .map_err(join_err)?
}

/// Process image bytes asynchronously and return all protection warnings.
#[must_use = "the protected image bytes and warnings should be used"]
pub async fn process_image_bytes_with_warnings_async(
    img_bytes: Vec<u8>,
    level: ProtectionLevel,
    ctx: ProtectionContext,
) -> Result<(Vec<u8>, Vec<ProtectionWarning>)> {
    tokio::task::spawn_blocking(move || {
        crate::process_image_bytes_with_warnings(&img_bytes, level, &ctx)
    })
    .await
    .map_err(join_err)?
}

/// Process image bytes asynchronously using a [`ProtectionRequest`].
#[must_use = "the protected image bytes should be saved or used"]
pub async fn process_request_bytes_async(
    img_bytes: Vec<u8>,
    request: ProtectionRequest,
) -> Result<Vec<u8>> {
    tokio::task::spawn_blocking(move || crate::process_request_bytes(&img_bytes, &request))
        .await
        .map_err(join_err)?
}

/// Process image bytes asynchronously using a [`ProtectionRequest`], returning warnings.
#[must_use = "the protected image bytes and warnings should be used"]
pub async fn process_request_bytes_with_warnings_async(
    img_bytes: Vec<u8>,
    request: ProtectionRequest,
) -> Result<(Vec<u8>, Vec<ProtectionWarning>)> {
    tokio::task::spawn_blocking(move || {
        crate::process_request_bytes_with_warnings(&img_bytes, &request)
    })
    .await
    .map_err(join_err)?
}

/// Process image bytes asynchronously using a [`ProtectionRequest`], returning a report.
#[must_use = "the protected image bytes and report should be used"]
pub async fn process_request_bytes_with_report_async(
    img_bytes: Vec<u8>,
    request: ProtectionRequest,
) -> Result<(Vec<u8>, ExecutionReport)> {
    tokio::task::spawn_blocking(move || {
        crate::process_request_bytes_with_report(&img_bytes, &request)
    })
    .await
    .map_err(join_err)?
}

/// Process multiple images asynchronously and in parallel.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected images should be saved or used"]
pub async fn process_images_parallel_async(
    images: Vec<DynamicImage>,
    level: ProtectionLevel,
    ctx: ProtectionContext,
) -> Result<Vec<DynamicImage>> {
    tokio::task::spawn_blocking(move || crate::process_images_parallel(&images, level, &ctx))
        .await
        .map_err(join_err)?
}

/// Process multiple image byte buffers asynchronously and in parallel.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes should be saved or used"]
pub async fn process_images_bytes_parallel_async(
    images: Vec<Vec<u8>>,
    level: ProtectionLevel,
    ctx: ProtectionContext,
) -> Result<Vec<Vec<u8>>> {
    tokio::task::spawn_blocking(move || crate::process_images_bytes_parallel(&images, level, &ctx))
        .await
        .map_err(join_err)?
}

/// Process multiple image byte buffers asynchronously using one shared [`ProtectionRequest`].
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes should be saved or used"]
pub async fn process_request_bytes_parallel_async(
    images: Vec<Vec<u8>>,
    request: ProtectionRequest,
) -> Result<Vec<Vec<u8>>> {
    tokio::task::spawn_blocking(move || crate::process_request_bytes_parallel(&images, &request))
        .await
        .map_err(join_err)?
}

/// Process multiple image byte buffers asynchronously using one shared request, with warnings.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes and warnings should be used"]
pub async fn process_request_bytes_with_warnings_parallel_async(
    images: Vec<Vec<u8>>,
    request: ProtectionRequest,
) -> Result<Vec<(Vec<u8>, Vec<ProtectionWarning>)>> {
    tokio::task::spawn_blocking(move || {
        crate::process_request_bytes_with_warnings_parallel(&images, &request)
    })
    .await
    .map_err(join_err)?
}

/// Process multiple image byte buffers asynchronously using one shared request, with reports.
#[cfg(feature = "parallel")]
#[cfg_attr(docsrs, doc(cfg(feature = "parallel")))]
#[must_use = "the protected image bytes and reports should be used"]
pub async fn process_request_bytes_with_report_parallel_async(
    images: Vec<Vec<u8>>,
    request: ProtectionRequest,
) -> Result<Vec<(Vec<u8>, ExecutionReport)>> {
    tokio::task::spawn_blocking(move || {
        crate::process_request_bytes_with_report_parallel(&images, &request)
    })
    .await
    .map_err(join_err)?
}

/// Verify image bytes asynchronously.
#[must_use = "the verification result should be checked"]
pub async fn verify_image_bytes_async(
    img_bytes: Vec<u8>,
    mac_key: Vec<u8>,
) -> Result<VerificationStatus> {
    tokio::task::spawn_blocking(move || crate::verify_image_bytes(&img_bytes, &mac_key))
        .await
        .map_err(join_err)
}
