mod schema;

use anyhow::Result;
use orbis_db::OrbisDb;
use orbis_types::{SearchHit, SearchHitKind};
use schema::{SearchFields, build_schema};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, FuzzyTermQuery, Occur, Query, TermQuery};
use tantivy::schema::{IndexRecordOption, Schema, TantivyDocument, Value};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyError, Term, doc};

const MAX_QUERY_BYTES: usize = 256;
const MAX_SEARCH_TOKENS: usize = 8;
const MAX_TOKEN_CHARS: usize = 32;
const MAX_FUZZY_CHARS: usize = 24;

/// Ephemeral-writer `15MB` Tantivy search index synced via SQLite `search_seq` outbox.
/// `IndexWriter` is created ONLY during mutations/sync and dropped immediately on idle.
pub struct SearchIndex {
    dir: PathBuf,
    index: Index,
    reader: IndexReader,
    fields: SearchFields,
    /// Set when `open` had to wipe/recreate the index; the next sync re-enqueues every DB row.
    recreated: AtomicBool,
}

fn resolve_existing_fields(schema: &Schema) -> Option<SearchFields> {
    Some(SearchFields {
        doc_key: schema.get_field("doc_key").ok()?,
        entity_kind: schema.get_field("entity_kind").ok()?,
        entity_id: schema.get_field("entity_id").ok()?,
        title: schema.get_field("title").ok()?,
        subtitle: schema.get_field("subtitle").ok()?,
        body: schema.get_field("body").ok()?,
    })
}

fn is_rebuildable_error(err: &TantivyError) -> bool {
    matches!(
        err,
        TantivyError::SchemaError(_)
            | TantivyError::DataCorruption(_)
            | TantivyError::IncompatibleIndex(_)
    )
}

