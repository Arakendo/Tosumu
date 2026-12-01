# MVP+10 Multiple Readers And Coordination

| Field | Value |
| --- | --- |
| Status | Shared KV snapshot contract implemented; broader milestone active |
| Opened | 2026-08-27 |
| Last updated | 2026-09-02 |
| Owner | Tosumu maintainers |
| Target | MVP+10 core storage and embedded provider coordination |
| Related ADRs | ADR-0001, ADR-0002, ADR-0004, ADR-0005, ADR-0006, ADR-0007 |
| Related reviews | AR-0009, AR-0011, AR-0012 |
| Related CRs | None |
| Depends on | MVP+9 baseline, authenticated pager, WAL recovery, provider boundary |

## Status

The pre-MVP+10 executable baseline and ADR-0004 writer admission are complete.
ADR-0005's format-v3 generation, finite registry, reader-pinned WAL residence,
and generation-selecting B+ tree reads are exposed through ADR-0006's supported
`SharedKvStore`, `KvReadTransaction`, atomic write callback, and bounded
diagnostics. The richer generic `Database`/`Session` and execution-policy model
remains future work; AR-0009 is accepted for the evidenced minimum contract.

## Purpose

Establish and then deliberately evolve Tosumu's single-writer/multiple-reader
behavior without letting threads, locks, or waiting mechanisms accidentally
define storage visibility. MVP+10 must make writer exclusion, reader snapshot
meaning, and checkpoint safety explicit and inspectable.

## Trigger And Evidence

- The SDD describes a future shared database handle, committed-LSN snapshots,
  one writer, reader-pinned WAL frames, and checkpoint diagnostics.
- Current consumers hold independent `KvStore`/`PageStore` instances rather
  than sessions over one shared engine owner.
- Existing recovery tests establish single-handle durability but do not prove
  concurrent snapshot isolation.
- `tests/mvp10_baseline.rs` demonstrates current handle, visibility, and writer
  admission behavior without treating it as a guarantee.
- AR-0009 requires a focused executable baseline before implementation begins.

## Current State

### Ownership Graph

```text
independent KvStore / PageStore handle
    -> independent BTree
        -> independent Pager
            -> one File and optional WalWriter per handle

writable Pager open
    -> acquires and retains <database>.writer.lock
    -> checkpoints an existing WAL under that guard
    -> opens its own WalWriter

read-only Pager open
    -> opens the main file read-only
    -> overlays committed WAL frames in that handle's memory
    -> does not register or pin a reader
```

- `SharedKvStore` is a cloneable `Send + Sync` owner. Its
  `KvReadTransaction` is `Send + !Sync`, while its borrowed
  `KvWriteTransaction` is `!Send + !Sync`.
- Multiple read-only handles can open simultaneously.
- An existing read-only handle observes main-file changes after a writer
  commits. It is a live view, not an LSN-pinned snapshot.
- A read-only handle opened during an uncommitted transaction observes the
  pre-transaction main-file state; after commit, that same handle can observe
  the newly flushed state.
- One writable handle is admitted at a time across cooperating processes by a
  persistent advisory sidecar lock. A second writable open fails immediately
  with structured `FILE_OPEN_BUSY` details.
- Transaction exclusion is local to one mutable pager instance. Transaction
  IDs and WAL next-LSN state are also initialized per handle.
- Protector edits and public recovery/checkpoint operations participate in the
  same gate. Direct raw `WalWriter` mutation remains outside the coordination
  contract as documented by ADR-0004.
- Independent public handles do not join the shared reader registry or expose
  a committed-generation snapshot, checkpoint pin, cancellation token, busy
  timeout, coordinated shutdown operation, or long-lived-reader diagnostic.
  Dropping an independent handle remains their only lifecycle mechanism.
- The public `SharedKvStore` wraps the private storage owner: snapshot capture
  and commits serialize through one mutex, while a non-cloneable read
  transaction retains its generation pin and locks only for each logical point
  or range read. `KvConnectionInfo` reports active and maximum pins, oldest
  generation, retained WAL bytes and frame versions, both generation horizons,
  and whether readers block checkpointing.

These are observations of the 2026-08-27 implementation. The writer gate is an
accepted cooperative admission guarantee; the reader observations are not
snapshot-isolation, freshness, fairness, or broader concurrency guarantees.

