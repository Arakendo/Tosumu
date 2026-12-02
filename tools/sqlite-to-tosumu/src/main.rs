//! Native representation probe for the first SQLite import profile.
#![forbid(unsafe_code)]

use rusqlite::{types::ValueRef, Connection, OpenFlags};
use std::{env, error::Error, path::Path, process::ExitCode};
use tosumu_sql::{QueryResult, SqlDatabase, Value};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn sample_row(row: &rusqlite::Row<'_>) -> Result<Vec<Value>> {
    let ValueRef::Integer(id) = row.get_ref(0)? else {
        return Err("id requires an INTEGER value".into());
    };
    let ValueRef::Text(label) = row.get_ref(1)? else {
        return Err(format!("row {id}: label requires a TEXT value").into());
    };
    let ValueRef::Blob(payload) = row.get_ref(2)? else {
        return Err(format!("row {id}: payload requires a BLOB value").into());
    };
    Ok(vec![
        Value::Integer(id),
        Value::Text(std::str::from_utf8(label)?.to_owned()),
        Value::Blob(payload.to_vec()),
    ])
}

fn probe(source: &Path) -> Result<u64> {
    let mut connection = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.execute_batch("PRAGMA trusted_schema=OFF")?;
    let snapshot = connection.transaction()?;
    let ordinary: bool = snapshot.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_list
         WHERE schema='main' AND name='sample' AND type='table')",
        [],
        |row| row.get(0),
    )?;
    if !ordinary {
        return Err("expected an ordinary main.sample table".into());
    }
    let mut select = snapshot.prepare("SELECT id, label, payload FROM main.sample")?;
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("probe.tsm");
    let mut destination = SqlDatabase::create(&path)?;
    destination
        .execute("CREATE TABLE sample (id INTEGER PRIMARY KEY, label TEXT, payload BLOB)")?;
    let insert = destination.prepare("INSERT INTO sample VALUES (?, ?, ?)")?;
    {
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            destination.execute_prepared(&insert, &sample_row(row)?)?;
        }
    }
    drop(destination);

    let mut reopened = SqlDatabase::open(&path)?;
    let lookup = reopened.prepare("SELECT * FROM sample WHERE id = ?")?;
    let mut count = 0;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        let expected = sample_row(row)?;
        let result = reopened.execute_prepared(&lookup, &expected[..1])?;
        let QueryResult::Select { rows, .. } = result.result else {
            return Err("destination lookup did not return rows".into());
        };
        if rows.as_slice() != [expected] {
            return Err("destination row differs from the source snapshot".into());
        }
        count += 1;
    }
    Ok(count)
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() != 2 || args[0] != "probe" {
        return Err("usage: sqlite-to-tosumu probe <sample.sqlite>".into());
    }
    let count = probe(Path::new(&args[1]))?;
    println!("Verified {count} sample rows after reopening a temporary Tosumu database.");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_wal_rows_and_refuses_unsupported_cells() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("sample.sqlite");
        let source = Connection::open(&path)?;
        source.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
            CREATE TABLE sample(id INTEGER PRIMARY KEY, label, payload)",
        )?;
        for (id, label, bytes) in [
            (i64::MIN, "", vec![]),
            (i64::MAX, "雪\0A", vec![0u8; 20_000]),
        ] {
            source.execute(
                "INSERT INTO sample VALUES (?, ?, ?)",
                rusqlite::params![id, label, bytes],
            )?;
        }
        assert_eq!(probe(&path)?, 2);
        source.execute_batch("INSERT INTO sample VALUES (1, NULL, X'')")?;
        assert!(probe(&path)
            .unwrap_err()
            .to_string()
            .contains("label requires a TEXT"));
        source.execute_batch("UPDATE sample SET label='ok', payload=1.25 WHERE id=1")?;
        assert!(probe(&path)
            .unwrap_err()
            .to_string()
            .contains("payload requires a BLOB"));
        Ok(())
    }
}
