# Storage, ownership and portability

MVP uses managed copies, not fragile references. User explicitly chooses imported files; app copies bytes into an app-owned library directory with generated IDs. Display storage cost before bulk import. Default folder via OS app data; permit user-selected export destination. Changing library location is a later tested feature. Originals remain untouched. Notes/links stored in DB.

## Portable format v1

ZIP contains manifest.json with format version, exported_at UTC, app version, item IDs, metadata, tags, content hashes, relative paths and notes/URLs; managed files under files/. Exclude transient caches/jobs and FTS index; derived OCR text may be included with version and source hash to reduce reprocessing. Manifest fields validated; safe path names and SHA-256 checksums verify integrity, not authenticity.

Export uses consistent snapshot and temp output then atomic rename; alert user to unencrypted content. Never include host absolute paths, secrets, diagnostic logs, or unrelated files. Mixed partial/failed items retain original and processing status.

Restore validates archive bounds, format compatibility, paths, checksums and conflicts before changing state. MVP restore creates a new library; no silent merge or overwrite. Rebuild FTS from canonical records, retry missing/unsupported derived data. On failure clean staging and leave original library unchanged.

## Tests

Round-trip notes/URLs/files, Unicode filenames, identical names with different content, missing or tampered data, cancellation, insufficient disk, permissions, old/new versions, malformed ZIP. Verify original and exported bytes.
