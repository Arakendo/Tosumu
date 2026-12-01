// B+ tree index on top of the Pager.
//
// Source of truth: docs-site/Specifications/Tosumu Software Design Document.md §5.5, §6.2.
//
// Layout recap
// ─────────────
// Page header (22 bytes):
//   [0]  page_type: u8
//   [1]  flags: u8
//   [2]  slot_count: u16 LE
//   [4]  free_start: u16 LE   (end of slot array)
//   [6]  free_end:   u16 LE   (start of heap, grows down)
//   [8]  fragmented_bytes: u16 LE
//   [10] reserved: u16
//   [12] reserved: u16
//   [14] next_leaf / leftmost_child: u64 LE
//        • leaf pages:     pgno of next leaf in sorted chain (0 = end)
//        • internal pages: pgno of leftmost child
//
// Leaf slot payload:   existing RECORD_LIVE / RECORD_TOMBSTONE wire format
// Internal slot payload: [right_child: u64 LE][key_len: u16 LE][key bytes]
//   Slot i represents the separator key whose right child is right_child.
//   leftmost_child lives in the page header (HDR_LEFTMOST).
//   Slots are maintained in sorted order by separator key.
//
// Splits
// ──────
// Leaf split: read all records (LWW), split at midpoint, rewrite both halves,
//             link the new leaf into the chain, promote min-key-of-right upward.
// Internal split: collect all (sep_key, right_child) + leftmost, insert new entry,
//                 split at mid; promote entries[mid].key. Left keeps original
//                 leftmost; right's leftmost = entries[mid].right_child.
// Root split: allocate new root, leftmost = old_root, one slot = (promoted_key, new_half).

use std::path::Path;

use crate::error::{Result, TosumuError};
use crate::format::*;
use crate::pager::{OpenUnlock, Pager, RebuildContext};
use crate::writer_gate::WriterGuard;

#[path = "btree/read.rs"]
mod read;

// Page header field offsets — canonical definitions are PAGE_OFF_* in format.rs.
// Local aliases kept for readability within btree.rs.
const HDR_PAGE_TYPE: usize = PAGE_OFF_TYPE;
const HDR_SLOT_COUNT: usize = PAGE_OFF_SLOT_COUNT;
const HDR_FREE_START: usize = PAGE_OFF_FREE_START;
const HDR_FREE_END: usize = PAGE_OFF_FREE_END;
/// Dual-purpose field at offset 14:
/// • leaf pages:     pgno of next leaf in sorted order (0 = tail)
/// • internal pages: pgno of leftmost child
const HDR_LEFTMOST: usize = PAGE_OFF_LEFTMOST;

// Internal slot overhead: right_child(u64) + key_len(u16) = 10 bytes.
const INTERNAL_RECORD_OVERHEAD: usize = 10;

// Record-type discriminants (re-exported from format.rs via glob, kept explicit for clarity).
// RECORD_LIVE   = 0x01
// RECORD_TOMBSTONE = 0x02

/// B+ tree stored in a tosumu pager file.
pub struct BTree {
    pub(crate) pager: Pager,
}

impl BTree {
    pub(crate) fn from_open_pager(pager: Pager) -> Result<Self> {
        if pager.root_page() == 0 {
            return Err(TosumuError::Corrupt {
                pgno: 0,
                reason: "root_page is 0 — not a BTree file",
            });
        }
        Ok(BTree { pager })
    }

    pub(crate) fn open_with_writer_guard(
        path: &Path,
        unlock: OpenUnlock<'_>,
        writer_guard: &WriterGuard,
    ) -> Result<Self> {
        Self::from_open_pager(Pager::open_with_writer_guard_and_unlock(
            path,
            unlock,
            writer_guard,
        )?)
    }

    pub(crate) fn create_rebuild_staging(path: &Path, context: &RebuildContext) -> Result<Self> {
        // A create_new failure means this call never owned the path and must
        // not clean anything at that name.
        let mut pager = Pager::create_rebuild_staging(path, context)?;
        let result = (|| {
            let root_pgno = pager.allocate(PAGE_TYPE_LEAF)?;
            pager.set_root_page(root_pgno)?;
            Ok(Self { pager })
        })();
        if result.is_err() {
            // Pager creation succeeded with create_new, so this call owns the
            // staging artifacts even if root initialization failed.
            let _ = std::fs::remove_file(path);
            let _ = std::fs::remove_file(crate::wal::wal_path(path));
            let _ = std::fs::remove_file(crate::writer_gate::writer_lock_path(path));
        }
        result
    }

    pub(crate) fn rebuild_context(&mut self) -> Result<RebuildContext> {
        self.pager.rebuild_context()
    }

    // ── Construction ─────────────────────────────────────────────────────────

    /// Create a new `.tsm` file with an empty B+ tree.
    pub fn create(path: &Path) -> Result<Self> {
        let mut pager = Pager::create(path)?;
        let root_pgno = pager.allocate(PAGE_TYPE_LEAF)?;
        pager.set_root_page(root_pgno)?;
        Ok(BTree { pager })
    }

    /// Create a new passphrase-encrypted `.tsm` file with an empty B+ tree.
    pub fn create_encrypted(path: &Path, passphrase: &str) -> Result<Self> {
        let mut pager = Pager::create_encrypted(path, passphrase)?;
        let root_pgno = pager.allocate(PAGE_TYPE_LEAF)?;
        pager.set_root_page(root_pgno)?;
        Ok(BTree { pager })
    }

