//! Generate the website's recorded snapshot experiment from a disposable database.
use tosumu_core::SharedKvStore;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let db = SharedKvStore::create(&directory.path().join("demo.tsm"))?;
    let key = b"colour";
    db.put(key, b"blue")?;
    let first = db.get_with_version(key)?;
    println!(
        "Commit blue. The database is at generation {}.",
        first.version.generation()
    );

    let pinned = db.snapshot()?;
    println!(
        "Open reader A. Its snapshot is pinned to generation {}.",
        pinned.generation()
    );
    db.put(key, b"green")?;
    let fresh = db.snapshot()?;
    println!(
        "Commit green and open reader B. Its snapshot is at generation {}.",
        fresh.generation()
    );

    for (name, reader) in [("A", &pinned), ("B", &fresh)] {
        let bytes = reader.get(key)?.ok_or("expected the colour key")?;
        let value = std::str::from_utf8(&bytes)?;
        println!(
            "Reader {name} reads {value} at generation {}.",
            reader.generation()
        );
    }
    let write = db.put_if_version(key, &first.version, b"red")?;
    println!(
        "Try writing red using the original generation. Applied: {}.",
        write.applied()
    );
    let latest = db.get_with_version(key)?;
    let value = std::str::from_utf8(latest.value.as_deref().ok_or("missing final colour")?)?;
    println!(
        "Read the committed value: {value}, generation {}.",
        latest.version.generation()
    );
    Ok(())
}
