//! Synthetic consumer for KASEKI-001. Every fixture identity is one byte.
use std::sync::Barrier;
use tosumu_core::{KvReadTransaction, SharedKvStore, TosumuError};

#[derive(Debug)]
enum Stop {
    Storage(TosumuError),
    Conflict,
    Replay(Vec<u8>),
    Injected,
}

impl From<TosumuError> for Stop {
    fn from(error: TosumuError) -> Self {
        Self::Storage(error)
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Publish,
    CommitReplay,
    FailAfterLink,
}

struct Request {
    id: u8,
    adopter: u8,
    heads: [u8; 5],
    finding: u8,
}

fn keys(adopter: u8) -> [[u8; 2]; 5] {
    [*b"hs", *b"he", [b'a', adopter], *b"sc", [b'p', adopter]]
}

fn prepare(db: &SharedKvStore, adopter: u8, id: u8) -> Request {
    let reader = db.snapshot().unwrap();
    let heads = keys(adopter).map(|key| reader.get(&key).unwrap().unwrap()[0]);
    for revision in &heads[..3] {
        assert!(reader.get(&[b'd', *revision]).unwrap().is_some());
    }
    assert_eq!(reader.get(b"excluded").unwrap(), None);
    Request {
        id,
        adopter,
        heads,
        finding: 42,
    }
}

impl Request {
    // Fixed-width encoding binds every variable part of the submission.
    fn receipt(&self) -> Vec<u8> {
        let mut bytes = vec![self.id, self.adopter, self.finding];
        bytes.extend(self.heads);
        bytes
    }

    fn submit(&self, db: &SharedKvStore, mode: Mode) -> Result<Vec<u8>, Stop> {
        let receipt = self.receipt();
        let result = db.try_write(|tx| {
            if let Some(saved) = tx.get(&[b'r', self.id])? {
                if saved != receipt {
                    return Err(Stop::Conflict);
                }
                return match mode {
                    Mode::CommitReplay => Ok(saved),
                    _ => Err(Stop::Replay(saved)),
                };
            }
            for (key, expected) in keys(self.adopter).iter().zip(self.heads) {
                if tx.get(key)? != Some(vec![expected]) {
                    return Err(Stop::Conflict);
                }
            }
            for revision in &self.heads[..3] {
                if tx.get(&[b'd', *revision])?.is_none() {
                    return Err(Stop::Conflict);
                }
            }
            if tx.get(b"excluded")?.is_some()
                || tx.get(&[b'f', self.id])?.is_some()
                || tx.get(&[b'l', self.id])?.is_some()
            {
                return Err(Stop::Conflict);
            }
            tx.put(&[b'f', self.id], &[self.finding])?;
            tx.put(&[b'l', self.id], &self.heads)?;
            if matches!(mode, Mode::FailAfterLink) {
                return Err(Stop::Injected);
            }
            tx.put(&[b'r', self.id], &receipt)?;
            tx.put(&[b'p', self.adopter], &[self.id])?;
            Ok(receipt)
        });
        match result {
            Err(Stop::Replay(saved)) => Ok(saved),
            other => other,
        }
    }