    /// Open an existing `.tsm` file.
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_open_pager(Pager::open(path)?)
    }

    /// Open an existing `.tsm` file in read-only mode.
    pub fn open_readonly(path: &Path) -> Result<Self> {
        Self::from_open_pager(Pager::open_readonly(path)?)
    }

    /// Open an existing passphrase-protected `.tsm` file.
    pub fn open_with_passphrase(path: &Path, passphrase: &str) -> Result<Self> {
        Self::from_open_pager(Pager::open_with_passphrase(path, passphrase)?)
    }

    pub fn open_with_passphrase_readonly(path: &Path, passphrase: &str) -> Result<Self> {
        Self::from_open_pager(Pager::open_with_passphrase_readonly(path, passphrase)?)
    }

    /// Open an existing recovery-key-protected `.tsm` file.
    pub fn open_with_recovery_key(path: &Path, recovery_str: &str) -> Result<Self> {
        Self::from_open_pager(Pager::open_with_recovery_key(path, recovery_str)?)
    }

    pub fn open_with_recovery_key_readonly(path: &Path, recovery_str: &str) -> Result<Self> {
        Self::from_open_pager(Pager::open_with_recovery_key_readonly(path, recovery_str)?)
    }

    pub fn open_with_keyfile(path: &Path, keyfile_path: &Path) -> Result<Self> {
        Self::from_open_pager(Pager::open_with_keyfile(path, keyfile_path)?)
    }

    pub fn open_with_keyfile_readonly(path: &Path, keyfile_path: &Path) -> Result<Self> {
        Self::from_open_pager(Pager::open_with_keyfile_readonly(path, keyfile_path)?)
    }

    // ── Point operations ─────────────────────────────────────────────────────

    /// Look up `key`. Returns `Some(value)` if found and live, `None` otherwise.
    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        read::get(&self.pager, key)
    }

    /// Insert or update `key` → `value`.
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        self.write_atomically_if_needed(|tree| tree.put_inner(key, value))
    }

    fn put_inner(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        if key.is_empty() {
            return Err(TosumuError::InvalidArgument("key must not be empty"));
        }
        if key.len() > u16::MAX as usize {
            return Err(TosumuError::InvalidArgument(
                "key exceeds u16 maximum length",
            ));
        }
        if value.len() > MAX_VALUE_SIZE {
            return Err(TosumuError::ValueTooLarge {
                actual: value.len() as u64,
                maximum: MAX_VALUE_SIZE as u64,
            });
        }
        let leaf_pgno = self.find_leaf(key)?;
        let previous_overflow = self.pager.with_page(leaf_pgno, |page| {
            Ok(match leaf_get(page, leaf_pgno, key)? {
                Some(LeafValue::Overflow { head, length }) => Some((head, length)),
                _ => None,
            })
        })?;
        let record = if key
            .len()
            .checked_add(value.len())
            .map_or(true, |size| size > RECORD_MAX_KV)
        {
            let head = self.allocate_overflow_chain(value)?;
            encode_overflow(key, value.len(), head)
        } else {
            encode_live(key, value)
        };
        let root = self.pager.root_page();
        if let Some((promoted_key, new_pgno)) = self.insert_record(root, key, &record)? {
            // Root split — allocate a new root internal page.
            let old_root = root;
            let new_root = self.pager.allocate(PAGE_TYPE_INTERNAL)?;
            self.pager.with_page_mut(new_root, |page| {
                write_u64(page, HDR_LEFTMOST, old_root);
                internal_slot_insert_sorted(page, &promoted_key, new_pgno)
            })?;
            self.pager.set_root_page(new_root)?;
        }
        if let Some((head, length)) = previous_overflow {
            self.free_overflow_chain(head, length)?;
        }
        Ok(())
    }

    /// Delete `key`. No-op if the key does not exist.
    ///
    /// If the leaf has room, appends a tombstone (lazy delete). If the leaf is
    /// full, compacts it in place (removes the key from the live set).
    pub fn delete(&mut self, key: &[u8]) -> Result<()> {
        self.write_atomically_if_needed(|tree| tree.delete_inner(key))
    }

    fn delete_inner(&mut self, key: &[u8]) -> Result<()> {
        let leaf_pgno = self.find_leaf(key)?;

        // Check the key is actually present.
        let previous = self
            .pager
            .with_page(leaf_pgno, |page| leaf_get(page, leaf_pgno, key))?;
        if previous.is_none() {
            return Ok(());
        }
        let previous_overflow = match previous {
            Some(LeafValue::Overflow { head, length }) => Some((head, length)),
            Some(LeafValue::Inline(_)) => None,
            None => unreachable!(),
        };

        let tomb = encode_tombstone(key);
        let needed = SLOT_SIZE + tomb.len();
        let fits = self
            .pager
            .with_page(leaf_pgno, |page| Ok(leaf_free_space(page) >= needed))?;

        if fits {
            self.pager
                .with_page_mut(leaf_pgno, |page| leaf_slot_append(page, &tomb))?;
        } else {
            // Compact: rewrite leaf without the deleted key.
            let (mut live, next) = self.pager.with_page(leaf_pgno, |page| {
                let live = leaf_read_all_refs(page);
                let next = read_u64(page, HDR_LEFTMOST);
                Ok((live, next))
            })?;
            live.retain(|(k, _)| k.as_slice() != key);
            self.pager
                .with_page_mut(leaf_pgno, |page| leaf_rewrite_refs(page, next, &live))?;
        }
        if let Some((head, length)) = previous_overflow {
            self.free_overflow_chain(head, length)?;
        }
        Ok(())
    }

    fn write_atomically_if_needed<F, T>(&mut self, operation: F) -> Result<T>
    where
        F: FnOnce(&mut Self) -> Result<T>,
    {
        if self.pager.transaction_active() {
            return operation(self);
        }

        self.pager.begin_txn()?;
        match operation(self) {
            Ok(value) => {
                self.pager.commit_txn()?;
                Ok(value)
            }
            Err(error) => {
                self.pager.rollback_txn();
                Err(error)
            }
        }
    }

    // ── Range scan ───────────────────────────────────────────────────────────

    /// Return all live key-value pairs where `start <= key <= end`, sorted by key.
    ///
    /// Descends to the leaf containing `start`, then walks the leaf chain forward.
    /// Stops as soon as any key on the current page exceeds `end`: the B+ tree
    /// invariant guarantees that all keys on subsequent pages in the chain are
    /// >= the page-separator between the current and next page, which is > any
    /// key on the current page, so those pages cannot contain in-range keys.
    pub fn scan_by_key(&self, start: &[u8], end: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        read::scan(&self.pager, start, end)
    }

    /// Scan all pages in physical order (for debugging / verification).
    ///
    /// Correctness invariant: pages are iterated in allocation order (pgno 1,
    /// 2, … page_count-1). Because records are always appended and never moved
    /// between pages, later entries for the same key always appear at higher
    /// pgnos.  The `BTreeMap` last-write-wins semantics therefore always
    /// reflect the most recently written value — this is a required ordering
    /// assumption.  If page reuse / compaction is added in future stages, this
    /// scan must be revisited.
    pub fn scan_physical(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut map: std::collections::BTreeMap<Vec<u8>, Option<LeafValue>> = Default::default();
        for pgno in 1..self.pager.page_count() {
            self.pager.with_page(pgno, |page| {
                match page[HDR_PAGE_TYPE] {
                    PAGE_TYPE_LEAF => {}
                    // Non-leaf pages carry no KV data; skip cleanly.
                    // OVERFLOW and FREE are defined types (Stage 2+); treat
                    // them the same as INTERNAL for forward-compatibility.
                    PAGE_TYPE_INTERNAL | PAGE_TYPE_OVERFLOW | PAGE_TYPE_FREE => return Ok(()),
                    _ => {
                        return Err(TosumuError::Corrupt {
                            pgno,
                            reason: "unknown page type in physical scan",
                        })
                    }
                }
                // Validate slot array bounds before reading any record data.
                // After this returns Ok, every slot's off+len is within
                // PAGE_PLAINTEXT_SIZE and the slot array itself doesn't
                // overlap the heap — no further bounds checks needed below.
                inv_check_slots(page, pgno)?;
                let slot_count = read_u16(page, HDR_SLOT_COUNT) as usize;
                for i in 0..slot_count {
                    let slot_pos = PAGE_HEADER_SIZE + i * SLOT_SIZE;
                    let off = read_u16(page, slot_pos) as usize;
                    let len = read_u16(page, slot_pos + 2) as usize;
                    // Bounds already verified by inv_check_slots.
                    let rec = &page[off..off + len];
                    if rec.is_empty() {
                        continue;
                    }
                    match rec[0] {
                        RECORD_LIVE if rec.len() >= 5 => {
                            let kl = u16::from_le_bytes([rec[1], rec[2]]) as usize;
                            let vl = u16::from_le_bytes([rec[3], rec[4]]) as usize;
                            if 5 + kl + vl == rec.len() {
                                let k = rec[5..5 + kl].to_vec();
                                let v = rec[5 + kl..5 + kl + vl].to_vec();
                                map.insert(k, Some(LeafValue::Inline(v)));
                            }
                        }
                        RECORD_OVERFLOW if rec.len() >= 19 => {
                            let kl = u16::from_le_bytes([rec[1], rec[2]]) as usize;
                            let length = u64::from_le_bytes(rec[3..11].try_into().unwrap());
                            let head = u64::from_le_bytes(rec[11..19].try_into().unwrap());
                            if 19 + kl == rec.len() {
                                let k = rec[19..19 + kl].to_vec();
                                map.insert(k, Some(LeafValue::Overflow { head, length }));
                            }
                        }
                        RECORD_TOMBSTONE if rec.len() >= 3 => {
                            let kl = u16::from_le_bytes([rec[1], rec[2]]) as usize;
                            if 3 + kl == rec.len() {
                                let k = rec[3..3 + kl].to_vec();
                                map.insert(k, None);
                            }
                        }
                        _ => {}
                    }
                }
                Ok(())
            })?;
        }
        map.into_iter()
            .filter_map(|(key, value)| match value {
                Some(LeafValue::Inline(value)) => Some(Ok((key, value))),
                Some(LeafValue::Overflow { head, length }) => Some(
                    self.read_overflow_chain(head, length)
                        .map(|value| (key, value)),
                ),
                None => None,
            })
            .collect()
    }

    /// Return the current page count (header page + data pages).
    pub fn page_count(&self) -> u64 {
        self.pager.page_count()
    }

    fn allocate_overflow_chain(&mut self, value: &[u8]) -> Result<u64> {
        let page_count = value.len().div_ceil(OVERFLOW_PAYLOAD_SIZE);
        let mut pages = Vec::with_capacity(page_count);
        for _ in 0..page_count {
            pages.push(self.pager.allocate(PAGE_TYPE_OVERFLOW)?);
        }

        for (index, pgno) in pages.iter().copied().enumerate() {
            let next = pages.get(index + 1).copied().unwrap_or(0);
            let start = index * OVERFLOW_PAYLOAD_SIZE;
            let end = (start + OVERFLOW_PAYLOAD_SIZE).min(value.len());
            self.pager.with_page_mut(pgno, |page| {
                write_u64(page, HDR_LEFTMOST, next);
                page[PAGE_HEADER_SIZE..PAGE_HEADER_SIZE + end - start]
                    .copy_from_slice(&value[start..end]);
                Ok(())
            })?;
        }
        Ok(pages[0])
    }

    fn read_overflow_chain(&self, head: u64, length: u64) -> Result<Vec<u8>> {
        read::read_overflow_chain(&self.pager, head, length)
    }

    fn free_overflow_chain(&mut self, head: u64, length: u64) -> Result<()> {
        let expected_pages = usize::try_from(length)
            .map_err(|_| TosumuError::OverflowChainCorrupt {
                pgno: head,
                length,
                reason: "overflow logical length does not fit usize",
            })?
            .div_ceil(OVERFLOW_PAYLOAD_SIZE);
        let mut current = head;
        let mut seen = std::collections::HashSet::new();
        for _ in 0..expected_pages {
            if current == 0 || !seen.insert(current) {
                return Err(TosumuError::OverflowChainCorrupt {
                    pgno: current,
                    length,
                    reason: "overflow chain is missing or cyclic",
                });
            }
            let next = self
                .pager
                .with_page(current, |page| Ok(read_u64(page, HDR_LEFTMOST)))?;
            self.pager.release_page(current)?;
            current = next;
        }
        if current != 0 {
            return Err(TosumuError::OverflowChainCorrupt {
                pgno: current,
                length,
                reason: "overflow chain has extra segments",
            });
        }
        Ok(())
    }

    /// Return the root page number.
    pub fn root_page(&self) -> u64 {
        self.pager.root_page()
    }

    /// Begin a write transaction on the underlying pager.
    pub(crate) fn begin_txn(&mut self) -> Result<()> {
        self.pager.begin_txn()
    }

    /// Commit the current transaction (fsync WAL + flush dirty pages to .tsm).
    pub(crate) fn commit_txn(&mut self) -> Result<()> {
        self.pager.commit_txn()
    }

    #[cfg(test)]
    pub(crate) fn commit_txn_with_crash_file(
        &mut self,
        crash_file: &mut crate::test_helpers::CrashFile,
    ) -> Result<()> {
        self.pager.commit_txn_with_crash_file(crash_file)
    }

    /// Roll back the current transaction (discard dirty pages).
    pub(crate) fn rollback_txn(&mut self) {
        self.pager.rollback_txn()
    }

    #[cfg(test)]
    pub(crate) fn appended_wal_record_count(&self) -> u64 {
        self.pager.appended_wal_record_count()
    }

    /// Walk from the root to the leftmost leaf and return the height (1 = single leaf).
    pub fn tree_height(&self) -> Result<usize> {
        const MAX_DEPTH: usize = 64;
        let mut pgno = self.pager.root_page();
        let mut h = 1;
        loop {
            if h > MAX_DEPTH {
                return Err(TosumuError::Corrupt {
                    pgno,
                    reason: "tree height exceeds maximum (cycle suspected)",
                });
            }
            let page_count = self.pager.page_count();
            if pgno == 0 || pgno >= page_count {
                return Err(TosumuError::Corrupt {
                    pgno,
                    reason: "internal page has out-of-range leftmost child",
                });
            }
            let page_type = self.pager.with_page(pgno, |page| Ok(page[HDR_PAGE_TYPE]))?;
            if page_type == PAGE_TYPE_LEAF {
                return Ok(h);
            }
            pgno = self
                .pager
                .with_page(pgno, |page| Ok(read_u64(page, HDR_LEFTMOST)))?;
            h += 1;
        }
    }

    // ── Private — traversal ──────────────────────────────────────────────────

    /// Traverse internal pages to reach the leaf that contains (or should contain) `key`.
    fn find_leaf(&self, key: &[u8]) -> Result<u64> {
        read::find_leaf(&self.pager, key)
    }

    // ── Private — recursive insert ───────────────────────────────────────────

    /// Recursively insert `record` (keyed by `sort_key`) into the subtree rooted at `pgno`.
    ///
    /// Returns `Some((promoted_key, new_pgno))` when the node split; `None` otherwise.
    fn insert_record(
        &mut self,
        pgno: u64,
        sort_key: &[u8],
        record: &[u8],
    ) -> Result<Option<(Vec<u8>, u64)>> {
        let page_type = self.pager.with_page(pgno, |page| Ok(page[HDR_PAGE_TYPE]))?;

        if page_type == PAGE_TYPE_LEAF {
            let needed = SLOT_SIZE + record.len();
            let fits = self
                .pager
                .with_page(pgno, |page| Ok(leaf_free_space(page) >= needed))?;
            if fits {
                self.pager
                    .with_page_mut(pgno, |page| leaf_slot_append(page, record))?;
                return Ok(None);
            }
            return self.split_leaf(pgno, sort_key, record);
        }

        // Internal page: recurse into the child that covers sort_key.
        let child_pgno = self
            .pager
            .with_page(pgno, |page| internal_find_child(page, pgno, sort_key))?;
        let split = self.insert_record(child_pgno, sort_key, record)?;

        let Some((promoted_key, new_child)) = split else {
            return Ok(None);
        };

        // Absorb the split into this internal page.
        let needed = SLOT_SIZE + INTERNAL_RECORD_OVERHEAD + promoted_key.len();
        let fits = self
            .pager
            .with_page(pgno, |page| Ok(leaf_free_space(page) >= needed))?;
        if fits {
            self.pager.with_page_mut(pgno, |page| {
                internal_slot_insert_sorted(page, &promoted_key, new_child)
            })?;
            return Ok(None);
        }
        self.split_internal(pgno, &promoted_key, new_child)
    }

    // ── Private — splits ─────────────────────────────────────────────────────

    /// Split a full leaf page. Inserts `new_record` (keyed by `sort_key`) among the existing
    /// records, redistributes into left/right halves, links the new leaf, and returns the
    /// split key to promote.
    fn split_leaf(
        &mut self,
        pgno: u64,
        sort_key: &[u8],
        new_record: &[u8],
    ) -> Result<Option<(Vec<u8>, u64)>> {
        // Collect all live records from the old leaf (LWW-deduplicated).
        let (mut records, old_next) = self.pager.with_page(pgno, |page| {
            Ok((leaf_read_all_refs(page), read_u64(page, HDR_LEFTMOST)))
        })?;

        // Insert new record in key-sorted position (replacing existing key if present).
        let sort_key_vec = sort_key.to_vec();
        records.retain(|(k, _)| k != &sort_key_vec);
        let pos = records.partition_point(|(k, _)| k.as_slice() < sort_key);

        // Decode the new record to extract value for the records list.
        match decode_leaf_record(new_record) {
            Some((_, value)) => records.insert(pos, (sort_key_vec, value)),
            None if new_record.first() == Some(&RECORD_TOMBSTONE) => {
                // Tombstone on a full page: key was already removed by retain above.
                // Just rewrite without it.
            }
            None => {
                return Err(TosumuError::Corrupt {
                    pgno,
                    reason: "invalid record during leaf split",
                })
            }
        }

        // A physically full leaf can still have a small live set after
        // last-write-wins deduplication (for example, repeated overwrites of
        // one hot key). Compact that set in place before deciding a structural
        // split is necessary. Splitting a one-record live set would create an
        // empty left leaf and repeated equal separators on later fills.
        match self
            .pager
            .with_page_mut(pgno, |page| leaf_rewrite_refs(page, old_next, &records))
        {
            Ok(()) => return Ok(None),
            Err(TosumuError::OutOfSpace) => {}
            Err(error) => return Err(error),
        }

        if records.is_empty() {
            return Err(TosumuError::Corrupt {
                pgno,
                reason: "split produced empty leaf",
            });
        }

        let mid = records.len() / 2;
        let split_key = records[mid].0.clone();

        // Allocate new leaf, write right half into it.
        let new_pgno = self.pager.allocate(PAGE_TYPE_LEAF)?;
        let right: Vec<_> = records[mid..].to_vec();
        self.pager
            .with_page_mut(new_pgno, |page| leaf_rewrite_refs(page, old_next, &right))?;

        // Rewrite left half into old page; link it to new leaf.
        let left: Vec<_> = records[..mid].to_vec();
        self.pager
            .with_page_mut(pgno, |page| leaf_rewrite_refs(page, new_pgno, &left))?;

        Ok(Some((split_key, new_pgno)))
    }

    /// Split a full internal page after absorbing a child split.
    ///
    /// After the split, the promoted key rises further up (or creates a new root).
    fn split_internal(
        &mut self,
        pgno: u64,
        new_sep: &[u8],
        new_child: u64,
    ) -> Result<Option<(Vec<u8>, u64)>> {
        // Collect all (sep_key, right_child) + leftmost_child from old page.
        let (mut entries, leftmost) = self
            .pager
            .with_page(pgno, |page| Ok(internal_read_all(page)))?;

        // Append new separator then sort: produces a sorted entry list for mid-split.
        entries.push((new_sep.to_vec(), new_child));
        // Sort to make mid-split deterministic (entries arrived in key order but
        // push appends at the tail).
        entries.sort_by(|(a, _), (b, _)| a.cmp(b));

        let mid = entries.len() / 2;
        let promote_key = entries[mid].0.clone();
        let right_leftmost = entries[mid].1;

        // Right node: leftmost = entries[mid].right_child, slots = entries[mid+1..]
        let new_pgno = self.pager.allocate(PAGE_TYPE_INTERNAL)?;
        let right: Vec<_> = entries[mid + 1..].to_vec();
        self.pager.with_page_mut(new_pgno, |page| {
            *page = [0u8; PAGE_PLAINTEXT_SIZE];
            page[HDR_PAGE_TYPE] = PAGE_TYPE_INTERNAL;
            write_u16(page, HDR_SLOT_COUNT, 0);
            write_u16(page, HDR_FREE_START, PAGE_HEADER_SIZE as u16);
            write_u16(page, HDR_FREE_END, PAGE_PLAINTEXT_SIZE as u16);
            write_u64(page, HDR_LEFTMOST, right_leftmost);
            for (k, c) in &right {
                internal_slot_append(page, k, *c)?;
            }
            Ok(())
        })?;

        // Left node: leftmost = original leftmost, slots = entries[..mid]
        let left: Vec<_> = entries[..mid].to_vec();
        self.pager.with_page_mut(pgno, |page| {
            *page = [0u8; PAGE_PLAINTEXT_SIZE];
            page[HDR_PAGE_TYPE] = PAGE_TYPE_INTERNAL;
            write_u16(page, HDR_SLOT_COUNT, 0);
            write_u16(page, HDR_FREE_START, PAGE_HEADER_SIZE as u16);
            write_u16(page, HDR_FREE_END, PAGE_PLAINTEXT_SIZE as u16);
            write_u64(page, HDR_LEFTMOST, leftmost);
            for (k, c) in &left {
                internal_slot_append(page, k, *c)?;
            }
            Ok(())
        })?;

        Ok(Some((promote_key, new_pgno)))
    }

    // ── Invariant checker ────────────────────────────────────────────────────

    /// Verify structural invariants of the B+ tree.
    ///
    /// Checks performed (insert-only build; half-occupancy deferred until
    /// delete/merge rebalancing exists):
    /// - Root is non-zero and has a valid page type
    /// - Every visited page is PAGE_TYPE_LEAF or PAGE_TYPE_INTERNAL
    /// - Every slot has in-bounds offset and length
    /// - Separator keys within each internal node are distinct
    /// - Separator routing: each child subtree's min/max live key respects its enclosing separators
    /// - All leaves are at the same depth from the root
    /// - Live keys within each leaf are sorted (LWW-deduplicated)
    /// - Leaf chain is ordered: first live key of leaf N+1 > last live key of leaf N
    /// - No duplicate live keys across the entire tree
    pub fn check_invariants(&self) -> Result<()> {
        let root = self.pager.root_page();
        if root == 0 {
            return Err(TosumuError::Corrupt {
                pgno: 0,
                reason: "root_page is 0",
            });
        }
        let root_type = self.pager.with_page(root, |p| Ok(p[HDR_PAGE_TYPE]))?;
        if root_type != PAGE_TYPE_LEAF && root_type != PAGE_TYPE_INTERNAL {
            return Err(TosumuError::Corrupt {
                pgno: root,
                reason: "root has unexpected page type",
            });
        }
        self.inv_check_subtree(root)?;
        self.inv_check_leaf_chain(root)?;
        Ok(())
    }

    /// DFS invariant check on the subtree rooted at `pgno`.
    ///
    /// Returns `(min_live_key, max_live_key, depth)` where min/max are `None`
    /// when the subtree contains no live keys, and depth is 1 at a leaf.
    fn inv_check_subtree(&self, pgno: u64) -> Result<(Option<Vec<u8>>, Option<Vec<u8>>, usize)> {
        let page_type = self.pager.with_page(pgno, |p| Ok(p[HDR_PAGE_TYPE]))?;
        match page_type {
            PAGE_TYPE_LEAF => {
                let live_refs = self.pager.with_page(pgno, |page| {
                    inv_check_slots(page, pgno)?;
                    Ok(leaf_read_all_refs(page))
                })?;
                for (_, value) in &live_refs {
                    if let LeafValue::Overflow { head, length } = value {
                        self.read_overflow_chain(*head, *length)?;
                    }
                }
                let live_keys: Vec<Vec<u8>> = live_refs.into_iter().map(|(key, _)| key).collect();
                // leaf_read_all_refs uses BTreeMap so keys emerge sorted.
                // Verify explicitly for the invariant record.
                for i in 1..live_keys.len() {
                    if live_keys[i] <= live_keys[i - 1] {
                        return Err(TosumuError::Corrupt {
                            pgno,
                            reason: "leaf live keys are not strictly sorted",
                        });
                    }
                }
                Ok((live_keys.first().cloned(), live_keys.last().cloned(), 1))
            }
            PAGE_TYPE_INTERNAL => {
                let (mut entries, leftmost) = self.pager.with_page(pgno, |page| {
                    inv_check_slots(page, pgno)?;
                    Ok(internal_read_all(page))
                })?;
                if leftmost == 0 {
                    return Err(TosumuError::Corrupt {
                        pgno,
                        reason: "internal page has zero leftmost child",
                    });
                }
                // Sort by separator for deterministic duplicate/routing checks.
                // Slots are always written in sorted order; this also defends against
                // any on-disk reordering caused by corruption.
                entries.sort_by(|(a, _), (b, _)| a.cmp(b));
                // Separators must be distinct.
                for i in 1..entries.len() {
                    if entries[i].0 == entries[i - 1].0 {
                        return Err(TosumuError::Corrupt {
                            pgno,
                            reason: "internal page contains duplicate separator keys",
                        });
                    }
                }
                // All right-child pgnos must be non-zero.
                for (_, child) in &entries {
                    if *child == 0 {
                        return Err(TosumuError::Corrupt {
                            pgno,
                            reason: "internal slot has zero right child",
                        });
                    }
                }
                // Recurse into leftmost child.
                let (lc_min, lc_max, depth) = self.inv_check_subtree(leftmost)?;
                // leftmost child's max must be < first separator.
                if let (Some(ref max_k), Some(first_sep)) = (&lc_max, entries.first()) {
                    if max_k.as_slice() >= first_sep.0.as_slice() {
                        return Err(TosumuError::Corrupt {
                            pgno,
                            reason: "leftmost child max key >= first separator (routing error)",
                        });
                    }
                }
                let mut overall_min = lc_min;
                let mut overall_max = lc_max;
                // Recurse into right children.
                for i in 0..entries.len() {
                    let (sep_key, right_child) = &entries[i];
                    let (child_min, child_max, child_depth) =
                        self.inv_check_subtree(*right_child)?;
                    if child_depth != depth {
                        return Err(TosumuError::Corrupt {
                            pgno,
                            reason: "children are at different depths (unbalanced tree)",
                        });
                    }
                    // child min must be >= sep_key.
                    if let Some(ref min_k) = child_min {
                        if min_k.as_slice() < sep_key.as_slice() {
                            return Err(TosumuError::Corrupt {
                                pgno,
                                reason: "right subtree min key < separator (routing error)",
                            });
                        }
                    }
                    // child max must be < next separator (if one exists).
                    if let Some(ref max_k) = child_max {
                        if let Some(next_sep) = entries.get(i + 1) {
                            if max_k.as_slice() >= next_sep.0.as_slice() {
                                return Err(TosumuError::Corrupt {
                                    pgno,
                                    reason:
                                        "right subtree max key >= next separator (routing error)",
                                });
                            }
                        }
                    }
                    if let Some(ref k) = child_min {
                        match overall_min {
                            None => overall_min = Some(k.clone()),
                            Some(ref cur) if k < cur => overall_min = Some(k.clone()),
                            _ => {}
                        }
                    }
                    if let Some(ref k) = child_max {
                        match overall_max {
                            None => overall_max = Some(k.clone()),
                            Some(ref cur) if k > cur => overall_max = Some(k.clone()),
                            _ => {}
                        }
                    }
                }
                Ok((overall_min, overall_max, 1 + depth))
            }
            _ => Err(TosumuError::Corrupt {
                pgno,
                reason: "unexpected page type in tree traversal",
            }),
        }
    }

    /// Walk the leaf chain, checking:
    /// - All pages in the chain are PAGE_TYPE_LEAF
    /// - first live key of each leaf > last live key of its predecessor
    /// - No live key appears in more than one leaf
    fn inv_check_leaf_chain(&self, root: u64) -> Result<()> {
        // Descend to the leftmost leaf.
        let mut pgno = root;
        loop {
            let page_type = self.pager.with_page(pgno, |p| Ok(p[HDR_PAGE_TYPE]))?;
            if page_type == PAGE_TYPE_LEAF {
                break;
            }
            pgno = self
                .pager
                .with_page(pgno, |p| Ok(read_u64(p, HDR_LEFTMOST)))?;
        }
        let mut seen: std::collections::HashSet<Vec<u8>> = Default::default();
        let mut seen_pages: std::collections::HashSet<u64> = Default::default();
        let mut prev_max: Option<Vec<u8>> = None;
        loop {
            if !seen_pages.insert(pgno) {
                return Err(TosumuError::Corrupt {
                    pgno,
                    reason: "cycle detected in leaf chain",
                });
            }
            let (live_keys, next) = self.pager.with_page(pgno, |page| {
                if page[HDR_PAGE_TYPE] != PAGE_TYPE_LEAF {
                    return Err(TosumuError::Corrupt {
                        pgno,
                        reason: "non-leaf page encountered in leaf chain",
                    });
                }
                let keys: Vec<Vec<u8>> = leaf_read_all_refs(page)
                    .into_iter()
                    .map(|(k, _)| k)
                    .collect();
                Ok((keys, read_u64(page, HDR_LEFTMOST)))
            })?;
            if let (Some(ref prev), Some(first)) = (&prev_max, live_keys.first()) {
                if first <= prev {
                    return Err(TosumuError::Corrupt {
                        pgno,
                        reason: "leaf chain out of order: first key <= previous leaf max key",
                    });
                }
            }
            for k in &live_keys {
                if !seen.insert(k.clone()) {
                    return Err(TosumuError::Corrupt {
                        pgno,
                        reason: "duplicate live key found in leaf chain",
                    });
                }
            }
            prev_max = live_keys.last().cloned();
            if next == 0 {
                break;
            }
            pgno = next;
        }
        Ok(())
    }
}

