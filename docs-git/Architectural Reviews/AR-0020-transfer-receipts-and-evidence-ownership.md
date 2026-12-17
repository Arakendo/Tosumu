# AR-0020: Evidence for writes, sync, and transfers

| Field | Value |
| --- | --- |
| Status | Incubating |
| Opened and last reviewed | 2026-12-02 |
| Scope | Storage mutation and synchronization boundaries, native SQLite exporter, recipient checker |
| Trigger | The exporter holds a consistent source snapshot and a reopened destination together. The recipient receives the file after that comparison context is gone. |
| Related decisions | [ADR-0001, layer ownership](../../docs-site/ADR/ADR-0001-storage-engine-layer-boundaries.md) and [ADR-0011, conformance evidence](../../docs-site/ADR/ADR-0011-specification-conformance-corpora-and-fuzzing.md) |

## Architectural question

At each write, synchronization, or transfer boundary, what can the owner observe, what minimum should survive for a selected profile, and what can a later observer conclude when fields are missing? The SQLite handoff is the first recipient-facing example.

## Current evidence

The [native exporter](../../tools/sqlite-to-tosumu/src/main.rs) reads a single SQLite transaction, stages a Tosumu database, copies its main file alone, reopens the copy, and looks up each source key. It compares the supported typed cells, publishes the staged main file, and prints a count and path. The Chinook trial compared 25 Genre keys. A separate CLI opened a renamed copy and read Jazz at key 2. The corpus manifest identifies the upstream fixture for that trial. An ordinary recipient gets neither a per-export record of those comparisons nor an independent enumeration of destination rows. [Workbench trial](../Plans/sqlite-import-and-file-inspection-workbench.md#single-file-native-handoff-2026-12-02)

## Evidence for ordinary writes and sync

The [staged pager path](../../crates/tosumu-core/src/pager.rs) appends page frames and a commit record, checks the commit LSN, then requests [WAL sync](../../crates/tosumu-core/src/wal.rs). A pinned reader can defer checkpoint. A main-file flush failure after WAL sync can return CommittedButFlushFailed. Later checkpointing can truncate the WAL. These paths expose useful observations at different times. The review found no common, durable per-write evidence envelope.

| Event | Candidate observation |
| --- | --- |
| Logical write or conditional refusal | Capture the attempted operation and its transaction or batch relationship. Distinguish staged, refused, rolled back and committed. Several logical edits can produce one final page frame. Application record meaning and actor attribution belong to the caller. |
| Commit | Capture the commit phase, observed generation or LSN when available, and typed outcome. A failed WAL sync can leave persistence uncertain. |
| Local sync or checkpoint | Name the WAL, main file or directory; identify the primitive, observer and return. Record a deferred checkpoint separately. Preserve a successful commit when a later flush or evidence write fails. Power-loss survival requires evidence for the storage profile. |
| Semantic sync or replica acknowledgement | Future profiles must distinguish sent, received, applied and durably acknowledged, and identify the observing peer and generation. The local file-sync path supplies no remote acknowledgement. See the [semantic sync review](AR-0004-semantic-change-history-and-sync.md). |

### Proposed minimum and missing values

For every logical operation a profile elects to record, require the profile/version, operation and phase, subject and identity scope, producer, attempt ID, observation time or ordering with its source, and outcome or explicit unresolved state. Include a typed cause when available. State which writes are grouped into a transaction and which physical calls are captured. Per-operation evidence need not incur a separate durable write per page.

- **Generate** an attempt ID at entry and attach the producer’s actual clock or sequence. Label a local timestamp as observation time. Keep retries distinct and link attempts when known.
- **Observe** the sync target, return value and committed generation at the owning boundary. If only a start survives a crash, mark the outcome unresolved. A later recovery observation has its own producer and time. Follow [AR-0008](AR-0008-operation-outcome-closure-and-crash-evidence.md) for closure.
- **Attribute** caller-supplied identity and domain context to their source. Leave an unknown actor, device identity, source time or remote acknowledgement explicitly unavailable. A process ID cannot establish a human identity. An attempt UUID cannot establish durable database identity.
- **Validate** required caller context before mutation in a profile that demands it. If capture fails after commit, report the data result and evidence failure separately. A caller must be able to recover without blindly repeating an already committed operation.

Trial an ordinary embedded profile with caller-visible outcomes and optional retention, and an audit profile with explicit durability and acknowledgement requirements. For the latter, define atomic capture or crash reconciliation, access, redaction, retention, full-sink behavior and restart handling. Keep payloads, secrets and raw keys out of routine records. Measure latency, write amplification and recovery cost before deciding defaults.

### Operation outcome and evidence retention

For the operation trial, score two questions independently. What happened to the data? What record of that outcome survived? Set the expected answers before injecting each fault. The following are candidate observations for the experiment.

| Fault or event | Data observation | Evidence observation |
| --- | --- | --- |
| Conditional write refused | Precondition failed before mutation | The refusal record was retained if the sink acknowledged it under the selected profile. |
| Commit succeeded, then the evidence sink failed | The live caller observed a committed transaction | Retention failed. Retrying evidence delivery must preserve the original attempt identity and avoid executing the mutation again. |
| Process stopped between issuing sync and recording its return | The original caller’s observation is unavailable | A start record may survive. On reopen, report what recovery finds under its own observer and time. |
| Recovery finds the committed generation | Recovery observed committed data | A reconciliation record can identify the generation and original attempt when that link survives. The original sync return remains unknown. |

An in-transaction record can bind intent to a committed change. The return value of the sync that makes that change durable becomes observable only after the call returns. Interrupt the experiment on both sides of that return and again before evidence acknowledgement. Compare the live caller’s view with the fresh reader’s view. This also identifies information that disappears when recovery changes the file or checkpoint truncates historical frames.

### Completeness of an audit history

A profile claiming complete capture must name the producer, sequence scope (including restart or epoch), profile revision, event selection rule, and interval covered. Specify when sequence positions are allocated and whether filtering happens before allocation. An attempt UUID correlates records but supplies no expected next position.

Give the checker individually valid records numbered 1001, 1002 and 1004. Under a profile that assigns consecutive positions to in-scope events, it should report position 1003 as unresolved. Run variants with evidence of a policy exclusion, a capture outage, and an authorized redaction or retention expiry. Credit an explanation only when the profile and retained records support it. A gap by itself cannot tell the recipient which event occurred or who removed it.

Also remove the final record or present an older, internally consistent history. Local sequence checks alone can miss both cases. A stronger claim needs a trusted expected endpoint or checkpoint that survives the same failure or rollback. Record who holds it, its interval and what happens between anchors. Standalone transfer receipts and ordinary embedded operations need no claim of complete history.

### Standards mapping

| Reference | Use in Tosumu |
| --- | --- |
| [NIST SP 800-53 Rev. 5](https://csrc.nist.gov/pubs/sp/800/53/r5/upd1/final), AU-2, AU-3, AU-5, AU-8, AU-9 and AU-11 | Use event selection, record content, logging failure, timestamps, protection and retention as audit-profile design questions. AU-3 helps identify what happened, when, where, its source and outcome, and the associated identities. Map applicability and gaps before making a compliance claim. |
| [W3C PROV-DM](https://www.w3.org/TR/prov-dm/) | Describe artifacts or generations as entities, writes or transfers as activities, and responsible producers as agents. Preserve who made each observation. |
| [IEEE 1849-2023, XES](https://standards.ieee.org/ieee/1849/10907/) | Consider its event-log interchange model when an independent consumer needs compatible exports. The engine still owns its commit semantics. |
| [IEEE Std 1003.1-2017, POSIX fsync](https://man7.org/linux/man-pages/man3/fsync.3p.html) | Interpret a local POSIX acknowledgement within the documented primitive and its implementation-defined transfer semantics. Record the actual primitive on other platforms. |

Tosumu would write its own versioned operation evidence profile. It defines which observations support a Tosumu claim, which authority supplies them, what survives restart, and which missing fields make that claim unavailable. External specifications supply control objectives, vocabulary, or platform semantics. The profile remains a candidate for trials under ADR-0011.

## Exploratory studies: authorized exchange, custody and intelligence sharing

Use one synthetic handoff to test three questions that a matching digest leaves open. The following cases are proposed research. The SQLite export creates a derivative artifact; retain a reference to its source and the transformation that produced it.

| Study | Evidence to ask for and its owner | Discriminating case |
| --- | --- | --- |
| Criminal justice information (CJI) exchange | The agency or hosting application supplies the authenticated requester, recipient and applicable exchange authority. The exporter records which decision it received, the scope of the release and its actual outcome. Consider what sensitive details the receipt itself discloses. | The artifact matches, but the recipient falls outside the synthetic exchange agreement. Under a profile requiring authorization, the host refuses release; the record distinguishes that refusal from a storage integrity failure. |
| Digital evidence custody | Link the original evidence identifier, working copy and derived export to their respective digests. For each transfer, let the releasing and receiving custodians record their own identity, action, time and purpose. Keep a subsequent correction attributable and preserve the original entry. | Alice records release; Bob checks the derivative bytes but never acknowledges taking custody. Byte verification can pass while the handoff remains unacknowledged. A later acknowledgement carries its own time and author. |
| Defensive cyber threat intelligence | The producer or analyst supplies the observation window, assessment, confidence if known, version and sharing markings. The receiving system records ingest time and which version it saw. The application interprets sharing policy. | Deliver a revised assessment with the same underlying observation. Preserve both versions and their provenance. An absent confidence stays unspecified. A restricted field or its contents must not leak through a more widely shared receipt. |

**Reading anchors.** For the CJI study, start with information exchange (CA-3) and auditing in the FBI policy. Pin the policy edition and applicable agency agreement for any later deployment review. For custody, use the evidence-handler perspective in NIST IR 8387. For intelligence, use STIX 2.1 for object provenance, versioning, confidence and markings, and FIRST TLP 2.0 for sharing boundaries. A marking describes the source’s sharing instruction; enforcement needs a policy decision at release. [FBI CJIS Security Policy v6.0, December 2024](https://le.fbi.gov/file-repository/cjis_security_policy_v6-0_20241227.pdf) · [NIST IR 8387](https://www.nist.gov/publications/digital-evidence-preservation-considerations-evidence-handlers) · [OASIS STIX 2.1](https://docs.oasis-open.org/cti/stix/v2.1/os/stix-v2.1-os.html) · [FIRST TLP 2.0](https://www.first.org/tlp/)

**Review gate.** Give a reviewer the synthetic export, receipt and separately attributed agency, custodian or analyst records. Ask them to identify which bytes match, who authorized disclosure, who accepted custody and who made the assessment. Record which answers remain unknown and which fields came from an external authority. Consider a shared field only when more than one workflow needs the same meaning. Keep domain-specific records with their owners. These studies supply design questions; deployment compliance and evidentiary admissibility require separate assessment.

## Ownership

| Information | Owner | What a recipient can establish |
| --- | --- | --- |
| Measurement, units, device identifier, collection time, calibration reference | Application | Read the values supplied by the application. Their accuracy requires domain evidence. |
| Source snapshot scope, conversion rules, omissions and comparisons | Importer/exporter | Read the producer’s account. Recheck source fidelity only with suitable source evidence. |
| Format, generation, integrity findings and recovery observations | Tosumu storage and inspection | Run supported checks on an identified file and report scope and incomplete checks. |
| Authenticated sender, freshness witness or calibration authority | External authority | Evaluate separately trusted evidence under the recipient’s policy. |

The importer owns the receipt experiment above core. A recipient checker can use ordinary file hashing and public inspection operations. The application owns the meaning of its records throughout.

## Candidate receipt and lifecycle

- **Destination subject.** Record the receipt version, digest algorithm, digest and byte length of the exact completed .tsm file. A filename is a display hint. Check the delivered bytes before any writable open or recovery. A rename can preserve this identity. A later edit leaves the receipt as a historical account of the earlier bytes.
- **Logical source.** Identify SQLite, the selected table and projection, and the snapshot used for comparison. Trial a versioned logical digest computed within that same read transaction so committed WAL-resident rows participate. Specify column order, type tags, unambiguous length framing, integer encoding, and deterministic row order. The current profile can order by its unique signed integer key. Retain each occurrence when a future profile admits duplicates. Publish vectors including empty text versus empty blob and the effect of changing one cell. Define whether schema metadata contributes to the digest and label the projection’s scope.
- **Transfer observations.** Record producer build and profile, source declarations and destination mappings, material omissions, source rows visited, destination reopen outcome, and typed key lookups completed. Credit total destination cardinality or multiplicity only if separately checked. Reuse the [assurance plan’s subject, provenance and observation model](../Plans/high-assurance-engineering-and-evidence-export.md#evidence-subjects-and-observation-states) as design guidance. Review disclosure of schema names and omit raw cell values, credentials and host paths by default.
- **Recipient observations.** Report the exporter’s comparison and Bob’s digest check under their respective producers. A matching unsigned file/receipt pair can be substituted together. Authenticating Alice requires an independently trusted digest or signature. Measurement accuracy and source freshness require their own authorities.
- **Publication.** Define when the pair becomes available and how a retry treats existing outputs. Exercise interruption between publication steps, missing components and pre-existing files. A partial pair must produce an explicit incomplete outcome. Existing single-file export remains a separately usable operation.

## Alternatives and tradeoffs

A terminal summary costs little and works while Alice has both databases open. A detached versioned receipt travels independently and can describe the final artifact bytes, at the cost of pairing, disclosure and publication rules. Embedding metadata in the database simplifies transport but complicates binding a digest to the complete file containing that digest. A general EvidenceBundle could later compose this receipt with other observations. A second consumer, such as backup and restore, would help establish which fields and lifecycle rules deserve generalization. Recovery, migration, replication and fencing are possible later applications with their own gates.

## Required follow-up and decision criteria

1. Specify a minimal machine-readable experimental receipt and independent logical-digest vectors. Generate observations while the source snapshot is open and bind the receipt to the exact file published. Leave existing storage formats and public inspection contracts alone for this trial.
2. Give an independent checker only a .tsm and receipt. Test an intact renamed file, missing or swapped files, a changed record, a malformed or unknown receipt version, interrupted publication, and replacement of both unsigned artifacts. Define expected outcomes before running the cases. For a digest mismatch report the observation; deciding whether it reflects a later edit or substitution requires additional history.
3. Show exporter-reported and recipient-verified results separately in the inspector prototype. Ask a recipient unfamiliar with Tosumu to identify what Alice checked, what Bob checked, and what remains unknown without the source. Retain misunderstandings alongside technical results.
4. Review the pair-publication behavior, disclosure costs, reproducibility and recipient findings before deciding whether to stabilize the receipt, revise it, or keep it tool-local. Revisit the scope if another operation needs to preserve comparable evidence, if a trusted sender or freshness requirement emerges, or if the input profile expands beyond unique keys.

## Disposition and review history

Cycle 1, 2026-12-02. Incubating. The native handoff exposed a concrete opportunity to capture evidence at transfer time. Monday’s sidebar informed the proposed ownership and lifecycle cases. The receipt schema, digest encoding, checker, and pair-publication protocol remain candidates for the experiment.

Cycle 2, 2026-12-02. Incubating. Inventory all mutation paths, including protector changes, raw WAL operations, recovery and checkpoint. Mark each candidate observation as available in memory, returned, or durably retained. Trial a successful commit, refused conditional write, pinned checkpoint, post-commit flush failure and loss of the evidence sink before and after commit. Compare ordinary and required capture costs. Keep the native transfer receipt as the first independent-recipient trial.

Cycle 3, 2026-12-02. Incubating. Keep two experiments: native transfer receipt and independent recipient check; operation outcomes and retention across faults. Compare their vocabulary after both trials. An EvidenceBundle could carry the resulting attributed observations and their limits. Decisions on a public provider interface, mandatory audit format, generic event bus, distributed evidence service, and domain-specific compliance implementation are deferred.
