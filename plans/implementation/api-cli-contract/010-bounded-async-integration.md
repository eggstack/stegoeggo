# Api Cli Contract Milestone 010 — Bounded Async Consumer Integration

Status: closed; implementation and candidate CI verified (see closure record)
Repository baseline: `a0c349707aacbad291e523f6b565a65b068df8e6`
Source roadmap: `plans/subsystems/api-cli-contract-roadmap.md#7-milestones`
Long-term requirements: `plans/000-long-term-specification.md#2-canonical-api-invariants`; `plans/000-long-term-specification.md#3-execution-invariants`
Applicable ADRs: `plans/adrs/ADR-0001-canonical-protection-request.md`; `plans/adrs/ADR-0003-byte-vs-pixel-paths.md`
Primary class: capability

Implementation is integrated. The example, admission tests, cancellation behavior,
and candidate-specific workflow evidence are recorded in the closure record.

## 1. Objective

Provide a compiling and tested service-integration recipe that bounds admitted image
work before buffering or spawning it, and explains cancellation accurately. Addresses
review finding 6 (medium priority for server users).


## 2. Why this milestone is ready

No hard dependencies. `architecture/pipeline.md` explicitly assigns concurrency,
request bodies and cancellation to the consuming proxy. Preserve that decision:
this milestone supplies a consumer example and guidance, not a global executor or
new public async API. Findings do not establish a library contract violation.


## 3. Current implementation evidence

`src/async_api.rs` owns a Vec/request and delegates each call through spawn_blocking;
parallel wrappers submit a whole Rayon batch. Dropping the awaiter cannot stop an
already-running blocking closure. Existing per-image ResourceLimits do not bound
aggregate service memory or queued admission. docs/rust-api.md and async module docs
are the natural consumer entry points.


## 4. Invariants that must not regress

Keep current async signatures and sync delegation, output order, runtime errors and
feature gates. Service control remains consumer-owned. No global semaphore, hidden
thread pool, change to canonical policy, or promise of preempting image processing.


## 5. Scope (in / explicitly out)

In: a feature-gated compilable example with concurrency and bounded body ingestion,
load/cancellation tests of its admission mechanics, and guide updates. Out: an HTTP
framework/server, production executor type, global limits, arbitrary Tokio timeouts
as CPU cancellation, or batch memory guarantees from a single permit.


## 6. Required production changes

No library production behavior changes. Add a consumer example that acquires an owned
permit using try-acquire before reading an image; reject overload without retaining
an unbounded queue of full image bodies. Read at most max_input_bytes+1, then move the
permit into the same spawn_blocking closure that executes the canonical synchronous
byte API. Keep it until real completion even if the caller stops awaiting. Do not
wrap an existing async wrapper with a permit that is dropped when its future is
cancelled. Document a streaming/limited outer admission design for HTTP consumers.
Use Tokio sync support only as an example/dev dependency feature where feasible.


## 7. Ordered work packages (intent, changes, acceptance evidence)

1. Specify overload and ownership behavior in the guide and example; compile with
   only the features the example declares.
2. Add deterministic admission tests using synchronization barriers: saturation
   rejects before reading, cancellation does not release active capacity, and
   completed/failed work returns capacity. Exercise a real small image consumer path.
3. Document fixed-size input limits versus decoded-memory/CPU bounds, caller timeouts,
   shutdown waits, and separate batch admission needs; run targeted/full checks.


## 8. Failure, cancellation, restart, contention semantics

Reject a saturated service promptly; do not queue full buffers. Input read failure
releases an unsubmitted permit. Once submitted, a worker owns capacity until its
closure exits, including if its JoinHandle is dropped. Panic unwinding can release
RAII state, but panic=abort terminates the process; promise no recovery there. Runtime
shutdown may wait for blocking work; timeout does not stop it. Restart has no durable
queue. Do not detach unbounded new work on retry.


## 9. Compatibility and migration

Existing wrappers remain usable and experimental under their current feature gates.
The documented recipe recommends direct sync execution inside the consumer's own
blocking closure for correct permit lifetime. No change to byte-versus-pixel behavior
or public dependency requirements outside optional example/dev support.


## 10. Required tests

Test max-active count, immediate rejection before input read, oversized input,
worker failure/release, dropped waiter with a still-running worker, no permit leak,
and real canonical protection with deterministic seed/timestamp. Use barriers/channels,
not timing-sensitive sleeps. Do not claim a single batch permit bounds Rayon memory;
explain or exclude batches explicitly.


## 11. Required verification commands

```bash
cargo test -p stegoeggo --no-default-features --features async --test async_integration
cargo test -p stegoeggo --no-default-features --features async --example bounded_async_integration
cargo check -p stegoeggo --no-default-features --features async --example bounded_async_integration
./scripts/check.sh
```
The example target is created by implementation; record actual target names at closure.


## 12. Documentation updates

Update `docs/rust-api.md` and async module usage guidance; add
`examples/bounded_async_integration.rs` with a required-features declaration.
Update `architecture/async-api.md` after loading its review skill; keep the existing
consumer-ownership statement. Closure: `plans/closure/api-cli-contract/010-status.md`.


## 13. Acceptance criteria (externally observable)

A consumer can compile and run the recipe, observe saturation rejection before
buffering, and verify capacity stays occupied after waiter cancellation until actual
worker completion. Documentation states what body, memory and cancellation limits do
and do not guarantee; existing wrappers behave identically.


## 14. Stop conditions (report rather than improvise)

Stop if a new public executor, changed wrapper cancellation contract, production
Tokio sync feature, or global scheduler is needed; record a proposed ADR before that
scope. A permit dropped with the awaiter is not an acceptable implementation.


## 15. Closure evidence required

Record example compile/run evidence, deterministic ownership/admission test results,
feature/dependency diff, observed cancellation behavior, commands and candidate SHA.
Explicitly distinguish consumer mitigation from a new library guarantee.


## 16. Handoff notes

The source review's semaphore suggestion needs worker-lifetime ownership to be safe.
Read architecture/pipeline.md's reverse-proxy boundary and architecture/async-api.md.
This plan intentionally preserves that established ownership decision.
