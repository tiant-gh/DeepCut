// SPDX-License-Identifier: MIT OR Apache-2.0
//! Discovery starts with validated torrent listings. Catalogs only enrich a listing.
use super::{SearchError, archive_item, catalog, download_image, get, response};
use crate::{ContentKind, EmberglowProvider, SearchResponse, SearchResult};
use chrono::{DateTime, Datelike as _, Utc};
use reqwest::Client;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use url::Url;

/// Emberglow has no browse endpoint: sample two common release tags and the current
/// year, through the same rate limiter as a normal search.
/// A partial result is useful even when an index times out.
///
/// # Errors
/// Returns an error if no search succeeded.
pub async fn public(provider: &EmberglowProvider, tv: bool) -> Result<SearchResponse, SearchError> {
    let year = Utc::now().year().to_string();
    let provider = provider.clone().limit(400);
    let category = if tv { 5000 } else { 2000 };
    let fetch = |query| {
        tokio::time::timeout(
            std::time::Duration::from_secs(14),
            provider.listings(query, category),
        )
    };
    let (a, b, c) = tokio::join!(
        fetch(&year),
        fetch("1080p"),
        fetch(if tv { "WEB-DL" } else { "2160p" })
    );
    let mut merged = SearchResponse::default();
    let mut success = false;
    for mut part in [a, b, c].into_iter().flatten().flatten() {
        if !part.results.is_empty() || part.indexers.iter().any(|i| i.error.is_none()) {
            success = true;
            merged.results.append(&mut part.results);
        }
    }
    if success {
        Ok(merged)
    } else {
        Err(SearchError::BadResponse)
    }
}

/// Newly indexed public records explicitly offering a torrent.
/// # Errors
/// Returns an error if the Archive is unreachable or its response is malformed.
pub async fn archive(
    client: &Client,
    tv: bool,
    open_only: bool,
    converts: bool,
) -> Result<SearchResponse, SearchError> {
    let collection = if tv { "classic_tv" } else { "feature_films" };
    let mut q = format!(
        "collection:{collection} AND mediatype:movies AND format:\"Archive BitTorrent\" AND NOT access-restricted-item:true AND NOT subject:(adult OR pornography OR xxx OR hentai)"
    );
    if open_only {
        q.push_str(" AND licenseurl:*");
    }
    let mut url = Url::parse("https://archive.org/advancedsearch.php")
        .map_err(|_| SearchError::BadResponse)?;
    url.query_pairs_mut()
        .append_pair("q", &q)
        .append_pair("fl[]", "identifier,title,licenseurl,publicdate,mediatype")
        .append_pair("sort[]", "publicdate desc")
        .append_pair("rows", "180")
        .append_pair("output", "json");
    let result = get(client, url, "Internet Archive").await?;
    let docs = result["response"]["docs"]
        .as_array()
        .ok_or(SearchError::BadResponse)?;
    let candidates = docs
        .iter()
        .take(180)
        .filter_map(archive_item)
        .filter(|c| !open_only || c.license.is_some())
        .map(|mut c| {
            if tv {
                c.category = Some("TV".into());
            }
            c
        })
        .collect();
    Ok(response("Internet Archive", candidates, false, converts))
}

/// Exclude future listings, dead or suspicious swarms, and non-video results.
/// The Archive does not report swarm health. Only a verified Archive listing can
/// be shown without a seed count. Publication time is not the movie's release year.
#[must_use]
pub fn newest(parts: Vec<SearchResponse>) -> Vec<SearchResult> {
    let now = Utc::now();
    let mut rows: Vec<_> = parts
        .into_iter()
        .flat_map(|p| p.results)
        .filter_map(|mut row| {
            let date = DateTime::parse_from_rfc3339(row.published.as_deref()?)
                .ok()?
                .to_utc();
            let archive = row
                .download
                .as_deref()
                .is_some_and(|url| url.starts_with("https://archive.org/download/"));
            if row.adult
                || row.suspicious
                || row.quality.kind != ContentKind::Video
                || row.health.as_deref() == Some("dead")
                || date > now
                || (!archive && (row.seeders.unwrap_or(0) == 0 || (now - date).num_days() > 30))
            {
                return None;
            }
            row.best_pick = false;
            Some((date, row))
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.seeders.cmp(&a.1.seeders)));
    let mut seen = HashSet::new();
    rows.into_iter()
        .map(|(_, row)| row)
        .filter(|row| seen.insert(row.key.clone()))
        .take(400)
        .collect()
}

