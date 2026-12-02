# SQLite to Tosumu

The experimental `probe` command reads the `id, label, payload` projection of an ordinary SQLite table named `sample` in a read-only transaction. It copies those cells into a temporary Tosumu SQL database, closes it, reopens it, and compares each row by integer key against the same SQLite snapshot. Success prints the number of rows verified. Use disposable sample data. Temporary files use the host temporary directory.

Create a source with these statements in SQLite:

```sql
CREATE TABLE sample (id INTEGER PRIMARY KEY, label TEXT, payload BLOB);
INSERT INTO sample VALUES (1, 'Alice', X'0001'), (2, 'Bob', X'');
```

From the Tosumu repository root:

```sh
cargo run -p sqlite-to-tosumu -- probe sample.sqlite
cargo test -p sqlite-to-tosumu
```

This profile requires distinct signed integer keys, UTF-8 text, and blobs. The probe handles only the named projection. Other columns, tables, schema objects, and constraints are outside its comparison. A general importer, schema preflight, and verified publication to a user-selected destination are later [workbench gates](../../docs-git/Plans/sqlite-import-and-file-inspection-workbench.md). The experimental tool uses the bundled rusqlite version already locked for benchmarking. Review its runtime role before distributing the converter.
