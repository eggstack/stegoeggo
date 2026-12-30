use std::io::{self, Read};
use std::sync::Arc;

use stegoeggo::{process_request_bytes_with_report, ExecutionReport, ProtectionRequest};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

type WorkerResult = stegoeggo::Result<(Vec<u8>, ExecutionReport)>;

#[derive(Debug)]
enum SubmitError {
    Busy,
    TooLarge,
    Io(io::Error),
}

impl std::fmt::Display for SubmitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => write!(f, "service is busy"),
            Self::TooLarge => write!(f, "input exceeds byte limit"),
            Self::Io(error) => write!(f, "input read failed: {error}"),
        }
    }
}

impl std::error::Error for SubmitError {}

fn submit<R: Read>(
    slots: &Arc<Semaphore>,
    reader: R,
    max_bytes: usize,
    request: ProtectionRequest,
) -> Result<JoinHandle<WorkerResult>, SubmitError> {
    submit_with(slots, reader, max_bytes, move |bytes| {
        process_request_bytes_with_report(&bytes, &request)
    })
}

fn submit_with<R, F, T>(
    slots: &Arc<Semaphore>,
    reader: R,
    max_bytes: usize,
    worker: F,
) -> Result<JoinHandle<T>, SubmitError>
where
    R: Read,
    F: FnOnce(Vec<u8>) -> T + Send + 'static,
    T: Send + 'static,
{
    let permit = Arc::clone(slots)
        .try_acquire_owned()
        .map_err(|_| SubmitError::Busy)?;
    let sentinel = max_bytes.checked_add(1).ok_or(SubmitError::TooLarge)?;
    let mut bytes = Vec::new();
    reader
        .take(u64::try_from(sentinel).map_err(|_| SubmitError::TooLarge)?)
        .read_to_end(&mut bytes)
        .map_err(SubmitError::Io)?;
    if bytes.len() > max_bytes {
        return Err(SubmitError::TooLarge);
    }
    Ok(tokio::task::spawn_blocking(move || {
        let _permit = permit;
        worker(bytes)
    }))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = std::env::args_os()
        .nth(1)
        .ok_or("usage: bounded_async_integration IMAGE")?;
    let input = std::fs::File::open(input)?;
    let slots = Arc::new(Semaphore::new(2));
    let request = ProtectionRequest::metadata_only(
        stegoeggo::RightsNotice::new(),
        stegoeggo::RightsPolicy::ProhibitedAiMlTraining,
    );
    let limit = stegoeggo::resource_limits::ResourceLimits::default().max_input_bytes();
    let (output, report) = submit(&slots, input, limit, request)?.await??;
    println!(
        "Processed {} bytes; metadata: {}",
        output.len(),
        report.metadata_injected()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    fn request() -> ProtectionRequest {
        ProtectionRequest::metadata_only(
            stegoeggo::RightsNotice::new(),
            stegoeggo::RightsPolicy::ProhibitedAiMlTraining,
        )
        .with_seed(42)
        .with_timestamp_override("2026-01-01T00:00:00Z")
    }

    struct CountReader(Arc<AtomicUsize>);
    impl Read for CountReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(0)
        }
    }

    struct FailReader;
    impl Read for FailReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("read failed"))
        }
    }

    #[tokio::test]
    async fn busy_rejects_before_reading_and_oversize_releases_permit() {
        let slots = Arc::new(Semaphore::new(1));
        let permit = Arc::clone(&slots).try_acquire_owned().unwrap();
        let reads = Arc::new(AtomicUsize::new(0));
        assert!(matches!(
            submit(&slots, CountReader(reads.clone()), 4, request()),
            Err(SubmitError::Busy)
        ));
        assert_eq!(reads.load(Ordering::SeqCst), 0);
        drop(permit);
        assert!(matches!(
            submit(&slots, &b"12345"[..], 4, request()),
            Err(SubmitError::TooLarge)
        ));
        assert_eq!(slots.available_permits(), 1);
        assert!(matches!(
            submit(&slots, FailReader, 4, request()),
            Err(SubmitError::Io(_))
        ));
        assert_eq!(slots.available_permits(), 1);
        let work = submit(&slots, &b"invalid"[..], 7, request()).unwrap();
        assert!(work.await.unwrap().is_err());
        assert_eq!(slots.available_permits(), 1);
    }

    #[tokio::test]
    async fn dropped_waiter_keeps_permit_until_worker_finishes() {
        let slots = Arc::new(Semaphore::new(1));
        let (started_tx, started_rx) = mpsc::channel();
        let (finish_tx, finish_rx) = mpsc::channel();
        let work = submit_with(&slots, &b""[..], 1, move |_| {
            started_tx.send(()).unwrap();
            finish_rx.recv().unwrap();
        })
        .unwrap();
        started_rx.recv().unwrap();
        drop(work);
        assert!(matches!(
            submit(&slots, &b""[..], 1, request()),
            Err(SubmitError::Busy)
        ));
        finish_tx.send(()).unwrap();
        let permit = Arc::clone(&slots).acquire_owned().await.unwrap();
        drop(permit);
        assert_eq!(slots.available_permits(), 1);
    }

    #[tokio::test]
    async fn protects_a_real_image() {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&[128; 12], 2, 2, image::ExtendedColorType::Rgb8)
            .unwrap();
        let slots = Arc::new(Semaphore::new(1));
        let (output, report) = submit(&slots, bytes.as_slice(), bytes.len(), request())
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert!(report.metadata_injected());
        assert!(image::load_from_memory(&output).is_ok());
        assert_eq!(slots.available_permits(), 1);
    }
}