## Goals

- Define one core-owned committed visibility model for readers.
- Enforce at most one admitted writer with typed, bounded contention behavior.
- Prevent checkpoint/truncation from invalidating active reader snapshots.
- Expose bounded diagnostics for active readers, writer contention, and
  checkpoint blocking.
- Retain synchronous and fail-fast operation as valid host policy choices.

## Non-Goals

- SQL transaction meaning, query scheduling, or consumer request policy.
- A general executor, async runtime, background worker, or unbounded queue.
- Secondary indexes, `VACUUM`, logical SQL scans, replication, or networking.
- Treating current live-view behavior as snapshot isolation.
- Changing the on-disk or WAL format without a separate accepted decision and
  migration behavior.

## Ownership And Dependency Boundary

Core owns committed visibility, snapshot validity, writer serialization,
checkpoint safety, and typed busy outcomes. Pager and WAL retain physical page,
record, recovery, and publication mechanics. Hosts choose whether and how to
wait, cancel, schedule, or move work across threads.

```text
consumer transaction scope and scheduling
    -> provider/session composition
        -> core visibility and coordination contracts
            -> pager, WAL, recovery, and physical format
```

No SQL or consumer meaning may flow into `tosumu-core`, and platform primitives
must not become the definition of commit visibility.

## Public Contract Impact

Slice 0 changed no public or format contract. Slice 1 reuses the public
`FileBusy`/`FILE_OPEN_BUSY` vocabulary and adds the persistent writer-sidecar
operational contract accepted by ADR-0004; it changes no authenticated page or
WAL bytes. ADR-0006 adds the supported provider-neutral `SharedKvStore`,
`KvReadTransaction`, `KvWriteTransaction`, and `KvConnectionInfo` API without
changing page or WAL bytes. Generic sessions, busy policies, and richer
checkpoint policy remain deferred.

## Implementation Slices

### Slice 4: Versioned Reads And Conditional Writes

- [x] Distinguish durable database generations from nonexistent per-key
      revisions and unrelated physical page versions.
- [x] Decide version-token identity, cross-database rejection, and conservative
      conflicts under AR-0012 and ADR-0007.
- [x] Treat unmet preconditions as typed outcomes rather than new errors.
- [x] Add atomic versioned read, put-if-absent, value compare-and-set, and
      generation-checked put operations to `SharedKvStore`.
- [x] Exercise the supported surface from core and the separate SQL crate.

Exit state: callers can avoid open-coded optimistic-concurrency races without a
format change or a false per-key revision claim.

### Slice 0: Executable Baseline And Boundary Confirmation

- [x] Read the normative transaction design, ADR-0001, ADR-0002, and AR-0009.
- [x] Record the current handle and ownership graph.
- [x] Add focused observations for simultaneous readers, commit visibility,
      writable-handle admission, and `Send + Sync` intent.
- [x] Record absent LSN, cancellation, timeout, shutdown, checkpoint-pinning,
      and long-lived-reader behavior.
- [x] Confirm that the baseline changes no public API or on-disk bytes.

Exit state: current behavior is reproducible and observation is separated from
the target guarantees.

### Slice 1: First Coordination Contract

- [x] Use the baseline to choose the smallest candidate ownership boundary: a
      pager-lifetime writer guard plus short-lived guarded maintenance paths.
- [x] Audit the preferred persistent writer-sidecar mechanism and its sync-only
      locking dependency under AR-0009 and AR-0010.
- [x] Specify fail-fast writer admission and typed contention without adding an
      unbounded queue.
- [x] Decide whether coordination is process-local, cross-process, or explicitly
      staged, and diagnose unsupported scope.
- [x] Update AR-0009 and create an ADR because the sidecar and busy behavior are
      a durable operational contract.
- [x] Exercise the contract through the provider and one independent caller.

Exit state: one writer can be admitted or rejected deterministically, without
claiming snapshot isolation.

### Slice 2: Committed-LSN Reader Snapshots

- [x] Trace current LSN assignment, page-zero checkpoint state, main-file
      publication, WAL truncation, direct writes, and read-only overlay behavior.
- [x] Define a monotonic committed generation across checkpoint and reopen.
- [x] Route explicit transactions and ordinary writes through one atomic
      publication path.
