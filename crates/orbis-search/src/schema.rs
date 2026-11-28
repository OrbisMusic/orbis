use tantivy::schema::{Field, STORED, STRING, Schema, TEXT};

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
    let mut b = Schema::builder();
    let doc_key = b.add_text_field("doc_key", STRING);
    let entity_kind = b.add_text_field("entity_kind", STRING | STORED);
    let entity_id = b.add_text_field("entity_id", STRING | STORED);
    let title = b.add_text_field("title", TEXT | STORED);
    let subtitle = b.add_text_field("subtitle", TEXT | STORED);
    let body = b.add_text_field("body", TEXT);
    (
        b.build(),
        SearchFields {
            doc_key,
            entity_kind,
            entity_id,
            title,
            subtitle,
            body,
        },
    )
}
