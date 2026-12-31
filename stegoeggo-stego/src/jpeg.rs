//! Encoded-JPEG DCT carrier with strict/best-effort F5 embedding, tiled redundancy-1 copies, and a quantization-table seed hint.

use crate::error::{JpegUnsupportedReason, StegoError};
use crate::jpeg_transcoder::{DctStegoF5, JpegHeader, JpegTranscoder, TranscoderError};

#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    static JPEG_COEFFICIENT_DECODE_COUNT: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_decode_count() {
    JPEG_COEFFICIENT_DECODE_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn decode_count() -> usize {
    JPEG_COEFFICIENT_DECODE_COUNT.with(Cell::get)
}

/// Basic JPEG dimensions returned by a bounded structural inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JpegInfo {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
}

/// Inspect a JPEG header with caller-provided segment limits.
pub fn inspect(
    jpeg_bytes: &[u8],
    max_segments: usize,
    max_segment_bytes: usize,
) -> std::result::Result<JpegInfo, StegoError> {
    let limits = crate::CarrierLimits::legacy_compatibility();
    let limits = crate::CarrierLimits::builder()
        .max_jpeg_segments(max_segments)
        .max_jpeg_segment_bytes(max_segment_bytes)
        .max_input_bytes(limits.max_input_bytes())
        .max_width(limits.max_width())
        .max_height(limits.max_height())
        .max_pixels(limits.max_pixels())
        .build();
    inspect_header(jpeg_bytes, &limits, true)
}

/// Inspect a JPEG header under [`crate::CarrierLimits`]; limit failures map to [`StegoError::ResourceLimitExceeded`].
pub fn inspect_with_limits(
    jpeg_bytes: &[u8],
    limits: &crate::CarrierLimits,
) -> std::result::Result<JpegInfo, StegoError> {
    inspect_header(jpeg_bytes, limits, false)
}

fn inspect_header(
    jpeg_bytes: &[u8],
    limits: &crate::CarrierLimits,
    legacy_error_mapping: bool,
) -> std::result::Result<JpegInfo, StegoError> {
    limits.check_input_bytes(jpeg_bytes.len())?;
    let header =
        JpegHeader::parse_with_limits(jpeg_bytes, &limits.parse_limits()).map_err(|e| match e {
            TranscoderError::LimitExceeded(message) if !legacy_error_mapping => {
                StegoError::ResourceLimitExceeded(message)
            }
            other => StegoError::MalformedInput(other.to_string()),
        })?;
    limits.check_dimensions(header.width as u32, header.height as u32)?;
    Ok(JpegInfo {
        width: header.width as u32,
        height: header.height as u32,
    })
}

/// Returns whether a JPEG header declares progressive encoding.
#[must_use]
pub fn is_progressive_jpeg(jpeg_bytes: &[u8]) -> bool {
    JpegHeader::parse(jpeg_bytes)
        .map(|header| header.is_progressive)
        .unwrap_or(false)
}

fn dct_payload_capacity(coefficients: &crate::jpeg_transcoder::Coefficients) -> usize {
    coefficients
        .values()
        .flat_map(|blocks| blocks.iter())
        .map(|block| {
            block
                .iter()
                .skip(1)
                .filter(|&&coef| {
                    let clamped = coef.clamp(-1023, 1023);
                    clamped.abs_diff(0) >= 2
                })
                .count()
        })
        .sum()
}

pub(crate) struct DecodedJpegCarrier {
    header: Box<crate::jpeg_transcoder::JpegHeader>,
    coefficients: crate::jpeg_transcoder::Coefficients,
    available_capacity: usize,
}

impl DecodedJpegCarrier {
    pub(crate) fn header(&self) -> &crate::jpeg_transcoder::JpegHeader {
        &self.header
    }

    pub(crate) fn coefficients(&self) -> &crate::jpeg_transcoder::Coefficients {
        &self.coefficients
    }

    pub(crate) fn available_capacity(&self) -> usize {
        self.available_capacity
    }

    pub(crate) fn extract_raw(
        &self,
        payload_len: usize,
        seed: u64,
        redundancy: usize,
    ) -> std::result::Result<Vec<u8>, StegoError> {
        extract_from_decoded(self, payload_len, seed, redundancy)
    }

    pub(crate) fn capacity_for(
        &self,
        payload_len: usize,
        redundancy: usize,
    ) -> std::result::Result<super::CapacityReport, StegoError> {
        capacity_from_decoded(self, payload_len, redundancy)
    }
}

fn checked_payload_bits(payload_len: usize) -> std::result::Result<usize, StegoError> {
    payload_len.checked_mul(8).ok_or_else(|| {
        StegoError::InvalidConfig(format!(
            "payload length {payload_len} overflows the JPEG bit-count calculation"
        ))
    })
}

pub(crate) fn checked_required_capacity(
    payload_len: usize,
    redundancy: usize,
) -> std::result::Result<usize, StegoError> {
    checked_payload_bits(payload_len)?.checked_mul(redundancy).ok_or_else(|| {
        StegoError::InvalidConfig(format!(
            "payload length {payload_len} and redundancy {redundancy} overflow the JPEG capacity calculation"
        ))
    })
}

pub(crate) fn decode_supported_carrier(
    jpeg_bytes: &[u8],
) -> std::result::Result<DecodedJpegCarrier, StegoError> {
    decode_supported_carrier_profile(
        jpeg_bytes,
        &crate::CarrierLimits::legacy_compatibility(),
        true,
    )
}

pub(crate) fn decode_supported_carrier_with_limits(
    jpeg_bytes: &[u8],
    limits: &crate::CarrierLimits,
) -> std::result::Result<DecodedJpegCarrier, StegoError> {
    decode_supported_carrier_profile(jpeg_bytes, limits, false)
}

fn decode_supported_carrier_profile(
    jpeg_bytes: &[u8],
    limits: &crate::CarrierLimits,
    legacy_error_mapping: bool,
) -> std::result::Result<DecodedJpegCarrier, StegoError> {
    if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(StegoError::MalformedInput("not a valid JPEG".to_string()));
    }
    limits.check_input_bytes(jpeg_bytes.len())?;

    #[cfg(test)]
    JPEG_COEFFICIENT_DECODE_COUNT.with(|count| count.set(count.get() + 1));

    let decoded = JpegTranscoder::decode_coefficients_with_probe_and_limits(
        jpeg_bytes,
        &limits.parse_limits(),
    )
    .map_err(|e| match e {
        TranscoderError::LimitExceeded(message) if !legacy_error_mapping => {
            StegoError::ResourceLimitExceeded(message)
        }
        other => StegoError::MalformedInput(other.to_string()),
    })?;
    let (header, coefficients) = match decoded {
        crate::jpeg_transcoder::CoefficientDecode::Supported {
            header,
            coefficients,
        } => (header, coefficients),
        crate::jpeg_transcoder::CoefficientDecode::Unsupported(reason) => {
            return Err(StegoError::UnsupportedJpeg(map_unsupported_reason(reason)));
        }
    };
    limits.check_dimensions(header.width as u32, header.height as u32)?;
    let available_capacity = dct_payload_capacity(&coefficients);

    Ok(DecodedJpegCarrier {
        header,
        available_capacity,
        coefficients,
    })
}

pub(crate) fn capacity_from_decoded(
    decoded: &DecodedJpegCarrier,
    payload_len: usize,
    redundancy: usize,
) -> std::result::Result<super::CapacityReport, StegoError> {
    crate::constants::validate_redundancy(redundancy)?;
    let required = checked_required_capacity(payload_len, redundancy)?;

    Ok(super::CapacityReport {
        required,
        available: decoded.available_capacity,
    })
}

pub(crate) fn extract_from_decoded(
    decoded: &DecodedJpegCarrier,
    payload_len: usize,
    seed: u64,
    actual_redundancy: usize,
) -> std::result::Result<Vec<u8>, StegoError> {
    crate::constants::validate_redundancy(actual_redundancy)?;
    let capacity = capacity_from_decoded(decoded, payload_len, actual_redundancy)?;
    if !capacity.is_sufficient() {
        return Err(StegoError::InsufficientCapacity {
            required: capacity.required,
            available: capacity.available,
        });
    }
    let carrier_positions = DctStegoF5::carrier_positions(&decoded.coefficients);
    let positions = DctStegoF5::shuffled_positions(&carrier_positions, seed);
    extract_from_shuffled_positions(decoded, &positions, payload_len, actual_redundancy)
}

fn extract_from_shuffled_positions(
    decoded: &DecodedJpegCarrier,
    positions: &[(u8, usize, usize)],
    payload_len: usize,
    actual_redundancy: usize,
) -> std::result::Result<Vec<u8>, StegoError> {
    let payload_bits = checked_payload_bits(payload_len)?;
    let extracted_bits = DctStegoF5::with_redundancy(actual_redundancy).extract_f5_at_positions(
        &decoded.coefficients,
        positions,
        payload_bits,
    );

    if extracted_bits.is_empty() {
        return Err(StegoError::MalformedInput(
            "extraction returned no data".to_string(),
        ));
    }

    Ok(extracted_bits
        .as_chunks::<8>()
        .0
        .iter()
        .map(|chunk| {
            chunk
                .iter()
                .enumerate()
                .fold(0u8, |acc, (i, &bit)| acc | (bit << i))
        })
        .collect())
}

#[derive(Default)]
struct FramedFailure {
    full_frame: Option<StegoError>,
    prefix: Option<StegoError>,
    capacity: Option<super::CapacityReport>,
}

impl FramedFailure {
    fn record_capacity(&mut self, capacity: super::CapacityReport) {
        if self.capacity.is_none() {
            self.capacity = Some(capacity);
        }
    }

