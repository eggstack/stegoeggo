# CLI Tool

**Source:** `stegoeggo-cli/src/` — `args.rs` (clap topology), `main.rs`
(routing), `request.rs` (normalization), `protect.rs` (execution), `verify.rs`
(inspection and assertion), `update.rs` (version resolution and self-update),
`output.rs` (formatting and exit mapping), `keys.rs`, and `manifest.rs`
(feature-gated detached-manifest commands).

The CLI has a command-oriented surface while retaining the flag-first 0.x
syntax as an implicit `protect` alias. All image protection requests pass
through one `ProtectionRequest` builder.

## Command topology

```text
stegoeggo protect <INPUT>...
stegoeggo inspect <IMAGE>
stegoeggo verify <IMAGE>
stegoeggo version
stegoeggo update
```

The `keygen`, `sign`, and `verify-manifest` commands remain flat and are
compiled only with the `signatures` feature. `version` prints the compile-time
package version as its stable first line and has no network or configuration
inputs. `update` uses crates.io `stegoeggo-cli` stable versions as its authority
and the matching GitHub Release as its binary source.

The update flow is:

```text
crates.io stable version
        ↓
current-version comparison ── current is newest → exit 0
        ↓
replaceability preflight and host-target mapping
        ↓
version-tagged binary + SHA-256 sidecar download
        ↓
checksum → executable permissions → candidate version/identity
        ↓
self-replace at the running executable path
```

Only an unsupported target or HTTP 404 for the exact binary asset may invoke
`cargo install stegoeggo-cli --locked --version =X.Y.Z`. The crates.io lookup
happens before destination preflight, so an already-current installation
reports current without requiring writability; preflight runs before
downloading any update artifact only when a newer stable version exists.
The updater uses the
embedded eggup acquisition over eggfetch transport with a 10-second connect deadline, a
60-second total deadline, strict HTTPS-downgrade denial, explicit conventional
proxy-environment handling, and finite response bounds (4 MiB registry JSON,
8 KiB sidecar, 64 MiB executable). Candidate and Cargo subprocesses remain
bounded and use argument arrays; no shell command strings, no external curl,
and no implicit privilege escalation are used. A staged failure leaves the
current executable untouched.

### Release and installer contract

The Eggpack-generated `release-binaries.yml` workflow checks out an exact
`vX.Y.Z` tag and stages a draft GitHub Release with all five CLI assets,
their `.sha256` sidecars, `install.sh`, `install.ps1`, the generated exact
installers, and `release-manifest.json` for maintainer publication. The
versionless asset names are:

| Target | Asset |
|---|---|
| `x86_64-unknown-linux-gnu` | `stegoeggo-x86_64-unknown-linux-gnu` |
| `aarch64-unknown-linux-gnu` | `stegoeggo-aarch64-unknown-linux-gnu` |
| `x86_64-apple-darwin` | `stegoeggo-x86_64-apple-darwin` |
| `aarch64-apple-darwin` | `stegoeggo-aarch64-apple-darwin` |
| `x86_64-pc-windows-msvc` | `stegoeggo-x86_64-pc-windows-msvc.exe` |

Eggpack is the producer authority: `release/eggpack/distribution.toml` owns
the target set, asset names, and sidecars, and the checked-in workflow is
generated from that configuration (drift-gated by `eggpack ci check` at the
pinned tool revision). The build captures the canonical Cargo output per
target through the Eggpack handoff; broad filesystem discovery is not
permitted. The required documentation-contract check verifies that the
generated workflow, the Eggpack contract, and the product docs remain
aligned.

The stable Unix bootstrap URL is
`releases/latest/download/install.sh`. Installers and the updater treat
checksums as corruption detection within the GitHub trust boundary, validate
the candidate's `stegoeggo X.Y.Z` identity, never elevate privileges, and only
use Cargo for unsupported targets or an exact binary HTTP 404. The release
workflow never publishes crates; crates.io publication remains the manual
carrier → library → CLI sequence in `RELEASING.md`.

### Compatibility routing

`main::uses_command_parser()` recognizes a command token after leading CLI
options. A recognized command is parsed by `RootArgs`; all other invocations
are parsed by the legacy-compatible `Args` wrapper and routed to `run_protect`.
This preserves invocations such as:

```bash
stegoeggo image.png --level standard --profile legal-notice-stego
stegoeggo image.png --verify
```

The exact tokens `protect`, `inspect`, `verify`, `version`, and `update` are
therefore command names when used as the first positional token. A file or
directory with one of those names must be written as an unambiguous path such
as `./verify` or `-- ./verify`. The router skips values for known value-taking
options, so a value such as `--key version` is not mistaken for a command.
A token that is not valid UTF-8 can never name a command; the router skips it
and keeps scanning rather than abandoning the scan, so a non-UTF-8 option value
cannot demote a later `verify` into a legacy `protect` input.

## Protection arguments

`ProtectArgs` is shared by the explicit `protect` command and the implicit
root compatibility parser. Its help headings group the options into:

- Policy and evidence: `--rights-policy`, `--preset`, `--hidden-marker`,
  `--authentication`, and `--key`.
- Rights metadata: legal-notice fields and `--legal-claims`.
- Image output: `--output`, `--format`, JPEG quality, progressive encoding, and
  stego redundancy.
- Execution: seed, intensity, batch jobs, JSON, strict, verbose, and dry run.
- Compatibility (legacy): `--level`, `--profile`, `--dmi`, metadata controls,
  and AI/TDM shorthands.

The compatibility `--verify` option is hidden in generated protection help but
remains parseable. The top-level help is generated from `RootArgs`, so it lists
commands without dumping the legacy protection surface.

## Request normalization

All explicit and implicit protection modes (single-file, batch, dry-run, and
JSON) call:

```text
request::build_protection_request_with_explicit_options()
    -> ProtectionRequest
    -> process_request_bytes_with_warnings/report()
```

The builder translates legacy flags into the canonical request model; it does
not maintain a second processing pipeline.

Modern fields are `--rights-policy`, `--preset`, `--hidden-marker`, and
`--authentication`. Legacy policy sources are `--dmi`, `--no-ai-training`,
`--no-genai-training`, and `--tdm-reserved`. Legacy channel sources are
`--level` and `--profile`.

Explicit modern fields take precedence over translated legacy defaults.
A channel field is not a policy expression: `--hidden-marker`,
`--authentication`, and `--preset` never clear the resolved policy. When no
explicit policy source is present (`--rights-policy`, `--dmi`, or an AI/TDM
shorthand), the policy still comes from the legacy level default, so adding
stego to the bare default cannot silently drop the rights notice.
Contradictory explicit combinations return exit code 2. In particular, the
builder rejects:

- `--preset` with explicit `--level` or `--profile`;
- `--preset` with `--hidden-marker` or `--authentication`;
- explicit channel flags with explicit legacy channel flags;
- contradictory policy sources;
- `--metadata false` with legal metadata or metadata-injecting channels;
- HMAC without a key or with a disabled hidden marker;
- out-of-range numeric flags: `--stego-redundancy` outside `1..=10` and
  `--jpeg-quality` outside `1..=100` (values are never silently clamped).

Legacy defaults remain unchanged: `standard` plus `legal-notice` resolves to
rights metadata, a best-effort hidden marker, and
`ProhibitedAiMlTraining`. `authenticated-provenance` and `maximal` currently
expand to the same metadata + best-effort marker + HMAC channel set; both names
remain available through 0.x.

## Inspection and verification

`inspect` reads the image and prints the rights fields, detected policy/evidence
channels, hidden-marker status, authentication state, payload details, and
evidence strength. It normally exits 0 whenever the image can be inspected,
including an unprotected image. `--json` retains the compatibility verification
object with `schema_version: 1`.

`verify` uses the same `verify_legal_notice()` canonical-facts projection as
`inspect`, but is assertion-oriented. It exits 3 when a marker is present but
integrity/authentication verification fails, or when no protection evidence is
found. A valid metadata-only notice satisfies the assertion even without a
hidden marker. Runtime/I/O errors use exit 1, invalid configuration uses exit 2,
and unexpected failures use exit 5. JSON output is emitted before the non-zero
verification result, with `status: "failed"`.

The compatibility root `--verify` path is verify-only: it inspects the file it is
given and never protects anything. It keeps its historical always-zero exit
behavior. Because it cannot write a file, combining it with `--output` is
rejected as a configuration error (exit 2) rather than attempted.