- [x] Decide main-file/WAL version residence, page selection, crash ordering,
      and format/migration impact.
- [x] Decide whether snapshots are scoped to one shared database owner or join
      a cross-process reader protocol.
- [x] Define the committed-LSN source of truth and reader capture point.
- [x] Retain versions needed by the oldest active reader.
- [x] Prove at the authenticated-page boundary that a pinned read does not
      observe commits newer than its snapshot, then expose the logical B+ tree
      behavior only through the admitted shared KV API.
- [x] Bound and diagnose long-lived-reader WAL pressure.
- [x] Stop for a format decision if retained versions require new WAL or page
      representation.

Exit state: snapshot visibility and lifetime are executable supported KV
contracts; physical storage ownership remains private.

### Slice 3: Checkpoint Coordination And Diagnostics

- [x] Define passive and blocking checkpoint behavior around active readers.
      Reader release performs no hidden work; the next zero-reader commit runs
      the admitted full checkpoint.
- [x] Report frames retained, oldest reader LSN, and the blocking owner without
      leaking host or consumer meaning.
- [x] Add crash, cancellation, timeout, shutdown, and cross-handle contention
      evidence appropriate to the admitted mechanisms. Existing pager crash
      tests cover committed-WAL recovery ordering; a last-reader lifecycle
      fixture retains the writer gate and recovers retained WAL on reopen. No
      blocking operation is admitted, so cancellation and timeout remain
      explicitly unsupported.
- [x] Reconcile the SDD, AR-0009, public docs, and compatibility claims.

Exit state: writer, reader, and checkpoint lifecycles compose without hidden
waiting or stale-frame truncation.

## Validation Matrix

| Concern | Evidence | Command Or Artifact | Required Result |
| --- | --- | --- | --- |
| Current behavior | MVP+10 baseline integration tests | `cargo test -p tosumu-core --test mvp10_baseline` | Pass |
| Supported KV caller | External-style integration test | `cargo test -p tosumu-core --test shared_kv_store` | Pass |
| SQL-layer caller | SQL row-codec integration | `cargo test -p tosumu-sql --test shared_kv_store` | Pass |
| Recovery | Existing pager/WAL recovery suites | `cargo test -p tosumu-core wal` | Pass |
| Provider boundary | External consumer suite | `cargo test -p tosumu-core --test provider_boundary` | Pass |
| Static quality | Workspace formatting and Clippy | Standard workspace commands | Pass |
| Documentation | Strict MkDocs build | `mkdocs build --strict` | Pass |

## Failure And Diagnostic Semantics

ADR-0004 admits `FILE_OPEN_BUSY` for non-blocking writer-gate contention. Its
structured path names the `.writer.lock` sidecar and its operation is
`acquiring database writer gate`. Snapshot exhaustion reports structured
`SNAPSHOT_LIMIT_REACHED`; retained-WAL pressure reports
`WAL_RETENTION_LIMIT_REACHED`. Waiting, timeout, and cancellation remain
unsupported rather than being implied by the synchronous mutex.

## Compatibility And Migration

Slice 1 added the persistent `.writer.lock` operational artifact and changed a
second cooperating writable open from admission to structured busy rejection.
ADR-0005 introduced format 3 and its documented format-2 refusal; ADR-0006 adds
only Rust API shape and changes no page or WAL bytes. Further retained-version
or committed-generation representation changes require explicit compatibility
and migration treatment before implementation.

## Security And Trust

Reader snapshots must remain inside the authenticated pager trust boundary.
Coordination must not expose plaintext pages, key material, raw WAL frames, or
stronger freshness claims. A committed LSN is local visibility evidence, not an
external anti-rollback or witness guarantee.

## Performance And Resource Bounds

Baseline tests establish behavior, not throughput. Writer admission is
fail-fast, reader registration and retained WAL growth have finite limits, and
long-lived readers produce observable pressure. Representative concurrency and
checkpoint-cost measurements remain open.

## Risks And Mitigations

