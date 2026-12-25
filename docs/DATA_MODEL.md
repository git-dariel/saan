# Logical data model

Schema is conceptual; actual SQL migrations are Phase 03.

| Entity | Essential fields |
|---|---|
| items | UUID, display_title, original_name, kind, mime, managed_relpath nullable, size, SHA-256 nullable, source_label, imported_at UTC, original_modified_at nullable, category_id, category_override flag, status, extracted_text, extraction_version |
| categories | ID, label, builtin/custom flag |
| tags | ID, label, normalized_label |
| item_tags | item_id, tag_id, origin (rule/manual) |
| jobs | UUID, item_id, type, state, attempts, progress_count/total nullable, safe_error_code, timestamps |
| extraction_metadata | item_id, field, value, source range nullable, rule ID, user_confirmed |
| settings | typed/versioned values |
| schema_migrations | version, applied_at |

Inline notes and URLs store canonical text; file items use owned relative path. Do not persist original absolute paths unless explicitly necessary and disclosed; source label is optional. Distinguish imported date from file-modified date and extracted content dates. User-edited title/category override reprocessing. Use foreign keys, unique non-null file hash policy as applicable, and indexes on status/category/type/date. FTS index tracks title, extracted text, tags and category; update in transaction. FTS is rebuildable. Test migrations and rollback/recovery. Do not store secrets or tokens in plain settings.

## Status vocabulary

queued → processing → ready / partial / failed / cancelled. Retrying creates or resets a durable job; interrupted processing on startup becomes retryable. Removal cancels relevant jobs before deleting owned files after confirmation; never points to external original.