/// Catalog result pages are for finding candidates, never evidence of availability.
#[derive(Debug, Serialize)]
pub struct CatalogPage {
    /// Catalog metadata without remote image URLs or download information.
    pub items: Vec<Details>,
    /// The service uses fixed windows of 50, including unavailable titles.
    pub more: bool,
}

fn candidate(m: &Value, tv: bool) -> Option<Details> {
    let id = m["id"].as_str()?;
    let digits = id.strip_prefix("tt")?;
    let title = m["name"].as_str()?.trim();
    let year = m["year"].as_str()?.get(..4)?.parse::<u16>().ok()?;
    let kind = if tv { "series" } else { "movie" };
    if !(5..=12).contains(&digits.len())
        || !digits.bytes().all(|c| c.is_ascii_digit())
        || m["type"] != kind
        || m["imdb_id"].as_str().is_some_and(|v| v != id)
        || !catalog::valid_title(title)
        || crate::results::is_adult(title)
        || i32::from(year) > Utc::now().year()
        || year < 1880
        || m["released"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .is_some_and(|d| d > Utc::now())
    {
        return None;
    }
    let mut info = Details {
        id: id.to_owned(),
        title: title.to_owned(),
        year: Some(year),
        kind: if tv { "tvSeries" } else { "movie" }.into(),
        ..Details::default()
    };
    enrich(&mut info, m, tv);
    info.episodes.clear();
    (!info.restricted).then_some(info)
}

/// Browse a fixed Cinemeta catalog, validating both the route and each title.
/// # Errors
/// Returns an error when the parameters or catalog response are invalid.
pub async fn page(
    client: &Client,
    tv: bool,
    genre: &str,
    year: Option<u16>,
    page: u32,
) -> Result<CatalogPage, SearchError> {
    if page > 2000
        || genre.len() > 32
        || !genre.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
        || year.is_some_and(|y| y < 1880 || i32::from(y) > Utc::now().year())
    {
        return Err(SearchError::BadResponse);
    }
    let kind = if tv { "series" } else { "movie" };
    let list = if year.is_some() { "year" } else { "top" };
    let filter = year.map_or_else(|| genre.to_owned(), |y| y.to_string());
    let mut args = vec![];
    if page > 0 {
        args.push(format!("skip={}", page * 50));
    }
    if !filter.is_empty() {
        args.push(format!("genre={filter}"));
    }
    let suffix = if args.is_empty() {
        String::new()
    } else {
        format!("/{}", args.join("&"))
    };
    let url = Url::parse(&format!(
        "https://cinemeta-catalogs.strem.io/{list}/catalog/{kind}/{list}{suffix}.json"
    ))
    .map_err(|_| SearchError::BadResponse)?;
    let data = get(client, url, "Cinemeta").await?;
    let rows = data["metas"].as_array().ok_or(SearchError::BadResponse)?;
    let items = rows
        .iter()
        .take(50)
        .filter_map(|m| candidate(m, tv))
        .collect();
    Ok(CatalogPage {
        items,
        more: !rows.is_empty() && page < 2000,
    })
}

/// Only title, type and premiere year can be sent to the public index.
#[derive(serde::Deserialize, Debug)]
pub struct Target {
    /// Display title.
    pub title: String,
    /// Original release year.
    pub year: u16,
    /// Restrict to the TV category.
    pub tv: bool,
}

fn words(text: &str) -> String {
    text.replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn matches_release(t: &Target, raw: &str) -> bool {
    // Ignore bracketed uploader tags, not arbitrary leading words. Compare the
    // entire title before a year or episode boundary, never a substring.
    let mut name = raw.trim();
    while let Some(rest) = name.strip_prefix('[').and_then(|s| s.split_once(']')) {
        if rest.0.len() > 48 {
            break;
        }
        name = rest
            .1
            .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '[');
    }
    let text = words(name);
    let parts: Vec<_> = text.split_whitespace().collect();
    let key = catalog::normalized(&t.title);
    let movie = (!t.tv).then(|| catalog::film(&t.title, t.year)).flatten();
    let episode = |s: &str| {
        s == "season"
            || s.strip_prefix('s').is_some_and(|tail| {
                let (season, ep) = tail.split_once('e').unwrap_or((tail, "0"));
                season.parse::<u16>().is_ok() && ep.parse::<u16>().is_ok()
            })
            || s.split_once('x')
                .is_some_and(|(s, e)| s.parse::<u16>().is_ok() && e.parse::<u16>().is_ok())
    };
    for i in 1..parts.len() {
        let is_year = parts[i].parse::<u16>() == Ok(t.year);
        if !(is_year || (t.tv && episode(parts[i]))) {
            continue;
        }
        if t.tv && is_year && !parts.get(i + 1).is_some_and(|v| episode(v)) {
            continue;
        }
        if !t.tv && parts.get(i + 1).is_some_and(|v| episode(v)) {
            continue;
        }
        let prefix = catalog::normalized(&parts[..i].concat());
        if prefix == key
            || movie.is_some_and(|m| {
                std::iter::once(&m.title)
                    .chain(&m.aliases)
                    .any(|alias| catalog::normalized(alias) == prefix)
            })
        {
            return true;
        }
    }
    false
}

fn queries(t: &Target) -> Vec<String> {
    let clean = |s: &str| words(&s.replace(['’', '\''], "").replace('&', " and "));
    let title = clean(&t.title);
    if t.tv {
        return vec![title];
    }
    let primary = format!("{title} {}", t.year);
    let alternate = catalog::film(&t.title, t.year)
        .and_then(|film| {
            std::iter::once(&film.title)
                .chain(&film.aliases)
                .map(|s| clean(s))
                .find(|s| s != &title)
        })
        .map(|name| format!("{name} {}", t.year))
        .unwrap_or(title);
    vec![primary, alternate]
}

/// Check a small batch against public listings, preserving input order.
/// # Errors
/// Invalid requests and failed searches are distinct from genuine empty results.
pub async fn available(
    provider: &EmberglowProvider,
    targets: Vec<Target>,
) -> Result<Vec<Vec<SearchResult>>, SearchError> {
    use futures_util::{StreamExt, stream};
    if targets.is_empty()
        || targets.len() > 6
        || targets.iter().any(|t| {
            !catalog::valid_title(&t.title)
                || crate::results::is_adult(&t.title)
                || words(&t.title).is_empty()
                || t.year < 1880
                || i32::from(t.year) > Utc::now().year()
        })
    {
        return Err(SearchError::BadResponse);
    }
    let provider = provider.clone().limit(60);
    let results = stream::iter(targets.into_iter().map(|t| {
        let provider = &provider;
        async move {
            let mut rows = vec![];
            let mut answered = false;
            for query in queries(&t) {
                let Ok(Ok(found)) = tokio::time::timeout(
                    std::time::Duration::from_secs(14),
                    provider.listings(&query, if t.tv { 5000 } else { 2000 }),
                )
                .await
                else {
                    break;
                };
                if found.results.is_empty()
                    && !found.indexers.is_empty()
                    && found.indexers.iter().all(|i| i.error.is_some())
                {
                    break;
                }
                answered = true;
                rows.extend(found.results.into_iter().filter(|r| {
                    r.quality.kind == ContentKind::Video
                        && !r.suspicious
                        && !r.adult
                        && r.health.as_deref() != Some("dead")
                        && r.seeders.unwrap_or(0) > 0
                        && r.published.as_deref().is_none_or(|s| {
                            DateTime::parse_from_rfc3339(s).is_ok_and(|d| d <= Utc::now())
                        })
                        && matches_release(&t, &r.title)
                }));
                if !rows.is_empty() {
                    break;
                }
            }
            if !answered {
                return None;
            }
            rows.sort_by_key(|r| std::cmp::Reverse(r.seeders));
            rows.truncate(if t.tv { 30 } else { 12 });
            Some(rows)
        }
    }))
    .buffered(3)
    .collect::<Vec<_>>()
    .await;
    if results.iter().all(Option::is_none) {
        return Err(SearchError::BadResponse);
    }
    Ok(results.into_iter().map(Option::unwrap_or_default).collect())
}

/// Matched IMDb identity and optional display metadata.
#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    /// IMDb title ID, never a download address.
    pub id: String,
    /// IMDb display name.
    pub title: String,
    /// Premiere year rather than torrent publication time.
    pub year: Option<u16>,
    /// IMDb's media type.
    pub kind: String,
    /// Genres for this exact IMDb ID.
    pub genres: Vec<String>,
    /// Production countries; include all co-productions.
    pub countries: Vec<String>,
    /// IMDb score, when published.
    pub rating: Option<f64>,
    /// Synopsis.
    pub description: String,
    /// Names of principal cast members.
    pub cast: String,
    /// Film or episode runtime.
    pub runtime: String,
    /// Episode guide by season and episode code. Empty names still represent real episodes.
    pub episodes: std::collections::BTreeMap<String, String>,
    /// Suppress a listing classified as adult by the catalog.
    pub restricted: bool,
}

