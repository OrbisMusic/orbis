mod schema;

use anyhow::Result;
use orbis_db::OrbisDb;
use orbis_types::{SearchHit, SearchHitKind};
use schema::{SearchFields, build_schema};
use std::fs;
use std::path::{Path, PathBuf};
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, FuzzyTermQuery, Occur, Query};
use tantivy::schema::{TantivyDocument, Value};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, Term, doc};

/// Ephemeral-writer `15MB` Tantivy search index synced via SQLite `search_seq` outbox.
/// `IndexWriter` is created ONLY during mutations/sync and dropped immediately on idle.
pub struct SearchIndex {
    dir: PathBuf,
    index: Index,
    reader: IndexReader,
    fields: SearchFields,
}

impl SearchIndex {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let (schema, fields) = build_schema();
        let index = if dir.join("meta.json").exists() {
            match Index::open_in_dir(dir) {
                Ok(existing) if existing.schema().get_field("doc_key").is_ok() => existing,
                _ => {
                    // Legacy schema missing composite `doc_key`: rebuild cleanly on next sync.
                    let _ = fs::remove_dir_all(dir);
                    fs::create_dir_all(dir)?;
                    Index::create_in_dir(dir, schema)?
                }
            }
        } else {
            Index::create_in_dir(dir, schema)?
        };
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Self {
            dir: dir.to_path_buf(),
            index,
            reader,
            fields,
        })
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

    /// Replays all SQLite outbox rows newer than `synced_seq()` using an ephemeral `15MB` writer.
    pub fn sync_from_db(&self, db: &OrbisDb) -> Result<u64> {
        let cur_seq = self.synced_seq();
        let db_max = db.max_search_seq()?;
        if db_max <= cur_seq {
            return Ok(cur_seq);
        }
        let docs = db.fetch_outbox_since(cur_seq)?;
        if docs.is_empty() {
            return Ok(cur_seq);
        }
        // Ephemeral 15MB writer — dropped immediately after commit to maintain ~35MB idle RAM.
        let mut writer: IndexWriter = self.index.writer(15_000_000)?;
        let mut last_seq = cur_seq;
        for d in docs {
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
        writer.commit()?;
        drop(writer);
        self.write_synced_seq(last_seq)?;
        self.reader.reload()?;
        Ok(last_seq)
    }

    /// Typo-tolerant multi-entity fuzzy search (`limit <= 100`, default 25).
    pub fn unified_search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let cap = if limit == 0 { 25 } else { limit.min(100) };
        let searcher = self.reader.searcher();
        let tokens: Vec<String> = trimmed
            .split_whitespace()
            .map(|t| {
                t.chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect::<String>()
            })
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        let mut must_clauses: Vec<(Occur, Box<dyn Query>)> = Vec::with_capacity(tokens.len());
        for tok in tokens {
            let dist: u8 = if tok.len() >= 6 {
                2
            } else if tok.len() >= 3 {
                1
            } else {
                0
            };
            let q_title =
                FuzzyTermQuery::new(Term::from_field_text(self.fields.title, &tok), dist, true);
            let q_sub = FuzzyTermQuery::new(
                Term::from_field_text(self.fields.subtitle, &tok),
                dist,
                true,
            );
            let q_body =
                FuzzyTermQuery::new(Term::from_field_text(self.fields.body, &tok), dist, true);
            let any_field = BooleanQuery::new(vec![
                (Occur::Should, Box::new(q_title)),
                (Occur::Should, Box::new(q_sub)),
                (Occur::Should, Box::new(q_body)),
            ]);
            must_clauses.push((Occur::Should, Box::new(any_field)));
        }
        let combined = BooleanQuery::new(must_clauses);
        let top_docs = searcher.search(&combined, &TopDocs::with_limit(cap).order_by_score())?;
        let mut hits = Vec::with_capacity(top_docs.len());
        for (score, addr) in top_docs {
            let doc: TantivyDocument = searcher.doc(addr)?;
            let kind_str = doc
                .get_first(self.fields.entity_kind)
                .and_then(|v| v.as_str())
                .unwrap_or("track");
            let id = doc
                .get_first(self.fields.entity_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title = doc
                .get_first(self.fields.title)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let subtitle = doc
                .get_first(self.fields.subtitle)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let kind = match kind_str {
                "work" => SearchHitKind::Work,
                "credit" => SearchHitKind::Credit,
                "album" => SearchHitKind::Album,
                "artist" => SearchHitKind::Artist,
                _ => SearchHitKind::Track,
            };
            hits.push(SearchHit {
                kind,
                id,
                title,
                subtitle,
                score,
            });
        }
        Ok(hits)
    }
}
