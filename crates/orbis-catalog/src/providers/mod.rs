//! Concurrent federated search dispatcher across open-licensed music catalogs.

pub mod archive;
mod archive_meta;
pub mod openverse;
pub mod wikimedia;

use crate::security::build_client;
use crate::types::{OnlineItem, OnlineSearchResult, OnlineSource, ProviderStatus, ReleaseTrack, SearchFilter};
use anyhow::Result;
use std::time::Duration;

const PROVIDER_TIMEOUT: Duration = Duration::from_secs(7);

/// Executes enabled zero-key open-licensed providers concurrently and ranks combined hits.
pub async fn search_all(query: &str, filter: SearchFilter, per_source_limit: usize) -> OnlineSearchResult {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return OnlineSearchResult::default();
    }
    let client = match build_client(PROVIDER_TIMEOUT) {
        Ok(c) => c,
        Err(e) => {
            return OnlineSearchResult {
                items: Vec::new(),
                statuses: vec![(OnlineSource::InternetArchive, ProviderStatus::Error(e.to_string()))],
            };
        }
    };

    let run_ia = filter.source.is_none() || filter.source == Some(OnlineSource::InternetArchive);
    let run_ov = (filter.source.is_none() || filter.source == Some(OnlineSource::Jamendo)) && !filter.lossless_only;
    let run_wm = filter.source.is_none() || filter.source == Some(OnlineSource::Wikimedia);

    let ia_fut = async {
        if !run_ia { return None; }
        Some(archive::search(&client, trimmed, filter.lossless_only, per_source_limit).await)
    };
    let ov_fut = async {
        if !run_ov { return None; }
        Some(openverse::search(&client, trimmed, per_source_limit).await)
    };
    let wm_fut = async {
        if !run_wm { return None; }
        Some(wikimedia::search(&client, trimmed, filter.lossless_only, per_source_limit).await)
    };

    let (ia_res, ov_res, wm_res) = tokio::join!(ia_fut, ov_fut, wm_fut);
    let mut items = Vec::new();
    let mut statuses = Vec::with_capacity(3);

    collect_outcome(OnlineSource::InternetArchive, ia_res, &mut items, &mut statuses);
    collect_outcome(OnlineSource::Jamendo, ov_res, &mut items, &mut statuses);
    collect_outcome(OnlineSource::Wikimedia, wm_res, &mut items, &mut statuses);

    rank_items(&mut items, trimmed);
    OnlineSearchResult { items, statuses }
}

/// Fetches the deduplicated lossless tracklist for an Internet Archive release identifier.
///
/// # Errors
/// Returns an error if the HTTP request fails or the metadata JSON is malformed.
pub async fn fetch_release_tracks(identifier: &str) -> Result<Vec<ReleaseTrack>> {
    let client = build_client(Duration::from_secs(10))?;
    archive::fetch_release_tracks(&client, identifier).await
}

fn collect_outcome(
    source: OnlineSource,
    outcome: Option<Result<Vec<OnlineItem>>>,
    items: &mut Vec<OnlineItem>,
    statuses: &mut Vec<(OnlineSource, ProviderStatus)>,
) {
    match outcome {
        None => statuses.push((source, ProviderStatus::Skipped)),
        Some(Ok(list)) => {
            statuses.push((source, ProviderStatus::Ok(list.len())));
            items.extend(list);
        }
        Some(Err(err)) => statuses.push((source, ProviderStatus::Error(err.to_string()))),
    }
}

/// Scores combined hits by query token relevance, lossless tier bonus, and artwork presence.
pub fn rank_items(items: &mut [OnlineItem], query: &str) {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect())
        .filter(|t: &String| !t.is_empty())
        .collect();
    items.sort_by(|a, b| score_item(b, &tokens).cmp(&score_item(a, &tokens)));
}

fn score_item(item: &OnlineItem, tokens: &[String]) -> i32 {
    let title_low = item.title.to_ascii_lowercase();
    let artist_low = item.artist.to_ascii_lowercase();
    let mut score = 0_i32;
    for tok in tokens {
        let in_title = title_low.contains(tok.as_str());
        let in_artist = artist_low.contains(tok.as_str());
        if in_title && in_artist {
            score += 36;
        } else if in_title {
            score += 30;
        } else if in_artist {
            score += 24;
        }
    }
    if item.format.is_lossless() { score += 26; }
    if item.cover_url.is_some() { score += 6; }
    if !item.is_release { score += 4; }
    score
}