fn clean(v: &Value, limit: usize) -> String {
    v.as_str()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

fn enrich(details: &mut Details, m: &Value, tv: bool) {
    if m["id"] != details.id
        || m["type"] != if tv { "series" } else { "movie" }
        || m["imdb_id"].as_str().is_some_and(|id| id != details.id)
    {
        return;
    }
    let genres = m["genres"].as_array().or_else(|| m["genre"].as_array());
    details.restricted = m["adult"] == true
        || m["isAdult"] == true
        || genres
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(crate::results::is_adult);
    if details.restricted {
        return;
    }
    details.genres = genres
        .into_iter()
        .flatten()
        .map(|v| clean(v, 32))
        .filter(|s| !s.is_empty())
        .take(6)
        .collect();
    details.countries = clean(&m["country"], 260)
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    details.rating = m["imdbRating"]
        .as_f64()
        .or_else(|| m["imdbRating"].as_str()?.parse().ok())
        .filter(|v| (1.0..=10.0).contains(v));
    details.description = clean(&m["description"], 550);
    let runtime = clean(&m["runtime"], 24);
    if runtime
        .split_whitespace()
        .next()
        .is_some_and(|n| n.parse::<u16>().is_ok_and(|v| v > 0))
    {
        details.runtime = runtime;
    }
    if tv {
        // The response is already byte-limited. Keep every valid episode, including
        // specials and unnamed entries: source availability is checked separately.
        for v in m["videos"].as_array().into_iter().flatten() {
            let (Some(season), Some(number)) = (v["season"].as_u64(), v["episode"].as_u64()) else {
                continue;
            };
            if season > 999
                || number > 9999
                || v["id"] != format!("{}:{season}:{number}", details.id)
            {
                continue;
            }
            let name = details
                .episodes
                .entry(format!("S{season:02}E{number:02}"))
                .or_default();
            let title = clean(v.get("title").unwrap_or(&v["name"]), 100);
            if name.is_empty() && title != format!("Episode {number}") {
                *name = title;
            }
        }
    }
    let cast = m["cast"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| clean(v, 70))
        .filter(|s| !s.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join(", ");
    if !cast.is_empty() {
        details.cast = cast;
    }
}

type Image = (&'static str, Vec<u8>);

/// Match title, kind and optional year first. Never submit a listing URL, tracker,
/// magnet, or filename to Cinemeta. Only request artwork if enabled.
/// # Errors
/// IMDb is unreachable. Missing fields and artwork do not prevent browsing.
pub async fn details(
    client: &Client,
    title: &str,
    year: Option<u16>,
    tv: bool,
    art: bool,
) -> Result<Option<(Details, Option<Image>)>, SearchError> {
    let mut matched = catalog::discovery_match(client, title, year, tv).await?;
    if matched.is_none()
        && !tv
        && year.is_some()
        && let Some(short) = title
            .get(..title.len().saturating_sub(6))
            .filter(|s| s.len() >= 8 && title[s.len()..].eq_ignore_ascii_case(" movie"))
    {
        // Uploaders sometimes append "Movie" before the year. Exact titles win.
        matched = catalog::lookup(client, short, year, false).await?;
    }
    let Some(m) = matched else {
        return Ok(None);
    };
    let id = m["id"].as_str().ok_or(SearchError::BadResponse)?;
    let kind = if tv { "series" } else { "movie" };
    let url = Url::parse(&format!(
        "https://v3-cinemeta.strem.io/meta/{kind}/{id}.json"
    ))
    .map_err(|_| SearchError::BadResponse)?;
    let mut details = Details {
        id: id.to_owned(),
        title: clean(&m["l"], 160),
        kind: clean(&m["qid"], 32),
        year: m["y"].as_u64().and_then(|y| u16::try_from(y).ok()),
        cast: clean(&m["s"], 180),
        ..Details::default()
    };
    let poster = async {
        if !art {
            return None;
        }
        download_image(client, catalog::poster_url(&m)?).await
    };
    // Cinemeta moves uncached titles to its live service. Keep the client
    // redirect-free: reconstruct the destination from the verified ID only.
    let meta = async {
        if let Ok(data) = get(client, url, "Cinemeta").await {
            return Ok(data);
        }
        let live = Url::parse(&format!(
            "https://cinemeta-live.strem.io/meta/{kind}/{id}.json"
        ))
        .map_err(|_| SearchError::BadResponse)?;
        get(client, live, "Cinemeta").await
    };
    let (meta, poster) = tokio::join!(meta, poster);
    if let Ok(data) = meta {
        enrich(&mut details, &data["meta"], tv);
    }
    if details.restricted {
        return Ok(Some((
            Details {
                restricted: true,
                ..Details::default()
            },
            None,
        )));
    }
    let poster = if art && poster.is_none() {
        // Build the fallback URL only from the validated IMDb ID.
        let url = Url::parse(&format!(
            "https://images.metahub.space/poster/small/{id}/img"
        ))
        .map_err(|_| SearchError::BadResponse)?;
        download_image(client, url).await
    } else {
        poster
    };
    Ok(Some((details, poster)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::{Candidate, build_response};
    use serde_json::json;
    #[test]
    fn catalog_rejects_mismatches_and_keeps_coproductions() {
        let mut m = json!({"id":"tt1345678","type":"series","name":"Signal","country":"United States, Japan","genre":["Drama"],"year":"2021–2023","imdbRating":"8.1"});
        let info = candidate(&m, true).unwrap();
        assert_eq!(info.countries, ["United States", "Japan"]);
        assert_eq!(info.year, Some(2021));
        assert_eq!(info.genres, ["Drama"]);
        assert!(candidate(&m, false).is_none());
        m["imdb_id"] = json!("tt2222222");
        assert!(candidate(&m, true).is_none());
        m["imdb_id"] = json!("tt1345678");
        m["adult"] = json!(true);
        assert!(candidate(&m, true).is_none());
    }

    #[test]
    fn collection_matches_require_the_right_release() {
        let mut t = Target {
            title: "Signal".into(),
            year: 2021,
            tv: false,
        };
        assert!(matches_release(&t, "Signal (2021) 1080p"));
        assert!(!matches_release(&t, "Signal.1998.1080p"));
        assert!(!matches_release(&t, "Signal.Lost.2021.1080p"));
        t.tv = true;
        assert!(matches_release(&t, "Signal.S02E08.720p"));
        assert!(matches_release(&t, "Signal.2021.S01.Complete"));
        assert!(!matches_release(&t, "Signal.2016.S01E02"));
        assert!(!matches_release(&t, "Signal.2021.1080p"));
    }

    #[test]
    fn collection_identities_and_aliases_are_year_specific() {
        let movies: Value = serde_json::from_str(include_str!("films.json")).unwrap();
        for entries in movies["shelves"].as_object().unwrap().values() {
            for entry in entries.as_array().unwrap() {
                let (title, year) = entry.as_str().unwrap().rsplit_once(' ').unwrap();
                let year: u16 = year.parse().unwrap();
                let movie = catalog::film(title, year).unwrap();
                assert!(catalog::valid_title(title), "{title}");
                assert_eq!(movie.title, title);
                for alias in &movie.aliases {
                    assert_eq!(catalog::film(alias, year).unwrap().id, movie.id);
                }
            }
        }
        let t = Target {
            title: "Parasite".into(),
            year: 2019,
            tv: false,
        };
        assert!(matches_release(&t, "[Team] 기생충.2019.1080p"));
        assert!(!matches_release(&t, "Parasite.2.2019.1080p"));
        assert!(!matches_release(&t, "Parasite.2019.S01E02"));
        assert!(!matches_release(&t, "기생충.2020.1080p"));
        let t = Target {
            title: "The Avengers".into(),
            year: 2012,
            tv: false,
        };
        assert!(matches_release(&t, "Marvel’s.The.Avengers.(2012).UHD"));
        assert!(!matches_release(&t, "Avengers.Endgame.2012"));
    }

    #[test]
    fn listings_follow_upload_time_and_require_viable_sources() {
        let now = Utc::now();
        let row = |key: char, minutes: i64, seeders: u32| Candidate {
            infohash: Some(key.to_string().repeat(40)),
            title: "Example.1997.1080p.mkv".into(),
            published: Some((now - chrono::Duration::minutes(minutes)).to_rfc3339()),
            category: Some("Movies".into()),
            seeders: Some(seeders),
            ..Candidate::default()
        };
        let mut suspect = row('e', 4, 33);
        suspect.suspicious = true;
        let mut adult = row('f', 3, 22);
        adult.adult = true;
        let mut dead = row('0', 1, 5);
        dead.health = Some("dead".into());
        let mut unknown = row('1', 1, 5);
        unknown.seeders = None;
        let mut archive=archive_item(&json!({"identifier":"film","title":"Short","mediatype":"movies","publicdate":"2005-01-01T00:00:00Z"})).unwrap();
        archive.category = Some("Movies".into());
        let rows = newest(vec![
            build_response(
                vec![
                    row('a', 100, 12),
                    row('b', 20, 3),
                    row('c', -5, 100),
                    row('d', 1, 0),
                    suspect,
                    adult,
                    dead,
                    unknown,
                    archive,
                ],
                vec![],
                true,
                false,
            ),
            build_response(vec![row('a', 120, 5)], vec![], false, false),
        ]);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].seeders, Some(3));
        assert_eq!(rows[1].seeders, Some(12));
        assert!(rows[2].link.starts_with("https://archive.org/"));
    }

    #[test]
    fn guide_keeps_early_seasons_specials_and_unnamed_episodes() {
        let mut details = Details {
            id: "tt1234567".into(),
            ..Details::default()
        };
        let mut videos = vec![
            json!({"id":"tt1234567:0:1","season":0,"episode":1,"title":"Special"}),
            json!({"id":"tt1234567:1:1","season":1,"episode":1,"title":"Episode 1"}),
            json!({"id":"tt1234567:1:2","season":1,"episode":2}),
            json!({"id":"tt1234567:1:3","season":1,"episode":3,"title":"An episode"}),
            json!({"id":"tt1234567:1:3","season":1,"episode":3,"title":""}),
        ];
        for episode in 1..=501 {
            videos
                .push(json!({"id":format!("tt1234567:2:{episode}"),"season":2,"episode":episode}));
        }
        enrich(
            &mut details,
            &json!({"type":"series","id":"tt1234567","videos":videos}),
            true,
        );
        assert_eq!(details.episodes.len(), 505);
        assert_eq!(details.episodes["S00E01"], "Special");
        assert_eq!(details.episodes["S01E01"], "");
        assert_eq!(details.episodes["S01E03"], "An episode");
        assert!(details.episodes.contains_key("S02E501"));
    }

    #[test]
    fn no_metadata_from_lookalikes_mismatched_types_or_bad_scores() {
        let mut details = Details {
            id: "tt1234567".into(),
            ..Details::default()
        };
        let mut data = json!({"meta":{"id":"tt1234568","type":"movie","imdbRating":"7.1","genres":["Action","Comedy"]}});
        enrich(&mut details, &data["meta"], false);
        assert!(details.rating.is_none());
        data["meta"]["id"] = json!("tt1234567");
        enrich(&mut details, &data["meta"], true);
        assert!(details.genres.is_empty());
        enrich(&mut details, &data["meta"], false);
        assert_eq!(details.rating, Some(7.1));
        assert_eq!(details.genres, ["Action", "Comedy"]);
        data["meta"]["imdbRating"] = json!("11");
        enrich(&mut details, &data["meta"], false);
        assert!(details.rating.is_none());
        let show = json!({"meta":{"type":"series","id":"tt1234567","runtime":"16S min","videos":[
            {"id":"tt1234567:2:9","season":2,"episode":9,"title":"Finale"},
            {"id":"tt1111111:2:8","season":2,"episode":8,"title":"Wrong series"}
        ]}});
        enrich(&mut details, &show["meta"], true);
        assert_eq!(details.episodes.len(), 1);
        assert_eq!(details.episodes["S02E09"], "Finale");
        assert!(details.runtime.is_empty());
        data["meta"]["genres"] = json!(["Adult"]);
        enrich(&mut details, &data["meta"], false);
        assert!(details.restricted);
    }
}