    fn record_prefix(&mut self, error: StegoError) {
        if self.prefix.is_none() {
            self.prefix = Some(error);
        }
    }

    fn record_full_frame(&mut self, error: StegoError) {
        if self.full_frame.is_none() {
            self.full_frame = Some(error);
        }
    }

    fn into_error(self) -> StegoError {
        if let Some(error) = self.full_frame {
            return error;
        }
        if let Some(error) = self.prefix {
            return error;
        }
        if let Some(capacity) = self.capacity {
            return StegoError::InsufficientCapacity {
                required: capacity.required,
                available: capacity.available,
            };
        }
        StegoError::FrameNotFound
    }
}

fn map_seed_hint_error(error: TranscoderError) -> StegoError {
    match error {
        TranscoderError::InsufficientHintCapacity {
            required,
            available,
        } => StegoError::InsufficientCapacity {
            required,
            available,
        },
        other => StegoError::MalformedInput(other.to_string()),
    }
}

pub(crate) fn try_write_seed_hint(
    header: &mut JpegHeader,
    seed: u64,
) -> std::result::Result<bool, StegoError> {
    match DctStegoF5::new().embed_seed_in_quantization_tables(header, seed) {
        Ok(()) => Ok(true),
        Err(TranscoderError::InsufficientHintCapacity { .. }) => Ok(false),
        Err(other) => Err(StegoError::MalformedInput(other.to_string())),
    }
}

fn embed_seed_hint_internal(
    jpeg_bytes: &[u8],
    seed: u64,
) -> std::result::Result<Vec<u8>, StegoError> {
    if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(StegoError::MalformedInput("Not a valid JPEG".to_string()));
    }
    let mut header =
        JpegHeader::parse(jpeg_bytes).map_err(|e| StegoError::MalformedInput(e.to_string()))?;
    DctStegoF5::new()
        .embed_seed_in_quantization_tables(&mut header, seed)
        .map_err(map_seed_hint_error)?;
    reassemble_jpeg_with_qtables(jpeg_bytes, &header)
}

fn extract_seed_hint_internal(jpeg_bytes: &[u8]) -> std::result::Result<Option<u64>, StegoError> {
    if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(StegoError::MalformedInput("Not a valid JPEG".to_string()));
    }
    let header =
        JpegHeader::parse(jpeg_bytes).map_err(|e| StegoError::MalformedInput(e.to_string()))?;
    Ok(DctStegoF5::new().extract_seed_from_quantization_tables(&header))
}

fn reassemble_jpeg_with_qtables(
    jpeg_bytes: &[u8],
    header: &JpegHeader,
) -> std::result::Result<Vec<u8>, StegoError> {
    let mut output = Vec::with_capacity(jpeg_bytes.len() + 256);
    output.extend_from_slice(&jpeg_bytes[0..2]);

    let mut pos = 2;
    let mut found_terminator = false;

    while pos + 4 <= jpeg_bytes.len() {
        if jpeg_bytes[pos] != 0xFF {
            pos += 1;
            continue;
        }

        let marker = jpeg_bytes[pos + 1];

        if marker == 0xFF {
            pos += 1;
            continue;
        }

        if marker == 0xDA || marker == 0xD9 {
            output.extend_from_slice(&jpeg_bytes[pos..]);
            found_terminator = true;
            break;
        }

        if marker == 0xDB {
            let segment_len =
                u16::from_be_bytes([jpeg_bytes[pos + 2], jpeg_bytes[pos + 3]]) as usize;
            let Some(segment_end) = pos.checked_add(2).and_then(|p| p.checked_add(segment_len))
            else {
                return Err(StegoError::MalformedInput(
                    "Malformed JPEG DQT length overflow".into(),
                ));
            };
            if segment_end > jpeg_bytes.len() {
                return Err(StegoError::MalformedInput(
                    "Malformed JPEG segment length exceeds buffer".into(),
                ));
            }
            let payload = &jpeg_bytes[pos + 4..segment_end];
            let mut table_pos = 0;
            let mut rewritten = Vec::with_capacity(segment_len);
            while table_pos < payload.len() {
                if table_pos + 1 > payload.len() {
                    return Err(StegoError::MalformedInput(
                        "Truncated JPEG DQT table header".into(),
                    ));
                }
                let info = payload[table_pos];
                let precision_bit = info >> 4;
                let table_id = info & 0x0F;
                if table_id > 15 {
                    return Err(StegoError::MalformedInput(
                        "Invalid JPEG DQT table id".into(),
                    ));
                }
                if precision_bit > 1 {
                    return Err(StegoError::MalformedInput(
                        "Invalid JPEG DQT precision".into(),
                    ));
                }
                let value_bytes = if precision_bit == 0 { 64 } else { 128 };
                if table_pos + 1 + value_bytes > payload.len() {
                    return Err(StegoError::MalformedInput(
                        "Truncated JPEG DQT table data".into(),
                    ));
                }
                let updated = if (table_id as usize) < header.quantization_tables.len() {
                    header.quantization_tables[table_id as usize].as_ref()
                } else {
                    None
                };
                if let Some(table) = updated {
                    let table_precision_bit = if table.precision == 16 { 1 } else { 0 };
                    rewritten.push((table_precision_bit << 4) | table.table_id);
                    if table.precision == 8 {
                        for &val in &table.values {
                            rewritten.push(val as u8);
                        }
                    } else {
                        for &val in &table.values {
                            rewritten.extend_from_slice(&val.to_be_bytes());
                        }
                    }
                } else {
                    rewritten.extend_from_slice(&payload[table_pos..table_pos + 1 + value_bytes]);
                }
                table_pos += 1 + value_bytes;
            }
            let Some(total_len) = rewritten.len().checked_add(2) else {
                return Err(StegoError::MalformedInput(
                    "JPEG DQT length overflow".into(),
                ));
            };
            let Ok(total_len_u16) = u16::try_from(total_len) else {
                return Err(StegoError::MalformedInput(
                    "JPEG DQT length exceeds u16".into(),
                ));
            };
            output.push(0xFF);
            output.push(0xDB);
            output.extend_from_slice(&total_len_u16.to_be_bytes());
            output.extend_from_slice(&rewritten);
            pos = segment_end;
            continue;
        }

        if marker == 0x00 {
            pos += 2;
            continue;
        }

        let segment_len = u16::from_be_bytes([jpeg_bytes[pos + 2], jpeg_bytes[pos + 3]]) as usize;
        let Some(segment_end) = pos.checked_add(2).and_then(|p| p.checked_add(segment_len)) else {
            return Err(StegoError::MalformedInput(
                "Malformed JPEG segment length overflow".into(),
            ));
        };
        if segment_end > jpeg_bytes.len() {
            return Err(StegoError::MalformedInput(
                "Malformed JPEG segment length exceeds buffer".into(),
            ));
        }
        output.extend_from_slice(&jpeg_bytes[pos..segment_end]);
        pos = segment_end;
    }

    if !found_terminator {
        return Err(StegoError::MalformedInput(
            "Truncated JPEG: missing SOS/EOI".into(),
        ));
    }

    Ok(output)
}

/// Configuration for JPEG DCT carrier operations (seed and redundancy).
#[derive(Debug, Clone)]
pub struct JpegConfig {
    seed: u64,
    redundancy: usize,
}

impl JpegConfig {
    /// Create a new configuration with the given seed and default redundancy (3).
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            redundancy: 3,
        }
    }

    /// Fallible constructor rejecting redundancy outside `1..=10`.
    pub fn try_new(seed: u64, redundancy: usize) -> Result<Self, StegoError> {
        crate::constants::validate_redundancy(redundancy)?;
        Ok(Self { seed, redundancy })
    }

    /// Infallible constructor from a validated [`Redundancy`](crate::Redundancy).
    #[must_use]
    pub fn from_redundancy(seed: u64, redundancy: crate::Redundancy) -> Self {
        Self {
            seed,
            redundancy: redundancy.get_usize(),
        }
    }

    /// Set redundancy, clamping out-of-range values; prefer validated setters for runtime values.
    #[must_use]
    pub fn with_redundancy(mut self, redundancy: usize) -> Self {
        if !(1..=10).contains(&redundancy) {
            self.redundancy = redundancy.clamp(1, 10);
            return self;
        }
        self.redundancy = redundancy;
        self
    }

    /// Fallible [`with_redundancy`](Self::with_redundancy), rejecting values outside `1..=10`.
    pub fn try_with_redundancy(mut self, redundancy: usize) -> Result<Self, StegoError> {
        crate::constants::validate_redundancy(redundancy)?;
        self.redundancy = redundancy;
        Ok(self)
    }

    /// Infallible setter from a validated [`Redundancy`](crate::Redundancy).
    #[must_use]
    pub fn with_redundancy_value(mut self, redundancy: crate::Redundancy) -> Self {
        self.redundancy = redundancy.get_usize();
        self
    }

    /// The redundancy level as a validated [`Redundancy`](crate::Redundancy).
    #[must_use]
    pub fn redundancy_value(&self) -> crate::Redundancy {
        crate::Redundancy::from_usize(self.redundancy).unwrap_or(crate::Redundancy::MIN)
    }

    /// The seed used for DCT coefficient selection.
    #[must_use]
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The redundancy level.
    #[must_use]
    pub fn redundancy(&self) -> usize {
        self.redundancy
    }
}

/// DCT support classification for a JPEG input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JpegSupport {
    /// DCT embedding is supported.
    Supported,
    /// DCT embedding is not supported for the given reason.
    Unsupported(JpegUnsupportedReason),
}

