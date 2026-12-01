# Tosumu Reference Implementations

Over several years we built a C# system with libraries for indexing, migrations,
encrypted vaults, and application services. We revisit those implementations
when a Tosumu design question overlaps with a problem we have solved before.
The comparisons below describe what we study. Tosumu's own specifications,
implementation, and tests establish its behavior.

## Finding and updating records

Our earlier B+ tree maintained sorted keys through insertions, splits, and
deletions. Following a range across leaves helps us reason about preserving
key order when a node splits. Tosumu adds a physical constraint: a node has
to fit on a page, and a structural update has to survive recovery.

The cache implementation lets us study how a lookup changes recency and which
entry becomes eligible for eviction. In a database pager, eviction also has to
respect page ownership and pending writes. A ring buffer from the same system
offers a comparison for bounded buffering. Its wraparound behavior alone says
nothing about when a database write has reached durable storage.

## Protecting data and changing credentials

Our vault code separated the key that encrypted stored data from the
credentials used to unlock that key. This lets us trace a concrete operation:
when someone changes a passphrase, which key material must be rewrapped, and
which encrypted data can stay in place? The earlier security libraries also
give us examples of deriving keys for distinct purposes and handling a failed
authentication check. Tosumu's page authentication and protector behavior are
specified in the [Software Design Document](Tosumu%20Software%20Design%20Document.md).

## Changing schemas and exchanging application data

The earlier migration runner tracked schema changes and applied them in order.
We consult it when asking how a caller identifies the starting version and
what it can safely do after an interrupted upgrade. Tosumu's physical format
has its own [compatibility and migration rules](../file-format.md).

The prior system also recorded application changes for synchronization and
delivered notifications to subscribers. Those functions help us ask what a
recipient needs to resume after missing an update. Tosumu's WAL serves local
crash recovery. Application history, subscriptions, and replication have
different consumers and delivery requirements.

## Other design comparisons

The earlier in-memory resource store associated names with bytes, metadata,
and hashes. It provides examples for distinguishing a lookup by name from a
comparison of contents. Bloom filters, prefix trees, spatial indexes, and
time-sortable identifiers provide examples to revisit when a workload calls
for their lookup or ordering behavior.

Tonesu, a separate language-design project, influenced how we describe stable
meanings across revisions. One example in Tosumu is the distinction between
authenticating a stored page and establishing that it belongs to the latest
database state. The [security summary](../safety-and-limits.md) explains the
limits of the current engine.

## Public sources readers can inspect

- [SQLite](https://www.sqlite.org/src/doc/trunk/README.md) provides a comparison for page layout, overflow records, and WAL checkpoints.
- [LevelDB](https://github.com/google/leveldb) provides a comparison for sorted files, filtering, and compaction.
- The RustCrypto documentation describes the APIs for [authenticated encryption](https://docs.rs/chacha20poly1305/) and [Argon2](https://docs.rs/argon2/).

For shipped capabilities and work in progress, see the [roadmap](../roadmap.md).
