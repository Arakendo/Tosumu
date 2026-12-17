# KASEKI-001 · Conditional publication across independent revisions

| Field | Value |
| --- | --- |
| Status | Closed after provider and consumer qualification. [Plan and results](kaseki-001-qualification.md) |
| Requested by | Kaseki |
| Opened | 2026-12-16 |
| Target | Rust shared KV transaction documentation and regression suite |
| Consumer evidence | Kaseki AR-0018 Cycle 5 and ADR-0017 |
| Priority | Development qualification |

## Requested change

Document and test how a Rust caller can release a snapshot, work offline,
then atomically publish a result only if several independently maintained
revision pointers still match. An unrelated commit should be tolerable
when the caller can account for every dependency. A relevant change
must prevent publication even when the original payload has returned.

Start with the existing [shared store](../../../crates/tosumu-core/src/shared_store.rs)
and a synthetic consumer test. A tested recipe satisfies this request.
If the public API cannot provide a guarantee below, record the failing
interleaving and the smallest missing capability before proposing an API
or storage format change.

## Consumer problem

Kaseki compares a system revision against a body of knowledge under a
governing authority. In the Iris study the same edit changed attribution
on 87 rows. Historical preservation went from zero violations to 87,
correct attribution from 87 to zero, and monetary preservation stayed
at zero. Without a governing rule, conformity remained unknown.

One retained replay can support multiple assessments when it captures
all required observables under the same conditions. Each assessment
needs its own binding to the system, evidence and authority revisions.
Two organizations may adopt identical text independently. A withdrawal
by one must leave the other's adoption and both histories intact.

## Candidate recipe to qualify

1. Read the selected heads, immutable records and dependencies from one
   short snapshot. Materialize the bounded context and close the reader.
   Persist application revision IDs for later submission. A store-scoped
   version token cannot be presented to a reopened handle.
2. Give each revision a fresh identity even when content is deduplicated.
   Include expected absences and a caller-maintained scope revision for
   changes such as insertion of a competing rule. Every relevant writer
   must update that revision atomically with the change.
3. In one `SharedKvStore::try_write` callback, check for an existing
   submission receipt first. Return it on an identical retry and reject
   reuse of the ID with a different request. For new work, reread the
   expected pointers, dependencies and destination parent inside the
   writer. On mismatch return a caller conflict. Otherwise append the
   assessment, links and receipt and advance the destination together.
4. Distinguish callback refusal from storage failure and a commit whose
   acknowledgement was lost. Document how to reconcile by submission ID
   after reopening, including the limits of any durability claim.

Use database-wide generation protection or reassess from a fresh snapshot
when selective validation is unjustified. A generation match alone cannot
establish completeness or freshness across database replacement.

## Acceptance fixture

Use opaque synthetic keys, two writers sharing a store and deterministic
barriers. Retain no private investigation data. Check the following after
releasing readers and reopening as well as during the live run.

| Case | Required observation |
| --- | --- |
| Two adopters reference one body, then A withdraws | A's old submission conflicts. B can publish against unchanged heads. Both past assessments remain reproducible from retained records. |
| Change just the system, just the evidence or just the authority | Each invalidates an outstanding submission that cited that head. An unrelated write alone permits it. |
| Restore identical bytes under a new revision | The pre-withdrawal submission still conflicts. A fresh event can reference the shared body. |
| Insert a competing record or lose a required dependency | A changed scope revision, failed absence check or missing record prevents publication. |
| Race two submissions against one destination parent | Exactly one advances that parent. A reader sees one complete revision at a time. |
| Fail the callback after staging a link | No partial event, link, receipt or head change survives. |
| Discard a successful acknowledgement and retry after restart | Same ID and request recover the original receipt even after head advancement. Altered request conflicts. A new ID with identical findings and current parents records another event. |

## Ownership and evidence

Tosumu supplies consistent reads, serialized validation and atomic storage
within its documented guarantees. Kaseki owns the key layout, complete
dependency set, effective dates, admission, retention, replay suitability
and conformity decisions. Historical replay uses retained application
records after snapshots expire. No durable reader lease, automatic
dependency discovery or built-in authority model is requested.

Record the tested revision, commands, failure boundaries and gaps against
[ADR-0005](../../../docs-site/ADR/ADR-0005-committed-generation-and-retained-wal-snapshots.md),
[ADR-0006](../../../docs-site/ADR/ADR-0006-shared-kv-store-and-snapshot-transactions.md)
and [ADR-0007](../../../docs-site/ADR/ADR-0007-database-generation-conditional-writes.md).
[AR-0020](../../Architectural%20Reviews/AR-0020-transfer-receipts-and-evidence-ownership.md)
tracks storage evidence separately. An application receipt records the
submitted assessment and cannot independently attest to media durability.

## Consumer closure · 2026-12-16

Kaseki adopted the rollback-with-receipt recipe for identical single
submissions that arrive after the initial read. Known retries still
return directly from the read path. Refused publications roll back.
The provider qualification is recorded at `a995fbd86bdf9e26198037f11212049a8ad343ea`.
The consumer independently exercised its existing development pin
`5371717dd4a7066430d5502e546d2d3b4daecdb8`.

In Kaseki, with `KASEKI_TEST_TOSUMU=1`, run
`python -m unittest python.tests.test_investigation.Investigation.test_publication_retry`.
The stale-read control returned the original receipt and retained the later
head. The storage control held generation and retained WAL bytes constant,
allowed a second conditional writer and verified the reopened history.
These checks concern one shared owner. The journal still uses one parent.
The synthetic provider suite covers selective validation across multiple
heads. No new provider API or storage format is required.