| Risk | Impact | Mitigation Or Evidence |
| --- | --- | --- |
| Mechanism defines semantics | Platform-specific behavior becomes contract | Specify visibility before selecting locks or runtimes |
| Two writers mutate one WAL | Lost updates or corrupt recovery ordering | First implementation slice admits or rejects one writer |
| Live read mislabeled snapshot | Repeat reads observe different commits | Baseline test names current live-view behavior explicitly |
| Reader pins grow without bound | Disk/resource exhaustion | Finite registration/WAL limits, typed rejection, and bounded diagnostics |
| Premature format work | Unmigratable compatibility boundary | Stop at AR/ADR gate before changing WAL or page bytes |

## Completion Criteria

- [x] One-writer admission and reader snapshot visibility are explicit and
      executable.
- [x] Checkpoint safety accounts for every active reader.
- [x] Busy, timeout, cancellation, and unsupported behavior are typed and
      bounded.
- [x] Public, format, recovery, security, and documentation claims agree.
- [x] Full workspace validation and applicable crash evidence pass.

## Parking Or Reopening Criteria

Park before semantic implementation if AR-0009 cannot choose a visibility or
ownership boundary without consumer evidence. Reopen for a consumer requiring
concurrent reads, a demonstrated writer race, unacceptable WAL growth, or a
format/recovery design that can retain committed versions safely.

## Progress Log

### 2026-08-27

- Recorded the current ownership and lifecycle graph.
- Added focused executable observations for handle concurrency, pre/post-commit
  visibility, writable admission, and `Send + Sync`.
- Validation passed formatting, strict workspace Clippy, all five focused
  baseline tests, and `mkdocs build --strict`; Rust reported only the known
  incremental-cache hard-link fallback warning.
- Kept all target snapshot and checkpoint semantics provisional under AR-0009.
- Reviewed mechanism constraints: standard file locking would raise the Rust
  1.75 MSRV, a database-file exclusive lock would reject readers, and a
  process-local registry would not coordinate other processes.
- Retained a persistent advisory writer-lock sidecar as the preferred first
  candidate, pending mutation-path inventory and sync-only dependency review.
- Inventoried normal pager writes, protector edits, recovery/checkpoint,
  direct public WAL mutation, and backup/export paths. Direct `WalWriter`
  mutation remains an unresolved coordination bypass.
- Retained the exact `fs4` 1.1.0 sync-only native closure and found that an
  unconditional dependency breaks `wasm32-unknown-unknown`; any admitted
  dependency must be target-specific to Unix/Windows with an explicit
  unsupported non-native writer path.
- At that checkpoint, implementation remained gated on scoping the bypass and
  completing the transitive dependency review.
- Closed admission prerequisites in ADR-0004: exact sidecar lifecycle, guarded
  database/maintenance paths, raw-WAL unsupported concurrency scope,
  `FILE_OPEN_BUSY` details, and bounded dependency admission are now explicit.
- Implemented ADR-0004 with a native-only exact `fs4` dependency, a retained
  pager-lifetime guard, and guarded protector, recovery, checkpoint, and
  portable-export staging paths.
- Updated the executable baseline so the only reader/writer semantic change is
  rejection of the second cooperating writer; existing live-reader behavior is
  unchanged.
- Exercised structured busy reporting through the public `KvStore` provider
  boundary and exercised independent maintenance participation through public
  checkpoint/protector calls.
- Validation passed focused writer-gate and provider tests, all 207 active core
  library tests, strict workspace Clippy, the full workspace all-targets suite,
  formatting, and `mkdocs build --strict`. The native-only locking dependency
  is absent from the WASM dependency graph; a direct core WASM check remains
  blocked earlier by the pre-existing unconditional `getrandom` configuration.
- Slice 1 is complete. Slice 2 remains gated on an admitted committed-LSN
  snapshot and version-retention design under AR-0009.
- Traced the Slice 2 storage prerequisites. Current LSNs reset with WAL
  truncation, page zero does not advance its checkpoint LSN, successful commits
  discard old frames, ordinary writes may bypass WAL, and read-only handles mix
  open-time metadata with live page reads. AR-0009 Cycle 5 therefore blocks
  snapshot implementation until publication, version residence, reader scope,
  and format impact are explicit.
- Reopened AR-0006 with the first concrete incompatible-format pressure. A v2
  writer would not preserve snapshot WAL history even though the checkpoint-LSN
  field already exists, so a snapshot format must exclude old writers and
  choose between a clean pre-stability break and an explicit offline logical
  rewrite; automatic migration on open remains rejected.