    fn check(&self, reader: &KvReadTransaction, published: bool) {
        for (kind, value) in [
            (b'f', vec![self.finding]),
            (b'l', self.heads.to_vec()),
            (b'r', self.receipt()),
        ] {
            assert_eq!(
                reader.get(&[kind, self.id]).unwrap(),
                published.then_some(value)
            );
        }
    }
}

fn fixture() -> (tempfile::TempDir, SharedKvStore) {
    let dir = tempfile::tempdir().unwrap();
    let db = SharedKvStore::create(&dir.path().join("case.tsm")).unwrap();
    db.write(|tx| {
        for (key, rev) in keys(1).iter().zip([1, 2, 3, 5, 0]) {
            tx.put(key, &[rev])?;
        }
        tx.put(&[b'a', 2], &[4])?;
        tx.put(&[b'p', 2], &[0])?;
        for (id, body) in [(1, 10), (2, 20), (3, 30), (4, 30)] {
            tx.put(&[b'd', id], &[body])?;
        }
        Ok(())
    })
    .unwrap();
    (dir, db)
}

fn verify_twice(dir: &tempfile::TempDir, db: SharedKvStore, check: impl Fn(&KvReadTransaction)) {
    check(&db.snapshot().unwrap());
    drop(db);
    let reopened = SharedKvStore::open(&dir.path().join("case.tsm")).unwrap();
    check(&reopened.snapshot().unwrap());
}

#[test]
fn independent_adoptions_withdrawal_and_identical_readoption() {
    let (dir, db) = fixture();
    let a = prepare(&db, 1, 10);
    let b = prepare(&db, 2, 11);
    a.submit(&db, Mode::Publish).unwrap();
    b.submit(&db, Mode::Publish).unwrap();
    let stale = prepare(&db, 1, 12);
    let next_b = prepare(&db, 2, 13);
    db.delete(&[b'a', 1]).unwrap();
    assert!(matches!(
        stale.submit(&db, Mode::Publish),
        Err(Stop::Conflict)
    ));
    next_b.submit(&db, Mode::Publish).unwrap();
    db.write(|tx| {
        tx.put(&[b'd', 6], &[30])?;
        tx.put(&[b'a', 1], &[6])
    })
    .unwrap();
    assert!(matches!(
        stale.submit(&db, Mode::Publish),
        Err(Stop::Conflict)
    ));
    let fresh = prepare(&db, 1, 14);
    fresh.submit(&db, Mode::Publish).unwrap();
    verify_twice(&dir, db, |reader| {
        for event in [&a, &b, &next_b, &fresh] {
            event.check(reader, true);
            for (id, body) in event.heads.iter().zip([10, 20, 30]) {
                assert_eq!(reader.get(&[b'd', *id]).unwrap(), Some(vec![body]));
            }
        }
        stale.check(reader, false);
        assert_eq!(reader.get(&[b'p', 1]).unwrap(), Some(vec![14]));
        assert_eq!(reader.get(&[b'p', 2]).unwrap(), Some(vec![13]));
    });
}

#[test]
fn selective_dependencies_and_callback_rollback() {
    for key in [
        *b"hs",
        *b"he",
        [b'a', 1],
        *b"sc",
        *b"ex",
        *b"dd",
        *b"ok",
        *b"xx",
    ] {
        let (dir, db) = fixture();
        let request = prepare(&db, 1, 10);
        match &key {
            b"sc" => db
                .write(|tx| {
                    tx.put(b"competitor", b"new")?;
                    tx.put(b"sc", &[6])
                })
                .unwrap(),
            b"ex" => db.put(b"excluded", b"new").unwrap(),
            b"dd" => db.delete(&[b'd', 2]).unwrap(),
            b"xx" => (),
            b"ok" => db.put(b"unrelated", b"other").unwrap(),
            _ => db
                .write(|tx| {
                    tx.put(&[b'd', 6], b"new")?;
                    tx.put(&key, &[6])
                })
                .unwrap(),
        }
        let before = db.connection_info().unwrap().latest_generation;
        let applied = key == *b"ok";
        if key == *b"xx" {
            assert!(matches!(
                request.submit(&db, Mode::FailAfterLink),
                Err(Stop::Injected)
            ));
        } else if applied {
            request.submit(&db, Mode::Publish).unwrap();
        } else {
            assert!(matches!(
                request.submit(&db, Mode::Publish),
                Err(Stop::Conflict)
            ));
        }
        if !applied {
            assert_eq!(db.connection_info().unwrap().latest_generation, before);
        }
        verify_twice(&dir, db, |reader| {
            request.check(reader, applied);
            assert_eq!(
                reader.get(&[b'p', 1]).unwrap(),
                Some(vec![if applied { 10 } else { 0 }])
            );
        });
    }
}

#[test]
fn competing_parents_publish_one_complete_revision() {
    let (dir, db) = fixture();
    let requests = [prepare(&db, 1, 10), prepare(&db, 1, 11)];
    let old = db.snapshot().unwrap();
    let start = Barrier::new(3);
    let results = std::thread::scope(|scope| {
        let start = &start;
        let db = &db;
        let workers = [&requests[0], &requests[1]].map(|req| {
            scope.spawn(move || {
                start.wait();
                req.submit(db, Mode::Publish)
            })
        });
        start.wait();
        workers.map(|worker| worker.join().unwrap())
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(Stop::Conflict)))
            .count(),
        1
    );
    for req in &requests {
        req.check(&old, false);
    }
    assert_eq!(old.get(&[b'p', 1]).unwrap(), Some(vec![0]));
    drop(old);
    verify_twice(&dir, db, |reader| {
        for (req, result) in requests.iter().zip(&results) {
            req.check(reader, result.is_ok());
            if result.is_ok() {
                assert_eq!(reader.get(&[b'p', 1]).unwrap(), Some(vec![req.id]));
            }
        }
    });
}