## Input and output handling

- A single input writes `{stem}_protected.{ext}` or the path supplied by
  `--output`.
- Multiple inputs or a directory use batch processing and a flat output
  directory; duplicate stems receive `_protected_N` suffixes.
- `--output` is read as a directory when the path has no extension or already
  exists as a directory, and as a file otherwise. A batch run requires a
  directory `--output` and rejects a file-valued one. Before writing,
  batch output paths are checked against all selected input identities. A collision
  returns a configuration error without writing batch outputs.
- Input format is detected from magic bytes. `--format` overrides it; otherwise
  the input format is preserved. Batch workers read their own input, so peak
  memory is bounded by the worker count rather than the total input size.
- `--dry-run` resolves and prints the protection plan without writing files.
  `--strict` is still evaluated on this path, so a plan carrying an
  error-severity warning exits non-zero exactly as it would when processing.
- `--json` on `protect` reports the existing execution schema. `--json` on
  `inspect`/`verify` reports the compatibility verification schema.
- `protect --json` on a batch run emits one document whose `files` array carries
  the per-input `input_path`, `status`, `output_path`, `error`, and `warnings`;
  the per-file path lines are not printed on stdout.

## Exit codes

| Code | Constant | Meaning |
|---|---|---|
| 0 | `EXIT_OK` | Operation succeeded; inspection can report no protection |
| 1 | `EXIT_ERROR` | I/O, image decode/encode, or general runtime error |
| 2 | `EXIT_CONFIG` | Invalid invocation or configuration |
| 3 | `EXIT_INTEGRITY` | `verify` assertion or payload/authentication failure |
| 4 | — | `verify-manifest`: verified but untrusted |
| 5 | `EXIT_INTERNAL` | Unexpected/internal failure |

## Modules and dependencies

| File | Responsibility |
|---|---|
| `args.rs` | Root/command clap structures and value enums |
| `request.rs` | Canonical request construction, precedence validation, legal metadata, warnings |
| `protect.rs` | Single/batch processing, output paths, atomic writes |
| `verify.rs` | Inspection and verification rendering, JSON compatibility output |
| `output.rs` | Human/JSON types and exit-code mapping |
| `keys.rs` | Hex, `@file`, stdin, and `STEGOEGGO_KEY` resolution |
| `manifest.rs` | `signatures`-gated detached-manifest operations |
| `update.rs` | Stable version lookup, release asset verification, Cargo fallback, and self-replacement |
| `main.rs` | Parser selection, command dispatch, and orchestration |

Production dependencies are clap 4, the `stegoeggo` library, rayon for
error-tolerant CLI batches, hex, serde/serde_json, sha2, self-replace,
tempfile, zeroize for CLI-held key material, and
eggup-acquisition/eggup-eggfetch over eggfetch-core for the
embedded updater transport. The updater calls the synchronous Eggup
acquisition seam directly from synchronous CLI code; `tokio` remains only as
a CLI dev-dependency for the retained test-only direct-`eggfetch_core`
policy harness. The CLI does
not enable the library's `parallel`, `iscc`, or `conformance` features. The
package's default feature is `signatures`, which adds the detached-manifest
commands to Cargo-installed and prebuilt binaries. Release asset names,
checksum handling, and installer fallback rules are documented in
[`docs/installation.md`](../docs/installation.md) and
[`RELEASING.md`](../RELEASING.md); they are not part of the image-processing
command router.

## JSON projection

Protect, inspect, and verify preserve schema version 1 compatibility fields.
Verbose progress goes to stderr in JSON mode. Protection dry runs return a
`plans` array, while runtime errors are reported as a JSON error document.
Inspection adds notice presence, policy values and conflicts, rights details,
and authentication state from the existing notice projection. Missing values
are null. The status is the command result, not proof of ownership.

## Bounded file ingestion

Protection, inspection, verification and detached-manifest verification read image
files through a bounded reader using the operation resource limit. Manifest JSON
reads use the separate detached-manifest byte limit. The reader consumes at most
one byte beyond the limit before returning an error. The image bound does not
represent a limit on decoded memory or aggregate worker memory. Key files and
updater artifacts follow their own contracts.