- Opened AR-0011 with a concrete preferred candidate: the durable `Commit`
  record LSN is the atomic generation; the main file represents the page-zero
  checkpoint horizon; newer committed page versions remain in WAL; snapshots
  select the newest owning commit no later than their captured generation; and
  one shared database owner retains the writer gate plus a process-local reader
  registry. Crash ordering, WAL epoch metadata, raw-WAL scope, finite retention
  limits, and v3 migration behavior remain required evidence before an ADR.
- Replaced duplicate recovery/read-overlay committed-ID classification with one
  private sequential transaction analyzer. Reusing a previously committed
  transaction ID no longer makes an incomplete later sequence appear committed;
  focused framing tests, all 211 active core tests, and strict workspace Clippy
  pass without changing snapshot, format, or public API behavior.
- Preferred page-zero checkpoint state over a duplicate WAL header as the sole
  monotonic-LSN epoch authority. Future database-owned WAL mutation is seeded
  from that checkpoint plus validated retained records; raw `WalWriter`
  mutation is reduced to an internal or explicit physical-fixture boundary and
  does not participate in the format-v3 database contract.
- Quantified retained-WAL pressure: one 64 MiB value requires at least 16,636
  overflow frames and 68,690,094 WAL bytes before leaf/header metadata. The
  existing per-value cap cannot bound a transaction because a closure may write
  arbitrarily many values, and rollback does not reclaim its appended WAL tail.
  Hard retention limits are therefore gated on transaction budgeting and safe
  tail reclamation; a pre-begin watermark alone is only pressure telemetry.
- Confirmed the Slice 2 crash ordering: WAL remains authoritative until data
  pages plus authenticated page zero at T are synced; afterward main is the
  base at T and persistent-sidecar truncation may be retried safely. Reopening
  an empty WAL seeds `T + 1`; surviving obsolete bytes cannot publish a new
  generation. Format-v3 crash fixtures remain required before implementation
  claims the behavior.
- Preferred a clean format-v3 pre-stability break. Snapshot-capable ordinary
  open accepts only its explicit supported interval and refuses v2 before WAL
  recovery; the current direction-specific `NewerFormat` failure must be
  generalized for older unsupported files. Any future v2 preservation path is
  an offline logical rewrite to a separate verified destination, admitted only
  when non-regenerable data supplies evidence for it.
- Preferred commit-time WAL staging from the pager's existing final dirty-frame
  map. Ordinary closure rollback then appends nothing, repeated page rewrites
  consume one final frame, and an exact transaction byte budget can be checked
  before append. Commit append/sync ambiguity poisons the handle for validated
  reopen rather than silently truncating a possibly complete commit.
- Implemented that staging prerequisite without changing format v2: rollback
  leaves no WAL tail, commit logs one final frame per dirty page in page order,
  and recovery still publishes the final value. Commit-path I/O ambiguity now
  structurally poisons both reads and writes until reopen. Focused tests, all
  212 active core library tests, the nine-test MVP+10 baseline, and strict
  workspace Clippy pass.
- Added executable transaction-pressure evidence. Exact framing is 25 bytes for
  `Begin`/`Commit` and 4,129 bytes per page write; replacing one existing 64 MiB
  value measures 33,274 final page frames and 137,388,396 WAL bytes (131.02
  MiB), so 128 MiB is invalid. AR-0011 now prefers initial private limits of
  160 MiB per transaction, 512 MiB retained committed WAL, and 64 registered
  snapshots, all rejected before append/registration when exceeded.
- Promoted AR-0011's accepted mechanism to ADR-0005. Format-v3 committed
  generation, retained-WAL page selection, process-local snapshot ownership,
  zero-reader full checkpointing, finite private defaults, explicit v2 refusal,
  and raw-WAL exclusion are now binding architecture. Public session type names
  remain provisional pending the private implementation and independent caller.
- Added the first private ADR-0005 storage primitive: `CommittedWalIndex`
  retains page versions by owning commit LSN above a checkpoint horizon and
  selects the newest version visible to a requested generation. The existing
  read-only WAL overlay now consumes that index for its latest view. Focused
  atomic-selection tests and the current live-view baseline pass without a
  format or public API change.
