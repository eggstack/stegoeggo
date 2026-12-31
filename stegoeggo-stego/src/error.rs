use std::fmt;

/// Error type for generic steganographic carrier operations.
#[derive(Debug)]
#[non_exhaustive]
pub enum StegoError {
    InvalidConfig(String),

    InsufficientCapacity {
        /// Required capacity in carrier units (LSB slots, eligible AC coefficients, or hint positions).
        required: usize,
        /// Available capacity in the same units.
        available: usize,
    },

    MalformedInput(String),

    UnsupportedJpeg(JpegUnsupportedReason),

    UnsupportedWebP(WebpUnsupportedReason),

    FrameNotFound,

    MalformedFrame(String),

    FrameChecksumMismatch,

    ResourceLimitExceeded(String),

    EmptyCarrier,
}

/// Reason a JPEG structure is not supported for DCT embedding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum JpegUnsupportedReason {
    Progressive,
    MultipleScans,
    ArithmeticCoding,
    LosslessCoding,
    UnsupportedPrecision,
    RestartIntervals,
    UnsupportedColorProcess,
    MissingTables,
    MalformedHeader,
    TrailingSegmentsAfterScan,
}

impl fmt::Display for StegoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StegoError::InvalidConfig(msg) => write!(f, "invalid stego configuration: {msg}"),
            StegoError::InsufficientCapacity {
                required,
                available,
            } => write!(
                f,
                "insufficient capacity: need {required} carrier units, have {available}"
            ),
            StegoError::MalformedInput(msg) => write!(f, "malformed input: {msg}"),
            StegoError::UnsupportedJpeg(reason) => {
                write!(f, "unsupported JPEG structure: {reason}")
            }
            StegoError::UnsupportedWebP(reason) => {
                write!(f, "unsupported WebP structure: {reason}")
            }
            StegoError::FrameNotFound => write!(f, "frame not found in carrier data"),
            StegoError::MalformedFrame(msg) => write!(f, "malformed frame: {msg}"),
            StegoError::FrameChecksumMismatch => write!(f, "frame CRC32 checksum mismatch"),
            StegoError::ResourceLimitExceeded(msg) => {
                write!(f, "resource limit exceeded: {msg}")
            }
            StegoError::EmptyCarrier => write!(f, "carrier produced no data"),
        }
    }
}

impl std::error::Error for StegoError {}

/// Reason a WebP structure is not usable by the still-lossless byte carrier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebpUnsupportedReason {
    /// Lossy VP8 image data (never transcoded into the lossless carrier).
    LossyVp8,
    /// Animated image (never reduced to a single still frame).
    Animated,
    /// Extended container without still lossless image data.
    MissingLosslessImageData,
}

impl fmt::Display for WebpUnsupportedReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LossyVp8 => write!(f, "lossy VP8 image data"),
            Self::Animated => write!(f, "animated image"),
            Self::MissingLosslessImageData => write!(f, "missing still lossless image data"),
        }
    }
}

impl fmt::Display for JpegUnsupportedReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Progressive => write!(f, "progressive JPEG"),
            Self::MultipleScans => write!(f, "multiple scans"),
            Self::ArithmeticCoding => write!(f, "arithmetic coding"),
            Self::LosslessCoding => write!(f, "lossless coding"),
            Self::UnsupportedPrecision => write!(f, "unsupported precision"),
            Self::RestartIntervals => write!(f, "restart intervals"),
            Self::UnsupportedColorProcess => write!(f, "unsupported color process"),
            Self::MissingTables => write!(f, "missing Huffman tables"),
            Self::MalformedHeader => write!(f, "malformed header"),
            Self::TrailingSegmentsAfterScan => write!(f, "trailing segments after scan"),
        }
    }
}

/// A specialized `Result` type for generic stego operations.
pub type StegoResult<T> = std::result::Result<T, StegoError>;