/// Probe whether a JPEG is supported for DCT embedding; malformed headers return `MalformedInput`.
pub fn probe_support(jpeg_bytes: &[u8]) -> std::result::Result<JpegSupport, StegoError> {
    probe_support_profile(
        jpeg_bytes,
        &crate::CarrierLimits::legacy_compatibility(),
        true,
    )
}

/// Probe DCT support under [`crate::CarrierLimits`], bounding input, segments, and dimensions first.
pub fn probe_support_with_limits(
    jpeg_bytes: &[u8],
    limits: &crate::CarrierLimits,
) -> std::result::Result<JpegSupport, StegoError> {
    probe_support_profile(jpeg_bytes, limits, false)
}

fn probe_support_profile(
    jpeg_bytes: &[u8],
    limits: &crate::CarrierLimits,
    legacy_error_mapping: bool,
) -> std::result::Result<JpegSupport, StegoError> {
    if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(StegoError::MalformedInput("not a valid JPEG".to_string()));
    }
    limits.check_input_bytes(jpeg_bytes.len())?;

    let header =
        JpegHeader::parse_with_limits(jpeg_bytes, &limits.parse_limits()).map_err(|e| match e {
            TranscoderError::LimitExceeded(message) if !legacy_error_mapping => {
                StegoError::ResourceLimitExceeded(message)
            }
            other => StegoError::MalformedInput(other.to_string()),
        })?;
    limits.check_dimensions(header.width as u32, header.height as u32)?;

    let support = crate::jpeg_transcoder::probe_dct_support_full(&header, jpeg_bytes);

    match support {
        crate::jpeg_transcoder::DctSupport::Supported => Ok(JpegSupport::Supported),
        crate::jpeg_transcoder::DctSupport::Unsupported(reason) => {
            Ok(JpegSupport::Unsupported(map_unsupported_reason(reason)))
        }
    }
}

fn map_unsupported_reason(
    r: crate::jpeg_transcoder::DctUnsupportedReason,
) -> JpegUnsupportedReason {
    match r {
        crate::jpeg_transcoder::DctUnsupportedReason::Progressive => {
            JpegUnsupportedReason::Progressive
        }
        crate::jpeg_transcoder::DctUnsupportedReason::MultipleScans => {
            JpegUnsupportedReason::MultipleScans
        }
        crate::jpeg_transcoder::DctUnsupportedReason::ArithmeticCoding => {
            JpegUnsupportedReason::ArithmeticCoding
        }
        crate::jpeg_transcoder::DctUnsupportedReason::LosslessCoding => {
            JpegUnsupportedReason::LosslessCoding
        }
        crate::jpeg_transcoder::DctUnsupportedReason::UnsupportedPrecision => {
            JpegUnsupportedReason::UnsupportedPrecision
        }
        crate::jpeg_transcoder::DctUnsupportedReason::RestartIntervals => {
            JpegUnsupportedReason::RestartIntervals
        }
        crate::jpeg_transcoder::DctUnsupportedReason::UnsupportedColorProcess => {
            JpegUnsupportedReason::UnsupportedColorProcess
        }
        crate::jpeg_transcoder::DctUnsupportedReason::MissingTables => {
            JpegUnsupportedReason::MissingTables
        }
        crate::jpeg_transcoder::DctUnsupportedReason::MalformedHeader => {
            JpegUnsupportedReason::MalformedHeader
        }
        crate::jpeg_transcoder::DctUnsupportedReason::TrailingSegmentsAfterScan => {
            JpegUnsupportedReason::TrailingSegmentsAfterScan
        }
    }
}

/// Query available DCT capacity in eligible AC coefficients (`|coef| >= 2`); parse failures and unsupported JPEGs return errors.
pub fn capacity(
    jpeg_bytes: &[u8],
    payload_len: usize,
    config: &JpegConfig,
) -> std::result::Result<super::CapacityReport, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    let required = checked_required_capacity(payload_len, config.redundancy())?;
    let decoded = decode_supported_carrier(jpeg_bytes)?;
    Ok(super::CapacityReport {
        required,
        available: decoded.available_capacity,
    })
}

/// Query DCT capacity under [`crate::CarrierLimits`], bounding input, segments, and dimensions first.
pub fn capacity_with_limits(
    jpeg_bytes: &[u8],
    payload_len: usize,
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<super::CapacityReport, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    let required = checked_required_capacity(payload_len, config.redundancy())?;
    let decoded = decode_supported_carrier_with_limits(jpeg_bytes, limits)?;
    Ok(super::CapacityReport {
        required,
        available: decoded.available_capacity,
    })
}

/// Compatibility name for [`embed_best_effort`], selecting the largest feasible redundancy or emitting a seed-hint carrier.
pub fn embed(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    embed_best_effort_with_profile(
        jpeg_bytes,
        payload,
        config,
        &crate::CarrierLimits::legacy_compatibility(),
        true,
    )
}

/// Best-effort embed under [`crate::CarrierLimits`], bounding input, segments, and dimensions first.
pub fn embed_best_effort_with_limits(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<super::EmbedReport, StegoError> {
    embed_best_effort_with_profile(jpeg_bytes, payload, config, limits, false)
}

fn embed_best_effort_with_profile(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
    legacy_error_mapping: bool,
) -> std::result::Result<super::EmbedReport, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    if payload.is_empty() {
        return Err(StegoError::InvalidConfig(
            "empty payload requires no carrier".to_string(),
        ));
    }
    let payload_bits = checked_payload_bits(payload.len())?;
    let required = checked_required_capacity(payload.len(), config.redundancy())?;

    let decoded = if legacy_error_mapping {
        decode_supported_carrier(jpeg_bytes)?
    } else {
        decode_supported_carrier_with_limits(jpeg_bytes, limits)?
    };
    let header = decoded.header.as_ref().clone();
    let coefficients = decoded.coefficients.clone();

    let available = decoded.available_capacity();

    let max_feasible = available.checked_div(payload_bits).unwrap_or(0);
    let selected_redundancy = config.redundancy().min(max_feasible).max(1);

    if max_feasible >= 1 && !payload.is_empty() {
        let mut embedded_coefficients = coefficients.clone();
        if DctStegoF5::with_redundancy(selected_redundancy)
            .embed_f5(&mut embedded_coefficients, payload, config.seed())
            .is_ok()
        {
            let mut header = header;
            let _ = try_write_seed_hint(&mut header, config.seed())?;

            let output = JpegTranscoder::encode_coefficients(
                &header,
                &embedded_coefficients,
                Some(jpeg_bytes),
            )
            .map_err(|e| StegoError::MalformedInput(e.to_string()))?;

            let required_actual =
                checked_required_capacity(payload.len(), selected_redundancy).unwrap_or(required);
            return Ok(super::EmbedReport {
                embedded: true,
                output,
                payload_bytes: payload.len(),
                required_capacity: required_actual,
                available_capacity: available,
                actual_redundancy: selected_redundancy,
            });
        }
    }

    let mut header = header;
    let _ = try_write_seed_hint(&mut header, config.seed())?;

    let output = JpegTranscoder::encode_coefficients(&header, &coefficients, Some(jpeg_bytes))
        .map_err(|e| StegoError::MalformedInput(e.to_string()))?;

    Ok(super::EmbedReport {
        embedded: false,
        output,
        payload_bytes: payload.len(),
        required_capacity: required,
        available_capacity: available,
        actual_redundancy: 0,
    })
}

/// Best-effort embed selecting the largest feasible redundancy, else emitting a seed-hint carrier with `embedded == false`.
pub fn embed_best_effort(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    embed(jpeg_bytes, payload, config)
}

/// Embed at exactly the requested redundancy, never lowering it or emitting a seed-only carrier; insufficient capacity returns `InsufficientCapacity` and empty payloads return `InvalidConfig`.
pub fn embed_strict(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    embed_strict_with_profile(
        jpeg_bytes,
        payload,
        config,
        &crate::CarrierLimits::legacy_compatibility(),
        true,
    )
}

/// Strict embed under [`crate::CarrierLimits`], bounding input, segments, and dimensions first.
pub fn embed_strict_with_limits(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<super::EmbedReport, StegoError> {
    embed_strict_with_profile(jpeg_bytes, payload, config, limits, false)
}

fn embed_strict_with_profile(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
    legacy_error_mapping: bool,
) -> std::result::Result<super::EmbedReport, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    if payload.is_empty() {
        return Err(StegoError::InvalidConfig(
            "strict JPEG embedding requires a non-empty payload".to_string(),
        ));
    }
    checked_required_capacity(payload.len(), config.redundancy())?;
    let decoded = if legacy_error_mapping {
        decode_supported_carrier(jpeg_bytes)?
    } else {
        decode_supported_carrier_with_limits(jpeg_bytes, limits)?
    };
    embed_strict_from_decoded(&decoded, jpeg_bytes, payload, config)
}

pub(crate) fn embed_strict_from_decoded(
    decoded: &DecodedJpegCarrier,
    source: &[u8],
    payload: &[u8],
    config: &JpegConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    if payload.is_empty() {
        return Err(StegoError::InvalidConfig(
            "strict JPEG embedding requires a non-empty payload".to_string(),
        ));
    }
    let required = checked_required_capacity(payload.len(), config.redundancy())?;
    let available = decoded.available_capacity;
    if required > available {
        return Err(StegoError::InsufficientCapacity {
            required,
            available,
        });
    }

    let mut embedded_coefficients = decoded.coefficients.clone();
    DctStegoF5::with_redundancy(config.redundancy())
        .embed_f5(&mut embedded_coefficients, payload, config.seed())
        .map_err(|error| match error {
            TranscoderError::EmbeddingFailed(_) => StegoError::InsufficientCapacity {
                required,
                available,
            },
            other => StegoError::MalformedInput(other.to_string()),
        })?;

    let mut header = decoded.header().clone();
    let _ = try_write_seed_hint(&mut header, config.seed())?;
    let output = JpegTranscoder::encode_coefficients(&header, &embedded_coefficients, Some(source))
        .map_err(|e| StegoError::MalformedInput(e.to_string()))?;

    Ok(super::EmbedReport {
        embedded: true,
        output,
        payload_bytes: payload.len(),
        required_capacity: required,
        available_capacity: available,
        actual_redundancy: config.redundancy(),
    })
}

