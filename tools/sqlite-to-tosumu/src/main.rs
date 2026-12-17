//! Native representation probe for the first SQLite import profile.
#![forbid(unsafe_code)]

mod projection;
use projection::Projection;
use rusqlite::{types::ValueRef, Connection, OpenFlags};
use std::{env, error::Error, path::Path, process::ExitCode};
use tosumu_sql::{QueryResult, SqlDatabase, Value};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn matches_source(row: &rusqlite::Row<'_>, actual: &[Value]) -> Result<bool> {
    if row.as_ref().column_count() != actual.len() {
        return Ok(false);
    }
    for (i, value) in actual.iter().enumerate() {
        let equal = match (row.get_ref(i)?, value) {
            (ValueRef::Integer(a), Value::Integer(b)) => a == *b,
            (ValueRef::Text(a), Value::Text(b)) => a == b.as_bytes(),
            (ValueRef::Blob(a), Value::Blob(b)) => a == b,
            _ => false,
        };
        if !equal {
            return Ok(false);
        }
    }
    Ok(true)
}

fn check_export_path(output: &Path) -> Result<()> {
    if output.extension().and_then(|v| v.to_str()) != Some("tsm") {
        return Err("export destination must have the .tsm extension".into());
    }
    for suffix in ["", ".wal", ".writer.lock"] {
        let mut name = output.as_os_str().to_owned();
        name.push(suffix);
        match std::fs::symlink_metadata(&name) {
            Ok(_) => return Err(format!("destination or sidecar already exists: {name:?}").into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn transfer(source: &Path, table: Option<&str>, output: Option<&Path>) -> Result<u64> {
    let mut connection = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.execute_batch("PRAGMA trusted_schema=OFF")?;
    let snapshot = connection.transaction()?;
    let profile = Projection::read(&snapshot, table.unwrap_or("sample"), table.is_none())?;
    let mut select = snapshot.prepare(&profile.select())?;
    let scratch = if let Some(output) = output {
        check_export_path(output)?;
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        tempfile::tempdir_in(parent)?
    } else {
        tempfile::tempdir()?
    };
    let path = scratch.path().join("probe.tsm");
    let mut destination = SqlDatabase::create(&path)?;
    destination.execute(&profile.create())?;
    let insert = destination.prepare(&profile.insert())?;
    {
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            destination.execute_prepared(&insert, &profile.values(row)?)?;
        }
    }
    drop(destination);

    let recipient = tempfile::tempdir_in(scratch.path())?;
    let standalone = recipient.path().join("received.tsm");
    std::fs::copy(&path, &standalone)?;
    let mut reopened = SqlDatabase::open(&standalone)?;
    // Resolve the catalog even if the source has no rows to look up.
    reopened.explain(&profile.lookup())?;
    let lookup = reopened.prepare(&profile.lookup())?;
    let mut count = 0;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        let key = row.get::<_, i64>(0)?;
        let result = reopened.execute_prepared(&lookup, &[Value::Integer(key)])?;
        let QueryResult::Select { rows, .. } = result.result else {
            return Err("destination lookup did not return rows".into());
        };
        if rows.len() != 1 || !matches_source(row, &rows[0])? {
            return Err(format!("destination differs from source at key {key}").into());
        }
        count += 1;
    }
    drop(reopened);
    if let Some(output) = output {
        check_export_path(output)?;
        std::fs::File::options()
            .write(true)
            .open(&path)?
            .sync_all()?;
        // Linking publishes the closed main file in one no-replace operation.
        std::fs::hard_link(&path, output)?;
    }
    Ok(count)
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (source, table, output) = match args.as_slice() {
        [cmd, path] if cmd == "probe" => (path, None, None),
        [cmd, path, table] if cmd == "probe-table" => {
            (path, Some(table.to_str().ok_or("invalid table name")?), None)
        }
        [cmd, path, table, output] if cmd == "export-table" => (path, Some(table.to_str().ok_or("invalid table name")?), Some(Path::new(output))),
        _ => {
            return Err(
                "usage: sqlite-to-tosumu probe <source> | probe-table <source> <table> | export-table <source> <table> <new.tsm>".into(),
            )
        }
    };
    let count = transfer(Path::new(source), table, output)?;
    if let Some(path) = output {
        println!("Exported {count} verified rows to {}", path.display());
        return Ok(());
    }
    println!(
        "Verified {count} {} rows after reopening a temporary Tosumu database.",
        table.unwrap_or("sample")
    );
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
    fn export_preserves_existing_files_and_rolls_back_failed_transfers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("source.sqlite");
        let output = dir.path().join("out.tsm");
        let source = Connection::open(&path)?;
        source.execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY, label TEXT)")?;
        assert_eq!(transfer(&path, Some("t"), Some(&output))?, 0);
        let before = std::fs::read(&output)?;
        assert!(transfer(&path, Some("t"), Some(&output)).is_err());
        assert_eq!(std::fs::read(&output)?, before);

        let other = dir.path().join("other.tsm");
        source.execute_batch("INSERT INTO t VALUES (1,'ok'),(2,NULL)")?;
        assert!(transfer(&path, Some("t"), Some(&other))
            .unwrap_err()
            .to_string()
            .contains("requires a TEXT"));
        assert!(!other.exists());
        let wal = dir.path().join("other.tsm.wal");
        std::fs::write(&wal, b"existing")?;
        assert!(transfer(&path, Some("t"), Some(&other))
            .unwrap_err()
            .to_string()
            .contains("sidecar already exists"));
        assert_eq!(std::fs::read(wal)?, b"existing");
        assert!(!other.exists());
        Ok(())
    }

    #[test]
    fn verifier_detects_altered_value_and_type() -> Result<()> {
        let source = Connection::open_in_memory()?;
        let mut stmt = source.prepare("SELECT 2, 'Jazz'")?;
        let mut rows = stmt.query([])?;
        let row = rows.next()?.unwrap();
        let expected = [Value::Integer(2), Value::Text("Jazz".into())];
        assert!(matches_source(row, &expected)?);
        assert!(!matches_source(
            row,
            &[Value::Integer(3), expected[1].clone()]
        )?);
        assert!(!matches_source(
            row,
            &[Value::Integer(2), Value::Blob(b"Jazz".to_vec())]
        )?);
        Ok(())
    }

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
        assert_eq!(transfer(&path, None, None)?, 2);
        source.execute_batch("INSERT INTO sample VALUES (1, NULL, X'')")?;
        assert!(transfer(&path, None, None)
            .unwrap_err()
            .to_string()
            .contains("label requires a TEXT"));
        source.execute_batch("UPDATE sample SET label='ok', payload=1.25 WHERE id=1")?;
        assert!(transfer(&path, None, None)
            .unwrap_err()
            .to_string()
            .contains("payload requires a BLOB"));
        Ok(())
    }
}
