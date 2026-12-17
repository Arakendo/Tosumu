# SQLite import and Tosumu file inspection workbench

| Field | Value |
| --- | --- |
| Status | Active, single-table native export and local recipient handoff exercised |
| Opened | 2026-12-02 |
| Target | Native importer, read-only inspector, then a browser demo |
| Owners | Import tooling, SQL layer, inspection adapters, and website |

## Reviewer scenario

Alice brings a disposable SQLite database, picks a table and a row she recognizes, imports the table, and saves a Tosumu file. Bob receives the file, opens it in a fresh session without Alice’s source database, and finds the row. He can inspect the same artifact with native tooling. A visitor who already has a Tosumu file can enter directly at Open. The first release targets data transfer. Schema and application behavior compatibility would need a separate migration contract.

The [existing browser lab](../../docs-site/labs/inspection-boundary.md) already accepts user-selected Tosumu bytes up to 16 MiB and inspects the plaintext header through WASM. That gives the workbench a starting point. Import, writable browser storage, unlocked row browsing, and self-contained file exchange each need evidence of their own.

## Ownership and representation gate

Keep SQLite access, source snapshot selection, type mapping, and import reports in a consumer tool above core. The [SQL layer plan](initial-sql-layer.md) describes typed columns and primary-key requirements. Use a small, recognizable public sample table for the walkthrough so a first-time visitor can pick a row, hand off the file, and check its contents without writing an application. Keep the following edge cases in the reproducible import corpus. Compare reopened destination values with the same SQLite snapshot used for import.

| Fixture | What the verifier checks |
| --- | --- |
| Mixed storage classes in one column, including REAL, NULL, empty TEXT and empty BLOB | Compare each cell’s storage class and value. Empty values remain distinguishable from each other and from NULL. |
| Minimum and maximum signed 64-bit integers | Read back both endpoints exactly, including through the data view. A JavaScript number cannot represent both endpoints exactly. |
| Embedded NUL in TEXT and BLOB, Unicode values and identifiers | Compare the full text and binary payloads including bytes after NUL. Select the table and columns by their original names. |
| Duplicate rows in a table without a declared primary key, plus a composite primary key on a WITHOUT ROWID table | Compare row multiplicity and all key components without assuming a hidden row identifier. |
| A supported value large enough to span Tosumu overflow pages | Compare the complete reopened value even when the inspector displays a bounded preview. |
| A committed sentinel row still in the SQLite WAL | Confirm the sentinel is visible in the source snapshot and in the reopened export. Record how the fixture keeps the WAL present during import. |

Record a support matrix. For each case choose faithful representation or an explicit preflight refusal. Record how row multiplicity and source keys survive. If the existing table layer cannot express the desired scope, narrow the first demo or open an architectural review for a versioned application-level representation. Admit any new runtime SQLite dependency through the project’s dependency review. Keep SQLite interpretation out of the pager and JavaScript. [Layer boundaries](../../docs-site/ADR/ADR-0001-storage-engine-layer-boundaries.md) · [Inspection contract](<../../docs-site/Specifications/Tosumu Inspect API Specification.md>)

The [native probe](../../tools/sqlite-to-tosumu/README.md) exercises a fixed integer-key, text, and blob projection through the public SQL API. Its local regression reopened both signed integer endpoints, empty values, embedded NUL and Unicode text, and a 20,000-byte blob from a WAL-mode source. It refused NULL in the text column and REAL in the blob column. General schema preflight, the remaining corpus, and publishing a portable file are open.

### External corpus trial, 2026-12-02

On native Windows, the [pinned Chinook v1.4.5 manifest](../../tools/sqlite-to-tosumu/corpus/chinook-v1.4.5.json) passed both expected outcomes. Genre returned 25 verified source-key lookups after reopening. PlaylistTrack exited with the composite-primary-key refusal during schema inspection, before creation of a temporary destination. The standalone SQLite file hash matched before and after the trial. The [replay command](../../tools/sqlite-to-tosumu/README.md) runs both cases against the original upstream artifact.

The focused verifier control accepted the original integer and text values and rejected an integer changed by one and text replaced by a blob with identical bytes. The probe opens the destination in its temporary working directory. That initial trial exercised temporary destinations. The [separate fuzz-target trial](../Notes/tql-parser-fuzz-conformance-trial.md) records the companion ADR-0011 evidence.

