pub use crate::genre_data::{GENRE_ENCYCLOPEDIA, GenreMeta};
pub use orbis_types::catalog_keys::resolve_track_genre;

pub fn lookup_genre_meta(name: &str) -> Option<&'static GenreMeta> {
    GENRE_ENCYCLOPEDIA.iter().find(|g| g.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encyclopedia_lookup() {
        assert_eq!(GENRE_ENCYCLOPEDIA.len(), 27);
        assert!(lookup_genre_meta("Indie / Alternative").is_some());
        assert!(lookup_genre_meta("Children's").is_some());
    }
}