// ── Internal page helpers ─────────────────────────────────────────────────────

/// Find the child pgno to follow for `key` in an internal page.
///
/// Returns the rightmost slot's child whose separator key <= key, or
/// leftmost_child if key is less than all separator keys.
fn internal_find_child(page: &[u8; PAGE_PLAINTEXT_SIZE], pgno: u64, key: &[u8]) -> Result<u64> {
    let leftmost = read_u64(page, HDR_LEFTMOST);
    let slot_count = read_u16(page, HDR_SLOT_COUNT) as usize;

    // Linear scan: find the rightmost separator key ≤ key.
    let mut result = leftmost;
    for i in 0..slot_count {
        let (sep_key, right_child) = read_internal_slot(page, pgno, i)?;
        if key >= sep_key.as_slice() {
            result = right_child;
        }
    }
    Ok(result)
}

/// Read the i-th internal slot: returns (separator_key, right_child_pgno).
fn read_internal_slot(
    page: &[u8; PAGE_PLAINTEXT_SIZE],
    pgno: u64,
    i: usize,
) -> Result<(Vec<u8>, u64)> {
    let slot_pos = PAGE_HEADER_SIZE + i * SLOT_SIZE;
    let off = read_u16(page, slot_pos) as usize;
    let len = read_u16(page, slot_pos + 2) as usize;
    if off + len > PAGE_PLAINTEXT_SIZE || len < INTERNAL_RECORD_OVERHEAD {
        return Err(TosumuError::Corrupt {
            pgno,
            reason: "invalid internal slot",
        });
    }
    let rec = &page[off..off + len];
    let right_child = u64::from_le_bytes(rec[0..8].try_into().unwrap());
    let key_len = u16::from_le_bytes([rec[8], rec[9]]) as usize;
    if 10 + key_len > len {
        return Err(TosumuError::Corrupt {
            pgno,
            reason: "internal slot key overflow",
        });
    }
    Ok((rec[10..10 + key_len].to_vec(), right_child))
}

