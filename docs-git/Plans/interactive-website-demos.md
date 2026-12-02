# Interactive demos for the Tosumu website

**Status:** All four demos are implemented and verified in the local build. Hosted verification follows publication. These stages sequence website work. Engine milestone status stays in the [main roadmap](main-feature-roadmap.md).

## Starting point

A reviewer should be able to try an operation, predict its outcome, and see how Tosumu reached the answer. The [Inspection Boundary Lab](../../docs-site/labs/inspection-boundary.md) already runs five reviewed byte fixtures through Rust/WASM and presents a structured result and a Ratatui terminal. Start there. The [inspection island plan](tosumu-inspection-island-and-ui-providers.md) owns the provider contract and terminal work.

### Demo MVP 1 — Can a header tell you which store contains records?

- **Build:** Add a **Compare stores** action beside the existing fixtures. Inspect the fresh and populated stores independently through WASM. Show their reported byte counts, format versions, page sizes, declared page counts, and root page numbers side by side. Keep each raw response expandable.
- **What the visitor learns:** The two reviewed fixtures contain different logical data yet share those header observations. The fixture labels supply the known setup. Reading a header supplies no record count.
- **Exit check:** Compare the displayed values with each actual response. If either fixture fails to load or inspect, show its error in that column and suppress the comparison conclusion. Verify keyboard operation and that both columns remain legible on a narrow screen.

### Demo MVP 2 — How much of a page does the inspector need?

- **Build:** Let the visitor submit a prefix of the bundled fresh fixture. Offer 128, 4,095, 4,096 bytes, and the complete fixture. Display the supplied length alongside the Rust inspector's observation or typed rejection. A reset restores the original input.
- **What the visitor learns:** A buffer can contain enough bytes for a page-zero observation while containing fewer pages than the header declares. The original database stays intact while the visitor experiments.
- **Exit check:** First run each prefix through the native inspection boundary and record the actual outcomes. Require browser parity, including the exact truncation diagnostic below the boundary. At 4,096 bytes check the result against the native oracle before writing explanatory copy. Exercise repeated changes and reset. Keep byte slicing in the browser and format interpretation in Rust.

### Demo MVP 3 — What does an open reader see after a write?

- **Build:** Present a short, step-through native trace: write a value, open a snapshot, commit its replacement, then read through the pinned snapshot and a fresh reader. Show the returned values next to the operations that produced them. Extend the trace with a conditional write using the old generation and a final read.
- **Evidence:** Generate the trace from a disposable database through the same public operations exercised by the [shared-store integration tests](../../crates/tosumu-core/tests/shared_kv_store.rs). Label it **Recorded native run** and retain the source revision and reproduction command. Browser controls advance or reset the recording.
- **Exit check:** The pinned reader sees its original value, the fresh reader sees the replacement, and the stale conditional write leaves the committed value intact. Regenerate the trace and compare semantic results independent of paths or timestamps.

### Demo MVP 4 — Can identical bytes leave a handle stale?

- **Build:** Add a guided replay to the [RustEditor finding](../../docs-site/findings/stale-backing-resource.md). Let the visitor select a guarded replacement or a direct resource replacement. Reveal the host outcome, then the next database operation where the consumer actually attempted one.
- **Evidence:** Use the consumer test and retained run from the private RustEditor repository at the revision identified in the finding. Attribute each observation to its owner: the host returns busy on the guarded path, the raw resource accepts the identical copy, and the adapter reports stale backing on the next write. Show the unchanged write counter as an assertion. Use a numeric counter only if the trace records it.
- **Exit check:** Verify both branches against the consumer source at the recorded revision. Label the replay at entry. Keep fresh-handle rollback and page-authentication experiments as separate future questions.

## Predict before revealing the result

Offer a prediction before each reveal, with a keyboard-accessible option to skip straight to the evidence. When a visitor runs an experiment or advances a replay, show the actual outcome alongside their prediction. Reset clears both. Use four short questions to guide the explanation: What did we observe? Where did the evidence come from? What conclusion does it support? What remains unknown?

| Stage | Prediction prompt | What to reveal |
| --- | --- | --- |
| 1 · Header contents | “From the headers alone, which store can you identify as populated?” Offer Store A, Store B, both, and insufficient evidence. | Use neutral A/B labels throughout the prediction view, including accessible names. After both inspections succeed, reveal the original fixture labels separately from the header results. Even a lucky guess relies on information outside those fields. |
| 2 · Inspection scope | “With this many bytes, will the inspector return a header or an error?” | Show the selected byte count and actual WASM response. Explain which checks a successful header read leaves open. |
| 3 · Snapshot time | “After the commit, what value will each reader see?” | Reveal the recorded values in order, identifying when each reader opened its snapshot. |
| 4 · Resource continuity | “If the bytes are identical, will the next write through this open handle succeed?” | On the raw replacement branch, reveal the successful replacement first, then the adapter error on the attempted write. On the guarded branch, stop at the host’s refusal. |

For the upcoming review, one complete compare-and-reveal experiment is a sufficient release. Check that both an incorrect prediction and a skipped prediction reach the same evidence, and that a failed inspection clears any previous conclusion. Revisit the proposed **Tosumu Epistemic Laboratory** name once several experiments are available; the existing lab URL can serve the first release.

## Delivery and verification

MVP 4 local evidence comes from checking the [consumer replay](../../docs-site/findings/stale-backing-resource.md) against the pinned RustEditor test and its retained results. Edge at 1440 and 390 CSS pixels exercised the guarded Busy outcome, the raw replacement followed by StaleBacking and the unchanged write count, keyboard activation, switching branches, skipping the prediction, and reset. These browser checks exercised playback of the recorded outcomes.

MVP 3 local evidence: two runs of the [native example](../../crates/tosumu-core/examples/snapshot_replay.rs) produced identical [seven-step output](../../docs-site/overrides/fixtures/snapshot-replay.txt). Reader A saw blue at generation 4 and reader B saw green at generation 8. The stale conditional write returned false and the final value remained green. Edge at 1440 and 390 CSS pixels displayed each retained line in sequence and passed fetch failure, retry, prediction, skip and reset checks.

MVP 2 local evidence: the native fixture regression and Edge at 1440 and 390 CSS pixels agreed on all four inputs. Prefixes of 128 and 4,095 bytes returned `FILE_TRUNCATED` with the supplied length. At 4,096 and 8,192 bytes the result declared two pages and reported zero protected pages checked. Reset restored the full-fixture selection and cleared the response.

MVP 1 local evidence: Edge at 1440 and 390 CSS pixels returned matching values for all five fields from the two WASM observations. Keyboard submission, skipped prediction, reset, expandable responses, and a failed fixture fetch after a successful comparison were exercised. The failed fetch cleared the earlier conclusion. The strict site build and publication artifact audit passed.

Start with MVP 1. Ship MVP 2 after confirming the native boundary cases. MVPs 3 and 4 can follow independently once their traces are reproducible and reviewed. A live writable browser database would require a separately exercised storage adapter.

For each release, exercise the reviewer path from the homepage on desktop and a phone-sized viewport, with keyboard access to every action. Run the fixture or trace checks, the strict MkDocs build, and the Pages artifact audit. Add only the reviewed public assets to the publication manifest. Keep raw logs and working notes under `docs-git/`. Verify the deployed result once, including that the published WASM accepts the current format fixture.