- Added strict database-WAL LSN validation. Recovery and read-only overlay now
  reject CRC-valid duplicate or decreasing record LSNs with the offending byte
  offset; the physical inspection reader remains observational. Focused order
  fixtures, committed-index tests, all nine MVP+10 baseline tests, and strict
  core Clippy pass.
- Routed writable pager WAL construction through the private database-seeded
  opener. Page-zero `wal_checkpoint_lsn + 1` supplies the minimum next LSN for
  an empty/obsolete sidecar, while a higher validated existing LSN is preserved.
  Raw public `WalWriter` remains epoch-local. Focused seed tests, the unchanged
  format-v2 LSN baseline, and strict core Clippy pass.
- Added the private bounded snapshot registry required by ADR-0005. Each
  registration pins one committed generation until its non-cloneable guard is
  dropped; diagnostics report active count, maximum count, and the oldest
  generation deterministically. The 65th default registration fails fast with
  structured `SNAPSHOT_LIMIT_REACHED`; WAL retention remains unchanged until
  the shared owner becomes its first production caller.
- Enforced ADR-0005's private 160 MiB final encoded-WAL transaction ceiling at
  commit. The pager counts exact `Begin`, unique final page frames, optional
  page zero, and `Commit` bytes with checked arithmetic before append. Rejected
  work rolls back in memory, leaves the WAL unchanged, and reports structured
  `TRANSACTION_WAL_TOO_LARGE`; a focused low-limit fixture proves the handle can
  immediately begin another transaction.
- Generalized physical-format admission from a one-sided "newer" check to an
  explicit inclusive interval shared by pager open and bounded byte inspection.
  Unsupported older and newer files now retain the stable
  `FORMAT_VERSION_UNSUPPORTED` code while reporting `found`, `supported_min`,
  and `supported_max`; this makes the later exact-v3 switch unambiguous.
- Enforced the private 512 MiB retained-WAL admission ceiling using checked
  `current WAL + staged transaction` arithmetic before append. Pressure reports
  `WAL_RETENTION_LIMIT_REACHED` with retained, transaction, and maximum byte
  counts and rolls the in-memory transaction back without touching the WAL.
  Its `Busy` status distinguishes reclaimable reader/checkpoint pressure from
  an intrinsically oversized transaction.
- Routed standalone B+ tree and provider `put`/`delete` through the same staged
  transaction boundary as explicit closures. A focused test proves an ordinary
  write consumes WAL LSNs before format-2's immediate checkpoint truncates the
  sidecar. Pager mutation primitives used by the tree are now crate-private, so
  external callers cannot bypass publication through raw page mutation.
- Activated physical format 3's durable generation in zero-reader full
  checkpoint mode. Every committed transaction predicts and records its actual
  `Commit` LSN in the WAL page-zero frame, authenticates that header, syncs WAL,
  checkpoints data plus page zero, and truncates while retaining `commit_lsn +
  1` as the next database-owned LSN. Successive commits advance across reopen;
  ordinary open now refuses format 2 before recovery or mutation.
- Made the pager the first production owner of the bounded snapshot registry.
  Any active generation pin suppresses main-file checkpoint and WAL truncation;
  the writer publishes the latest durable frames into a prepared in-memory
  view after WAL sync. The first later zero-reader commit checkpoints the
  complete retained latest-page set and truncates the WAL. A focused test
  proves retained main/WAL state, latest-view reads, read-only WAL overlay, and
  the later full checkpoint without claiming generation-selecting reads yet.
- Replaced the latest-only retained-frame map with a prepared committed-version
  index whose immutable frames are shared across pre-publication clones. The
  private pinned read path selects the newest authenticated frame no newer than
  its pin and validates page numbers against page zero at that same generation.
  Two pins now prove checkpoint, intermediate, and latest page views remain
  distinct across successive commits, including rejection of a page allocated
  after both snapshots.
- Added the first logical caller of the pinned pager view. Current and pinned
  B+ tree point lookups share one read-source-parameterized traversal and one
  overflow-chain decoder. A focused fixture proves an older lookup survives a
  later overflow replacement, reclamation writes, 500 subsequent commits, and
  a root split while excluding a key inserted after capture. The private pin is
  still not a public read-transaction or shared-session contract.
