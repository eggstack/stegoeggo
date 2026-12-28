# Pipeline & Public API

**Source:** `src/lib.rs` (public orchestration) + `src/pipeline.rs` (canonical executors)

The pipeline is the central orchestration layer. It provides two execution paths: the canonical request-based path (via direct plan executor) and the legacy level-based compatibility path (via a stateless `ProtectionPipeline`). Both paths share the same carrier operations and metadata injection. Parallel batch processing functions require the `parallel` feature.

## Direct Plan Executor (canonical path)

The canonical execution path for `process_request_bytes*` functions:

```
ProtectionRequest → resolve_request() → ResolvedProtectionPlan → execute_plan_bytes()
```

The three request-byte projections use a shared private preparation and execution
helper. It enforces the input limit, detects the format, resolves and validates
the request, and invokes the plan executor once. The bytes-only path returns
the bytes directly. The warnings path adds runtime embedding warnings; only the
report path inspects output metadata and finalizes resource usage.

Three crate-private executors in `src/pipeline.rs` perform the actual work, dispatched by a crate-private `process_plan_bytes()` router with a `warnings_from_embed_outcome()` helper. Container resource accounting is owned by `src/container_walk.rs` (`observe_container_work()`), which the executors call after each metadata-injection step:

- `execute_metadata_only()` — Same-format and cross-format metadata injection using plan fields directly (no `ProtectionContext` reconstruction)
- `execute_full_marker_and_metadata()` — BestEffort and Tiled hidden markers with one carrier router (`tile_size: None` vs `Some`); DCT/LSB stego + metadata injection
- `execute_seed_only_and_metadata()` — Seed-only marker + metadata injection

These functions use `RightsMetadataProtector::inject_bytes_from_plan()` for metadata injection, which accepts `&ResolvedProtectionPlan` directly. The steganography side exposes plan-driven entry points (`SteganographyProtector::apply_dct_stego_bytes_from_plan`, `apply_lsb_to_image_with_summary_from_plan`, `lsb_pixels_needed_from_plan`) that consume the plan directly. (`embed_lsb_tiled_in_place` is a non-plan helper used inside the raster path.) The `apply_dct_stego_bytes_from_plan` dispatcher lives in `src/protected/steganography/embed.rs`; the plan-driven embed path uses the stable public carrier operations (`lsb::embed_in_place`, `lsb::embed_tiled_in_place`, `jpeg::embed`, `jpeg::embed_tiled`) and never reconstructs a `ProtectionContext` from the plan. There is no `plan_to_context()` adapter: the resolved plan is the only execution state for the canonical path.

## Output-Domain Carrier Invariant

Carrier family is selected from the final output format; input format controls fast-path reuse only:

```
output_format == JPEG ? DCT/F5 carrier : LSB carrier
```

- JPEG output → DCT/F5 (`EmbedPath::DctF5`) or tiled DCT/F5 (`EmbedPath::DctF5Tiled`), after either reusing the original JPEG bytes (JPEG→JPEG) or decoding once and encoding JPEG once (PNG/WebP→JPEG).
- PNG/WebP output → LSB (`EmbedPath::Lsb`) or tiled LSB (`EmbedPath::LsbTiled`), executed directly on decoded pixels. JPEG→PNG/WebP is one pixel decode followed by raster LSB; there is no transient JPEG DCT step.
- `EmbedPath` is derived from the operation actually executed, never from `plan.input_format()`.
- `apply_lsb_to_image_with_summary_from_plan()` is explicitly raster-domain (`DynamicImage → owned RGBA → LSB/tiled-LSB → DynamicImage::ImageRgba8`) and cannot select JPEG DCT. JPEG DCT remains in the encoded-byte helper `apply_dct_stego_bytes_from_plan()`.

## ProtectionPipeline (legacy path)

The legacy struct for level-based APIs. It is stateless (also implements `Clone` and `Default`); its methods adapt the legacy level/context inputs into a `ProtectionRequest` and then use the canonical resolver and plan executor.
```rust
pub struct ProtectionPipeline {
}
```

### Key Methods

