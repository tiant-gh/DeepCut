// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cross-reference IMDb IDs in small batches. Only request public, fixed-host
//! score data; titles, search terms and download links are never submitted.
use super::{SearchError, get};
use futures_util::{StreamExt, stream};
use reqwest::Client;
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use url::Url;

/// Published scores, never treating missing ratings as zero.
#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Scores {
    /// A24 credited as producer or distributor.
    pub a24: bool,
    /// Unambiguous subject ID, even if a rating is not yet published.
    pub douban_id: Option<String>,
    /// Douban score out of ten.
    pub douban: Option<f64>,
    /// Some series link to a specific season on Douban.
    pub season: Option<u16>,
    /// Rotten Tomatoes critics' score, as a percentage.
    pub tomatoes: Option<u8>,
}

fn valid(id: &str) -> bool {
    id.strip_prefix("tt")
        .is_some_and(|s| (5..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
}

fn subject(data: &Value, id: &str) -> Option<(f64, Option<u16>)> {
    let item = &data["subject"];
    if item["id"] != id || data["r"] != 0 {
        return None;
    }
    let rating = item["rate"]
        .as_str()?
        .parse::<f64>()
        .ok()
        .filter(|v| (1.0..=10.0).contains(v))?;
    let name = item["title"].as_str().unwrap_or_default();
    let season = name.rsplit_once("Season ").and_then(|(_, suffix)| {
        suffix
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    });
    // Don't mix a season-specific Douban rating with a whole-series score.
    if season.is_none() && name.contains('第') && name.contains('季') {
        return None;
    }
    Some((rating, season))
}

fn critics(html: &str) -> Option<u8> {
    let section = html
        .split_once("id=\"media-scorecard-json\"")?
        .1
        .split_once('>')?
        .1
        .split_once("</script>")?
        .0;
    let card: Value = serde_json::from_str(section).ok()?;
    let score = &card["criticsScore"];
    if score["reviewCount"].as_u64()? == 0 || !score["title"].as_str()?.ends_with("Tomatometer") {
        return None;
    }
    score["scorePercent"]
        .as_str()?
        .strip_suffix('%')?
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= 100)
}

async fn tomatoes(client: &Client, slug: &str) -> Option<u8> {
    let (kind, name) = slug.split_once('/')?;
    if !matches!(kind, "m" | "tv")
        || name.is_empty()
        || name.len() > 190
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return None;
    }
    let mut res = client
        .get(format!("https://www.rottentomatoes.com/{slug}"))
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 1_500_000 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    critics(std::str::from_utf8(&bytes).ok()?)
}

fn valid_subject(id: &str) -> bool {
    (4..=12).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

async fn douban(client: &Client, id: &str) -> Option<(f64, Option<u16>)> {
    if !valid_subject(id) {
        return None;
    }
    let url = Url::parse(&format!(
        "https://movie.douban.com/j/subject_abstract?subject_id={id}"
    ))
    .ok()?;
    let data = tokio::time::timeout(Duration::from_secs(6), get(client, url, "Douban"))
        .await
        .ok()?
        .ok()?;
    subject(&data, id)
}

/// Find each title by exact IMDb ID, skipping ambiguous mappings.
/// # Errors
/// Returns an error for invalid inputs or unavailable cross-references.
pub async fn lookup(
    client: &Client,
    ids: &[String],
) -> Result<BTreeMap<String, Scores>, SearchError> {
    if ids.is_empty() || ids.len() > 12 || !ids.iter().all(|id| valid(id)) {
        return Err(SearchError::BadResponse);
    }
    let values = ids
        .iter()
        .map(|id| format!("\"{id}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let query = format!(
        "SELECT DISTINCT ?imdb ?douban ?rt ?studio WHERE {{ VALUES ?imdb {{ {values} }} ?item wdt:P345 ?imdb . OPTIONAL {{?item wdt:P4529 ?douban}} OPTIONAL {{?item wdt:P1258 ?rt}} OPTIONAL {{?item (wdt:P272|wdt:P750) wd:Q16248298 . BIND(\"1\" AS ?studio)}} }} LIMIT 64"
    );
    let mut url =
        Url::parse("https://query.wikidata.org/sparql").map_err(|_| SearchError::BadResponse)?;
    url.query_pairs_mut()
        .append_pair("format", "json")
        .append_pair("query", &query);
    let result = get(client, url, "Wikidata").await?;
    let bindings = result["results"]["bindings"]
        .as_array()
        .ok_or(SearchError::BadResponse)?;
    let requests = ids
        .iter()
        .map(|id| {
            let unique = |key: &str| {
                let mut fields = bindings
                    .iter()
                    .filter(|b| b["imdb"]["value"] == *id)
                    .filter_map(|b| b[key]["value"].as_str());
                let first = fields.next()?;
                fields.all(|s| s == first).then_some(first)
            };
            let a24 = unique("studio").is_some();
            let db = unique("douban").unwrap_or_default();
            let rt = unique("rt").unwrap_or_default();
            async move {
                let (score, tomatoes) = tokio::join!(douban(client, db), tomatoes(client, rt));
                (
                    id.clone(),
                    Scores {
                        a24,
                        douban_id: valid_subject(db).then(|| db.to_owned()),
                        douban: score.map(|s| s.0),
                        season: score.and_then(|s| s.1),
                        tomatoes,
                    },
                )
            }
        })
        .collect::<Vec<_>>();
    Ok(stream::iter(requests).buffer_unordered(3).collect().await)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_identity_and_denominator() {
        assert!(!valid("tt0123456\" }"));
        let mut item = serde_json::json!({"r":0,"subject":{"id":"123456","title":"Test Season 1 (2020)","rate":"8.9"}});
        assert_eq!(subject(&item, "123456"), Some((8.9, Some(1))));
        assert_eq!(subject(&item, "123457"), None);
        item["subject"]["rate"] = serde_json::json!("0");
        assert_eq!(subject(&item, "123456"), None);
        let html = r#"<script id="media-scorecard-json">{"audienceScore":{"scorePercent":"97%"},"criticsScore":{"title":"Avg. Tomatometer","scorePercent":"0%","reviewCount":10}}</script>"#;
        assert_eq!(critics(html), Some(0));
        assert_eq!(critics(&html.replace("0%", "120%")), None);
        assert_eq!(critics(&html.replace("criticsScore", "missing")), None);
    }
}