### Single-file native handoff, 2026-12-02

The subsequent corpus replay published a fresh Genre file after checking a standalone copy against all 25 source keys. A separate native CLI process opened a renamed copy in an empty directory and returned Jazz for key 2. Composite-key refusal produced no output. Focused tests exercised empty-table publication, an existing destination, an orphan destination WAL and a cell refusal after an earlier supported row. This local Windows result covers the sentinel-protected native profile. Cross-platform publication, protected credentials, user-facing schema omission previews and browser row access remain open.

## What the recipient sees

**Data view.** For a recognized import, show table and column names, typed values, paginated rows, and any preview limits. The report should identify which source objects were transferred or omitted. Evaluate retaining source schema metadata in the report as informational provenance. Mark source declarations separately from constraints or behaviors the destination actually enforces. Check the distinction with an omitted trigger and a composite key in the fixture.

**Storage view.** Start with format and header observations available before unlock. For any later generation, page protection, recovery, or integrity result, name the operation, its scope, and the evidence it returned. A header read alone leaves protected pages unchecked. Show freshness as unassessed when the session has no independent freshness evidence. The recipient should be able to inspect an unfamiliar Tosumu file even when only this view is available.

## Delivery gates

| Gate | Deliverable | Verification and exit |
| --- | --- | --- |
| 1. Open a Tosumu file | Reuse the read-only header inspector as a standalone entry point. Identify the selected file, the bytes examined, the checks performed, and the operations requiring an unlock. | Open a local fixture, then select a truncated file and an unrelated file. Check that the new result clears all previous observations. Compare supported observations with native inspection. File selection and inspection stay local. |
| 2. Import and save natively | Open SQLite read-only using a consistent snapshot, including committed data present in its WAL. Preflight the selected tables. List omitted indexes, triggers, views, and constraints before confirmation. Write to a fresh destination under a chosen protection policy. | Verify typed values and duplicate counts against the same source snapshot after reopening. Exercise concurrent source writes, an unsupported value, an existing destination, and interrupted output. Publish the completed artifact only after verification. Preserve source and existing destination on failure. |
| 3. Hand the file to another reader | Provide a read-only data view for a recognized representation alongside the storage view. Page rows and bound displayed cell sizes. For protected files, specify how the recipient gets unlock material separately. | Copy only the advertised export into an empty directory. In a fresh process with no source, sidecars, or cached keys, unlock and find the chosen row. Compare it with an independent native read. Exercise a wrong key and an unfamiliar application representation. Keep available storage observations accessible in each case. |
| 4. Complete the browser round trip | After qualifying a writable browser adapter and SQLite input path, select a source, preview scope, import, download, close the session, and reopen the download. Require a consistent SQLite export or an explicitly supported sidecar input set. | Repeat the handoff using a browser-produced file and a native reader. Check cancellation, memory and size limits, wrong keys, and an interrupted download. Verify input bytes and credentials stay local. Publish supported browser and input profiles with the result. |

## Evidence and release decision

Retain a reproducible synthetic SQLite fixture, generation command, source revision, selected tables, expected typed rows, import report, and fresh-reader verification command. Publish only reviewed synthetic artifacts. Let reviewers substitute their own files and repeat the checks without the website. Use a separate browser session or a second machine for the review walkthrough.

Start with the representation probe and the existing open-file path. The first useful release pairs the verified native SQLite importer with read-only browser inspection of its output. Use native tooling for row verification until the browser data view passes the handoff gate. Browser writing comes last. Describe portable single-file exchange only after the clean-directory test passes for the named protection and export profile. Track website presentation alongside the [interactive demo plan](interactive-website-demos.md).

A later workbench could offer an optional `EvidenceBundle` export alongside the database. Revisit it when the [assurance plan](high-assurance-engineering-and-evidence-export.md) establishes an export contract that can tie observations to the inspected artifact and preserve their scope. The initial handoff requires only the advertised database export and any separately supplied unlock material.

[AR-0020](<../Architectural Reviews/AR-0020-transfer-receipts-and-evidence-ownership.md>) incubates a narrower first experiment: retaining what the exporter observed while the SQLite snapshot and reopened destination were both available. Its clean-directory handoff adds an independent receipt check.
