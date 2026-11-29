use tantivy::schema::{FAST, Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions};
use tantivy::tokenizer::{
    AsciiFoldingFilter, LowerCaser, RemoveLongFilter, SimpleTokenizer, TextAnalyzer, Token, TokenStream, Tokenizer,
};

/// Accent-insensitive tokenizer name; changing its pipeline requires renaming it so old indexes get rebuilt.
pub const FOLD_TOKENIZER: &str = "orbis_fold_v1";

#[derive(Clone, Copy)]
pub struct SearchFields {
    pub doc_key: Field,
    pub entity_kind: Field,
    pub entity_id: Field,
    pub title: Field,
    pub subtitle: Field,
    pub body: Field,
}

pub fn build_schema() -> (Schema, SearchFields) {
    let indexing = TextFieldIndexing::default()
        .set_tokenizer(FOLD_TOKENIZER)
        .set_index_option(IndexRecordOption::WithFreqsAndPositions);
    let text = TextOptions::default().set_indexing_options(indexing);
    let mut b = Schema::builder();
    let doc_key = b.add_text_field("doc_key", STRING);
    let entity_kind = b.add_text_field("entity_kind", STRING | STORED);
    let entity_id = b.add_text_field("entity_id", STRING | STORED | FAST);
    let title = b.add_text_field("title", text.clone().set_stored());
    let subtitle = b.add_text_field("subtitle", text.clone().set_stored());
    let body = b.add_text_field("body", text);
    (b.build(), SearchFields { doc_key, entity_kind, entity_id, title, subtitle, body })
}

/// "Sơn Tùng", NFD "So\u{31B}n Tu\u{300}ng" and "son tung" all yield ["son", "tung"]; "Đen" -> "den".
pub fn fold_analyzer() -> TextAnalyzer {
    TextAnalyzer::builder(StripMarksTokenizer::default())
        .filter(RemoveLongFilter::limit(40))
        .filter(LowerCaser)
        .filter(AsciiFoldingFilter)
        .build()
}

/// Drops combining diacritics (U+0300..U+036F) before splitting, so NFD text (macOS filenames, some tag
/// writers) is not cut apart at each mark. Precomposed letters are left to `AsciiFoldingFilter`.
#[derive(Clone, Default)]
struct StripMarksTokenizer {
    buf: String,
    inner: SimpleTokenizer,
}

impl Tokenizer for StripMarksTokenizer {
    type TokenStream<'a> = <SimpleTokenizer as Tokenizer>::TokenStream<'a>;
    fn token_stream<'a>(&'a mut self, text: &'a str) -> Self::TokenStream<'a> {
        self.buf.clear();
        self.buf.extend(text.chars().filter(|c| !('\u{300}'..='\u{36F}').contains(c)));
        self.inner.token_stream(&self.buf)
    }
}

/// Query-side tokens through the exact index pipeline.
pub fn fold_tokens(analyzer: &mut TextAnalyzer, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut stream = analyzer.token_stream(text);
    stream.process(&mut |t: &Token| out.push(t.text.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_vietnamese_precomposed_and_nfd() {
        let mut a = fold_analyzer();
        assert_eq!(fold_tokens(&mut a, "Sơn Tùng M-TP"), ["son", "tung", "m", "tp"]);
        assert_eq!(fold_tokens(&mut a, "So\u{31B}n Tu\u{300}ng"), ["son", "tung"]);
        assert_eq!(fold_tokens(&mut a, "ĐEN Vâu – Bài Này Chill Phết"), ["den", "vau", "bai", "nay", "chill", "phet"]);
        assert_eq!(fold_tokens(&mut a, "Người Lạ Ơi"), ["nguoi", "la", "oi"]);
    }
}
