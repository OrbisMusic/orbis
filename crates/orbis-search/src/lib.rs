mod schema;

use anyhow::Result;
use orbis_db::OrbisDb;
use orbis_types::{SearchHit, SearchHitKind};
use schema::{FOLD_TOKENIZER, SearchFields, build_schema, fold_analyzer, fold_tokens};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tantivy::collector::{DocSetCollector, TopDocs};
use tantivy::query::{BooleanQuery, FuzzyTermQuery, Occur, Query, RegexQuery, TermQuery};
use tantivy::schema::{IndexRecordOption, TantivyDocument, Value};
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
                    // Any schema drift (e.g. the pre-fold `default` tokenizer) means rebuild from the DB.
                    if existing.schema() == schema {
                        recreated = false;
                        (existing, default_fields)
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
        // Tokenizers are not persisted in the index; register before any writer or query uses them.
        index.tokenizers().register(FOLD_TOKENIZER, fold_analyzer());
        let reader: IndexReader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        // An empty index may be one recreated by a run that crashed before its first sync (the outbox it
        // needs may be pruned already): refill from the DB. A no-op when the DB has no rows either.
        let recreated = recreated || reader.searcher().num_docs() == 0;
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
                if d.entity_kind == "track_remove" {
                    writer.delete_term(Term::from_field_text(self.fields.doc_key, &format!("track:{}", d.entity_id)));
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

    /// Query words through the index pipeline ("Sơn Tùng", "son tung" and NFD input all hit the same terms),
    /// bounded in bytes, count and length so fuzzy/regex automata stay small.
    fn query_tokens(&self, query: &str) -> Result<Vec<String>> {
        let raw = query.trim();
        let mut end = raw.len().min(MAX_QUERY_BYTES);
        while end > 0 && !raw.is_char_boundary(end) {
            end -= 1;
        }
        let mut analyzer = self.index.tokenizer_for_field(self.fields.title)?;
        let mut seen = HashSet::new();
        let mut tokens = Vec::new();
        for tok in fold_tokens(&mut analyzer, &raw[..end]) {
            let tok: String = tok.chars().take(MAX_TOKEN_CHARS).collect();
            if seen.insert(tok.clone()) {
                tokens.push(tok);
                if tokens.len() >= MAX_SEARCH_TOKENS {
                    break;
                }
            }
        }
        Ok(tokens)
    }

    /// Every track whose title/artist/album/genre/label has a word starting with each query word
    /// (accent-folded, "miles kin" = Miles Davis AND Kind of Blue). `None` when the query has no words.
    pub fn track_ids_matching(&self, query: &str) -> Result<Option<Vec<String>>> {
        let tokens = self.query_tokens(query)?;
        if tokens.is_empty() {
            return Ok(None);
        }
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = vec![(
            Occur::Must,
            Box::new(TermQuery::new(Term::from_field_text(self.fields.entity_kind, "track"), IndexRecordOption::Basic)),
        )];
        for tok in tokens {
            // Tokens are alphanumeric only (SimpleTokenizer), so they are literal in the regex.
            clauses.push((Occur::Must, Box::new(RegexQuery::from_pattern(&format!("{tok}.*"), self.fields.body)?)));
        }
        let searcher = self.reader.searcher();
        let docs = searcher.search(&BooleanQuery::new(clauses), &DocSetCollector)?;
        // Fast-field ords resolved in one sorted pass per segment: stored-doc or per-ord lookups cost
        // 0.5-1.3s when a broad query hits 300K tracks.
        let mut per_segment: HashMap<u32, Vec<u32>> = HashMap::new();
        for addr in docs {
            per_segment.entry(addr.segment_ord).or_default().push(addr.doc_id);
        }
        let mut ids = Vec::new();
        for (seg, doc_ids) in per_segment {
            let Some(col) = searcher.segment_reader(seg).fast_fields().str("entity_id")? else { continue };
            let mut ords: Vec<u64> = doc_ids.into_iter().filter_map(|d| col.term_ords(d).next()).collect();
            ords.sort_unstable();
            ords.dedup();
            col.dictionary().sorted_ords_to_term_cb(&ords, |b| ids.push(String::from_utf8_lossy(b).into_owned()))?;
        }
        Ok(Some(ids))
    }

    /// Typo-tolerant multi-entity fuzzy search (`limit <= 100`, bounded tokens/length to prevent DFA OOM).
    pub fn unified_search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let tokens = self.query_tokens(query)?;
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let cap = if limit == 0 { 25 } else { limit.min(100) };
        let searcher = self.reader.searcher();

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
