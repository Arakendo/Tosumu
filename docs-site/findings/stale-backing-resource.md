# When identical bytes leave a database handle stale

What should happen if another component replaces a database underneath an open writer, but supplies exactly the same bytes? RustEditor, a project currently in a private repository, tested this with Tosumu's main database and write-ahead log held in its in-memory Resource Space. A resource has an identity and a version as well as contents. Replacing it advances the version even when every byte matches.

<form hidden data-backing-replay aria-labelledby="backing-title">
  <h2 id="backing-title">Replay the replacement</h2>
  <p><strong>Recorded consumer experiment.</strong> A database handle is open. Follow one replacement attempt from the RustEditor tests. The steps summarize the test outcomes described <a href="#evidence">below</a>.</p>
  <label for="backing-path">How is the resource replaced?</label>
  <select id="backing-path" name="route">
    <option value="guarded">Through the host</option>
    <option value="raw">Through direct resource access, using identical bytes</option>
  </select>
  <label for="backing-guess">Where do you expect a refusal?</label>
  <select id="backing-guess" name="prediction">
    <option value="">Skip prediction</option><option>At replacement</option><option>At the next database write</option><option>Neither operation</option>
  </select>
  <button class="md-button" type="submit">Reveal next step</button>
  <button class="md-button" type="reset">Reset</button>
  <ol aria-label="Recorded observations"></ol>
  <p role="status"></p>
  <template data-route="guarded">
    <li>The host received a replacement request for a leased backing resource and returned Busy. The test made no database write attempt on this path.</li>
  </template>
  <template data-route="raw">
    <li>Resource Space accepted a copy of the main resource’s own bytes at its current version. The test sampled the adapter’s write counter after replacement.</li>
    <li>The consumer called db.put through the existing handle. Tosumu returned an I/O error carrying the adapter’s StaleBacking fault.</li>
    <li>The consumer compared the write counter with its pre-put value. They were equal.</li>
  </template>
</form>

## What the consumer tested

The experiment opened a database and tried to replace, rename, and delete its backing resources through the host. Each operation returned `Busy` while the database was open. A second test deliberately went through the lower-level resource API. It started with a fresh database for each case.

| Change through the raw resource API | Next database operation | Observed result |
| --- | --- | --- |
| Replace the main resource with a copy of its existing bytes | Write a key | Stale backing |
| Rename the main resource | Write a key | Stale backing |
| Delete the main resource | Write a key | Stale backing |

All three raw changes succeeded. In each case the test recorded the adapter's write counter immediately after the change, called `db.put`, and checked both the error and the counter. Tosumu surfaced `TosumuError::Io` carrying the adapter's `Fault::StaleBacking`. The counter stayed at its pre-put value. The retained September 26, 2026 native run passed all twelve adapter tests, including this one.

## Why the identical copy matters

Comparing the file contents before and after replacement would show equality. RustEditor could still tell that the handle referred to an earlier version of the resource. That distinction gives a storage adapter a useful failure to communicate: the caller needs to re-establish which resource it owns before it can safely write again. The raw change had already happened by the time the adapter reported it.

Page authentication answers a different question about the bytes read by the pager. This experiment exercised the resource-version check. It leaves two separate questions open: what happens when altered page bytes reach the pager, and what a freshly opened handle can establish after an entire authentic database is rolled back. The latter depends on which evidence survives the rollback. [Tosumu's safety and limits](../safety-and-limits.md).

## Evidence

The negative control is named `raw_resource_space_has_no_database_lease_but_adapter_detects_each_bypass`. Its companion test exercises the host's refusal while a handle is open. Both belong to RustEditor's experimental adapter.

The test source, experiment setup, and native run log are retained in the private RustEditor repository at revision `355d0e97ff29`. The table above reports the observations from that run.