/// Embed a self-describing framed payload; compatibility name for [`embed_framed_best_effort`], with `payload_bytes` including frame overhead.
pub fn embed_framed(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    let framed = crate::frame::encode(payload)?;
    embed(jpeg_bytes, &framed, config)
}

/// Embed a framed payload using best-effort semantics; canonical name for the behavior also exposed as [`embed_framed`].
pub fn embed_framed_best_effort(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    embed_framed(jpeg_bytes, payload, config)
}

/// Framed best-effort embed under [`crate::CarrierLimits`], bounding the framed total first.
pub fn embed_framed_best_effort_with_limits(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<super::EmbedReport, StegoError> {
    let framed = crate::frame::encode(payload)?;
    limits.check_frame_bytes(framed.len())?;
    embed_best_effort_with_limits(jpeg_bytes, &framed, config, limits)
}

/// Embed a framed payload at exactly the requested redundancy; `payload_bytes` includes frame overhead and insufficient capacity returns `InsufficientCapacity`.
pub fn embed_framed_strict(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    let framed = crate::frame::encode(payload)?;
    crate::CarrierLimits::default().check_frame_bytes(framed.len())?;
    embed_strict_with_profile(
        jpeg_bytes,
        &framed,
        config,
        &crate::CarrierLimits::legacy_compatibility(),
        true,
    )
}

/// Framed strict embed under [`crate::CarrierLimits`], bounding the framed total first.
pub fn embed_framed_strict_with_limits(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<super::EmbedReport, StegoError> {
    let framed = crate::frame::encode(payload)?;
    limits.check_frame_bytes(framed.len())?;
    embed_strict_with_profile(jpeg_bytes, &framed, config, limits, false)
}

/// Extract bytes, passing `config.redundancy()` or the report's `actual_redundancy` if embedding downgraded. Parse failures return `MalformedInput` and unsupported structures return `UnsupportedJpeg`.
pub fn extract(
    jpeg_bytes: &[u8],
    payload_len: usize,
    config: &JpegConfig,
    actual_redundancy: usize,
) -> std::result::Result<Vec<u8>, StegoError> {
    crate::constants::validate_redundancy(actual_redundancy)?;
    checked_payload_bits(payload_len)?;
    let decoded = decode_supported_carrier(jpeg_bytes)?;
    extract_from_decoded(&decoded, payload_len, config.seed(), actual_redundancy)
}

/// Raw extract under [`crate::CarrierLimits`], bounding input, segments, and dimensions first.
pub fn extract_with_limits(
    jpeg_bytes: &[u8],
    payload_len: usize,
    config: &JpegConfig,
    actual_redundancy: usize,
    limits: &crate::CarrierLimits,
) -> std::result::Result<Vec<u8>, StegoError> {
    crate::constants::validate_redundancy(actual_redundancy)?;
    checked_payload_bits(payload_len)?;

    let decoded = decode_supported_carrier_with_limits(jpeg_bytes, limits)?;
    extract_from_decoded(&decoded, payload_len, config.seed(), actual_redundancy)
}

/// Extract and validate a framed payload, trying configured down to redundancy 1; accepts only complete CRC32-valid frames and never seed hints.
pub fn extract_framed(
    jpeg_bytes: &[u8],
    config: &JpegConfig,
) -> std::result::Result<Vec<u8>, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    let decoded = decode_supported_carrier(jpeg_bytes)?;
    extract_framed_from_decoded_with_limits(&decoded, config, &crate::CarrierLimits::default())
}

/// Framed extract under [`crate::CarrierLimits`], bounding input, segments, dimensions, and frame total first.
pub fn extract_framed_with_limits(
    jpeg_bytes: &[u8],
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<Vec<u8>, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    let decoded = decode_supported_carrier_with_limits(jpeg_bytes, limits)?;
    extract_framed_from_decoded_with_limits(&decoded, config, limits)
}

pub(crate) fn extract_framed_from_decoded_with_limits(
    decoded: &DecodedJpegCarrier,
    config: &JpegConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<Vec<u8>, StegoError> {
    crate::constants::validate_redundancy(config.redundancy())?;
    let mut failures = FramedFailure::default();
    let carrier_positions = DctStegoF5::carrier_positions(&decoded.coefficients);
    let shuffled = DctStegoF5::shuffled_positions(&carrier_positions, config.seed());

    for redundancy in (1..=config.redundancy()).rev() {
        let prefix_capacity =
            capacity_from_decoded(decoded, crate::frame::FRAME_HEADER_SIZE, redundancy)?;
        if !prefix_capacity.is_sufficient() {
            failures.record_capacity(prefix_capacity);
            continue;
        }

        let prefix = match extract_from_shuffled_positions(
            decoded,
            &shuffled,
            crate::frame::FRAME_HEADER_SIZE,
            redundancy,
        ) {
            Ok(prefix) => prefix,
            Err(error) => {
                failures.record_prefix(error);
                continue;
            }
        };

        let (_, total_len) = match crate::frame::decode_prefix(&prefix) {
            Ok(prefix) => prefix,
            Err(error) => {
                failures.record_prefix(error);
                continue;
            }
        };

        limits.check_frame_bytes(total_len)?;

        let frame_capacity = capacity_from_decoded(decoded, total_len, redundancy)?;
        if !frame_capacity.is_sufficient() {
            failures.record_capacity(frame_capacity);
            continue;
        }

        let framed =
            match extract_from_shuffled_positions(decoded, &shuffled, total_len, redundancy) {
                Ok(framed) => framed,
                Err(error) => {
                    failures.record_full_frame(error);
                    continue;
                }
            };

        match crate::frame::decode(&framed) {
            Ok((_, payload)) => return Ok(payload),
            Err(error) => failures.record_full_frame(error),
        }
    }

    Err(failures.into_error())
}

/// Embed a transactional 96-bit `SEED` seed hint in quantization-table LSBs; short tables error without partial writes. Fragile under requantization, not proof of payload or authentication, and parse failures return `MalformedInput`.
pub fn embed_seed_hint(jpeg_bytes: &[u8], seed: u64) -> std::result::Result<Vec<u8>, StegoError> {
    embed_seed_hint_internal(jpeg_bytes, seed)
}

/// Extract `Some(seed)` or `None` from quantization-table LSBs; fragile under requantization and malformed JPEGs error.
pub fn extract_seed_hint(jpeg_bytes: &[u8]) -> std::result::Result<Option<u64>, StegoError> {
    extract_seed_hint_internal(jpeg_bytes)
}

pub use crate::types::TileConfig;

fn validate_jpeg_tile_size(tile_size: u32) -> std::result::Result<(), StegoError> {
    if tile_size < 8 {
        return Err(StegoError::InvalidConfig(format!(
            "JPEG tile size must be at least 8, got {tile_size}"
        )));
    }
    if !tile_size.is_multiple_of(8) {
        return Err(StegoError::InvalidConfig(format!(
            "JPEG tile size must be a multiple of 8, got {tile_size}"
        )));
    }
    Ok(())
}

fn jpeg_tile_geometry(header: &JpegHeader, tile_size: u32) -> Option<(u32, u32)> {
    let max_h = header
        .components
        .iter()
        .map(|c| c.h_sampling as u32)
        .max()
        .unwrap_or(1);
    let max_v = header
        .components
        .iter()
        .map(|c| c.v_sampling as u32)
        .max()
        .unwrap_or(1);
    let luma_blocks_x = (header.width as u32).div_ceil(max_h * 8) * max_h;
    let luma_blocks_y = (header.height as u32).div_ceil(max_v * 8) * max_v;
    let blocks_per_tile = tile_size / 8;
    (blocks_per_tile > 0).then(|| {
        (
            luma_blocks_x / blocks_per_tile,
            luma_blocks_y / blocks_per_tile,
        )
    })
}

fn jpeg_tiled_payload_matches_decoded(
    header: &JpegHeader,
    coefficients: &crate::jpeg_transcoder::Coefficients,
    payload: &[u8],
    tile_size: u32,
    tile_x: u32,
    tile_y: u32,
    local_seed: u64,
) -> bool {
    let tile_blocks = DctStegoF5::tile_block_set(header, coefficients, tile_x, tile_y, tile_size);
    let payload_bits = payload.len().saturating_mul(8);
    let bits = DctStegoF5::with_redundancy(1).extract_f5_from_blocks(
        coefficients,
        payload_bits,
        local_seed,
        &tile_blocks,
    );
    bits.len() >= payload_bits && crate::lsb_internal::bits_to_bytes(&bits) == payload
}

/// Embed the full payload per tile for crop resistance at redundancy 1 with a deterministic tile-local seed, never lowering redundancy or falling back to seed-only. Invalid tile sizes return `InvalidConfig` and unsupported JPEGs return `UnsupportedJpeg`.
pub fn embed_tiled(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &TileConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    validate_jpeg_tile_size(config.tile_size())?;
    if payload.is_empty() {
        return Err(StegoError::InvalidConfig(
            "empty payload requires no carrier".to_string(),
        ));
    }
    let decoded = decode_supported_carrier(jpeg_bytes)?;
    embed_tiled_from_decoded(&decoded, jpeg_bytes, payload, config)
}

/// Tiled exact embed under [`crate::CarrierLimits`], bounding input, segments, and dimensions first.
pub fn embed_tiled_with_limits(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &TileConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<super::EmbedReport, StegoError> {
    validate_jpeg_tile_size(config.tile_size())?;
    if payload.is_empty() {
        return Err(StegoError::InvalidConfig(
            "empty payload requires no carrier".to_string(),
        ));
    }
    let decoded = decode_supported_carrier_with_limits(jpeg_bytes, limits)?;
    embed_tiled_from_decoded(&decoded, jpeg_bytes, payload, config)
}

pub(crate) fn embed_tiled_from_decoded(
    decoded: &DecodedJpegCarrier,
    source: &[u8],
    payload: &[u8],
    config: &TileConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    validate_jpeg_tile_size(config.tile_size())?;
    if payload.is_empty() {
        return Err(StegoError::InvalidConfig(
            "empty payload requires no carrier".to_string(),
        ));
    }
    let tile_size = config.tile_size();
    let seed = config.seed();
    let payload_bits = checked_payload_bits(payload.len())?;

    let mut header = decoded.header().clone();
    let mut coefficients = decoded.coefficients().clone();
    let _ = try_write_seed_hint(&mut header, seed)?;

    let max_h = header
        .components
        .iter()
        .map(|c| c.h_sampling as u32)
        .max()
        .unwrap_or(1);
    let max_v = header
        .components
        .iter()
        .map(|c| c.v_sampling as u32)
        .max()
        .unwrap_or(1);
    let luma_blocks_x = (header.width as u32).div_ceil(max_h * 8) * max_h;
    let luma_blocks_y = (header.height as u32).div_ceil(max_v * 8) * max_v;
    let blocks_per_tile = tile_size / 8;
    let tiles_x = luma_blocks_x / blocks_per_tile;
    let tiles_y = luma_blocks_y / blocks_per_tile;
    let mut first_embedded: Option<(u32, u32, u64)> = None;

    let tile_stego = DctStegoF5::with_redundancy(1);
    tile_stego.canonicalize_ac_coefficients(&mut coefficients);

    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let tile_blocks = DctStegoF5::tile_block_set(&header, &coefficients, tx, ty, tile_size);
            if tile_blocks.is_empty() {
                continue;
            }
            if tile_stego
                .embed_f5_in_blocks(
                    &mut coefficients,
                    payload,
                    crate::lsb_internal::tile_seed(seed, tx, ty),
                    &tile_blocks,
                )
                .is_ok()
            {
                first_embedded.get_or_insert((
                    tx,
                    ty,
                    crate::lsb_internal::tile_seed(seed, tx, ty),
                ));
            }
        }
    }

    // No seed-hint fallback: report real carrier capacity so "no tile big enough" differs from "no capacity".
    let tiled_available_capacity = decoded.available_capacity();

    let Some((tile_x, tile_y, local_seed)) = first_embedded else {
        return Ok(super::EmbedReport {
            embedded: false,
            output: source.to_vec(),
            payload_bytes: payload.len(),
            required_capacity: payload_bits,
            available_capacity: tiled_available_capacity,
            actual_redundancy: 0,
        });
    };

    if !jpeg_tiled_payload_matches_decoded(
        &header,
        &coefficients,
        payload,
        tile_size,
        tile_x,
        tile_y,
        local_seed,
    ) {
        return Ok(super::EmbedReport {
            embedded: false,
            output: source.to_vec(),
            payload_bytes: payload.len(),
            required_capacity: payload_bits,
            available_capacity: tiled_available_capacity,
            actual_redundancy: 0,
        });
    }
    let output = JpegTranscoder::encode_coefficients(&header, &coefficients, Some(source))
        .map_err(|e| StegoError::MalformedInput(e.to_string()))?;
    Ok(super::EmbedReport {
        embedded: true,
        output,
        payload_bytes: payload.len(),
        required_capacity: payload_bits,
        available_capacity: tiled_available_capacity,
        actual_redundancy: 1,
    })
}

/// Extract tiled raw payload bytes with a known length from up to `max_origins` candidates at redundancy 1. Raw mode returns garbage on misaligned crops; invalid sizes or origins return `InvalidConfig`.
pub fn extract_tiled(
    jpeg_bytes: &[u8],
    payload_len: usize,
    config: &TileConfig,
    max_origins: u32,
) -> std::result::Result<Vec<u8>, StegoError> {
    let limits = crate::CarrierLimits::legacy_compatibility();
    limits.check_tiled_origins(max_origins)?;
    let decoded = decode_supported_carrier(jpeg_bytes)?;
    extract_tiled_from_decoded_with_limits(&decoded, payload_len, config, max_origins, &limits)
}

/// Tiled raw extract under [`crate::CarrierLimits`], bounding input, segments, dimensions, and `max_origins` first.
pub fn extract_tiled_with_limits(
    jpeg_bytes: &[u8],
    payload_len: usize,
    config: &TileConfig,
    max_origins: u32,
    limits: &crate::CarrierLimits,
) -> std::result::Result<Vec<u8>, StegoError> {
    limits.check_tiled_origins(max_origins)?;
    let decoded = decode_supported_carrier_with_limits(jpeg_bytes, limits)?;
    extract_tiled_from_decoded_with_limits(&decoded, payload_len, config, max_origins, limits)
}

pub(crate) fn extract_tiled_from_decoded_with_limits(
    decoded: &DecodedJpegCarrier,
    payload_len: usize,
    config: &TileConfig,
    max_origins: u32,
    limits: &crate::CarrierLimits,
) -> std::result::Result<Vec<u8>, StegoError> {
    validate_jpeg_tile_size(config.tile_size())?;
    limits.check_tiled_origins(max_origins)?;
    checked_payload_bits(payload_len)?;
    let tile_size = config.tile_size();
    let Some((tiles_x, tiles_y)) = jpeg_tile_geometry(&decoded.header, tile_size) else {
        return Err(StegoError::InvalidConfig(format!(
            "JPEG tile size {tile_size} does not map to DCT blocks"
        )));
    };
    if tiles_x == 0 || tiles_y == 0 {
        return Err(StegoError::InsufficientCapacity {
            required: checked_payload_bits(payload_len)?,
            available: 0,
        });
    }
    let payload_bits = checked_payload_bits(payload_len)?;
    let mut origins_tried = 0u32;
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            if origins_tried >= max_origins {
                return Err(StegoError::FrameNotFound);
            }
            origins_tried += 1;
            let tile_blocks = DctStegoF5::tile_block_set(
                &decoded.header,
                &decoded.coefficients,
                tx,
                ty,
                tile_size,
            );
            if tile_blocks.is_empty() {
                continue;
            }
            for dy in 0..=2u32 {
                if ty.saturating_add(dy) >= 16 {
                    break;
                }
                for dx in 0..=2u32 {
                    if tx.saturating_add(dx) >= 16 {
                        break;
                    }
                    let local_seed =
                        crate::lsb_internal::tile_seed(config.seed(), tx + dx, ty + dy);
                    let bits = DctStegoF5::with_redundancy(1).extract_f5_from_blocks(
                        &decoded.coefficients,
                        payload_bits,
                        local_seed,
                        &tile_blocks,
                    );
                    if bits.len() >= payload_bits {
                        return Ok(crate::lsb_internal::bits_to_bytes(&bits));
                    }
                }
            }
        }
    }
    Err(StegoError::FrameNotFound)
}

