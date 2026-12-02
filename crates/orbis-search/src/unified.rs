use crate::{MAX_FUZZY_CHARS, SearchIndex};
use anyhow::Result;
use orbis_types::{SearchHit, SearchHitKind};
use tantivy::Term;
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, FuzzyTermQuery, Occur, Query};
use tantivy::schema::{TantivyDocument, Value};

impl SearchIndex {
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
            let any_field = BooleanQuery::new(vec![(Occur::Should, Box::new(q_title)), (Occur::Should, Box::new(q_sub)), (Occur::Should, Box::new(q_body))]);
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
