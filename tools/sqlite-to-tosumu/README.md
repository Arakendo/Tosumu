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

This profile requires distinct signed integer keys, UTF-8 text, and blobs. The probe handles only the named projection. Other columns, tables, schema objects, and constraints are outside its comparison. Broader schema preflight and protected export profiles are later [workbench gates](../../docs-git/Plans/sqlite-import-and-file-inspection-workbench.md). The experimental tool uses the bundled rusqlite version already locked for benchmarking. Review its runtime role before distributing the converter.

## External corpus trial

Run the native table probe directly against an ordinary SQLite table:

```sh
cargo run --locked -p sqlite-to-tosumu -- probe-table Chinook_Sqlite.sqlite Genre
python tools/sqlite-to-tosumu/corpus/replay.py Chinook_Sqlite.sqlite
```

Download the standalone file from the origin in the [Chinook manifest](corpus/chinook-v1.4.5.json) into an otherwise empty directory. Run the replay with the locked Cargo dependencies available locally. The runner checks file identity before and after the cases and compares exit status, stdout, and stderr with the manifest.

This experimental profile reads all ordinary columns in declaration order and requires a single first-column INTEGER primary key. It translates INTEGER, TEXT, NVARCHAR(n), and BLOB declarations and checks each actual cell before insertion. It accepts simple identifiers that both SQL parsers can use. Generated columns and NULL cells are outside the profile. Verification looks up every source key in a freshly reopened temporary Tosumu database and compares SQLite cell classes and bytes or integer values directly. It establishes row fidelity for the exercised keys. Schema constraint fidelity and independent enumeration of all destination rows remain outside this comparison.

## Export and open a table

Use disposable or shareable data. This export uses the default Tosumu sentinel protector. Anyone with the file can read its contents. Export one table to a fresh, offline .tsm path in a directory you control.

```sh
cargo run -p sqlite-to-tosumu -- export-table Chinook_Sqlite.sqlite Genre genres.tsm
cargo run -p tosumu-cli -- sql genres.tsm "SELECT GenreId, Name FROM Genre WHERE GenreId = 2"
```

The converter stages a new database, copies only its main file into a clean directory and checks the copied catalog and every source key against the same SQLite snapshot. After verification it publishes the staged main file with a no-replace hard link. The destination filesystem must support hard links. Existing output and sidecar paths are refused. Closing or terminating the tool before publication can leave temporary staging files after a process crash. Directory durability across power loss is unqualified.

Send the resulting .tsm file by itself. The Chinook replay exercises a separate native CLI process opening a renamed copy and finding Jazz under key 2. Export transfers the selected typed cells and supported primary key. Other tables, source constraints, indexes, triggers, and views are omitted.
