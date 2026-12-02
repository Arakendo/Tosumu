# ADR-0011: Specification conformance evidence from corpora and fuzzing

## Status

Proposed, 2026-12-02. Draft for review under AR-0007. The accepted ADR index contains ratified decisions.

This is a living document. Revisit it as test requirements expand, supported input profiles evolve, or the threat model changes. Record what prompted each substantive revision and which claims need fresh evidence. Earlier results retain the scope of the requirements and threats assessed when those tests ran.

## Context

The Software Design Document §11 already establishes testing expectations. AR-0007 asks how much evidence a particular change warrants. The SQLite importer raises a narrower question: what evidence lets us say a particular implementation conforms to a particular contract? A successful run on a sample database could mean that the file opened, every selected cell survived, or an unsupported table was correctly refused. Each is a different test.

## Proposed decision

The owner of a public or durable boundary defines the conformance claim and its oracle (the rule for deciding whether an outcome is correct). Apply this discipline when claiming compatibility with a named specification, format version, or supported input profile. Choose the evidence according to what can go wrong at that boundary.

- **Define the case before scoring it.** Identify the specification clause or versioned profile, operation, input, preconditions, and expected observable outcome. Include relevant negative cases and externally visible side effects. Record an unspecified behavior as an open question for the contract owner. A repeated implementation result alone cannot resolve it.
- **Give the corpus a reproducible identity.** For external files, retain the upstream release or revision, artifact hash, origin, and redistribution terms. For generated cases, retain the generator revision, parameters or seed, and any required setup such as a live WAL connection. Preserve originals and identify derived projections separately. Keep private consumer data out of published fixtures.
- **Use an oracle that can detect the failure in question.** A format vector can have a known answer. A converter can compare typed source values and multiplicity against an independently reopened destination. A bounded traversal can compare concatenated pages against a complete scan. Document shared implementation dependencies where they limit independence.
- **Check oracle sensitivity where warranted.** For an important claim, the owner can pair a known-good result with a deliberately altered copy. Keep the expected result fixed, name the violation the oracle should detect, and record whether it accepted the original and rejected the altered copy for the expected reason. If both pass, revisit the oracle before relying on it for that claim.
- **Fuzz the property exposed to variation.** For a parser this can be bounded completion with a valid result or typed refusal. For a stateful operation it can be conservation of data across a generated sequence. Seed valid and boundary cases so mutations exercise deeper paths. A no-crash property supports a robustness observation. A semantic claim needs a semantic oracle.
- **Retain what ran.** Identify the implementation revision, target, corpus revision, oracle, environment relevant to the claim, and observed result. For fuzzing include the run budget, seed when available, observed termination and replay instructions. Replaying one saved input and reproducing a whole campaign are separate claims. A seed identifies one input to generation. When campaign reproducibility matters, also record the starting corpus, harness and engine revisions, toolchain, instrumentation, and relevant scheduling conditions. Identify any conditions that could not be reconstructed. Distinguish passed, failed, and unexercised cases. A correct refusal passes only a case that expected that refusal. Report a timeout or interrupted run explicitly.
- **Turn discoveries into regression cases.** Preserve the triggering input or operation sequence, minimize it while reproducing the same failure, and add a deterministic regression with the intended outcome once the owner resolves the contract. Review changed expectations alongside the specification or profile that justifies them.

## First application and acceptance gate

Use the SQLite workbench as the first trial. Its existing native probe exercises a fixed projection. For the planned table importer, use a pinned Chinook release and give each selected table its own expectation. For Genre, compare every key, storage class and value against the source snapshot after reopening the export. For PlaylistTrack, exercise composite-key refusal while that feature remains unsupported and verify no finished destination is published. A generated fixture should separately cover mixed storage classes and committed WAL-resident data. Possible sensitivity checks include changing one integer in a disposable copy of the reopened data, omitting the committed WAL sentinel, or leaving a partial destination after a simulated refusal. The corresponding verifier should identify the mismatched value, missing row, or unexpected file. These are proposed cases.

Before accepting this ADR, retain a case manifest and actual outcomes from the importer trial, then apply the same evidence rule to one existing fuzz target. Record what the fuzz run establishes and which semantic questions remain open. Review both records in AR-0007 to decide whether this policy generalizes and what belongs in ordinary tooling guidance.

## Consequences and alternatives

This adds maintenance for fixture provenance and expected outcomes, especially when a supported profile expands. Keep runner choice, scheduling, corpus size, and budgets with the owning subsystem. A fixed run count across all targets would be easy to report and would say little about semantic coverage. Full external-spec compliance requires accounting for the applicable requirements beyond the exercised examples.

## References

- [Software Design Document](<../../docs-site/Specifications/Tosumu Software Design Document.md>)
- [AR-0007, core change evidence](<../Architectural Reviews/AR-0007-core-change-evidence-and-resilience.md>)
- [AR-0008, operation outcomes and crash evidence](<../Architectural Reviews/AR-0008-operation-outcome-closure-and-crash-evidence.md>)
- [SQLite import workbench plan](../Plans/sqlite-import-and-file-inspection-workbench.md)
- [Current fuzz workflow](../../.github/workflows/fuzz.yml)