- Extended that single logical-read pipeline to ordered range scans. A pinned
  multi-leaf scan now reproduces its exact 200-row captured range after one
  later transaction deletes, overwrites, and appends across the tree, including
  an overflow-backed value and changed leaf frames. Current scans observe the
  later state; no separate snapshot traversal or decoder was introduced.
- Added the private shared B+ tree owner and non-cloneable read transaction.
  Snapshot capture serializes with commits; point and range reads borrow the
  owner only per operation. Diagnostics report finite pins, oldest generation,
  retained WAL bytes/frame versions, checkpoint/latest horizons, and blocked
  state. Reader drop remains passive until the next zero-reader commit.
- Corrected the experimental transaction's auto traits to the normative SDD:
  the shared owner is `Send + Sync`, while the read transaction is `Send` but
  structurally not `Sync`. A last-reader fixture proves it retains the pager
  and writer gate, continues reading its generation, and releases both so
  writable reopen can recover the newer retained commit.
- Reconciled the SDD's target API status, public README/roadmap, file-format
  compatibility summary, security freshness limitation, main roadmap audit,
  and documentation index. The private mechanism is complete; public names,
  independent-caller evidence, and API admission remain under AR-0009.
- Added an opt-in `experimental-shared-readers` feature with no default effect.
  Its logical `SharedKvDatabase`, `ReadTransaction`, and `ConnectionInfo`
  prototype hides pager/B+ tree types and is explicitly outside compatibility
  promises. An integration test compiled as an external crate exercises shared
  writer progress, stable point/range reads, generation identity, diagnostics,
  and the required `Send`/`!Sync` transaction shape.
- Extended the experimental caller seam with passphrase create/open and one
  atomic write closure. A borrowed `!Send`/`!Sync` write transaction performs
  logical put/delete/staged-get operations under the shared owner lock. The
  external fixture proves multi-mutation commit, caller-error rollback without
  generation advance, an unchanged older snapshot, wrong-key rejection, and
  encrypted reopen durability.
- Added a separate `tosumu-sql` integration caller using real SQL row keys and
  row encoding. Its captured range decodes the old rows after a later atomic
  update/delete/insert commit, while latest reads decode the new state. This
  closes AR-0009's downstream-caller gate without coupling SQL semantics into
  `tosumu-core`.
- Closed write-callback reentrancy and panic ambiguity. Same-owner access
  through a captured clone or snapshot now fails before mutex acquisition and
  rolls back without advancing the generation. Callback panic publishes no WAL
  bytes, poisons the owner, and requires drop plus validated reopen, which
  preserves the prior committed state.
- Promoted the caller-proven seam under ADR-0006. `SharedKvStore`,
  `KvReadTransaction`, `KvWriteTransaction`, and `KvConnectionInfo` now live at
  the `tosumu-core` crate root; the experimental feature/module and SQL feature
  forwarding are removed. Default-feature core and SQL integration tests retain
  the accepted snapshot, write-lifecycle, encryption, and auto-trait evidence.
- Added ADR-0007's owner-scoped database-generation token, atomic versioned
  read, `put_if_absent`, value compare-and-set, and generation-checked put.
  Failed preconditions return `NotApplied` without advancing the generation;
  invalid or reopened-owner tokens fail before mutation. A two-thread fixture
  proves exactly one put-if-absent winner, and the SQL caller exercises real row
  bytes through both absence and generation conditions.

## References

- `docs-site/Specifications/Tosumu Software Design Document.md` §§7.4-7.8, 28.4
- `docs-site/ADR/ADR-0001-storage-engine-layer-boundaries.md`
- `docs-site/ADR/ADR-0002-authenticated-pager-trust-boundary.md`
- `docs-site/ADR/ADR-0004-cooperative-single-writer-admission.md`
- `docs-site/ADR/ADR-0005-committed-generation-and-retained-wal-snapshots.md`
- `docs-site/ADR/ADR-0006-shared-kv-store-and-snapshot-transactions.md`
- `docs-site/ADR/ADR-0007-database-generation-conditional-writes.md`
- `docs-git/Architectural Reviews/AR-0009-multiple-reader-execution-and-coordination.md`
- `docs-git/Architectural Reviews/AR-0011-committed-generation-and-version-residence.md`
- `docs-git/Architectural Reviews/AR-0012-conditional-write-and-version-token-semantics.md`
- `docs-git/Plans/main-feature-roadmap.md`