#[test]
fn receipt_precedes_head_validation_after_restart() {
    let (dir, db) = fixture();
    let original = prepare(&db, 1, 10);
    drop(original.submit(&db, Mode::Publish).unwrap());
    let next = prepare(&db, 1, 11);
    next.submit(&db, Mode::Publish).unwrap();
    drop(db);
    let db = SharedKvStore::open(&dir.path().join("case.tsm")).unwrap();
    let before = db.connection_info().unwrap().latest_generation;
    assert_eq!(
        original.submit(&db, Mode::Publish).unwrap(),
        original.receipt()
    );
    let altered = Request {
        finding: 99,
        ..original
    };
    assert!(matches!(
        altered.submit(&db, Mode::Publish),
        Err(Stop::Conflict)
    ));
    assert_eq!(db.connection_info().unwrap().latest_generation, before);
    verify_twice(&dir, db, |reader| {
        original.check(reader, true);
        next.check(reader, true);
        assert_eq!(reader.get(&[b'p', 1]).unwrap(), Some(vec![11]));
    });
}

#[test]
fn three_investigators_compare_duplicate_completion_paths() {
    for mode in [Mode::CommitReplay, Mode::Publish] {
        let (dir, db) = fixture();
        let a = prepare(&db, 1, 10);
        drop(a.submit(&db, Mode::Publish).unwrap());
        let b = db.clone();
        let token = b.get_with_version(b"investigator-b").unwrap().version;
        let pin = db.snapshot().unwrap();
        let before = db.connection_info().unwrap();
        assert_eq!(a.submit(&db, mode).unwrap(), a.receipt());
        let after = db.connection_info().unwrap();
        let applied = b
            .put_if_version(b"investigator-b", &token, b"published")
            .unwrap()
            .applied();
        let rollback = matches!(mode, Mode::Publish);
        eprintln!(
            "rollback={rollback} generation {} -> {}, retained WAL {} -> {}, B applied={applied}",
            before.latest_generation,
            after.latest_generation,
            before.retained_wal_bytes,
            after.retained_wal_bytes
        );
        assert_eq!(
            before.latest_generation == after.latest_generation,
            rollback
        );
        assert_eq!(
            before.retained_wal_bytes == after.retained_wal_bytes,
            rollback
        );
        assert_eq!(applied, rollback);
        drop(pin);
        drop(b);
        verify_twice(&dir, db, |c| {
            a.check(c, true);
            assert_eq!(c.get(&[b'p', 1]).unwrap(), Some(vec![10]));
            assert_eq!(
                c.get(b"investigator-b").unwrap(),
                applied.then(|| b"published".to_vec())
            );
            assert_eq!(c.scan(b"f", b"g").unwrap().len(), 1);
        });
    }
}

#[test]
fn storage_failure_preserves_its_cause() {
    let (_dir, db) = fixture();
    let result: Result<(), Stop> = db.try_write(|tx| Ok(tx.put(b"", b"value")?));
    assert!(matches!(
        result,
        Err(Stop::Storage(TosumuError::InvalidArgument(_)))
    ));
}
