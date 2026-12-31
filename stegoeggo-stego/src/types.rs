/// Validated redundancy level shared by the LSB and JPEG carriers; construction is fallible identically across profiles, while builders accept only compile-time constants.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Redundancy(u8);

impl Redundancy {
    pub const MIN: Self = Self(1);
    pub const MAX: Self = Self(10);

    /// Validate a redundancy value in `1..=10`, failing with [`crate::StegoError::InvalidConfig`].
    pub fn new(value: u8) -> Result<Self, crate::StegoError> {
        if (1..=10).contains(&value) {
            Ok(Self(value))
        } else {
            Err(crate::StegoError::InvalidConfig(format!(
                "redundancy must be in 1..=10, got {value}"
            )))
        }
    }

    /// Validate a runtime `usize` redundancy in `1..=10`.
    pub fn from_usize(value: usize) -> Result<Self, crate::StegoError> {
        let byte: u8 = value.try_into().map_err(|_| {
            crate::StegoError::InvalidConfig(format!("redundancy must be in 1..=10, got {value}"))
        })?;
        Self::new(byte)
    }

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn get_usize(self) -> usize {
        self.0 as usize
    }
}

impl TryFrom<u8> for Redundancy {
    type Error = crate::StegoError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl TryFrom<usize> for Redundancy {
    type Error = crate::StegoError;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        Self::from_usize(value)
    }
}

impl From<Redundancy> for u8 {
    fn from(value: Redundancy) -> Self {
        value.get()
    }
}

impl From<Redundancy> for usize {
    fn from(value: Redundancy) -> Self {
        value.get_usize()
    }
}

impl std::fmt::Display for Redundancy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The embedding path used for payload insertion, including application-compatibility `QTableSeedOnly`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedPath {
    Lsb,
    LsbTiled,
    DctF5,
    DctF5Tiled,
    QTableSeedOnly,
}

/// Application-compatibility embedding outcome; new generic code should use [`crate::EmbedReport`].
#[derive(Debug, Clone)]
pub enum EmbedOutcome<T> {
    Embedded {
        /// The carrier image with embedded payload.
        output: T,
        /// Payload size in bytes.
        payload_bytes: usize,
        /// Required capacity (in units appropriate to the embedding path).
        required_capacity: usize,
        /// Available capacity in the carrier.
        available_capacity: usize,
        /// The embedding path used.
        path: EmbedPath,
    },
    SkippedCapacity {
        /// The carrier image with Q-table/seed metadata (no payload embedded).
        output: T,
        /// Payload size in bytes.
        payload_bytes: usize,
        /// Required capacity (in units appropriate to the embedding path).
        required_capacity: usize,
        /// Available capacity in the carrier.
        available_capacity: usize,
        /// The embedding path that was attempted.
        path: EmbedPath,
    },
    /// Progressive JPEG — fell back to Q-table seed only (no payload).
    UnsupportedProgressive {
        /// The carrier image with Q-table seed metadata (no payload embedded).
        output: T,
    },
}

impl<T> EmbedOutcome<T> {
    /// Map the inner output type.
    pub fn map<U, F: FnOnce(T) -> U>(self, f: F) -> EmbedOutcome<U> {
        match self {
            EmbedOutcome::Embedded {
                output,
                payload_bytes,
                required_capacity,
                available_capacity,
                path,
            } => EmbedOutcome::Embedded {
                output: f(output),
                payload_bytes,
                required_capacity,
                available_capacity,
                path,
            },
            EmbedOutcome::SkippedCapacity {
                output,
                payload_bytes,
                required_capacity,
                available_capacity,
                path,
            } => EmbedOutcome::SkippedCapacity {
                output: f(output),
                payload_bytes,
                required_capacity,
                available_capacity,
                path,
            },
            EmbedOutcome::UnsupportedProgressive { output } => {
                EmbedOutcome::UnsupportedProgressive { output: f(output) }
            }
        }
    }

    /// Consume the outcome and return the inner output value.
    pub fn into_inner(self) -> T {
        match self {
            EmbedOutcome::Embedded { output, .. }
            | EmbedOutcome::SkippedCapacity { output, .. }
            | EmbedOutcome::UnsupportedProgressive { output } => output,
        }
    }