- `process(&'a self, &'a img, level, &ctx) -> Result<Cow<'a, DynamicImage>>` — Pixel-level processing (validates dimensions)
- `process_bytes(&self, &img_bytes, level, &ctx) -> Result<Vec<u8>>` — Byte-level processing (validates dimensions for JPEG via header parse, and for non-JPEG via a header-only dimension gate before the single full decode; the preflight never performs a discarded decode)

### v1 Disposition (Plan 096)

`ProtectionPipeline` is an empty nominal wrapper with no state or value beyond
the free functions. At the explicit v1/breaking-version boundary it is removed;
canonical execution stays function-based (`process_request_bytes*`,
`resolve_request`, `execute_*` in `src/pipeline.rs`). Full table:
`plans/096-status.md` (`DEPRECATIONS.md`).

### Pipeline Flow (Standard)

`execute_full_marker_and_metadata()` (in `src/pipeline.rs`) is the single current full-marker router:

```
1. If JPEG input + JPEG output: reuse original bytes → DCT stego → inject metadata
2. Else if JPEG output: decode source once → encode JPEG once → DCT stego → inject metadata
3. Else (PNG/WebP output): decode source pixels → LSB/tiled-LSB → encode final format → inject metadata
```

The JPEG fast path (`execute_full_marker_and_metadata()` JPEG→JPEG branch) calls the carrier crate's encoded-byte JPEG operations. Those operations privately decode and re-encode DCT coefficients, bypassing pixel decode/encode cycles. It only triggers when **both** input and output are JPEG — format conversion always takes the full pipeline. This is critical for the sub-10ms latency target. The root-side call site is `SteganographyProtector::apply_dct_stego_bytes_from_plan` in `src/protected/steganography/embed.rs`; the carrier-side helpers are the stable `stegoeggo_stego::jpeg::embed` / `embed_tiled` operations so JPEG parser, coefficient, and F5 types stay private to the carrier crate.

### Light Level Flow

`process_bytes` preserves the detected input format unless `ProtectionContext::with_format()` requests conversion. For JPEG output, Light injects metadata and stores the seed in quantization tables. For PNG/WebP output, Light embeds a minimal LSB payload with redundancy=1, encodes to the target format, then injects metadata.

### JPEG→JPEG Fast Path (bypasses pixel decode/encode)

When both input and output are JPEG, `execute_full_marker_and_metadata()` skips pixel decode/encode entirely and only applies DCT steganography + metadata injection. This preserves original quality and avoids lossy re-encoding artifacts.

## Canonical Functions

- `process_request_bytes(bytes, &request) -> Result<Vec<u8>>` — Canonical single-image byte path.
- `process_request_bytes_with_warnings(bytes, &request)` — Canonical byte path with warnings.
- `process_request_bytes_with_report(bytes, &request)` — Canonical byte path with full `ExecutionReport`.
- `process_request_bytes_parallel(images, &request)` — Canonical Rayon batch (one shared request, order-preserving, no second executor).
- `process_request_bytes_with_warnings_parallel(images, &request)` — Canonical batch with warnings.
- `process_request_bytes_with_report_parallel(images, &request)` — Canonical batch with reports.

## Compatibility Functions

Legacy free functions translate once via `request_from_legacy()` into
`ProtectionRequest` and delegate to the canonical path:

- `process_image(img, level, &ctx) -> Result<DynamicImage>` — Pixel path. Resolves the translated request and dispatches on `plan.channels().hidden_marker`; no independent policy or marker selection.
- `process_image_bytes(bytes, level, &ctx) -> Result<Vec<u8>>` — Delegates directly to `process_request_bytes`.
- `process_images_parallel(images, level, &ctx)` — Rayon parallel batch over `process_image` (requires the `parallel` feature).
- `process_images_bytes_parallel(images, level, &ctx)` — Rayon parallel batch over `process_image_bytes` (requires the `parallel` feature).
- `process_image_bytes_with_info(bytes, level, &ctx) -> Result<(Vec<u8>, Option<ProtectionWarning>)>` — Returns the first warning.
- `process_image_bytes_with_warnings(bytes, level, &ctx) -> Result<(Vec<u8>, Vec<ProtectionWarning>)>` — Delegates to `process_request_bytes_with_warnings`, then adds only compatibility presentation warnings (`MissingMacKey` for legacy authenticated profiles, `ContradictoryLegalClaims`, `JpegReencodeFragile`). `MetadataInjectionDisabled` and capacity/runtime warnings come from the canonical path and are not duplicated.
- `verify_image_bytes(bytes, mac_key) -> VerificationStatus` — Free function (not a pipeline method). Runs the single canonical verification (`verify_canonical` in `src/verification/canonical.rs`) and projects the facts to a coarse stego status. Returns `VerificationStatus` (`Verified`, `Invalid`, `NotFound`).
- `verify_image_bytes_detailed(bytes, mac_key) -> VerificationResult` — Distinguishes verified payloads from metadata-only evidence.