impl SearchIndex {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let (schema, default_fields) = build_schema();
        let mut recreated = true;
        let (index, fields) = if dir.join("meta.json").exists() {
            match Index::open_in_dir(dir) {
                Ok(existing) => {
                    if let Some(f) = resolve_existing_fields(&existing.schema()) {
                        recreated = false;
                        (existing, f)
                    } else {
                        fs::remove_dir_all(dir)?;
                        fs::create_dir_all(dir)?;
                        (Index::create_in_dir(dir, schema)?, default_fields)
                    }
                }
                Err(err) if is_rebuildable_error(&err) => {
                    fs::remove_dir_all(dir)?;
                    fs::create_dir_all(dir)?;
                    (Index::create_in_dir(dir, schema)?, default_fields)
                }
                Err(err) => return Err(err.into()),
            }
        } else {
            // No index (even if the whole folder was deleted with its seq file): the outbox may already be
            // pruned, so refill from the DB. Re-adding is harmless; docs are replaced by id.
            let _ = fs::remove_file(dir.join("search_seq.txt"));
            (Index::create_in_dir(dir, schema)?, default_fields)
        };
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Self { dir: dir.to_path_buf(), index, reader, fields, recreated: AtomicBool::new(recreated) })
    }

    pub fn synced_seq(&self) -> u64 {
        fs::read_to_string(self.dir.join("search_seq.txt"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0)
    }

    fn write_synced_seq(&self, seq: u64) -> Result<()> {
        fs::write(self.dir.join("search_seq.txt"), seq.to_string())?;
        Ok(())
    }

    /// Replays SQLite outbox rows newer than `synced_seq()` in bounded batches and prunes committed rows.
    pub fn sync_from_db(&self, db: &OrbisDb) -> Result<u64> {
        if self.recreated.load(Ordering::Relaxed) {
            db.reenqueue_all_search()?;
            self.recreated.store(false, Ordering::Relaxed);
        }
        let mut last_seq = self.synced_seq();
        let db_max = db.max_search_seq()?;
        if db_max <= last_seq {
            return Ok(last_seq);
        }
        let mut writer: IndexWriter = self.index.writer(15_000_000)?;
        let mut any_indexed = false;
        loop {
            let docs = db.fetch_outbox_since(last_seq)?;
            if docs.is_empty() {
                break;
            }
            any_indexed = true;
            for d in docs {
                if d.entity_kind == "credit_clear" {
                    let clear: Box<dyn Query> = Box::new(BooleanQuery::new(vec![
                        (Occur::Must, Box::new(TermQuery::new(Term::from_field_text(self.fields.entity_kind, "credit"), IndexRecordOption::Basic)) as Box<dyn Query>),
                        (Occur::Must, Box::new(TermQuery::new(Term::from_field_text(self.fields.entity_id, &d.entity_id), IndexRecordOption::Basic))),
                    ]));
                    writer.delete_query(clear)?;
                    last_seq = last_seq.max(d.seq);
                    continue;
                }
                let doc_key = if d.entity_kind == "credit" {
                    format!("credit:{}:{}:{}", d.entity_id, d.title, d.subtitle)
                } else {
                    format!("{}:{}", d.entity_kind, d.entity_id)
                };
                writer.delete_term(Term::from_field_text(self.fields.doc_key, &doc_key));
                writer.add_document(doc!(
                    self.fields.doc_key => doc_key,
                    self.fields.entity_kind => d.entity_kind,
                    self.fields.entity_id => d.entity_id,
                    self.fields.title => d.title,
                    self.fields.subtitle => d.subtitle,
                    self.fields.body => d.body,
                ))?;
                last_seq = last_seq.max(d.seq);
            }
            if last_seq >= db_max {
                break;
            }
        }
        if !any_indexed {
            drop(writer);
            return Ok(last_seq);
        }
        writer.commit()?;
        drop(writer);
        self.write_synced_seq(last_seq)?;
        let _ = db.prune_outbox_up_to(last_seq);
        self.reader.reload()?;
        Ok(last_seq)
    }

    /// Typo-tolerant multi-entity fuzzy search (`limit <= 100`, bounded tokens/length to prevent DFA OOM).
    pub fn unified_search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let raw = query.trim();
        if raw.is_empty() {
            return Ok(Vec::new());
        }
        let mut end = raw.len().min(MAX_QUERY_BYTES);
        while end > 0 && !raw.is_char_boundary(end) {
            end -= 1;
        }
        let trimmed = &raw[..end];
        let cap = if limit == 0 { 25 } else { limit.min(100) };
        let searcher = self.reader.searcher();

        let mut seen = HashSet::new();
        let mut tokens: Vec<String> = Vec::new();
        // Split like the index tokenizer does (on every non-alphanumeric char), so "AC/DC" -> "ac" + "dc".
        for part in trimmed.split(|c: char| !c.is_alphanumeric()) {
            let tok: String = part
                .chars()
                .flat_map(char::to_lowercase)
                .take(MAX_TOKEN_CHARS)
                .collect();
            if !tok.is_empty() && seen.insert(tok.clone()) {
                tokens.push(tok);
                if tokens.len() >= MAX_SEARCH_TOKENS {
                    break;
                }
            }
        }
        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        let mut must_clauses: Vec<(Occur, Box<dyn Query>)> = Vec::with_capacity(tokens.len());
        for tok in tokens {
            let char_len = tok.chars().count();
            let dist: u8 = if char_len > MAX_FUZZY_CHARS {
                0
            } else if char_len >= 6 {
                2
            } else if char_len >= 3 {
                1
            } else {
                0
            };
            let q_title = FuzzyTermQuery::new(Term::from_field_text(self.fields.title, &tok), dist, true);
            let q_sub = FuzzyTermQuery::new(Term::from_field_text(self.fields.subtitle, &tok), dist, true);
            let q_body = FuzzyTermQuery::new(Term::from_field_text(self.fields.body, &tok), dist, true);
            let any_field = BooleanQuery::new(vec![
                (Occur::Should, Box::new(q_title)),
                (Occur::Should, Box::new(q_sub)),
                (Occur::Should, Box::new(q_body)),
            ]);
            must_clauses.push((Occur::Must, Box::new(any_field)));
        }
        let combined = BooleanQuery::new(must_clauses);
        let top_docs = searcher.search(&combined, &TopDocs::with_limit(cap).order_by_score())?;
        let mut hits = Vec::with_capacity(top_docs.len());
        for (score, addr) in top_docs {
            let doc: TantivyDocument = searcher.doc(addr)?;
            let kind_str = doc.get_first(self.fields.entity_kind).and_then(|v| v.as_str()).unwrap_or("track");
            let id = doc.get_first(self.fields.entity_id).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let title = doc.get_first(self.fields.title).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let subtitle = doc.get_first(self.fields.subtitle).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let kind = match kind_str {
                "work" => SearchHitKind::Work,
                "credit" => SearchHitKind::Credit,
                "album" => SearchHitKind::Album,
                "artist" => SearchHitKind::Artist,
                _ => SearchHitKind::Track,
            };
            hits.push(SearchHit { kind, id, title, subtitle, score });
        }
        Ok(hits)
    }
}