    /// Returns a reference to the inner output.
    #[must_use]
    pub fn output(&self) -> &T {
        match self {
            EmbedOutcome::Embedded { output, .. }
            | EmbedOutcome::SkippedCapacity { output, .. }
            | EmbedOutcome::UnsupportedProgressive { output } => output,
        }
    }

    #[must_use]
    pub fn is_embedded(&self) -> bool {
        matches!(self, EmbedOutcome::Embedded { .. })
    }

    #[must_use]
    pub fn is_skipped(&self) -> bool {
        matches!(self, EmbedOutcome::SkippedCapacity { .. })
    }

    #[must_use]
    pub fn required_capacity(&self) -> usize {
        match self {
            EmbedOutcome::Embedded {
                required_capacity, ..
            }
            | EmbedOutcome::SkippedCapacity {
                required_capacity, ..
            } => *required_capacity,
            EmbedOutcome::UnsupportedProgressive { .. } => 0,
        }
    }

    #[must_use]
    pub fn available_capacity(&self) -> usize {
        match self {
            EmbedOutcome::Embedded {
                available_capacity, ..
            }
            | EmbedOutcome::SkippedCapacity {
                available_capacity, ..
            } => *available_capacity,
            EmbedOutcome::UnsupportedProgressive { .. } => 0,
        }
    }

    /// Decompose into the output value and an [`EmbedOutcomeSummary`].
    #[must_use]
    pub fn into_parts(self) -> (T, EmbedOutcomeSummary) {
        let summary = match &self {
            EmbedOutcome::Embedded {
                payload_bytes,
                required_capacity,
                available_capacity,
                path,
                ..
            } => EmbedOutcomeSummary {
                status: EmbedStatus::Embedded,
                path: *path,
                payload_bytes: *payload_bytes,
                required_capacity: *required_capacity,
                available_capacity: *available_capacity,
            },
            EmbedOutcome::SkippedCapacity {
                payload_bytes,
                required_capacity,
                available_capacity,
                path,
                ..
            } => EmbedOutcomeSummary {
                status: EmbedStatus::SkippedCapacity,
                path: *path,
                payload_bytes: *payload_bytes,
                required_capacity: *required_capacity,
                available_capacity: *available_capacity,
            },
            EmbedOutcome::UnsupportedProgressive { .. } => EmbedOutcomeSummary {
                status: EmbedStatus::UnsupportedProgressive,
                path: EmbedPath::QTableSeedOnly,
                payload_bytes: 0,
                required_capacity: 0,
                available_capacity: 0,
            },
        };
        (self.into_inner(), summary)
    }
}

/// Status of a steganographic embedding attempt; prefer [`crate::EmbedReport`] in new code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedStatus {
    Embedded,
    SkippedCapacity,
    UnsupportedProgressive,
}

/// Summary of in-place LSB embedding; capacity is in RGB slots (`width * height * 3`), alpha is never a carrier, and `payload_bytes` includes frame overhead when framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InPlaceEmbedReport {
    /// Whether the payload was embedded.
    pub embedded: bool,
    /// Payload size in bytes placed in the carrier.
    pub payload_bytes: usize,
    /// Required capacity in RGB carrier slots.
    pub required_capacity: usize,
    /// Available capacity in RGB carrier slots.
    pub available_capacity: usize,
    /// The redundancy level used for embedding.
    pub actual_redundancy: usize,
}

impl InPlaceEmbedReport {
    #[must_use]
    pub fn is_embedded(&self) -> bool {
        self.embedded
    }

    #[must_use]
    pub fn embedded(&self) -> bool {
        self.embedded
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

    #[must_use]
    pub fn capacity(&self) -> crate::CapacityReport {
        crate::CapacityReport {
            required: self.required_capacity,
            available: self.available_capacity,
        }
    }
}

impl std::fmt::Display for EmbedStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EmbedStatus::Embedded => write!(f, "embedded"),
            EmbedStatus::SkippedCapacity => write!(f, "skipped_capacity"),
            EmbedStatus::UnsupportedProgressive => write!(f, "unsupported_progressive"),
        }
    }
}

/// Summary of a steganographic embedding attempt for reports and CLI output.
#[derive(Debug, Clone)]
pub struct EmbedOutcomeSummary {
    /// Whether the payload was embedded, skipped, or degraded.
    pub status: EmbedStatus,
    /// The embedding path used.
    pub path: EmbedPath,
    /// Payload size in bytes.
    pub payload_bytes: usize,
    /// Required capacity for the carrier (RGB slots for LSB paths, eligible AC coefficients with `|coef| >= 2` for DCT paths).
    pub required_capacity: usize,
    /// Available capacity in the carrier (same units as `required_capacity`).
    pub available_capacity: usize,
}

