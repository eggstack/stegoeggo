# Resource Limits

**Source:** `src/resource_limits.rs`

Configurable limits applied to externally reachable parsers to prevent resource exhaustion and denial-of-service attacks. Limits are enforced before allocation, returning structured errors rather than panicking.

## `ResourceLimits`

```rust
pub struct ResourceLimits {
    max_input_bytes: usize,           // 100 MiB
    max_width: u32,                   // 16384
    max_height: u32,                  // 16384
    max_png_chunks: usize,            // 500
    max_png_chunk_bytes: usize,       // 16 MiB
    max_jpeg_segments: usize,         // 256
    max_jpeg_segment_bytes: usize,    // 65535
    max_webp_riff_chunks: usize,      // 500
    max_webp_riff_bytes: usize,       // 16 MiB
    max_xmp_bytes: usize,             // 65535
    max_xml_depth: usize,             // 32
    max_xml_properties: usize,        // 256
    max_metadata_fields: usize,       // 64
    max_metadata_field_bytes: usize,  // 8192
    max_payload_bytes: usize,         // 256
    max_detached_manifest_bytes: usize, // 1 MiB
    max_tile_extraction_origins: usize, // 16
    max_verification_seeds: usize,    // 32
}
```

## Builder API

```rust
let limits = ResourceLimits::builder()
    .max_input_bytes(50 * 1024 * 1024)
    .max_png_chunks(1000)
    .max_jpeg_segments(512)
    .build();
```

## Enforcement Points

Limits are checked at these points in the pipeline:

1. **Input size** — `check_input_size()` before any processing
2. **Image dimensions** — `check_dimensions()` after format detection (JPEG via header parse, non-JPEG via decode)
3. **Container counts** — PNG chunks, JPEG segments, WebP RIFF chunks during parsing
4. **Metadata size** — XMP packet size, individual metadata fields during extraction
5. **Payload size** — Stego payload bytes during extraction
6. **Verification budget** — Tile origins, seed candidates during verification

## Error Variants

Limits violations produce structured errors:

- `Error::InputTooLarge { size, limit }` — Input exceeds `max_input_bytes`
- `Error::DimensionsExceeded { width, height, max_width, max_height }` — Image too large
- `Error::ContainerLimitExceeded { kind, count, limit }` — Too many chunks/segments
- `Error::MetadataLimitExceeded { kind, size, limit }` — Metadata too large
- `Error::VerificationBudgetExceeded { kind, count, limit }` — Too many candidates

Carrier-side limit violations reported by the generic carrier (`StegoError::ResourceLimitExceeded`, e.g. carrier dimension or payload-length overflow) convert to `Error::ResourceLimitExceeded(String)`, which keeps the carrier condition distinguishable from user configuration errors.

The generic carrier owns a separate bounded-input contract
(`stegoeggo_stego::CarrierLimits` with `*_with_limits` JPEG variants and
`PreparedJpeg::new_with_limits`; see `carrier-surface.md`): input bytes,
JPEG segments, dimensions/pixels, framed totals, and tiled-search extent,
all checked before allocation with `StegoError::ResourceLimitExceeded`
and no secret/input dump. Legacy 0.x JPEG one-shot operations and
`PreparedJpeg::new` preserve their historical input/dimension domain. The
root checks its own `ResourceLimits` before entering those carrier paths and
continues to enforce its policy independently. The carrier never depends on
the root `ResourceLimits` type.

Note the disposition split: `check_metadata_field_count()` reports field-count overflow as `Error::ContainerLimitExceeded { kind: "metadata fields", .. }`, not `MetadataLimitExceeded` — only byte-size overflow yields `MetadataLimitExceeded`. The observer records the first violation stickily (`limit_error`) and surfaces it via `check_limits()`.

## `OperationObserver`

`pub(crate)` struct that observes resource usage for a single processing operation, fed by the canonical bounded container traversal in `src/container_walk.rs`:

```rust
pub(crate) struct OperationObserver {
    usage: ResourceUsage,
    peak_alloc: usize,
    limits: ResourceLimits,                  // cloned budget enforced by observe_*/check_limits
    limit_error: Option<ObserverLimitError>, // first sticky violation (ContainerLimit | MetadataLimit)
}
```

Constructed via `OperationObserver::new(limits: &ResourceLimits, input_bytes: usize)` at the start of `process_plan_bytes()`. Consumed via `finish(self, output_bytes) -> ResourceUsage` at the end. Tracks resource consumption through `observe_*` methods (`observe_png_chunk`, `observe_jpeg_segment`, `observe_webp_chunk`, `observe_metadata_field`, `observe_alloc`). The returned `ResourceUsage` contains 10 tracked counters: `input_bytes`, `png_chunks_scanned`, `jpeg_segments_scanned`, `webp_riff_chunks_scanned`, `xmp_bytes_parsed`, `metadata_fields_extracted`, `metadata_bytes_copied`, `tile_origins_checked`, `verification_seeds_tried`, `peak_allocations_bytes`.

## Container traversal ownership (Plan 085)

`src/container_walk.rs` owns the single bounded structural walk used for resource accounting (`observe_container_work()` dispatched per `ImageOutputFormat` from `src/pipeline.rs`). It is streaming and index-based over slices, uses `checked_add` throughout, never allocates, and is lenient on malformed input (breaks and reports partial counts, then `check_limits()` surfaces only limit violations). `src/lib.rs` contains no container parser.

Intentional separate traversals remain for genuinely different parsing domains: strict metadata injection (`inject_text_chunks_png/jpeg`, `parse_webp` + `validate_webp_output`), ownership detection (`*_has_stego_metadata`, `collect_stego_owned_*_keys`), seed/notice extraction (`extract_seed_from_*`, `notice_verification`), and carrier DCT parsing (`JpegHeader::parse_with_limits`, `analyze_structure_checked`). Those walkers share the same checked-arithmetic discipline but differ in error disposition (strict `Err` vs lenient `None`/`false`) and content interpretation, so they are not unified with the accounting walk.

## Integration with ProtectionRequest

`ProtectionRequest` carries an optional `ResourceLimits`. If not set, the pipeline default (`ResourceLimits::default()`) is used. Limits are always enforced unconditionally — even when the caller did not set an explicit `max_dimension`.

## CLI ingestion

The CLI enforces the image byte limit while reading from the opened file, before
the byte API receives its input. Detached manifest JSON is similarly bounded by
`max_detached_manifest_bytes`. A read probes at most one byte beyond the limit.
These input bounds do not bound aggregate or decoded-image memory.