/// Collect all (separator_key, right_child) entries plus leftmost_child from an internal page.
fn internal_read_all(page: &[u8; PAGE_PLAINTEXT_SIZE]) -> (Vec<(Vec<u8>, u64)>, u64) {
    let leftmost = read_u64(page, HDR_LEFTMOST);
    let slot_count = read_u16(page, HDR_SLOT_COUNT) as usize;
    let mut entries = Vec::with_capacity(slot_count);
    for i in 0..slot_count {
        if let Ok((k, c)) = read_internal_slot(page, 0, i) {
            entries.push((k, c));
        }
    }
    (entries, leftmost)
}

/// Append a separator slot `(sep_key, right_child)` to an internal page.
///
/// Used only in bulk-rewrite paths where entries are already sorted.
fn internal_slot_append(
    page: &mut [u8; PAGE_PLAINTEXT_SIZE],
    sep_key: &[u8],
    right_child: u64,
) -> Result<()> {
    let mut rec = Vec::with_capacity(INTERNAL_RECORD_OVERHEAD + sep_key.len());
    rec.extend_from_slice(&right_child.to_le_bytes());
    rec.extend_from_slice(&(sep_key.len() as u16).to_le_bytes());
    rec.extend_from_slice(sep_key);
    leaf_slot_append(page, &rec) // same slotted-page append logic
}

