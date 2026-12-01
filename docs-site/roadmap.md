# Roadmap

This page is the public roadmap summary. It is intentionally shorter than the repository design document.

## Now

- maintain the ADR-0006/0007 `SharedKvStore` snapshot, atomic-write, and
  conditional-write contracts through core and SQL-layer caller tests
- maintain ADR-0008 plain single-column secondary indexes and their atomic
  row/index mutation contract
- maintain ADR-0006's accepted resumable, generation-pinned,
  pair/payload-bounded snapshot-page contract through its Rust and independent
  C conservation corpora
- retain the completed MVP+11 hostile ownership, multi-point panic, Linux C
  sanitizer, exact-symbol, and focused Miri evidence without treating it as a
  stable ABI, general memory-safety proof, or mobile-support result
- retain AR-0019's bounded copied command-batch evidence without calling it an
  interactive transaction or adding conditional/generation semantics
- continue MVP+11 mobile embedding validation. The experimental C archive ran
  in the iOS 18.5 simulator. Android has compile, link, and exported-symbol
  evidence. Running the Android loader in an emulator is the next target.
- advance [AR-0015](https://github.com/Arakendo/Tosumu/blob/main/docs-git/Architectural%20Reviews/AR-0015-native-replication-scope-authority-and-failure-model.md):
  define concrete failure domains, RPO/RTO hypotheses, authority epochs, and
  fencing requirements before native replication work
- continue the cross-cutting assurance inventory and AR-0010 source/build
  review from the retained dependency-closure baseline without changing the
  current pre-audit security posture
- retain the completed crypto C1/C2 private-seam and independent-oracle evidence
  without changing format v3 or exposing a provider SPI
- keep the CLI, inspect contract, and TUI viewer coherent
- keep crash, crypto, and verification behavior visible through tests and tooling
- improve the trust surface around docs, diagnostics, and website guidance

## Next

- prove one bounded service authority without changing embedded storage
  semantics
- package the admitted daemon and network-server hosts as reproducible,
  non-root OCI images; exercise them locally with Docker or Podman before K3s
- deploy one writable K3s host with exclusive storage, verified offsite
  backups, restore drills, topology-specific RPO/RTO evidence, and the same
  reviewed image pinned by digest
- add observer and witness freshness evidence without treating witnesses as
  replicas or readiness as automatic failover
- define a bounded evidence-export boundary for identity, generation,
  integrity, recovery, freshness, authority, backup, durability, and build
  provenance without merging those claims
- retain fail-fast writer admission and bounded snapshot/WAL pressure while the
  hosted authority and cancellation contracts are reviewed

## Later

- logical SQL scans built on the admitted reader-visibility contract
- composite and covering secondary indexes after measured caller pressure
- independently exercised Swift/Kotlin wrappers and qualified mobile profiles
  after the C ABI ownership contract is established
- provider-owned opaque key lifecycle for future HSM, KMS, TPM, mobile-keystore,
  or controlled cryptographic implementations
- authenticated cryptographic-suite identity through a deliberate format
  revision, followed by verified full-rewrite suite migration
- entropy bookkeeping and richer audit reporting
- an admitted single-leader replication representation, verified snapshot
  bootstrap, and asynchronous warm standby with manual fenced promotion
- fenced automatic authority transfer with stale-primary rejection and explicit
  partition behavior
- synchronous quorum durability only if a concrete near-zero-RPO requirement
  justifies distributed-state-machine scope
- reproducible and attested release artifacts, named platform qualification,
  privilege/key-lifecycle review, and independent assurance-profile review

## Not Planned Yet

- becoming a general-purpose relational database product
- networked client/server operation as the core project shape
- shared-filesystem multi-writer operation or active-active replication
- feature parity with SQLite
- full-text search, vector search, or advanced indexing families outside the documented scope
- production-hardening promises before the design and implementation earn them
- blanket high-assurance, regulatory, certification, or defense-suitability
  claims detached from a named reviewed deployment profile
- a `fips` feature flag or generic compliance claim inferred from algorithm or
  provider selection

## For the full roadmap

Use the [Main Feature Roadmap](https://github.com/Arakendo/Tosumu/blob/main/docs-git/Plans/main-feature-roadmap.md) for the canonical
delivery checklist and current completion status. The full normative MVP and
stage definitions remain in `docs-site/Specifications/Tosumu Software Design Document.md`.
