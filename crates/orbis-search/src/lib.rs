mod error;
mod schema;
mod unified;

pub use error::{Error, Result};
use orbis_db::OrbisDb;
use schema::{FOLD_TOKENIZER, SearchFields, build_schema, fold_analyzer, fold_tokens};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tantivy::collector::DocSetCollector;
use tantivy::query::{BooleanQuery, Occur, Query, RegexQuery, TermQuery};
use tantivy::schema::IndexRecordOption;
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyError, Term, doc};

const MAX_QUERY_BYTES: usize = 256;
const MAX_SEARCH_TOKENS: usize = 8;
const MAX_TOKEN_CHARS: usize = 32;
const MAX_FUZZY_CHARS: usize = 24;
const MAX_SYNC_BATCHES: usize = 40;

/// Ephemeral-writer `15MB` Tantivy search index synced via SQLite `search_seq` outbox.
/// `IndexWriter` is created ONLY during mutations/sync and dropped immediately on idle.
pub struct SearchIndex {
    dir: PathBuf,
    index: Index,
    reader: IndexReader,
    fields: SearchFields,
    /// Set when `open` had to wipe/recreate the index; the next sync re-enqueues every DB row.
    recreated: AtomicBool,
    /// Held while a sync runs: tantivy allows one writer, and a folder scan syncs from its own thread.
    syncing: std::sync::Mutex<()>,
    /// A catch-up thread is running (see [`Self::catch_up`]).
    catching_up: AtomicBool,
}

fn is_rebuildable_error(err: &TantivyError) -> bool {
    matches!(err, TantivyError::SchemaError(_) | TantivyError::DataCorruption(_) | TantivyError::IncompatibleIndex(_))
}

/// Most track ids one text query hands back (a lens or filter on a query this broad is no narrower than the first rows anyway).
// shortcut: a query matching more tracks than this answers for the first ones only; page the id list when a lens must count them all.
const MAX_MATCHING_IDS: usize = 50_000;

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
        let reader: IndexReader = index.reader_builder().reload_policy(ReloadPolicy::Manual).try_into()?;
        // An empty index may be one recreated by a run that crashed before its first sync (the outbox it
        // needs may be pruned already): refill from the DB. A no-op when the DB has no rows either.
        let recreated = recreated || reader.searcher().num_docs() == 0;
        Ok(Self {
            dir: dir.to_path_buf(),
            index,
            reader,
            fields,
            recreated: AtomicBool::new(recreated),
            syncing: std::sync::Mutex::new(()),
            catching_up: AtomicBool::new(false),
        })
    }

    pub fn synced_seq(&self) -> u64 {
        fs::read_to_string(self.dir.join("search_seq.txt")).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0)
    }

    fn write_synced_seq(&self, seq: u64) -> Result<()> {
        fs::write(self.dir.join("search_seq.txt"), seq.to_string())?;
        Ok(())
    }

    /// Empties the search index and resets `search_seq.txt` after a catalog restore so the next sync refills it.
    pub fn reset_for_restore(&self) -> Result<()> {
        // A scan thread inside `sync_from_db` holds the index writer: wait for it, or the reset fails and the stale index stays.
        let _idle = self.syncing.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut writer: IndexWriter = self.index.writer(15_000_000)?;
        writer.delete_all_documents()?;
        writer.commit()?;
        writer.wait_merging_threads()?;
        self.reader.reload()?;
        match fs::remove_file(self.dir.join("search_seq.txt")) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        self.recreated.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Fills a recreated or far-behind index on a background thread, so a million-row refill never waits behind the
    /// per-call batch cap (and its commits stay off the core thread). One thread at a time.
    pub fn catch_up(self: &std::sync::Arc<Self>, db: &OrbisDb) {
        if self.catching_up.swap(true, Ordering::AcqRel) {
            return;
        }
        let (index, db) = (std::sync::Arc::clone(self), db.clone());
        let spawned = std::thread::Builder::new().name("orbis-search-catchup".into()).spawn(move || {
            let mut last = index.synced_seq();
            while let Ok(seq) = index.sync_from_db(&db) {
                // A sync that moved nothing is done (or someone else holds the writer and will finish the work).
                if seq <= last || db.max_search_seq().is_ok_and(|max| seq >= max) {
                    break;
                }
                last = seq;
            }
            index.catching_up.store(false, Ordering::Release);
        });
        if spawned.is_err() {
            self.catching_up.store(false, Ordering::Release);
        }
    }

    /// Replays SQLite outbox rows newer than `synced_seq()` in bounded batches and prunes committed rows.
    pub fn sync_from_db(&self, db: &OrbisDb) -> Result<u64> {
        // A caller that finds a sync running leaves it the work (it replays everything in the outbox) instead of waiting.
        let Ok(_running) = self.syncing.try_lock() else { return Ok(self.synced_seq()) };
        self.sync_locked(db)
    }

    /// Like [`Self::sync_from_db`] for a read that must see the latest writes (a search): waits for a running sync
    /// (one bounded call of the catch-up thread), then replays what is left.
    pub fn sync_for_read(&self, db: &OrbisDb) -> Result<u64> {
        let _running = self.syncing.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.sync_locked(db)
    }

    /// The sync itself; the caller holds `syncing`.
    fn sync_locked(&self, db: &OrbisDb) -> Result<u64> {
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
        let mut batches = 0_usize;
        loop {
            if batches >= MAX_SYNC_BATCHES {
                break;
            }
            let docs = db.fetch_outbox_since(last_seq)?;
            if docs.is_empty() {
                break;
            }
            batches += 1;
            any_indexed = true;
            for d in docs {
                if d.entity_kind == "credit_clear" {
                    let clear: Box<dyn Query> = Box::new(BooleanQuery::new(vec![
                        (
                            Occur::Must,
                            Box::new(TermQuery::new(Term::from_field_text(self.fields.entity_kind, "credit"), IndexRecordOption::Basic)) as Box<dyn Query>,
                        ),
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
        // Dropping the writer kills its segment updater, so merges would never finish and segments would pile up.
        writer.wait_merging_threads()?;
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
        let mut clauses: Vec<(Occur, Box<dyn Query>)> =
            vec![(Occur::Must, Box::new(TermQuery::new(Term::from_field_text(self.fields.entity_kind, "track"), IndexRecordOption::Basic)))];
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
            if ids.len() >= MAX_MATCHING_IDS {
                break;
            }
            let Some(col) = searcher.segment_reader(seg).fast_fields().str("entity_id")? else { continue };
            let mut ords: Vec<u64> = doc_ids.into_iter().filter_map(|d| col.term_ords(d).next()).collect();
            ords.sort_unstable();
            ords.dedup();
            ords.truncate(MAX_MATCHING_IDS - ids.len());
            col.dictionary().sorted_ords_to_term_cb(&ords, |b| ids.push(String::from_utf8_lossy(b).into_owned()))?;
        }
        Ok(Some(ids))
    }
}