## No-new-legacy-features invariant

New processing features must be expressed in `ProtectionRequest` /
`ProcessingOptions` / `ProtectionChannels` first. Legacy `ProtectionContext`
builders may only translate into those fields when compatibility requires it;
they must not gain independent policy, routing, or warning behavior.

## Dimension Validation

`process()` validates image dimensions against `max_dimension` from the context and returns an error if exceeded. `process_bytes()` validates dimensions for active protection levels: JPEG inputs are checked from parsed headers before DCT/Q-table processing, and non-JPEG inputs pass a header-only dimension gate before their single full decode (whose executor re-checks dimensions defensively). Reverse proxies should still enforce input byte-size limits before calling the library.

## Reverse Proxy Integration

For tight reverse-proxy serving, prefer:

1. Cache lookup in the proxy before calling stegoeggo.
2. `process_request_bytes_with_warnings()` on cache misses.
3. A `ProtectionRequest` with `with_mac_key()`, `with_max_dimension()`, explicit `with_output_format()`, and bounded `with_stego_redundancy()`.
4. Policy/logging based on `ProtectionWarning`.

The library intentionally does not own proxy-level cache policy, concurrency limits, request body limits, or timeout/cancellation behavior.

## Format Routing

- `ImageOutputFormat::from_magic_bytes(bytes)` — Detects format from magic bytes
- `ImageOutputFormat::from_extension(path)` — Detects from file extension
- Carrier family follows the output domain only (`output_format == JPEG ? DCT : LSB`); the `(input_format, output_format)` pair is used solely to decide whether original JPEG bytes can be reused without transcoding
- The pipeline checks if input and output are both JPEG to decide on the fast path
- If input format cannot be determined, returns `Error::InvalidFormat`

## Module Interactions

- **types/**: Uses `ProtectionLevel`, `ProtectionContext`, `ImageOutputFormat`, `ProtectionRequest`, `ResolvedProtectionPlan` (via stable `stegoeggo::types::*` re-exports)
- **traits.rs**: Calls `Protector::apply()` and `Protector::apply_bytes()`
- **protected/*.rs**: Delegates to specific protector implementations
- **protected/steganography/**: Decomposed application stego adapter. `mod.rs` is the facade; `marker.rs` builds V3 application payloads, `embed.rs` dispatches embedding operations (plan-based LSB, tiled LSB, JPEG DCT/F5, seed-only via shared private report/outcome and raster helpers), `extract.rs` owns seed discovery and bounded search, `verify.rs` classifies payload integrity and authentication, `legacy.rs` isolates V1/V2 compatibility-only decoding
- **stegoeggo-stego/src/jpeg.rs**: Public encoded-byte JPEG carrier operations used by the application adapter; `jpeg_transcoder/` remains private.
- **stegoeggo-stego/src/lsb.rs**: Public generic LSB operations (raw, in-place, framed, tiled) plus shared `TileConfig`. `lsb_internal.rs` remains private.
- **stegoeggo-stego/src/application_support.rs**: Narrow hidden compatibility/search layer (legacy V1/V2, seed fallback, tile-seed derivation, `TiledJpegSearch`/`JpegSearchContext`) behind the optional `application-support` feature. Ordinary current embedding uses the stable facades, not this module.
- **stegoeggo-stego/src/frame.rs**: Self-describing framed payload (`encode`/`decode`/`decode_prefix`) used by the LSB and JPEG framed convenience methods.
- **util/image.rs**: Used for encoding, format detection, image loading