/// Embed a framed payload once per tile; `payload_bytes` includes frame overhead.
pub fn embed_tiled_framed(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &TileConfig,
) -> std::result::Result<super::EmbedReport, StegoError> {
    let framed = crate::frame::encode(payload)?;
    crate::CarrierLimits::default().check_frame_bytes(framed.len())?;
    embed_tiled(jpeg_bytes, &framed, config)
}

/// Framed tiled embed under [`crate::CarrierLimits`], bounding the framed total first.
pub fn embed_tiled_framed_with_limits(
    jpeg_bytes: &[u8],
    payload: &[u8],
    config: &TileConfig,
    limits: &crate::CarrierLimits,
) -> std::result::Result<super::EmbedReport, StegoError> {
    let framed = crate::frame::encode(payload)?;
    limits.check_frame_bytes(framed.len())?;
    embed_tiled_with_limits(jpeg_bytes, &framed, config, limits)
}

/// Extract and validate a framed tiled payload without a known length, retaining tile origin, seed offset, and redundancy 1; validates frame bounds and reports invalid input or missing frames.
pub fn extract_tiled_framed(
    jpeg_bytes: &[u8],
    config: &TileConfig,
    max_origins: u32,
) -> std::result::Result<Vec<u8>, StegoError> {
    let limits = crate::CarrierLimits::legacy_compatibility();
    limits.check_tiled_origins(max_origins)?;
    let decoded = decode_supported_carrier(jpeg_bytes)?;
    extract_tiled_framed_from_decoded_with_limits(&decoded, config, max_origins, &limits)
}

/// Framed tiled extract under [`crate::CarrierLimits`], bounding input, segments, dimensions, frame total, and `max_origins` first.
pub fn extract_tiled_framed_with_limits(
    jpeg_bytes: &[u8],
    config: &TileConfig,
    max_origins: u32,
    limits: &crate::CarrierLimits,
) -> std::result::Result<Vec<u8>, StegoError> {
    limits.check_tiled_origins(max_origins)?;
    let decoded = decode_supported_carrier_with_limits(jpeg_bytes, limits)?;
    extract_tiled_framed_from_decoded_with_limits(&decoded, config, max_origins, limits)
}

