# KASEKI-001 qualification plan and results

Accepted for development qualification, 2026-12-16. The [request](kaseki-001-conditional-publication.md) asks whether a caller can publish against selected revisions after releasing a snapshot. The [synthetic Rust consumer](../../../crates/tosumu-core/tests/conditional_publication.rs) exercises the public shared KV API on Windows against engine revision 004b8d041ec6b236e71c231709e91741b8627541. The fixture and this record accompany that baseline.

## Recipe for a caller

1. Use one short snapshot to read system, evidence, adopter-specific authority, scope and destination parent heads. Materialize the bounded dependencies and expected absences. Release the snapshot before doing the assessment. Retain immutable records for historical replay and persist the expected identities with the submission.
2. Allocate fresh, never-reused revision identities even if two revisions share content. Every writer that can affect scope membership must advance the scope head in the same transaction. A point absence check alone misses an intervening insert and delete. If dependency coverage is uncertain, reassess or use a conservative generation check within the original live owner. A reopened store cannot consume its predecessor’s token.
3. Enter one try_write callback. Use only the supplied transaction. Look up the submission receipt first. Bind it to an unambiguous, versioned encoding of every request field, including expected revisions, destination, findings and caller scope. The fixture uses fixed-width synthetic fields. Reject changed requests under an existing ID. For an identical retry, return a distinct caller error carrying the original receipt before staging any work.
4. For new work, compare all expected heads, require retained immutable dependencies and verify absences, including unused event and link keys. Any mismatch returns a caller conflict. Stage event, links, receipt and parent advancement together. Only this new publication returns success from the callback.
5. Outside the callback, translate only the duplicate-receipt variant into caller success. Preserve all storage errors. The callback error path rolls back any staged changes. A successful callback enters commit even if it only read a receipt.

```rust
// Inside try_write, after matching the entire stored request
return Err(Stop::Replay(saved));

// At the caller boundary
match result {
    Err(Stop::Replay(saved)) => Ok(saved),
    other => other,
}
```

After a lost acknowledgement, reopen as required and reconcile using the same ID and original request before validating current heads. Keep receipt IDs and records for at least the retry horizon. Absence after pruning, replacement or rollback cannot establish that a prior publication never happened. A committed write followed by a flush failure requires reopening and reconciliation. An application receipt alone cannot attest to freshness or media durability.

## Results and controls

Run from the workspace root:

```sh
cargo test --locked --offline -p tosumu-core --test conditional_publication -- --nocapture
```

A discarded its successful acknowledgement. B acquired an owner-scoped version token for an unrelated key. A retried while a reader pinned the generation to expose retained WAL growth. The measurements below end before B’s conditional write. C checked the event, links, receipt, head, event count and B’s key through fresh snapshots both live and after reopening.

| A’s duplicate callback | Generation | Retained WAL bytes | B’s conditional write | A’s events |
| --- | --- | --- | --- | --- |
| Return Ok with saved receipt | 8 → 11 | 0 → 4,179 | NotApplied | 1 |
| Roll back with saved receipt | 8 → 8 | 0 → 0 | Applied | 1 |

Both paths returned the original receipt. Exact deltas describe this run. The test compares generation and retained WAL changes, without fixing the byte count as a format requirement. A pinned reader exposes retention. Zero growth here says nothing about unrelated physical I/O.

The remaining cases checked independent adoption and withdrawal, readoption of identical content under a fresh identity, each changed head, a competing scope insertion, failed absence and missing dependency checks, and an unrelated commit. Two synchronized writers produced one winner for a shared parent. The pinned reader saw the old state and fresh readers saw the complete winner. Failure after staging a link left no event, link, receipt or parent change. After reopen, an identical retry recovered the prior receipt despite parent advancement, altered input conflicted, and a distinct ID with current parents preserved a second event. A separate invalid-key control preserved the storage cause.

## Decision boundary

The experiment uses ADR-0005 snapshot retention, ADR-0006 serialized callbacks and ADR-0007 owner-scoped generation protection. The selective preconditions belong to the caller. No new storage operation or format change was needed. The discarded reply simulates acknowledgement loss after success. The test does not inject process death or qualify a network transport. Reopen the API question if a concrete interleaving defeats this recipe under the stated writer and retention assumptions.