impl EmbedOutcomeSummary {
    /// Whether the payload was actually embedded.
    #[must_use]
    pub fn is_embedded(&self) -> bool {
        self.status == EmbedStatus::Embedded
    }
}

/// Hard maximum for bounded tiled recovery; `max_origins` must be in `1..=MAX_TILED_ORIGINS`.
pub const MAX_TILED_ORIGINS: u32 = 4096;

/// Shared configuration for tiled carrier operations; requires `tile_size > 0`, and JPEG tiled operations additionally require a multiple of 8 so tiles map deterministically to DCT blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileConfig {
    seed: u64,
    tile_size: u32,
}

impl TileConfig {
    /// Validate `tile_size > 0`, failing with [`crate::StegoError::InvalidConfig`] otherwise.
    pub fn try_new(seed: u64, tile_size: u32) -> Result<Self, crate::StegoError> {
        if tile_size == 0 {
            return Err(crate::StegoError::InvalidConfig(
                "tile size must be non-zero".to_string(),
            ));
        }
        Ok(Self { seed, tile_size })
    }

    /// The master seed tile coordinates are derived from.
    #[must_use]
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The tile edge length in pixels.
    #[must_use]
    pub fn tile_size(&self) -> u32 {
        self.tile_size
    }
}

pub(crate) fn validate_max_origins(max_origins: u32) -> Result<(), crate::StegoError> {
    if max_origins == 0 || max_origins > MAX_TILED_ORIGINS {
        return Err(crate::StegoError::InvalidConfig(format!(
            "max_origins must be in 1..={MAX_TILED_ORIGINS}, got {max_origins}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redundancy_accepts_full_valid_range() {
        for value in 1..=10u8 {
            let redundancy = Redundancy::new(value).unwrap();
            assert_eq!(redundancy.get(), value);
            assert_eq!(redundancy.get_usize(), value as usize);
            assert_eq!(Redundancy::from_usize(value as usize).unwrap(), redundancy);
            assert_eq!(Redundancy::try_from(value).unwrap(), redundancy);
            assert_eq!(Redundancy::try_from(value as usize).unwrap(), redundancy);
            assert_eq!(u8::from(redundancy), value);
            assert_eq!(usize::from(redundancy), value as usize);
            assert_eq!(redundancy.to_string(), value.to_string());
        }
        assert_eq!(Redundancy::MIN.get(), 1);
        assert_eq!(Redundancy::MAX.get(), 10);
        assert!(Redundancy::MIN < Redundancy::MAX);
    }

    #[test]
    fn redundancy_rejects_invalid_values_deterministically() {
        for value in [0u8, 11, 12, 100, u8::MAX] {
            assert!(
                Redundancy::new(value).is_err(),
                "u8 value {value} must be rejected"
            );
        }
        for value in [0usize, 11, 12, 100, 256, 1_000_000, usize::MAX] {
            assert!(
                Redundancy::from_usize(value).is_err(),
                "usize value {value} must be rejected"
            );
            assert!(
                Redundancy::try_from(value).is_err(),
                "TryFrom<usize> value {value} must be rejected"
            );
        }
    }

    #[test]
    fn embed_report_helpers_preserve_output_and_capacity() {
        let report = crate::EmbedReport {
            embedded: true,
            output: vec![7u8, 8, 9],
            payload_bytes: 3,
            required_capacity: 120,
            available_capacity: 400,
            actual_redundancy: 2,
        };
        let capacity = report.capacity();
        assert_eq!(capacity.required, 120);
        assert_eq!(capacity.available, 400);
        assert!(capacity.is_sufficient());
        let (output, capacity) = report.into_parts();
        assert_eq!(output, vec![7u8, 8, 9]);
        assert_eq!(capacity.required, 120);
        let report = crate::EmbedReport {
            embedded: false,
            output: vec![1u8],
            payload_bytes: 1,
            required_capacity: 10,
            available_capacity: 2,
            actual_redundancy: 0,
        };
        assert!(!report.capacity().is_sufficient());
        assert_eq!(report.into_output(), vec![1u8]);
    }
}
