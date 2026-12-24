// SPDX-License-Identifier: MIT OR Apache-2.0
//! Combine incremental public-index results with optional additional providers.
use crate::settings::SettingsState;
use tokio::sync::watch;
use torrentplayer_search::{
    EmberglowProvider, IndexerStatus, Query, SearchError, SearchProgress, SearchProvider as _,
    SearchResponse, extra, rank::rank,
};
use torrentplayer_settings::{ExposeSecret as _, SearchSettings, SecretKey};

fn merge(parts: &[SearchResponse], query: &Query, options: &SearchSettings) -> SearchResponse {
    let mut combined = SearchResponse::default();
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for part in parts {
        combined.excluded_adult += part.excluded_adult;
        combined.dropped += part.dropped;
        combined.indexers.extend(part.indexers.iter().cloned());
        for item in &part.results {
            if !options.allow_adult && item.adult {
                continue;
            }
            if options.open_license_only && item.license.is_none() {
                continue;
            }
            let identity = item.info_hash.as_ref().unwrap_or(&item.key);
            if let Some(index) = seen.get(identity) {
                let previous = &mut combined.results[*index];
                let adult = previous.adult || item.adult;
                let mut names = previous.indexers.clone();
                for name in &item.indexers {
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
                if item.seeders > previous.seeders {
                    let key = previous.key.clone();
                    *previous = item.clone();
                    previous.key = key;
                }
                previous.indexers = names;
                previous.adult = adult;
            } else {
                seen.insert(identity.clone(), combined.results.len());
                combined.results.push(item.clone());
            }
        }
    }
    rank(&mut combined.results, query.as_str());
    combined
        .results
        .truncate(options.results_per_search as usize);
    combined
}

pub(crate) async fn jackett_key(
    settings: &SettingsState,
) -> Result<torrentplayer_settings::SecretString, SearchError> {
    let store = settings.secrets();
    tokio::task::spawn_blocking(move || store.get(SecretKey::JackettApiKey))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .ok_or_else(|| {
            SearchError::Unavailable("Set your Jackett API key in Settings → Search.".into())
        })
}

pub(crate) async fn search(
    provider: &EmberglowProvider,
    query: &Query,
    settings: &SettingsState,
    network: &torrentplayer_net::Network,
    mut report: impl FnMut(SearchProgress) + Send,
) -> Result<SearchResponse, SearchError> {
    let options = settings.search_options();
    let sources = &options.sources;
    if options.open_license_only && !sources.internet_archive {
        return Err(SearchError::InvalidQuery(
            "Enable Internet Archive in Search settings for open-license results.".into(),
        ));
    }
    let mut enabled = [
        sources.emberglow && !options.open_license_only,
        sources.internet_archive,
        sources.jackett && !options.open_license_only,
    ];
    if !enabled.iter().any(|v| *v) {
        return Err(SearchError::InvalidQuery(
            "Enable a source in Settings → Search.".into(),
        ));
    }
    let (updates, mut rx) = watch::channel(None);
    let mut notify = |p| {
        updates.send_replace(Some(p));
    };
    let public = provider.search_progressive(query, &mut notify);
    let archive = provider.archive(query);
    let local = async {
        if !network.status().traffic_allowed {
            return Err(SearchError::Unavailable(
                "Search is paused by network settings.".into(),
            ));
        }
        let key = jackett_key(settings).await?;
        extra::jackett(
            query,
            key.expose_secret(),
            options.allow_adult,
            crate::convert::sidecar().is_some(),
        )
        .await
    };
    tokio::pin!(public, archive, local);
    let mut parts: [SearchResponse; 3] = Default::default();
    let mut failures = vec![];
    let mut succeeded = false;
    let extra = u32::from(enabled[1]) + u32::from(enabled[2]);
    let mut total = u32::from(enabled[0]);
    let mut completed = 0;
    let mut finished_extra = 0;
    loop {
        let event = tokio::select! {
            r=&mut public,if enabled[0]=> Some((0,r)),
            r=&mut archive,if enabled[1]=>Some((1,r)),
            r=&mut local,if enabled[2]=>Some((2,r)),
            _=rx.changed(),if enabled[0]=>None,
        };
        if let Some((slot, result)) = event {
            enabled[slot] = false;
            if slot == 0 {
                completed = total;
            } else {
                finished_extra += 1;
            }
            match result {
                Ok(r) => {
                    succeeded = true;
                    parts[slot] = r;
                }
                Err(error) => {
                    let name = ["Emberglow", "Internet Archive", "Local Jackett"][slot];
                    parts[slot].indexers.push(IndexerStatus {
                        id: None,
                        name: name.into(),
                        results: 0,
                        error: Some(error.to_string()),
                    });
                    failures.push(error);
                }
            }
        } else if let Some(p) = rx.borrow_and_update().clone() {
            total = p.total.max(1);
            completed = p.completed.min(total);
            parts[0] = p.response;
        }
        let done = !enabled.iter().any(|v| *v);
        if done && !succeeded && parts.iter().all(|s| s.results.is_empty()) {
            return Err(failures.pop().unwrap_or(SearchError::BadResponse));
        }
        if options.allow_adult && !settings.access.unlocked() {
            return Ok(SearchResponse::default());
        }
        let response = merge(&parts, query, &options);
        report(SearchProgress {
            response: response.clone(),
            completed: completed + finished_extra,
            total: total + extra,
            done,
            cached: false,
        });
        if done {
            return Ok(response);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use torrentplayer_search::results::{Candidate, build_response};
    #[test]
    fn general_search_keeps_anime_but_excludes_explicit_categories() {
        let candidate = |category: &str, hash: char| Candidate {
            title: "[Anime] Example".into(),
            category: Some(category.into()),
            infohash: Some(hash.to_string().repeat(40)),
            ..Default::default()
        };
        let parts = [build_response(
            vec![candidate("TV/Anime", 'a'), candidate("Anime/Hentai", 'b')],
            vec![],
            true,
            false,
        )];
        let query = Query::parse("Example").unwrap();
        let safe = merge(&parts, &query, &SearchSettings::default());
        assert_eq!(safe.results.len(), 1);
        assert_eq!(safe.results[0].category.as_deref(), Some("TV/Anime"));
    }
    #[test]
    fn combined_results_keep_one_best_copy_and_honor_filters_before_limit() {
        let make = |name: &str, n: u32, hash: char, open: bool| Candidate {
            title: "Short film 1080p.mp4".into(),
            indexer: Some(name.into()),
            seeders: Some(n),
            infohash: Some(hash.to_string().repeat(40)),
            license: open.then(|| "CC0".into()),
            ..Default::default()
        };
        let parts = [
            build_response(vec![make("First", 1, 'a', false)], vec![], false, false),
            build_response(
                vec![make("Second", 20, 'a', false), make("Third", 2, 'b', true)],
                vec![],
                false,
                false,
            ),
        ];
        let q = Query::parse("Short").unwrap();
        let mut opts = SearchSettings {
            results_per_search: 1,
            ..Default::default()
        };
        let merged = merge(&parts, &q, &opts);
        assert_eq!(merged.results.len(), 1);
        assert_eq!(merged.results[0].indexers, ["First", "Second"]);
        assert_eq!(merged.results[0].seeders, Some(20));
        opts.open_license_only = true;
        assert_eq!(merge(&parts, &q, &opts).results[0].indexers, ["Third"]);
    }
}