/// Insert a separator slot `(sep_key, right_child)` into an internal page in sorted order.
///
/// Reads all existing entries, inserts the new entry at the correct sorted position,
/// then rewrites the page from scratch. Used when absorbing a child split.
fn internal_slot_insert_sorted(
    page: &mut [u8; PAGE_PLAINTEXT_SIZE],
    sep_key: &[u8],
    right_child: u64,
) -> Result<()> {
    let (mut entries, leftmost) = internal_read_all(page);
    let pos = entries.partition_point(|(k, _)| k.as_slice() < sep_key);
    entries.insert(pos, (sep_key.to_vec(), right_child));
    let page_type = page[HDR_PAGE_TYPE];
    *page = [0u8; PAGE_PLAINTEXT_SIZE];
    page[HDR_PAGE_TYPE] = page_type;
    write_u16(page, HDR_SLOT_COUNT, 0);
    write_u16(page, HDR_FREE_START, PAGE_HEADER_SIZE as u16);
    write_u16(page, HDR_FREE_END, PAGE_PLAINTEXT_SIZE as u16);
    write_u64(page, HDR_LEFTMOST, leftmost);
    for (k, c) in &entries {
        internal_slot_append(page, k, *c)?;
    }
    Ok(())
}

// ── Leaf page helpers ─────────────────────────────────────────────────────────

/// Return the most recent live value for `key` in a leaf page, or `Ok(None)` if absent.
///
/// Returns `Err(Corrupt)` if any slot has an out-of-bounds offset or length.
#[derive(Clone)]
enum LeafValue {
    Inline(Vec<u8>),
    Overflow { head: u64, length: u64 },
}

fn leaf_get(page: &[u8; PAGE_PLAINTEXT_SIZE], pgno: u64, key: &[u8]) -> Result<Option<LeafValue>> {
    let slot_count = read_u16(page, HDR_SLOT_COUNT) as usize;
    let mut result: Option<Option<LeafValue>> = None;

    for i in 0..slot_count {
        let slot_pos = PAGE_HEADER_SIZE + i * SLOT_SIZE;
        let off = read_u16(page, slot_pos) as usize;
        let len = read_u16(page, slot_pos + 2) as usize;
        if off + len > PAGE_PLAINTEXT_SIZE {
            return Err(TosumuError::Corrupt {
                pgno,
                reason: "leaf slot out of bounds",
            });
        }
        let rec = &page[off..off + len];
        if rec.is_empty() {
            continue;
        }
        match rec[0] {
            RECORD_LIVE if rec.len() >= 5 => {
                let kl = u16::from_le_bytes([rec[1], rec[2]]) as usize;
                let vl = u16::from_le_bytes([rec[3], rec[4]]) as usize;
                if 5 + kl + vl == rec.len() && &rec[5..5 + kl] == key {
                    result = Some(Some(LeafValue::Inline(rec[5 + kl..5 + kl + vl].to_vec())));
                }
            }
            RECORD_OVERFLOW if rec.len() >= 19 => {
                let kl = u16::from_le_bytes([rec[1], rec[2]]) as usize;
                let length = u64::from_le_bytes(rec[3..11].try_into().unwrap());
                let head = u64::from_le_bytes(rec[11..19].try_into().unwrap());
                if 19 + kl == rec.len() && &rec[19..19 + kl] == key {
                    result = Some(Some(LeafValue::Overflow { head, length }));
                }
            }
            RECORD_TOMBSTONE if rec.len() >= 3 => {
                let kl = u16::from_le_bytes([rec[1], rec[2]]) as usize;
                if 3 + kl == rec.len() && &rec[3..3 + kl] == key {
                    result = Some(None);
                }
            }
            _ => {}
        }
    }
    Ok(result.flatten())
}

fn decode_leaf_record(record: &[u8]) -> Option<(Vec<u8>, LeafValue)> {
    match record.first().copied()? {
        RECORD_LIVE if record.len() >= 5 => {
            let key_len = u16::from_le_bytes([record[1], record[2]]) as usize;
            let value_len = u16::from_le_bytes([record[3], record[4]]) as usize;
            if 5 + key_len + value_len != record.len() {
                return None;
            }
            Some((
                record[5..5 + key_len].to_vec(),
                LeafValue::Inline(record[5 + key_len..].to_vec()),
            ))
        }
        RECORD_OVERFLOW if record.len() >= 19 => {
            let key_len = u16::from_le_bytes([record[1], record[2]]) as usize;
            if 19 + key_len != record.len() {
                return None;
            }
            Some((
                record[19..].to_vec(),
                LeafValue::Overflow {
                    head: u64::from_le_bytes(record[11..19].try_into().ok()?),
                    length: u64::from_le_bytes(record[3..11].try_into().ok()?),
                },
            ))
        }
        _ => None,
    }
}

fn leaf_read_all_refs(page: &[u8; PAGE_PLAINTEXT_SIZE]) -> Vec<(Vec<u8>, LeafValue)> {
    let slot_count = read_u16(page, HDR_SLOT_COUNT) as usize;
    let mut map: std::collections::BTreeMap<Vec<u8>, Option<LeafValue>> = Default::default();

    for i in 0..slot_count {
        let slot_pos = PAGE_HEADER_SIZE + i * SLOT_SIZE;
        let off = read_u16(page, slot_pos) as usize;
        let len = read_u16(page, slot_pos + 2) as usize;
        if off + len > PAGE_PLAINTEXT_SIZE {
            continue;
        }
        let record = &page[off..off + len];
        if let Some((key, value)) = decode_leaf_record(record) {
            map.insert(key, Some(value));
        } else if record.first() == Some(&RECORD_TOMBSTONE) && record.len() >= 3 {
            let key_len = u16::from_le_bytes([record[1], record[2]]) as usize;
            if 3 + key_len == record.len() {
                map.insert(record[3..].to_vec(), None);
            }
        }
    }

    map.into_iter()
        .filter_map(|(key, value)| value.map(|value| (key, value)))
        .collect()
}

/// Append a raw record to a leaf page using the slotted-page format.
fn leaf_slot_append(page: &mut [u8; PAGE_PLAINTEXT_SIZE], record: &[u8]) -> Result<()> {
    let slot_count = read_u16(page, HDR_SLOT_COUNT) as usize;
    let free_start = read_u16(page, HDR_FREE_START) as usize;
    let free_end = read_u16(page, HDR_FREE_END) as usize;

    if free_end.saturating_sub(free_start) < SLOT_SIZE + record.len() {
        return Err(TosumuError::OutOfSpace);
    }

    let rec_offset = free_end - record.len();
    page[rec_offset..rec_offset + record.len()].copy_from_slice(record);

    let slot_pos = free_start;
    write_u16(page, slot_pos, rec_offset as u16);
    write_u16(page, slot_pos + 2, record.len() as u16);

    write_u16(page, HDR_SLOT_COUNT, (slot_count + 1) as u16);
    write_u16(page, HDR_FREE_START, (free_start + SLOT_SIZE) as u16);
    write_u16(page, HDR_FREE_END, rec_offset as u16);

    Ok(())
}

fn leaf_rewrite_refs(
    page: &mut [u8; PAGE_PLAINTEXT_SIZE],
    next: u64,
    records: &[(Vec<u8>, LeafValue)],
) -> Result<()> {
    *page = [0u8; PAGE_PLAINTEXT_SIZE];
    page[HDR_PAGE_TYPE] = PAGE_TYPE_LEAF;
    write_u16(page, HDR_SLOT_COUNT, 0);
    write_u16(page, HDR_FREE_START, PAGE_HEADER_SIZE as u16);
    write_u16(page, HDR_FREE_END, PAGE_PLAINTEXT_SIZE as u16);
    write_u64(page, HDR_LEFTMOST, next);
    for (key, value) in records {
        let record = match value {
            LeafValue::Inline(value) => encode_live(key, value),
            LeafValue::Overflow { head, length } => encode_overflow(key, *length as usize, *head),
        };
        leaf_slot_append(page, &record)?;
    }
    Ok(())
}

/// Available free bytes between the slot array and the heap.
fn leaf_free_space(page: &[u8; PAGE_PLAINTEXT_SIZE]) -> usize {
    let free_start = read_u16(page, HDR_FREE_START) as usize;
    let free_end = read_u16(page, HDR_FREE_END) as usize;
    free_end.saturating_sub(free_start)
}

// ── Invariant helper ─────────────────────────────────────────────────────────

/// Validate that all slot offset+length pairs in `page` are in-bounds.
fn inv_check_slots(page: &[u8; PAGE_PLAINTEXT_SIZE], pgno: u64) -> Result<()> {
    let slot_count = read_u16(page, HDR_SLOT_COUNT) as usize;
    let free_start = read_u16(page, HDR_FREE_START) as usize;
    let free_end = read_u16(page, HDR_FREE_END) as usize;
    let slot_array_end = PAGE_HEADER_SIZE + slot_count * SLOT_SIZE;
    if slot_array_end > free_start {
        return Err(TosumuError::Corrupt {
            pgno,
            reason: "slot array end exceeds free_start",
        });
    }
    if free_start > free_end {
        return Err(TosumuError::Corrupt {
            pgno,
            reason: "free_start > free_end",
        });
    }
    if free_end > PAGE_PLAINTEXT_SIZE {
        return Err(TosumuError::Corrupt {
            pgno,
            reason: "free_end > PAGE_PLAINTEXT_SIZE",
        });
    }
    for i in 0..slot_count {
        let slot_pos = PAGE_HEADER_SIZE + i * SLOT_SIZE;
        let off = read_u16(page, slot_pos) as usize;
        let len = read_u16(page, slot_pos + 2) as usize;
        if len == 0 {
            return Err(TosumuError::Corrupt {
                pgno,
                reason: "slot has zero length",
            });
        }
        if off < free_end {
            return Err(TosumuError::Corrupt {
                pgno,
                reason: "slot offset below free_end (overlaps free area)",
            });
        }
        if off + len > PAGE_PLAINTEXT_SIZE {
            return Err(TosumuError::Corrupt {
                pgno,
                reason: "slot offset+length exceeds page boundary",
            });
        }
    }
    Ok(())
}

// ── Record encoding ───────────────────────────────────────────────────────────

fn encode_live(key: &[u8], value: &[u8]) -> Vec<u8> {
    let mut r = Vec::with_capacity(5 + key.len() + value.len());
    r.push(RECORD_LIVE);
    r.extend_from_slice(&(key.len() as u16).to_le_bytes());
    r.extend_from_slice(&(value.len() as u16).to_le_bytes());
    r.extend_from_slice(key);
    r.extend_from_slice(value);
    r
}

