# Carrier LSB (Pixel Domain)

**Sources:** `stegoeggo-stego/src/lsb.rs` (~299 lines, public facade) · `lsb_internal.rs` (~2246 lines, `pub(crate)` engine) · `pixels.rs` (~1078 lines, public borrowed views).

Pixel-domain carrier for PNG/WebP-raster output. One shared V2 mutation core; the facade, in-place, tiled, framed, and borrowed-view operations are thin projections over it. `#![forbid(unsafe_code)]` throughout.

## Layering

```
pixels::PixelView{,Mut} ─┐
lsb::{embed,extract,...} ─┼──► lsb_internal core (permutation, slot map, V2 codec)
lsb tiled/framed ────────┘
```

- `lsb.rs` — public facade: `capacity`, `embed`, `extract`, `embed_in_place`, `embed_framed`, `extract_framed`, `embed_tiled`, `embed_tiled_in_place`, `extract_tiled`, `embed_tiled_framed`, `extract_tiled_framed`. Re-exports `LsbConfig`, `TileConfig`, `DEFAULT_TILE_SIZE`, `InPlaceEmbedReport`.
- `lsb_internal.rs` — private engine: `stego_permutation` / `stego_permutation_v2`, `carrier_v2_slot_to_pixel_channel`, `lsb_available_slots`, `PixelCarrier` / `PixelCarrierMut` traits, `TileWindow{,Mut}` zero-copy windows, `extract_lsb`, `embed_lsb_v2_in_place`, `embed_lsb_tiled{,_in_place}`, `extract_tiled_carrier` / `extract_tiled_framed_carrier` (`crop_rgba` is test-only).
- `pixels.rs` — borrowed packed/strided `RGB8`/`RGBA8` views (`PixelLayout`, `PixelView`, `PixelViewMut`) implementing the same `PixelCarrier` traits. No `RgbaImage` conversion; alpha and padding bytes are never carriers. `as_view()` reborrows mut→const for extract-after-embed.

## Configuration

- `LsbConfig { seed, redundancy }` — `new` / `try_new` / `from_redundancy` (validated) / `with_redundancy` (constants-only compat: debug-assert, release-clamp) / `try_with_redundancy` / `with_redundancy_value` / `redundancy_value`. Zero seeds valid.
- `Redundancy` — validated `1..=10` (see `carrier-surface.md`). Capacity units are RGB carrier slots (one slot per non-alpha channel byte).
- `TileConfig::try_new(seed, tile_size)` — `tile_size > 0`; `DEFAULT_TILE_SIZE = 64`. Tiled extraction takes explicit `max_origins` in `1..=MAX_TILED_ORIGINS` (4096). Raw tiled recovery returns the first candidate and cannot authenticate — prefer framed tiled for crops.

## Core semantics

- One in-place core: `embed_lsb_tiled_in_place` is the shared algorithm; cloning `embed_lsb_tiled` delegates to it. Insufficient capacity leaves the caller's buffer unchanged.
- Transactional tiled in-place (stego-library-evolution M004): `embed_tiled_carrier` runs a complete checked preflight — viable tiles, exact `bit_len * 5` capacity (no saturation), and a per-tile permutation-domain check (`checked_next_power_of_two`) — before the first write. Slot resolution is a pure function of payload length, seeds, and dimensions (pixel values never steer control flow), and every `PixelCarrierMut` implementor (`RgbaImage`, `TileWindowMut`, `PixelViewMut`; the traits are `pub(crate)`) bounds-checks coordinates only, so the commit phase cannot fail on a live carrier. No rollback clone and no per-tile scan ledger are kept: the two-pass walk derives tile totals in one stack-only pass and embeds in a second pass in the same order, so peak auxiliary allocation is 0 bytes on a 1 MiB image (down from 5,376 bytes with the scan ledger and 1,053,952 bytes with the clone; regression test `stegoeggo-stego/tests/tiled_in_place_peak.rs`). Any `embedded == false` leaves caller bytes unchanged.
- Slot addressing is overflow-checked: the logical slot index uses `checked_mul`/`checked_add` and the flat pixel index is divided at full `usize` width before the `u32` coordinate conversion, so a carrier with more than `u32::MAX` pixels cannot alias two slots onto one pixel. Any arithmetic overflow reports `embedded: false` (embed) or `None` (extract) rather than wrapping.
- Any zero-width or zero-height carrier is `EmptyCarrier`; `embed`/`embed_tiled` and their in-place/borrowed-view forms all agree.
- V2 slot mapping is byte-frozen; injectivity is verified for documented domains only — never claim a full-domain bijection.
- Permutation seeds derive `offset_seed = seed * (STEGO_OFFSET_SEED_1 + pass)` internally; embed and extract must use the same seed.
- Stego shuffling uses `DctCoefficientRng` (`jpeg_transcoder/stego_f5.rs`, DCT shuffle), whose sequence is pinned by unit tests. The retired root-crate pixel RNG was removed in stego-library-evolution M001.

## Operation styles

| Style | Functions | Notes |
|-------|-----------|-------|
| Raw | `embed` / `extract` | Caller knows payload length |
| In-place | `embed_in_place`, `embed_tiled_in_place` | Mutates caller's `RgbaImage`; same V2 core as cloning `embed` |
| Borrowed views | `PixelView{,Mut}` | Same core over caller buffers; stride-aware |
| Framed | `embed_framed` / `extract_framed` | `frame::{encode,decode}` wrapper; length self-describing, CRC32 corruption detection |
| Tiled | `embed_tiled{,_in_place,_framed}` / `extract_tiled{,_framed}` | Full payload per tile; crop-resistant; `TileConfig` + `max_origins` |

Consumer tests: `stegoeggo-stego/tests/direct_consumer.rs`; rights-layer routing (output JPEG → DCT, else LSB): `overview.md` data flow and `output_domain_routing` tests.