pub(crate) fn extract_tiled_framed_from_decoded_with_limits(
    decoded: &DecodedJpegCarrier,
    config: &TileConfig,
    max_origins: u32,
    limits: &crate::CarrierLimits,
) -> std::result::Result<Vec<u8>, StegoError> {
    validate_jpeg_tile_size(config.tile_size())?;
    limits.check_tiled_origins(max_origins)?;
    let tile_size = config.tile_size();
    let Some((tiles_x, tiles_y)) = jpeg_tile_geometry(&decoded.header, tile_size) else {
        return Err(StegoError::InvalidConfig(format!(
            "JPEG tile size {tile_size} does not map to DCT blocks"
        )));
    };
    if tiles_x == 0 || tiles_y == 0 {
        let header_bits = crate::frame::FRAME_HEADER_SIZE.saturating_mul(8);
        return Err(StegoError::InsufficientCapacity {
            required: header_bits,
            available: 0,
        });
    }
    let prefix_bits = crate::frame::FRAME_HEADER_SIZE.saturating_mul(8);
    let mut origins_tried = 0u32;
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            if origins_tried >= max_origins {
                return Err(StegoError::FrameNotFound);
            }
            origins_tried += 1;
            let tile_blocks = DctStegoF5::tile_block_set(
                &decoded.header,
                &decoded.coefficients,
                tx,
                ty,
                tile_size,
            );
            if tile_blocks.is_empty() {
                continue;
            }
            for dy in 0..=2u32 {
                if ty.saturating_add(dy) >= 16 {
                    break;
                }
                for dx in 0..=2u32 {
                    if tx.saturating_add(dx) >= 16 {
                        break;
                    }
                    let local_seed =
                        crate::lsb_internal::tile_seed(config.seed(), tx + dx, ty + dy);
                    let prefix_bits_vec = DctStegoF5::with_redundancy(1).extract_f5_from_blocks(
                        &decoded.coefficients,
                        prefix_bits,
                        local_seed,
                        &tile_blocks,
                    );
                    if prefix_bits_vec.len() < prefix_bits {
                        continue;
                    }
                    let prefix = crate::lsb_internal::bits_to_bytes(&prefix_bits_vec);
                    let Ok((_, total_len)) = crate::frame::decode_prefix(&prefix) else {
                        continue;
                    };
                    if limits.check_frame_bytes(total_len).is_err() {
                        continue;
                    }
                    let Some(total_bits) = total_len.checked_mul(8) else {
                        continue;
                    };
                    let full_bits_vec = DctStegoF5::with_redundancy(1).extract_f5_from_blocks(
                        &decoded.coefficients,
                        total_bits,
                        local_seed,
                        &tile_blocks,
                    );
                    if full_bits_vec.len() < total_bits {
                        continue;
                    }
                    let framed = crate::lsb_internal::bits_to_bytes(&full_bits_vec);
                    if let Ok((_, payload)) = crate::frame::decode(&framed) {
                        return Ok(payload);
                    }
                }
            }
        }
    }
    Err(StegoError::FrameNotFound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jpeg_transcoder::JpegTranscoder;

    fn make_test_jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut img = image::RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 7 + y * 13) % 256) as u8;
                let g = ((x * 11 + y * 3) % 256) as u8;
                let b = ((x * 5 + y * 17) % 256) as u8;
                img.put_pixel(x, y, image::Rgb([r, g, b]));
            }
        }
        let mut buf = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
        image::DynamicImage::ImageRgb8(img)
            .write_with_encoder(encoder)
            .unwrap();
        buf
    }

    #[test]
    fn coefficient_roundtrip_is_lossless() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let (header, coefficients) = JpegTranscoder::decode_coefficients(&jpeg_bytes).unwrap();

        let output =
            JpegTranscoder::encode_coefficients(&header, &coefficients, Some(&jpeg_bytes)).unwrap();
        let (_, decoded) = JpegTranscoder::decode_coefficients(&output).unwrap();

        let mut total = 0;
        let mut diffs = 0;
        for (comp_id, blocks) in coefficients.iter() {
            for (block_idx, block) in blocks.iter().enumerate() {
                for (pos, &orig) in block.iter().enumerate() {
                    total += 1;
                    if let Some(decoded_block) = decoded.get(comp_id).and_then(|b| b.get(block_idx))
                    {
                        if orig != decoded_block[pos] {
                            diffs += 1;
                        }
                    } else {
                        diffs += 1;
                    }
                }
            }
        }
        assert_eq!(
            diffs, 0,
            "Coefficient roundtrip has {diffs} diffs out of {total}"
        );
    }

    #[test]
    fn dct_stego_raw_roundtrip() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let (header, coefficients) = JpegTranscoder::decode_coefficients(&jpeg_bytes).unwrap();

        let payload = b"test payload for jpeg dct";
        let mut embedded = coefficients.clone();
        crate::jpeg_transcoder::DctStegoF5::with_redundancy(3)
            .embed_f5(&mut embedded, payload, 42)
            .unwrap();

        let output =
            JpegTranscoder::encode_coefficients(&header, &embedded, Some(&jpeg_bytes)).unwrap();
        let (_, decoded) = JpegTranscoder::decode_coefficients(&output).unwrap();

        let extracted_bits = crate::jpeg_transcoder::DctStegoF5::with_redundancy(3).extract_f5(
            &decoded,
            payload.len() * 8,
            42,
        );
        let extracted: Vec<u8> = extracted_bits
            .as_chunks::<8>()
            .0
            .iter()
            .map(|chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .fold(0u8, |acc, (i, &bit)| acc | (bit << i))
            })
            .collect();
        assert_eq!(&extracted, payload);
    }

    #[test]
    fn public_embed_extract_roundtrip() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let payload = b"hello jpeg stego";
        let config = JpegConfig::new(42);

        let report = embed(&jpeg_bytes, payload, &config).unwrap();
        assert!(report.embedded);

        let recovered = extract(
            &report.output,
            payload.len(),
            &config,
            report.actual_redundancy,
        )
        .unwrap();
        assert_eq!(&recovered, payload);
    }

    #[test]
    fn jpeg_config_try_new_accepts_valid_redundancy() {
        for r in 1..=10usize {
            let config = JpegConfig::try_new(42, r).unwrap();
            assert_eq!(config.redundancy(), r);
            assert_eq!(config.seed(), 42);
        }
    }

    #[test]
    fn jpeg_config_try_new_rejects_out_of_range_redundancy() {
        assert!(matches!(
            JpegConfig::try_new(42, 0),
            Err(StegoError::InvalidConfig(_))
        ));
        assert!(matches!(
            JpegConfig::try_new(42, 11),
            Err(StegoError::InvalidConfig(_))
        ));
        assert!(matches!(
            JpegConfig::try_new(42, usize::MAX),
            Err(StegoError::InvalidConfig(_))
        ));
    }

    #[test]
    fn jpeg_config_try_with_redundancy_accepts_valid_values() {
        let config = JpegConfig::new(42).try_with_redundancy(7).unwrap();
        assert_eq!(config.redundancy(), 7);
    }

    #[test]
    fn jpeg_config_try_with_redundancy_rejects_out_of_range() {
        assert!(JpegConfig::new(42).try_with_redundancy(0).is_err());
        assert!(JpegConfig::new(42).try_with_redundancy(11).is_err());
        assert!(JpegConfig::new(42).try_with_redundancy(usize::MAX).is_err());
    }

    #[test]
    fn jpeg_config_fallible_does_not_panic() {
        for r in [0usize, 11, usize::MAX, 100, 1_000_000] {
            let result = std::panic::catch_unwind(|| JpegConfig::try_new(42, r));
            assert!(result.is_ok(), "try_new panicked for redundancy {r}");
            assert!(
                result.unwrap().is_err(),
                "expected error for redundancy {r}"
            );

            let result = std::panic::catch_unwind(|| JpegConfig::new(42).try_with_redundancy(r));
            assert!(
                result.is_ok(),
                "try_with_redundancy panicked for redundancy {r}"
            );
            assert!(
                result.unwrap().is_err(),
                "expected error for redundancy {r}"
            );
        }
    }

    #[test]
    fn jpeg_public_lengths_and_redundancy_are_checked() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let config = JpegConfig::new(42);

        let capacity_result =
            std::panic::catch_unwind(|| capacity(&jpeg_bytes, usize::MAX, &config));
        assert!(capacity_result.is_ok());
        assert!(matches!(
            capacity_result.unwrap(),
            Err(StegoError::InvalidConfig(_))
        ));

        let extract_result =
            std::panic::catch_unwind(|| extract(&jpeg_bytes, usize::MAX, &config, 1));
        assert!(extract_result.is_ok());
        assert!(matches!(
            extract_result.unwrap(),
            Err(StegoError::InvalidConfig(_))
        ));

        for redundancy in [0, 11, usize::MAX] {
            let result = extract(&jpeg_bytes, 1, &config, redundancy);
            assert!(matches!(result, Err(StegoError::InvalidConfig(_))));
        }

        for redundancy in [1, 10] {
            let config = JpegConfig::new(42).with_redundancy(redundancy);
            let report = embed(&jpeg_bytes, b"raw", &config).unwrap();
            assert!(report.embedded);
            assert_eq!(report.actual_redundancy, redundancy);
            let recovered = extract(&report.output, 3, &config, report.actual_redundancy).unwrap();
            assert_eq!(&recovered, b"raw");
        }
    }

    #[test]
    fn config_builders_never_produce_an_unvalidated_redundancy() {
        for raw in [1usize, 5, 10] {
            let config = JpegConfig::new(42).with_redundancy(raw);
            assert_eq!(config.redundancy_value().get_usize(), raw);
        }
        let clamped = JpegConfig::new(42).try_with_redundancy(usize::MAX);
        assert!(clamped.is_err());
        let validated = JpegConfig::from_redundancy(42, crate::Redundancy::new(7).unwrap())
            .with_redundancy_value(crate::Redundancy::new(7).unwrap());
        assert_eq!(validated.redundancy_value().get_usize(), 7);
        assert!(JpegConfig::try_new(42, 0).is_err());
    }

    #[test]
    fn framed_extraction_decodes_coefficients_once_per_operation() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let first = embed_framed(&jpeg_bytes, b"one", &JpegConfig::new(42).with_redundancy(1))
            .unwrap()
            .output;
        let second = embed_framed(&jpeg_bytes, b"three", &JpegConfig::new(42))
            .unwrap()
            .output;

        for (output, config) in [
            (first.clone(), JpegConfig::new(42).with_redundancy(1)),
            (second.clone(), JpegConfig::new(42)),
        ] {
            JPEG_COEFFICIENT_DECODE_COUNT.with(|count| count.set(0));
            assert!(extract_framed(&output, &config).is_ok());
            assert_eq!(JPEG_COEFFICIENT_DECODE_COUNT.with(Cell::get), 1);
        }

        let requested = JpegConfig::new(42);
        let available = capacity(&jpeg_bytes, 1, &requested).unwrap().available;
        let framed_len = available / 16;
        assert!(framed_len > crate::frame::FRAME_HEADER_SIZE);
        let payload = vec![0xA5; framed_len - crate::frame::FRAME_HEADER_SIZE];
        let downgraded = embed_framed(&jpeg_bytes, &payload, &requested).unwrap();
        assert!(downgraded.actual_redundancy < requested.redundancy());

        JPEG_COEFFICIENT_DECODE_COUNT.with(|count| count.set(0));
        assert_eq!(
            extract_framed(&downgraded.output, &requested).unwrap(),
            payload
        );
        assert_eq!(JPEG_COEFFICIENT_DECODE_COUNT.with(Cell::get), 1);

        let wrong_seed = JpegConfig::new(43).with_redundancy(10);
        JPEG_COEFFICIENT_DECODE_COUNT.with(|count| count.set(0));
        assert!(extract_framed(&second, &wrong_seed).is_err());
        assert_eq!(JPEG_COEFFICIENT_DECODE_COUNT.with(Cell::get), 1);
    }

    #[test]
    fn one_shot_extract_decodes_once_per_call() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let config = JpegConfig::new(42);
        let report = embed(&jpeg_bytes, b"raw", &config).unwrap();
        assert!(report.embedded);
        JPEG_COEFFICIENT_DECODE_COUNT.with(|count| count.set(0));
        for redundancy in 1..=10 {
            let _ = extract(&report.output, 3, &config, redundancy);
        }
        assert_eq!(JPEG_COEFFICIENT_DECODE_COUNT.with(Cell::get), 10);
    }

    #[test]
    fn framed_failure_precedence_is_deterministic() {
        let mut failures = FramedFailure::default();
        failures.record_capacity(crate::CapacityReport {
            required: 20,
            available: 10,
        });
        failures.record_prefix(StegoError::MalformedFrame("bad prefix".to_string()));
        failures.record_full_frame(StegoError::FrameChecksumMismatch);
        failures.record_prefix(StegoError::FrameNotFound);
        assert!(matches!(
            failures.into_error(),
            StegoError::FrameChecksumMismatch
        ));

        let mut all_capacity = FramedFailure::default();
        all_capacity.record_capacity(crate::CapacityReport {
            required: 20,
            available: 10,
        });
        assert!(matches!(
            all_capacity.into_error(),
            StegoError::InsufficientCapacity {
                required: 20,
                available: 10
            }
        ));

        let mut prefix_over_capacity = FramedFailure::default();
        prefix_over_capacity.record_capacity(crate::CapacityReport {
            required: 20,
            available: 10,
        });
        prefix_over_capacity.record_prefix(StegoError::FrameNotFound);
        assert!(matches!(
            prefix_over_capacity.into_error(),
            StegoError::FrameNotFound
        ));
    }

    #[test]
    fn tiled_config_jpeg_rejects_small_and_non_multiple() {
        assert!(TileConfig::try_new(42, 0).is_err());
        assert!(embed_tiled(
            &make_test_jpeg(256, 256),
            b"x",
            &TileConfig::try_new(42, 7).unwrap()
        )
        .is_err());
        assert!(embed_tiled(
            &make_test_jpeg(256, 256),
            b"x",
            &TileConfig::try_new(42, 65).unwrap()
        )
        .is_err());
        assert!(TileConfig::try_new(42, 64).is_ok());
    }

    #[test]
    fn tiled_raw_roundtrip() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let payload = vec![0xA5; 36];
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled(&jpeg_bytes, &payload, &config).unwrap();
        assert!(report.embedded);
        assert_eq!(report.actual_redundancy, 1);
        let recovered = extract_tiled(&report.output, payload.len(), &config, 64).unwrap();
        assert_eq!(recovered, payload);
    }

    #[test]
    fn tiled_capacity_failure_reports_the_real_carrier_capacity() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let payload = vec![0xA5; 1_000_000];
        let config = TileConfig::try_new(42, 64).unwrap();

        let report = embed_tiled(&jpeg_bytes, &payload, &config).unwrap();
        assert!(!report.is_embedded());
        assert!(report.required_capacity > report.available_capacity);
        assert!(
            report.available_capacity > 0,
            "a real carrier must report non-zero capacity"
        );
        assert_eq!(report.output, jpeg_bytes, "output must be untouched");

        let framed = embed_tiled_framed(&jpeg_bytes, &payload, &config).unwrap();
        assert!(!framed.is_embedded());
        assert!(framed.available_capacity > 0);
    }

    #[test]
    fn tiled_framed_recovers_without_length() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let payload = b"framed tiled jpeg";
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled_framed(&jpeg_bytes, payload, &config).unwrap();
        assert!(report.embedded);
        let recovered = extract_tiled_framed(&report.output, &config, 64).unwrap();
        assert_eq!(&recovered, payload);
    }

    #[test]
    fn tiled_extraction_rejects_zero_origins() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let config = TileConfig::try_new(42, 64).unwrap();
        assert!(extract_tiled(&jpeg_bytes, 4, &config, 0).is_err());
        assert!(extract_tiled_framed(&jpeg_bytes, &config, 0).is_err());
    }

    #[test]
    fn tiled_unsupported_jpeg_returns_structured_error() {
        use jpeg_encoder::Encoder as JpegEnc;
        let img = image::DynamicImage::new_rgb8(64, 64);
        let rgb = img.to_rgb8();
        let mut progressive_buf = Vec::new();
        {
            let mut enc = JpegEnc::new(&mut progressive_buf, 90);
            enc.set_progressive(true);
            enc.encode(rgb.as_raw(), 64, 64, jpeg_encoder::ColorType::Rgb)
                .unwrap();
        }
        let config = TileConfig::try_new(42, 64).unwrap();
        let result = embed_tiled(&progressive_buf, b"payload", &config);
        assert!(matches!(
            result,
            Err(StegoError::UnsupportedJpeg(_)) | Err(StegoError::MalformedInput(_))
        ));
    }

    #[test]
    fn tiled_framed_decodes_once_per_operation() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let config = TileConfig::try_new(42, 64).unwrap();
        let report = embed_tiled_framed(&jpeg_bytes, b"one", &config).unwrap();
        reset_decode_count();
        assert!(extract_tiled_framed(&report.output, &config, 64).is_ok());
        assert_eq!(decode_count(), 1);
    }

    #[test]
    fn tiled_embed_reports_the_real_carrier_capacity_on_success() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let payload = vec![0xA5; 36];
        let config = TileConfig::try_new(42, 64).unwrap();

        let carrier_capacity = capacity(&jpeg_bytes, payload.len(), &JpegConfig::new(42))
            .unwrap()
            .available;

        let report = embed_tiled(&jpeg_bytes, &payload, &config).unwrap();
        assert!(report.is_embedded());
        assert_eq!(
            report.available_capacity, carrier_capacity,
            "success must report the carrier capacity, not the consumed payload bits"
        );
        assert!(
            report.available_capacity > report.required_capacity,
            "a small payload must leave real carrier capacity above the payload bits"
        );

        let framed = embed_tiled_framed(&jpeg_bytes, &payload, &config).unwrap();
        assert!(framed.is_embedded());
        assert_eq!(framed.available_capacity, carrier_capacity);
    }

    #[test]
    fn tiled_embed_output_bytes_are_stable() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let payload: Vec<u8> = (0..37u8).map(|b| b.wrapping_mul(7)).collect();
        let config = TileConfig::try_new(42, 64).unwrap();

        let report = embed_tiled(&jpeg_bytes, &payload, &config).unwrap();
        assert!(report.is_embedded());
        assert_eq!(report.output.len(), 80_667);

        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in &report.output {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        assert_eq!(
            hash, 0x0755_90cd_5617_0fd9,
            "tiled embed bytes must stay byte-identical: the per-tile carrier set, the \
             canonicalization pass, and the single shuffling PRNG are all part of the format"
        );
    }

    #[test]
    fn strict_embed_keeps_requested_redundancy_when_it_fits() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let payload = b"strict payload fits";
        let config = JpegConfig::new(42);
        let report = embed_strict(&jpeg_bytes, payload, &config).unwrap();
        assert!(report.embedded);
        assert_eq!(report.actual_redundancy, config.redundancy());
        let recovered = extract(
            &report.output,
            payload.len(),
            &config,
            report.actual_redundancy,
        )
        .unwrap();
        assert_eq!(&recovered, payload);
    }

    #[test]
    fn jpeg_validated_config_matches_legacy_carrier_bytes() {
        let jpeg_bytes = make_test_jpeg(128, 128);
        let payload = b"validated jpeg equivalence";
        for redundancy in [1u8, 2, 3, 5, 10] {
            let legacy = JpegConfig::new(99).with_redundancy(redundancy as usize);
            let validated =
                JpegConfig::from_redundancy(99, crate::Redundancy::new(redundancy).unwrap());
            assert_eq!(validated.redundancy(), legacy.redundancy());
            assert_eq!(validated.redundancy_value().get(), redundancy);
            let legacy_report = embed(&jpeg_bytes, payload, &legacy).unwrap();
            let validated_report = embed(&jpeg_bytes, payload, &validated).unwrap();
            assert_eq!(legacy_report.embedded, validated_report.embedded);
            assert_eq!(legacy_report.output, validated_report.output);
            assert_eq!(
                legacy_report.actual_redundancy,
                validated_report.actual_redundancy
            );
            let strict_report = embed_strict(&jpeg_bytes, payload, &validated).unwrap();
            assert_eq!(strict_report.actual_redundancy, redundancy as usize);
        }
        let zero_seed = JpegConfig::try_new(0, 2).unwrap();
        let report = embed_strict(&jpeg_bytes, b"zero seed", &zero_seed).unwrap();
        assert!(report.embedded);
    }

    #[test]
    fn strict_embed_never_downgrades_redundancy() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let probe = JpegConfig::new(42);
        let available = capacity(&jpeg_bytes, 1, &probe).unwrap().available;
        assert!(available >= 16);
        let payload = vec![0xA5; available / 8];
        let requested = JpegConfig::new(42).try_with_redundancy(3).unwrap();
        let strict_result = embed_strict(&jpeg_bytes, &payload, &requested);
        assert!(
            matches!(strict_result, Err(StegoError::InsufficientCapacity { .. })),
            "strict embed must report insufficient capacity instead of downgrading"
        );
        let best_effort = embed(&jpeg_bytes, &payload, &requested).unwrap();
        assert!(best_effort.embedded);
        assert!(best_effort.actual_redundancy < requested.redundancy());
        let recovered = extract(
            &best_effort.output,
            payload.len(),
            &requested,
            best_effort.actual_redundancy,
        )
        .unwrap();
        assert_eq!(recovered, payload);
    }

    #[test]
    fn strict_insufficient_capacity_emits_no_output() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let probe = JpegConfig::new(42);
        let available = capacity(&jpeg_bytes, 1, &probe).unwrap().available;
        let payload = vec![0xA5; available + 64];
        let config = JpegConfig::new(42);
        assert!(matches!(
            embed_strict(&jpeg_bytes, &payload, &config),
            Err(StegoError::InsufficientCapacity { .. })
        ));
        let fallback = embed(&jpeg_bytes, &payload, &config).unwrap();
        assert!(!fallback.embedded);
        assert_eq!(fallback.actual_redundancy, 0);
    }

    #[test]
    fn strict_embed_rejects_empty_payload() {
        let jpeg_bytes = make_test_jpeg(64, 64);
        let config = JpegConfig::new(42);
        assert!(matches!(
            embed_strict(&jpeg_bytes, &[], &config),
            Err(StegoError::InvalidConfig(_))
        ));
    }

    #[test]
    fn strict_framed_roundtrip_matches_policy() {
        let jpeg_bytes = make_test_jpeg(256, 256);
        let config = JpegConfig::new(42);
        let report = embed_framed_strict(&jpeg_bytes, b"framed strict", &config).unwrap();
        assert!(report.embedded);
        assert_eq!(report.actual_redundancy, config.redundancy());
        assert_eq!(
            extract_framed(&report.output, &config).unwrap(),
            b"framed strict"
        );
        let probe = JpegConfig::new(42);
        let available = capacity(&jpeg_bytes, 1, &probe).unwrap().available;
        let oversized = vec![0xA5; available + 64];
        assert!(matches!(
            embed_framed_strict(&jpeg_bytes, &oversized, &config),
            Err(StegoError::InsufficientCapacity { .. })
        ));
    }

    #[test]
    fn strict_embed_rejects_unsupported_jpeg_without_seed_fallback() {
        use jpeg_encoder::Encoder as JpegEnc;
        let img = image::DynamicImage::new_rgb8(64, 64);
        let rgb = img.to_rgb8();
        let mut progressive_buf = Vec::new();
        {
            let mut enc = JpegEnc::new(&mut progressive_buf, 90);
            enc.set_progressive(true);
            enc.encode(rgb.as_raw(), 64, 64, jpeg_encoder::ColorType::Rgb)
                .unwrap();
        }
        let config = JpegConfig::new(42);
        assert!(matches!(
            embed_strict(&progressive_buf, b"payload", &config),
            Err(StegoError::UnsupportedJpeg(_)) | Err(StegoError::MalformedInput(_))
        ));
        assert!(matches!(
            embed_seed_hint(&progressive_buf, 42),
            Ok(_) | Err(StegoError::InsufficientCapacity { .. })
        ));
    }

    fn ac_size_15_jpeg() -> Vec<u8> {
        let mut data = vec![0xFF, 0xD8];
        data.extend_from_slice(&[
            0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x08, 0x00, 0x08, 0x01, 0x01, 0x11, 0x00,
        ]);
        let mut dc_dht = vec![0xFF, 0xC4, 0x00, 0x15, 0x00, 0x02];
        dc_dht.extend_from_slice(&[0u8; 15]);
        dc_dht.extend_from_slice(&[0x00, 0x01]);
        data.extend_from_slice(&dc_dht);
        let mut ac_dht = vec![0xFF, 0xC4, 0x00, 0x15, 0x10, 0x02];
        ac_dht.extend_from_slice(&[0u8; 15]);
        ac_dht.extend_from_slice(&[0x0F, 0x00]);
        data.extend_from_slice(&ac_dht);
        data.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]);
        data.extend_from_slice(&[0x00, 0x00, 0x7F]);
        data.extend_from_slice(&[0xFF, 0xD9]);
        data
    }

    #[test]
    fn capacity_decodes_ac_coefficient_with_size_nibble_15() {
        let jpeg_bytes = ac_size_15_jpeg();
        let config = JpegConfig::new(42);
        let report = capacity(&jpeg_bytes, 1, &config).unwrap();
        assert_eq!(
            report.available, 1,
            "crafted scan must yield exactly one eligible AC coefficient"
        );
    }

    #[test]
    fn raw_extract_rejects_payload_len_beyond_capacity() {
        let jpeg_bytes = make_test_jpeg(64, 64);
        let payload = b"carrier payload";
        let config = JpegConfig::new(42);
        let report = embed(&jpeg_bytes, payload, &config).unwrap();
        assert!(report.embedded);

        let recovered = extract(
            &report.output,
            payload.len(),
            &config,
            report.actual_redundancy,
        )
        .unwrap();
        assert_eq!(&recovered, payload);

        let available = capacity(&report.output, 1, &config).unwrap().available;
        assert!(matches!(
            extract(&report.output, available, &config, report.actual_redundancy),
            Err(StegoError::InsufficientCapacity { .. })
        ));
    }

    #[test]
    fn seed_hint_round_trip_covers_seed_boundaries() {
        let jpeg_bytes = make_test_jpeg(128, 128);
        for seed in [0u64, 1, 42, u64::MAX] {
            match embed_seed_hint(&jpeg_bytes, seed) {
                Ok(output) => {
                    assert_eq!(extract_seed_hint(&output).unwrap(), Some(seed));
                }
                Err(StegoError::InsufficientCapacity { .. }) => {}
                Err(other) => panic!("unexpected seed hint error: {other}"),
            }
        }
        assert!(matches!(
            embed_seed_hint(b"not a jpeg", 42),
            Err(StegoError::MalformedInput(_))
        ));
        assert!(matches!(
            embed_strict(b"not a jpeg", b"payload", &JpegConfig::new(42)),
            Err(StegoError::MalformedInput(_))
        ));
    }

    #[test]
    fn segment_limits_map_to_resource_limit_and_malformed_input_stays_malformed() {
        let jpeg_bytes = make_test_jpeg(64, 64);
        let config = JpegConfig::new(42);
        let count_limits = crate::CarrierLimits::builder().max_jpeg_segments(1).build();
        let size_limits = crate::CarrierLimits::builder()
            .max_jpeg_segment_bytes(1)
            .build();

        for (limits, needle) in [
            (&count_limits, "segment count"),
            (&size_limits, "segment size"),
        ] {
            match inspect_with_limits(&jpeg_bytes, limits) {
                Err(StegoError::ResourceLimitExceeded(message)) => {
                    assert!(message.contains(needle), "unexpected message: {message}");
                }
                other => panic!("inspect_with_limits returned {other:?}"),
            }
            match capacity_with_limits(&jpeg_bytes, 1, &config, limits) {
                Err(StegoError::ResourceLimitExceeded(message)) => {
                    assert!(message.contains(needle), "unexpected message: {message}");
                }
                other => panic!("capacity_with_limits returned {other:?}"),
            }
            match probe_support_with_limits(&jpeg_bytes, limits) {
                Err(StegoError::ResourceLimitExceeded(message)) => {
                    assert!(message.contains(needle), "unexpected message: {message}");
                }
                other => panic!("probe_support_with_limits returned {other:?}"),
            }
        }

        let malformed = [0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x01];
        assert!(matches!(
            inspect_with_limits(&malformed, &count_limits),
            Err(StegoError::MalformedInput(_))
        ));
        assert!(matches!(
            capacity_with_limits(&malformed, 1, &config, &count_limits),
            Err(StegoError::MalformedInput(_))
        ));
        assert!(matches!(
            probe_support_with_limits(&malformed, &count_limits),
            Err(StegoError::MalformedInput(_))
        ));
    }
}
