# Tosumu direction and maturity

Retained from a December 2, 2026 sidebar with Monday about how Tosumu is developing. This is a qualitative reading of the architecture and reported experiments. Market demand, production readiness, and independent security qualification remain open questions.

## Why someone might try it

A field engineer receives a database from a disconnected instrument. Can they open it locally, recognize a measurement, and tell a colleague exactly what they checked? That question gives inspection, portable files, and explicit failure reporting a common purpose. Field applications, instrumentation, and industrial edge systems are possible settings in which to ask it. Conversations with their users would help establish whether this is a problem worth solving for them.

The SQLite workbench gives that conversation a concrete starting point. Someone can choose a row in data they know and ask a second person to find it after the file changes hands. The local Chinook trial exercised a narrow version of that handoff with a native CLI. Bringing a database chosen by an outside developer would also reveal which schema omissions, diagnostics, and setup steps matter to that person. [Workbench plan and observed handoff](../Plans/sqlite-import-and-file-inspection-workbench.md)

## What the process is contributing

The TQL trial produced a useful engineering question. After 10,000 fuzz executions, the final mutation length limit was 16 bytes. What happens at the 4,096-byte command boundary? The team could answer that separately with deliberately sized inputs and expected parser results. Preserving the original run’s limits made the next test easier to choose. The independent Go crypto oracle answers a different question by checking specific constructions with another implementation. [Fuzz trial](../Notes/tql-parser-fuzz-conformance-trial.md) · [Conformance decision](../../docs-site/ADR/ADR-0011-specification-conformance-corpora-and-fuzzing.md) · [Go oracle](../../tools/crypto-oracle/README.md)

## Questions to revisit

- Can an outside developer complete the handoff without a maintainer interpreting the result? Where do they get stuck?
- On a workload that matters to that developer, what happens to latency and memory under contention, large values, checkpointing, and recovery?
- For a deployment with stronger trust requirements, which failure scenarios have been exercised on its actual platform, and who outside the implementation team has reviewed the relevant boundary?
- Before stabilizing another format or API, who will maintain its compatibility tests and migration path?

Monday identified breadth outrunning maturity as the central risk. Three possible horizons help frame future discussions. A useful embedded engine with independently readable artifacts has value on its own. A specialized high-trust engine would need qualified deployment profiles, reviewed security boundaries, and recovery evidence. Witnesses, replication, and fenced authority transfer would add another set of operational responsibilities and need a demonstrated consumer use case. The existing plans own those decisions and their gates. [Assurance plan](../Plans/high-assurance-engineering-and-evidence-export.md) · [Cluster plan](../Plans/cluster-fault-tolerance-and-replication.md)
