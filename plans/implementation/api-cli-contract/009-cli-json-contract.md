# Api Cli Contract Milestone 009 — CLI JSON Stream and Inspection Contract

Status: closed; implementation and candidate CI verified (see closure record)
Repository baseline: `a0c349707aacbad291e523f6b565a65b068df8e6`
Source roadmap: `plans/subsystems/api-cli-contract-roadmap.md#7-milestones`
Long-term requirements: `plans/000-long-term-specification.md#4-cli-invariants`; `plans/002-long-term-roadmap.md#phase-3--apicli-consolidation`
Applicable ADRs: `plans/adrs/ADR-0001-canonical-protection-request.md`; `plans/adrs/ADR-0003-byte-vs-pixel-paths.md`
Primary class: capability

Implementation is integrated. The closure record contains stream-contract,
compatibility and failure-path evidence, including candidate-specific CI.

## 1. Objective

Make successful JSON-mode output parseable as a single JSON document and expose the
rights facts available to human-readable inspection. Covers review findings 3 and 4
(medium priority) as one bounded output-contract milestone.


## 2. Why this milestone is ready

No hard dependencies; M007/M008 edits should land first when sharing CLI files.
`STABILITY.md` permits additive fields but forbids removing/renaming existing JSON
fields within the same major version. No breaking schema revision is necessary.


## 3. Current implementation evidence

`main.rs` prints verbose headings/configuration to stdout before its JSON response.
`args.rs` permits `--json --verbose`; dry-run also prints human-readable plans.
`output::JsonVerifyOutput` includes holder/URL/constraints and marker/evidence strings
but omits policy values, notice presence and conflicts exposed in `verify.rs` text.
Current JSON schema_version is 1 and inspection JSON is a compatibility projection.


## 4. Invariants that must not regress

Preserve every existing JSON field name/type/value meaning and schema_version=1.
Keep text output unchanged outside JSON mode; do not change canonical verification,
rights-policy interpretation, key handling, exit codes, or legacy verify semantics.
`Allowed` and `Unspecified` are not prohibition claims, even when has_notice is true.


## 5. Scope (in / explicitly out)

In: protect/inspect/verify/legacy verify JSON stream hygiene, compatible inspection
fields, and explicit handling of dry-run plus JSON. Out: replacing all command schemas,
changing sign/update output, new verification algorithms, or a public library schema
redesign. Preserve existing sign/verify-manifest JSON and stdout behavior.


## 6. Required production changes

Send protect progress/configuration to stderr in JSON mode; centralize command-level
JSON emission so runtime failures after argument parsing also produce a structured
error document. Parser/help errors keep clap's contract. For --dry-run --json emit one
schema-v1 document with an additive plan field (array for batches), not prose.
Extend inspection JSON additively with has_notice, observed DMI/canonical/legacy DMI,
dmi_conflict, TDM reservation, the other displayed rights fields, and authenticated.
Use explicit stable wire labels and null for absent values; do not derive policy by
inference. Reuse the existing notice facts, without running verification twice.


## 7. Ordered work packages (intent, changes, acceptance evidence)

1. Add failing subprocess tests parsing stdout for JSON/verbose, single/batch and
   dry-run combinations; capture existing field/value compatibility fixtures.
2. Fix stream routing and define the additive dry-run/error envelopes. Confirm
   unchanged non-JSON output and exit behavior.
3. Add inspection fields with explicit serializers; test policy presence, allowed,
   unspecified, absence and canonical/legacy conflict without parsing text output.
4. Exercise failure/partial batch paths, document the schema, run required checks.


## 8. Failure, cancellation, restart, contention semantics

Emit one document per invocation after parsing, including runtime I/O/config failures
and partial batches, with the existing nonzero exit status. Diagnostics belong on
stderr. Do not print a success document and then append a second error document when
strict mode fails. Broken-pipe errors must not trigger recursive JSON emission.
Dry-run remains read-only; no protected files are written.


## 9. Compatibility and migration

Keep --json schema v1 and its compatibility fields. All additions are optional or
nullable as appropriate. The current status field continues to describe command
success; explicit new notice/policy fields distinguish absence from a readable image.
Legacy --verify still exits 0 for missing evidence as documented.


## 10. Required tests

Extend `cli_output_contracts.rs` with valid-JSON assertions for verbose/nonverbose,
single/batch, dry-run, strict rejection, missing file, malformed image and partial
failure. Assert no prose prefix/suffix and one JSON value. Test inspect/verify policy
matrix and field presence/type compatibility, missing versus explicit unspecified,
legacy/canonical conflict, and authenticated boolean from existing known fixtures.
Keep existing detached verification contracts green.


## 11. Required verification commands

```bash
cargo test -p stegoeggo-cli --test cli_output_contracts
cargo test -p stegoeggo-cli --test cli
cargo test -p stegoeggo-cli --test cli_detached_verification
./scripts/check.sh
```


## 12. Documentation updates

Add field/null/status/dry-run/error examples in `docs/cli-usage.md`; update
`architecture/cli.md` after its review skill is loaded. Preserve STABILITY.md's
compatibility promise. Closure: `plans/closure/api-cli-contract/009-status.md`.


## 13. Acceptance criteria (externally observable)

A JSON parser consumes the entire stdout for supported combinations and runtime
failures; old consumers retain their fields. Integrations can read observed policies,
conflicts and notice presence without parsing human-readable output. Dry-run writes
no protected files; existing exit codes and text mode remain consistent.


## 14. Stop conditions (report rather than improvise)

Stop if exposing a fact requires new verification passes/semantics, removing or
retyping old JSON fields, or a schema-version replacement. Do not suppress real
verification diagnostics to manufacture success. Report any unavoidable schema
ambiguity before extending scope.


## 15. Closure evidence required

Record before/after stdout captures, schema compatibility fixtures, route/flag/error
matrix, field mapping and null semantics, exact commands/results, and candidate SHA.
The closure must identify both original findings, not close only the verbose bug.


## 16. Handoff notes

Keep the fix in the CLI projection. Reuse canonical facts and preserve the library's
verification model; no cryptographic or marker algorithm work is part of this plan.
