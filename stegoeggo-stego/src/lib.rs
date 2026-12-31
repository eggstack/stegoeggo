#![forbid(unsafe_code)]

//! Generic image steganography carriers: LSB, JPEG, framed, and optional WebP APIs.

pub mod constants;
pub mod error;
pub mod frame;
pub mod jpeg;
pub(crate) mod jpeg_transcoder;
pub mod limits;
pub mod lsb;
pub(crate) mod lsb_internal;
pub mod pixels;
pub mod prepared;
pub mod types;

#[cfg(feature = "application-support")]
#[doc(hidden)]
pub mod application_support;

#[cfg(feature = "webp")]
pub mod webp;

pub use error::{JpegUnsupportedReason, StegoError, StegoResult, WebpUnsupportedReason};
pub use jpeg::is_progressive_jpeg;
pub use limits::{CarrierLimits, CarrierLimitsBuilder};
pub use lsb::DEFAULT_TILE_SIZE;
pub use pixels::{PixelLayout, PixelView, PixelViewMut};
pub use prepared::PreparedJpeg;
pub use types::{
    EmbedOutcome, EmbedOutcomeSummary, EmbedPath, EmbedStatus, InPlaceEmbedReport, Redundancy,
    TileConfig, MAX_TILED_ORIGINS,
};

/// Capacity report in carrier units: LSB RGB slots or JPEG AC coefficients with `|coef| >= 2`. `required` and `available` always use the same unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapacityReport {
    /// Required capacity in carrier units.
    pub required: usize,
    /// Available capacity in the same units.
    pub available: usize,
}

impl CapacityReport {
    /// Returns `true` if the carrier has sufficient capacity.
    #[must_use]
    pub fn is_sufficient(&self) -> bool {
        self.available >= self.required
    }
}

/// Report returned by embedding operations; failures use [`StegoError`], never sentinel reports. Capacity fields use [`CapacityReport`] units and `payload_bytes` includes frame overhead.
#[derive(Debug, Clone)]
pub struct EmbedReport<T = Vec<u8>> {
    /// Whether the payload was embedded.
    pub embedded: bool,
    /// The carrier output (image pixels or encoded JPEG bytes).
    pub output: T,
    /// Payload size in bytes placed in the carrier (framed size when framed).
    pub payload_bytes: usize,
    /// Required capacity in carrier units.
    pub required_capacity: usize,
    /// Available capacity in carrier units.
    pub available_capacity: usize,
    /// Actual redundancy used; zero means nothing was embedded and is not valid for extraction.
    pub actual_redundancy: usize,
}

impl<T> EmbedReport<T> {
    /// Consume the report and return the carrier output.
    #[must_use]
    pub fn into_output(self) -> T {
        self.output
    }

    /// Decompose the report into the carrier output and its capacity facts.
    #[must_use]
    pub fn into_parts(self) -> (T, CapacityReport) {
        let capacity = CapacityReport {
            required: self.required_capacity,
            available: self.available_capacity,
        };
        (self.output, capacity)
    }

    /// The capacity facts behind this report, in carrier units.
    #[must_use]
    pub fn capacity(&self) -> CapacityReport {
        CapacityReport {
            required: self.required_capacity,
            available: self.available_capacity,
        }
    }

    #[must_use]
    pub fn is_embedded(&self) -> bool {
        self.embedded
    }

    #[must_use]
    pub fn embedded(&self) -> bool {
        self.embedded
    }

    #[must_use]
    pub fn output(&self) -> &T {
        &self.output
    }

    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        self.payload_bytes
    }

    #[must_use]
    pub fn required_capacity(&self) -> usize {
        self.required_capacity
    }

    #[must_use]
    pub fn available_capacity(&self) -> usize {
        self.available_capacity
    }

    #[must_use]
    pub fn actual_redundancy(&self) -> usize {
        self.actual_redundancy
    }
}