fn encode_overflow(key: &[u8], length: usize, head: u64) -> Vec<u8> {
    let mut r = Vec::with_capacity(19 + key.len());
    r.push(RECORD_OVERFLOW);
    r.extend_from_slice(&(key.len() as u16).to_le_bytes());
    r.extend_from_slice(&(length as u64).to_le_bytes());
    r.extend_from_slice(&head.to_le_bytes());
    r.extend_from_slice(key);
    r
}

fn encode_tombstone(key: &[u8]) -> Vec<u8> {
    let mut r = Vec::with_capacity(3 + key.len());
    r.push(RECORD_TOMBSTONE);
    r.extend_from_slice(&(key.len() as u16).to_le_bytes());
    r.extend_from_slice(key);
    r
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::codes;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tosumu_btree_{name}_{}.tsm", std::process::id()))
    }

    #[test]
    fn btree_put_get_round_trip() {
        let p = tmp("round_trip");
        let _ = std::fs::remove_file(&p);

        let mut t = BTree::create(&p).unwrap();
        t.put(b"alpha", b"1").unwrap();
        t.put(b"beta", b"2").unwrap();
        t.put(b"gamma", b"3").unwrap();

        assert_eq!(t.get(b"alpha").unwrap(), Some(b"1".to_vec()));
        assert_eq!(t.get(b"beta").unwrap(), Some(b"2".to_vec()));
        assert_eq!(t.get(b"gamma").unwrap(), Some(b"3".to_vec()));
        assert_eq!(t.get(b"missing").unwrap(), None);

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn btree_open_persists() {
        let p = tmp("persist");
        let _ = std::fs::remove_file(&p);

        {
            let mut t = BTree::create(&p).unwrap();
            t.put(b"x", b"hello").unwrap();
        }

        let t = BTree::open(&p).unwrap();
        assert_eq!(t.get(b"x").unwrap(), Some(b"hello".to_vec()));

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn btree_delete_removes_key() {
        let p = tmp("delete");
        let _ = std::fs::remove_file(&p);

        let mut t = BTree::create(&p).unwrap();
        t.put(b"k", b"v").unwrap();
        t.delete(b"k").unwrap();
        assert_eq!(t.get(b"k").unwrap(), None);

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn btree_overwrite_key() {
        let p = tmp("overwrite");
        let _ = std::fs::remove_file(&p);

        let mut t = BTree::create(&p).unwrap();
        t.put(b"k", b"v1").unwrap();
        t.put(b"k", b"v2").unwrap();
        assert_eq!(t.get(b"k").unwrap(), Some(b"v2".to_vec()));

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn pinned_lookup_survives_overflow_replacement_and_root_split() {
        let p = tmp("snapshot_lookup");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        let original = vec![0x5a; OVERFLOW_PAYLOAD_SIZE * 2 + 17];
        tree.put(b"anchor", &original).unwrap();
        let pin = tree.pin_snapshot().unwrap();
        let (snapshot_root, _) = tree.pager.snapshot_metadata(&pin).unwrap();

        tree.put(b"anchor", b"replacement").unwrap();
        for index in 0u32..500 {
            let key = format!("key-{index:05}");
            let value = format!("value-{index:05}");
            tree.put(key.as_bytes(), value.as_bytes()).unwrap();
        }

        assert_ne!(tree.root_page(), snapshot_root);
        assert_eq!(tree.get(b"anchor").unwrap(), Some(b"replacement".to_vec()));
        assert_eq!(
            tree.get_at_snapshot(&pin, b"anchor").unwrap(),
            Some(original)
        );
        assert_eq!(tree.get_at_snapshot(&pin, b"key-00499").unwrap(), None);

        drop(pin);
        tree.put(b"checkpoint", b"after-reader").unwrap();
        assert_eq!(
            tree.get(b"checkpoint").unwrap(),
            Some(b"after-reader".to_vec())
        );

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn pinned_range_scan_preserves_captured_leaf_chain() {
        let p = tmp("snapshot_scan");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        tree.begin_txn().unwrap();
        for index in 0u32..300 {
            let key = format!("key-{index:05}");
            let value = if index == 120 {
                vec![0x78; OVERFLOW_PAYLOAD_SIZE + 31]
            } else {
                format!("original-{index:05}").into_bytes()
            };
            tree.put(key.as_bytes(), &value).unwrap();
        }
        tree.commit_txn().unwrap();

        let expected = tree.scan_by_key(b"key-00050", b"key-00249").unwrap();
        assert_eq!(expected.len(), 200);
        let pin = tree.pin_snapshot().unwrap();

        tree.begin_txn().unwrap();
        for index in (50u32..150).step_by(2) {
            let key = format!("key-{index:05}");
            tree.delete(key.as_bytes()).unwrap();
        }
        for index in 75u32..175 {
            let key = format!("key-{index:05}");
            let value = format!("replacement-{index:05}");
            tree.put(key.as_bytes(), value.as_bytes()).unwrap();
        }
        for index in 300u32..500 {
            let key = format!("key-{index:05}");
            let value = format!("later-{index:05}");
            tree.put(key.as_bytes(), value.as_bytes()).unwrap();
        }
        tree.commit_txn().unwrap();

        let current = tree.scan_by_key(b"key-00050", b"key-00249").unwrap();
        assert_ne!(current, expected);
        assert_eq!(
            tree.scan_at_snapshot(&pin, b"key-00050", b"key-00249")
                .unwrap(),
            expected
        );

        drop(pin);
        tree.put(b"checkpoint", b"after-scan").unwrap();
        assert_eq!(
            tree.get(b"checkpoint").unwrap(),
            Some(b"after-scan".to_vec())
        );

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn overflow_chain_corruption_is_structured() {
        let p = tmp("overflow_corruption");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        let payload = vec![7u8; OVERFLOW_PAYLOAD_SIZE * 2];
        let head = tree.allocate_overflow_chain(&payload).unwrap();
        tree.pager
            .with_page_mut(head, |page| {
                write_u64(page, HDR_LEFTMOST, head);
                Ok(())
            })
            .unwrap();

        let error = tree
            .read_overflow_chain(head, payload.len() as u64)
            .unwrap_err();
        assert!(matches!(error, TosumuError::OverflowChainCorrupt { .. }));
        assert_eq!(error.error_report().code, codes::OVERFLOW_CHAIN_CORRUPT);
        assert_eq!(
            error.error_report().detail_u64("length"),
            Some(payload.len() as u64)
        );

        let missing = tree.read_overflow_chain(0, 1).unwrap_err();
        assert_eq!(missing.error_report().code, codes::OVERFLOW_CHAIN_CORRUPT);

        let truncated_head = tree
            .allocate_overflow_chain(&vec![9u8; OVERFLOW_PAYLOAD_SIZE])
            .unwrap();
        let truncated = tree
            .read_overflow_chain(truncated_head, (OVERFLOW_PAYLOAD_SIZE * 2) as u64)
            .unwrap_err();
        assert_eq!(truncated.error_report().code, codes::OVERFLOW_CHAIN_CORRUPT);

        let extra_head = tree.allocate_overflow_chain(&payload).unwrap();
        let extra = tree
            .read_overflow_chain(extra_head, OVERFLOW_PAYLOAD_SIZE as u64)
            .unwrap_err();
        assert_eq!(extra.error_report().code, codes::OVERFLOW_CHAIN_CORRUPT);

        let checked_path = tmp("overflow_invariant");
        let _ = std::fs::remove_file(&checked_path);
        let mut checked_tree = BTree::create(&checked_path).unwrap();
        checked_tree
            .put(b"payload", &vec![8u8; OVERFLOW_PAYLOAD_SIZE * 2])
            .unwrap();
        let root = checked_tree.pager.root_page();
        let (head, length) = checked_tree
            .pager
            .with_page(root, |page| match &leaf_read_all_refs(page)[0].1 {
                LeafValue::Overflow { head, length } => Ok((*head, *length)),
                LeafValue::Inline(_) => Err(TosumuError::Corrupt {
                    pgno: root,
                    reason: "expected overflow test value",
                }),
            })
            .unwrap();
        checked_tree
            .pager
            .with_page_mut(head, |page| {
                write_u64(page, HDR_LEFTMOST, head);
                Ok(())
            })
            .unwrap();
        let invariant_error = checked_tree.check_invariants().unwrap_err();
        assert!(matches!(
            invariant_error,
            TosumuError::OverflowChainCorrupt {
                pgno: _,
                length: found_length,
                ..
            } if found_length == length
        ));

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&checked_path);
    }

    #[test]
    fn btree_scan_sorted() {
        let p = tmp("scan");
        let _ = std::fs::remove_file(&p);

        let mut t = BTree::create(&p).unwrap();
        for i in (0u8..10).rev() {
            t.put(&[i], &[i * 2]).unwrap();
        }
        let pairs = t.scan_by_key(&[0u8], &[9u8]).unwrap();
        let keys: Vec<Vec<u8>> = pairs.iter().map(|(k, _)| k.clone()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted, "scan_by_key must return sorted results");

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn bounded_snapshot_pages_concatenate_to_complete_scan() {
        let p = tmp("bounded_scan_pages");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        for i in 0u32..180 {
            let key = format!("key{i:04}");
            let value = format!("value{i:04}");
            tree.put(key.as_bytes(), value.as_bytes()).unwrap();
        }
        let expected = tree.scan_by_key(b"key0010", b"key0169").unwrap();
        let pin = tree.pin_snapshot().unwrap();
        let mut start = b"key0010".to_vec();
        let mut observed = Vec::new();
        let mut pages = 0;

        loop {
            let page = tree
                .scan_page_at_snapshot(&pin, &start, b"key0169", 7, 96)
                .unwrap();
            assert!(page.pairs.len() <= 7);
            assert!(
                page.pairs
                    .iter()
                    .map(|(key, value)| (key.len() + value.len()) as u64)
                    .sum::<u64>()
                    <= 96
            );
            observed.extend(page.pairs);
            pages += 1;
            match page.next_start_inclusive {
                Some(next) => start = next,
                None => break,
            }
        }

        assert!(pages > 2, "fixture must cross multiple bounded pages");
        assert_eq!(observed, expected);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn bounded_snapshot_page_reports_oversized_overflow_without_returning_it() {
        let p = tmp("bounded_scan_overflow");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        let value = vec![0x5a; PAGE_PLAINTEXT_SIZE * 3];
        tree.put(b"large", &value).unwrap();
        let pin = tree.pin_snapshot().unwrap();
        let page = tree
            .scan_page_at_snapshot(&pin, b"large", b"large", 1, 64)
            .unwrap();

        assert!(page.pairs.is_empty());
        assert_eq!(page.next_start_inclusive, Some(b"large".to_vec()));
        assert_eq!(
            page.blocked_entry_payload_bytes,
            Some((b"large".len() + value.len()) as u64)
        );

        let admitted = tree
            .scan_page_at_snapshot(
                &pin,
                b"large",
                b"large",
                1,
                (b"large".len() + value.len()) as u64,
            )
            .unwrap();
        assert_eq!(admitted.pairs, vec![(b"large".to_vec(), value)]);
        assert_eq!(admitted.next_start_inclusive, None);
        assert_eq!(admitted.blocked_entry_payload_bytes, None);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn bounded_snapshot_continuation_key_has_an_explicit_additive_bound() {
        let p = tmp("bounded_scan_large_key");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        let key = vec![b'k'; 1_000];
        let value = vec![0x33; PAGE_PLAINTEXT_SIZE * 2];
        tree.put(&key, &value).unwrap();
        let pin = tree.pin_snapshot().unwrap();
        let page = tree
            .scan_page_at_snapshot(&pin, &key, &key, 1, 999)
            .unwrap();

        assert!(page.pairs.is_empty());
        assert_eq!(page.next_start_inclusive, Some(key.clone()));
        assert!(u16::try_from(page.next_start_inclusive.as_ref().unwrap().len()).is_ok());
        assert_eq!(
            page.blocked_entry_payload_bytes,
            Some((key.len() + value.len()) as u64)
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn bounded_scan_continues_at_the_first_key_of_the_next_leaf() {
        let p = tmp("bounded_scan_leaf_boundary");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        for i in 0u32..300 {
            let key = format!("key{i:04}");
            tree.put(key.as_bytes(), b"value").unwrap();
        }
        let first_leaf = tree.find_leaf(b"key0000").unwrap();
        let (first_pairs, next_leaf) = tree
            .pager
            .with_page(first_leaf, |page| {
                Ok((leaf_read_all_refs(page), read_u64(page, HDR_LEFTMOST)))
            })
            .unwrap();
        assert_ne!(next_leaf, 0, "fixture must span more than one leaf");
        let next_key = tree
            .pager
            .with_page(next_leaf, |page| Ok(leaf_read_all_refs(page)[0].0.clone()))
            .unwrap();
        let exact_payload = first_pairs
            .iter()
            .map(|(key, value)| match value {
                LeafValue::Inline(value) => (key.len() + value.len()) as u64,
                LeafValue::Overflow { .. } => unreachable!("fixture values are inline"),
            })
            .sum();
        let pin = tree.pin_snapshot().unwrap();
        let page = tree
            .scan_page_at_snapshot(
                &pin,
                b"key0000",
                b"key0299",
                first_pairs.len(),
                exact_payload,
            )
            .unwrap();

        assert_eq!(page.pairs.len(), first_pairs.len());
        assert_eq!(page.next_start_inclusive, Some(next_key));
        assert_eq!(page.blocked_entry_payload_bytes, None);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn bounded_scan_validates_metadata_before_skipping_overflow_materialization() {
        let p = tmp("bounded_scan_corruption");
        let _ = std::fs::remove_file(&p);

        let mut tree = BTree::create(&p).unwrap();
        let value = vec![0x77; OVERFLOW_PAYLOAD_SIZE * 2];
        tree.put(b"large", &value).unwrap();
        let root = tree.pager.root_page();
        let head = tree
            .pager
            .with_page(root, |page| match &leaf_read_all_refs(page)[0].1 {
                LeafValue::Overflow { head, .. } => Ok(*head),
                LeafValue::Inline(_) => unreachable!("fixture must use overflow storage"),
            })
            .unwrap();

        tree.pager
            .with_page_mut(head, |page| {
                write_u64(page, HDR_LEFTMOST, head);
                Ok(())
            })
            .unwrap();
        let blocked = read::scan_page(&tree.pager, b"large", b"large", 1, 64).unwrap();
        assert!(blocked.pairs.is_empty());
        assert_eq!(blocked.next_start_inclusive, Some(b"large".to_vec()));
        assert_eq!(
            blocked.blocked_entry_payload_bytes,
            Some((b"large".len() + value.len()) as u64)
        );
        let admitted = read::scan_page(
            &tree.pager,
            b"large",
            b"large",
            1,
            (b"large".len() + value.len()) as u64,
        )
        .unwrap_err();
        assert!(matches!(admitted, TosumuError::OverflowChainCorrupt { .. }));

        tree.pager
            .with_page_mut(root, |page| {
                let record_offset = read_u16(page, PAGE_HEADER_SIZE) as usize;
                page[record_offset + 3..record_offset + 11]
                    .copy_from_slice(&((MAX_VALUE_SIZE as u64) + 1).to_le_bytes());
                Ok(())
            })
            .unwrap();
        let malformed = read::scan_page(&tree.pager, b"large", b"large", 1, 64).unwrap_err();
        assert!(matches!(
            malformed,
            TosumuError::OverflowChainCorrupt {
                reason: "overflow logical length exceeds maximum",
                ..
            }
        ));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn btree_splits_on_many_inserts() {
        let p = tmp("splits");
        let _ = std::fs::remove_file(&p);

        let mut t = BTree::create(&p).unwrap();
        // 500 inserts should force leaf splits and eventually internal page splits.
        for i in 0u32..500 {
            let k = format!("key{i:05}");
            let v = format!("val{i:05}");
            t.put(k.as_bytes(), v.as_bytes()).unwrap();
        }

        // Verify a sample.
        for i in [0u32, 1, 100, 250, 499] {
            let k = format!("key{i:05}");
            let v = format!("val{i:05}");
            assert_eq!(
                t.get(k.as_bytes()).unwrap(),
                Some(v.into_bytes()),
                "key {k}"
            );
        }

        // Verify range scan returns sorted results.
        let start = b"key00100".as_ref();
        let end = b"key00199".as_ref();
        let results = t.scan_by_key(start, end).unwrap();
        assert_eq!(results.len(), 100, "expected 100 results in range");
        let keys: Vec<_> = results.iter().map(|(k, _)| k.clone()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn btree_tree_height_is_log() {
        let p = tmp("height");
        let _ = std::fs::remove_file(&p);

        let mut t = BTree::create(&p).unwrap();
        let n: u32 = 1000;
        for i in 0..n {
            let k = format!("{i:08}");
            t.put(k.as_bytes(), b"v").unwrap();
        }

        // Max expected height for 1000 keys with branching factor ~100+ is 3.
        let height = tree_height(&t).unwrap();
        assert!(height <= 4, "tree height {height} exceeds expected bound");

        let _ = std::fs::remove_file(&p);
    }

    /// Walk from root to leftmost leaf, counting levels.
    fn tree_height(t: &BTree) -> Result<usize> {
        let mut pgno = t.pager.root_page();
        let mut h = 1;
        loop {
            let page_type = t.pager.with_page(pgno, |page| Ok(page[HDR_PAGE_TYPE]))?;
            if page_type == PAGE_TYPE_LEAF {
                break;
            }
            // Follow leftmost child.
            pgno = t
                .pager
                .with_page(pgno, |page| Ok(read_u64(page, HDR_LEFTMOST)))?;
            h += 1;
        }
        Ok(h)
    }

    // ── inv_check_slots unit tests ────────────────────────────────────────────

    /// Build a minimal valid LEAF page with `slot_count` slots pointing at
    /// records packed from the end of the page.  Returns the page buffer so
    /// tests can corrupt individual bytes.
    fn make_leaf_page(records: &[&[u8]]) -> [u8; PAGE_PLAINTEXT_SIZE] {
        let mut page = [0u8; PAGE_PLAINTEXT_SIZE];
        page[HDR_PAGE_TYPE] = PAGE_TYPE_LEAF;
        write_u16(&mut page, HDR_SLOT_COUNT, 0);
        write_u16(&mut page, HDR_FREE_START, PAGE_HEADER_SIZE as u16);
        write_u16(&mut page, HDR_FREE_END, PAGE_PLAINTEXT_SIZE as u16);
        for rec in records {
            leaf_slot_append(&mut page, rec).expect("record fits");
        }
        page
    }

    #[test]
    fn inv_check_slots_valid_page_ok() {
        let rec = encode_live(b"key", b"val");
        let page = make_leaf_page(&[&rec]);
        assert!(inv_check_slots(&page, 1).is_ok());
    }

    #[test]
    fn inv_check_slots_rejects_slot_count_overflow() {
        // Set slot_count so high that the slot array would overlap the heap.
        let mut page = make_leaf_page(&[]);
        // slot_array_end = PAGE_HEADER_SIZE + huge * SLOT_SIZE > free_start = PAGE_HEADER_SIZE
        write_u16(&mut page, HDR_SLOT_COUNT, 1000);
        let err = inv_check_slots(&page, 1).unwrap_err();
        assert!(matches!(err, TosumuError::Corrupt { pgno: 1, .. }));
    }

    #[test]
    fn inv_check_slots_rejects_slot_offset_out_of_bounds() {
        let rec = encode_live(b"key", b"val");
        let mut page = make_leaf_page(&[&rec]);
        // Corrupt the slot's offset field to point past the end of the page.
        write_u16(
            &mut page,
            PAGE_HEADER_SIZE,
            (PAGE_PLAINTEXT_SIZE - 1) as u16,
        ); // off
        write_u16(&mut page, PAGE_HEADER_SIZE + 2, 4u16); // len=4 → off+len > SIZE
        let err = inv_check_slots(&page, 1).unwrap_err();
        assert!(matches!(err, TosumuError::Corrupt { pgno: 1, .. }));
    }

    #[test]
    fn inv_check_slots_rejects_slot_in_free_area() {
        let rec = encode_live(b"key", b"val");
        let mut page = make_leaf_page(&[&rec]);
        // Point the slot into the slot-array area (below free_end) — overlaps free area.
        let free_end = read_u16(&page, HDR_FREE_END);
        write_u16(&mut page, PAGE_HEADER_SIZE, free_end - 2); // off < free_end
        write_u16(&mut page, PAGE_HEADER_SIZE + 2, 2u16);
        let err = inv_check_slots(&page, 1).unwrap_err();
        assert!(matches!(err, TosumuError::Corrupt { pgno: 1, .. }));
    }

    #[test]
    fn inv_check_slots_rejects_zero_length_slot() {
        let rec = encode_live(b"key", b"val");
        let mut page = make_leaf_page(&[&rec]);
        // Zero out the length field of the first slot.
        write_u16(&mut page, PAGE_HEADER_SIZE + 2, 0u16);
        let err = inv_check_slots(&page, 1).unwrap_err();
        assert!(matches!(err, TosumuError::Corrupt { pgno: 1, .. }));
    }

    // ── scan_physical corruption integration tests ────────────────────────────

    /// Write two records to a real BTree file, then byte-patch the slot_count
    /// of page 1 to a value that would make the slot array overflow.
    /// Expect scan() to return Corrupt rather than silently reading garbage.
    #[test]
    fn scan_physical_rejects_corrupt_slot_count() {
        use std::io::{Seek, SeekFrom, Write};
        let p = tmp("corrupt_slot_count");
        let _ = std::fs::remove_file(&p);
        let wal = wal_path(&p);
        let _ = std::fs::remove_file(&wal);

        {
            let mut t = BTree::create(&p).unwrap();
            t.put(b"a", b"1").unwrap();
            t.put(b"b", b"2").unwrap();
        }

        // Page 1 starts at PAGE_SIZE bytes into the file.
        // CIPHERTEXT_OFFSET (24) bytes of frame header precede the plaintext.
        // HDR_SLOT_COUNT is at PAGE_OFF_SLOT_COUNT (2) within the plaintext,
        // so the file offset of the slot_count field is:
        //   PAGE_SIZE + CIPHERTEXT_OFFSET + PAGE_OFF_SLOT_COUNT
        // But the entire page is encrypted — patching the ciphertext breaks
        // the AEAD tag and produces an auth failure, which is also an error.
        // That's the correct outcome: any byte-flip in an encrypted page
        // returns Err(AuthFailed), not silent garbage.
        let mut f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        // Flip a byte in the ciphertext of page 1 (after the nonce).
        let corrupt_offset = (PAGE_SIZE as u64) + CIPHERTEXT_OFFSET as u64 + 4;
        f.seek(SeekFrom::Start(corrupt_offset)).unwrap();
        f.write_all(&[0xFF]).unwrap();
        drop(f);

        let t = BTree::open(&p).unwrap();
        let err = t.scan_physical().unwrap_err();
        // Any corrupt ciphertext byte → AEAD auth failure or Corrupt.
        assert!(
            matches!(
                err,
                TosumuError::AuthFailed { .. } | TosumuError::Corrupt { .. }
            ),
            "expected AuthFailed or Corrupt, got {err:?}",
        );

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&wal);
    }

    // ── Property tests ────────────────────────────────────────────────────────

    use crate::wal::wal_path;
    use proptest::prelude::*;

    #[derive(Debug, Clone)]
    enum Op {
        Put(Vec<u8>, Vec<u8>),
        Delete(Vec<u8>),
    }

    fn arb_key() -> impl Strategy<Value = Vec<u8>> {
        // Narrow alphabet (0..16) forces frequent key reuse:
        // overwrites, deletes of existing keys, and eventually splits.
        prop::collection::vec(0u8..16, 1..=4)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn prop_btree_ops_invariants_always_hold(
            ops in prop::collection::vec(
                prop_oneof![
                    (arb_key(), prop::collection::vec(any::<u8>(), 1..=16))
                        .prop_map(|(k, v)| Op::Put(k, v)),
                    arb_key().prop_map(Op::Delete),
                ],
                1..=150,
            )
        ) {
            let p = tmp("proptest");
            let wp = wal_path(&p);
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(&wp);
            let mut t = BTree::create(&p).unwrap();
            let mut model: std::collections::BTreeMap<Vec<u8>, Vec<u8>> = Default::default();

            for op in &ops {
                match op {
                    Op::Put(k, v) => {
                        t.put(k, v).unwrap();
                        model.insert(k.clone(), v.clone());
                    }
                    Op::Delete(k) => {
                        t.delete(k).unwrap();
                        model.remove(k);
                    }
                }
                prop_assert!(
                    t.check_invariants().is_ok(),
                    "check_invariants failed after {:?}", op
                );
            }

            // Final model comparison: scan_physical must match the BTreeMap reference.
            let expected: Vec<_> = model.into_iter().collect();
            let actual = t.scan_physical().unwrap();
            prop_assert_eq!(actual, expected, "scan_physical must match BTreeMap model after all ops");

            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(&wp);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        #[test]
        fn prop_bounded_pages_equal_complete_snapshot_scan(
            maximum_pairs in 1usize..12,
            maximum_payload_bytes in 1u64..240,
            first in 0u32..40,
            width in 1u32..80,
        ) {
            let p = tmp("bounded_page_proptest");
            let wp = wal_path(&p);
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(&wp);
            let mut tree = BTree::create(&p).unwrap();
            for i in 0u32..120 {
                let key = format!("key{i:04}");
                let value = vec![(i % 251) as u8; (i as usize % 37) + 1];
                tree.put(key.as_bytes(), &value).unwrap();
            }
            let last = (first + width).min(119);
            let lower = format!("key{first:04}").into_bytes();
            let upper = format!("key{last:04}").into_bytes();
            let expected = tree.scan_by_key(&lower, &upper).unwrap();
            let pin = tree.pin_snapshot().unwrap();
            let mut start = lower;
            let mut observed = Vec::new();
            let mut page_budget = maximum_payload_bytes;

            for _ in 0..=expected.len() * 2 + 1 {
                let page = tree
                    .scan_page_at_snapshot(
                        &pin,
                        &start,
                        &upper,
                        maximum_pairs,
                        page_budget,
                    )
                    .unwrap();
                observed.extend(page.pairs);
                match page.next_start_inclusive {
                    None => break,
                    Some(next) => {
                        start = next;
                        page_budget = page
                            .blocked_entry_payload_bytes
                            .map_or(maximum_payload_bytes, |required| {
                                required.max(maximum_payload_bytes)
                            });
                    }
                }
            }

            prop_assert_eq!(observed, expected);
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(&wp);
        }
    }

    // ── check_invariants tests ────────────────────────────────────────────────

    #[test]
    fn invariants_empty_tree() {
        let p = tmp("inv_empty");
        let _ = std::fs::remove_file(&p);
        let t = BTree::create(&p).unwrap();
        t.check_invariants().unwrap();
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn invariants_small_tree() {
        let p = tmp("inv_small");
        let _ = std::fs::remove_file(&p);
        let mut t = BTree::create(&p).unwrap();
        for k in &[b"alpha" as &[u8], b"beta", b"gamma", b"delta", b"epsilon"] {
            t.put(k, b"v").unwrap();
        }
        t.check_invariants().unwrap();
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn invariants_after_many_inserts_with_splits() {
        let p = tmp("inv_splits");
        let _ = std::fs::remove_file(&p);
        let mut t = BTree::create(&p).unwrap();
        for i in 0u32..500 {
            let k = format!("key{i:05}");
            let v = format!("val{i:05}");
            t.put(k.as_bytes(), v.as_bytes()).unwrap();
        }
        t.check_invariants().unwrap();
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn invariants_after_reverse_order_inserts() {
        // Reverse insertion stresses the separator routing differently than forward order.
        let p = tmp("inv_reverse");
        let _ = std::fs::remove_file(&p);
        let mut t = BTree::create(&p).unwrap();
        for i in (0u32..300).rev() {
            let k = format!("{i:08}");
            t.put(k.as_bytes(), b"v").unwrap();
        }
        t.check_invariants().unwrap();
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn invariants_after_delete() {
        let p = tmp("inv_delete");
        let _ = std::fs::remove_file(&p);
        let mut t = BTree::create(&p).unwrap();
        for i in 0u32..50 {
            let k = format!("k{i:03}");
            t.put(k.as_bytes(), b"v").unwrap();
        }
        // Delete every third key.
        for i in (0u32..50).step_by(3) {
            let k = format!("k{i:03}");
            t.delete(k.as_bytes()).unwrap();
        }
        t.check_invariants().unwrap();
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn invariants_scan_matches_model() {
        // Verify that scan_physical() result matches an in-memory BTreeMap reference.
        let p = tmp("inv_model");
        let _ = std::fs::remove_file(&p);
        let mut model: std::collections::BTreeMap<Vec<u8>, Vec<u8>> = Default::default();
        let mut t = BTree::create(&p).unwrap();
        for i in 0u32..200 {
            // Mix forward and reverse to exercise both split directions.
            let idx = if i % 2 == 0 { i } else { 400 - i };
            let k = format!("key{idx:05}").into_bytes();
            let v = format!("val{idx:05}").into_bytes();
            model.insert(k.clone(), v.clone());
            t.put(&k, &v).unwrap();
        }
        t.check_invariants().unwrap();
        let expected: Vec<_> = model.into_iter().collect();
        let actual = t.scan_physical().unwrap();
        assert_eq!(actual, expected, "scan_physical must match BTreeMap model");
        let _ = std::fs::remove_file(&p);
    }
}
