// SPDX-License-Identifier: MIT OR Apache-2.0
//! Look up a title on IMDb, then use only its ID to search OpenSubtitles via Stremio.
use super::{SearchError, get};
use serde_json::Value;
use std::time::Duration;
use url::Url;

pub(super) fn normalized(s: &str) -> String {
    s.replace('&', "and")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'á' | 'à' | 'ä' | 'â' | 'å' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' | 'ě' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' | 'č' => 'c',
            'š' => 's',
            'ž' => 'z',
            other => other,
        })
        .collect()
}

#[derive(serde::Deserialize)]
pub(super) struct Film {
    pub id: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(skip)]
    pub title: String,
}

// The app and the matcher share the same reviewed identities. A year is required:
// an alternate spelling must never turn a different remake into a collection hit.
pub(super) fn film(title: &str, year: u16) -> Option<&'static Film> {
    use std::{collections::HashMap, sync::LazyLock};
    type Index = (Vec<Film>, HashMap<(String, u16), usize>);
    static FILMS: LazyLock<Index> = LazyLock::new(|| {
        #[derive(serde::Deserialize)]
        struct Catalog {
            titles: HashMap<String, Film>,
        }
        let catalog: Catalog =
            serde_json::from_str(include_str!("films.json")).expect("bundled film identities");
        let mut index = HashMap::new();
        let mut films = vec![];
        for (key, mut movie) in catalog.titles {
            let Some((name, date)) = key.rsplit_once(' ') else {
                continue;
            };
            let Ok(year) = date.parse() else { continue };
            movie.title = name.to_owned();
            for alias in std::iter::once(&movie.title).chain(&movie.aliases) {
                index.insert((normalized(alias), year), films.len());
            }
            films.push(movie);
        }
        (films, index)
    });
    FILMS
        .1
        .get(&(normalized(title), year))
        .and_then(|i| FILMS.0.get(*i))
}

fn match_title<'a>(data: &'a Value, title: &str, year: Option<u16>, tv: bool) -> Option<&'a Value> {
    let key = normalized(title);
    if key.is_empty() {
        return None;
    }
    data["d"].as_array()?.iter().find(|m| {
        let kind = m["qid"].as_str().unwrap_or_default();
        let id = m["id"]
            .as_str()
            .and_then(|s| s.strip_prefix("tt"))
            .unwrap_or_default();
        (5..=12).contains(&id.len())
            && id.bytes().all(|b| b.is_ascii_digit())
            && (if tv {
                matches!(kind, "tvSeries" | "tvMiniSeries")
            } else {
                matches!(kind, "movie" | "tvMovie" | "short")
            })
            && year.is_none_or(|year| m["y"].as_u64() == Some(u64::from(year)))
            && ["l", "originalTitle"]
                .iter()
                .any(|k| m[*k].as_str().is_some_and(|s| normalized(s) == key))
    })
}

pub(super) fn valid_title(title: &str) -> bool {
    !title.is_empty()
        && title.len() <= 170
        && !title.contains(['|', '/', '\\', '?', '#'])
        && !title.chars().any(char::is_control)
        && !title.to_ascii_lowercase().starts_with("magnet:")
}

async fn suggestions(client: &reqwest::Client, title: &str) -> Result<Option<Value>, SearchError> {
    let q = title.trim().to_lowercase();
    let Some(first) = q
        .chars()
        .find(|c| c.is_alphanumeric())
        .filter(|_| valid_title(&q))
    else {
        return Ok(None);
    };
    let mut url = Url::parse("https://v3.sg.media-imdb.com/suggestion/")
        .map_err(|_| SearchError::BadResponse)?;
    url.path_segments_mut()
        .map_err(|()| SearchError::BadResponse)?
        .pop_if_empty()
        .push(&first.to_string())
        .push(&format!("{q}.json"));
    let data = get(client, url, "IMDb").await?;
    Ok(Some(data))
}

pub(super) async fn lookup(
    client: &reqwest::Client,
    title: &str,
    year: Option<u16>,
    tv: bool,
) -> Result<Option<Value>, SearchError> {
    let Some(data) = suggestions(client, title).await? else {
        return Ok(None);
    };
    Ok(match_title(&data, title, year, tv).cloned())
}

// A localized release can have an entirely different English name. Require
// both catalogs to put the same IMDb ID first, with the correct type and year.
// Subtitles keep their stricter, exact-title match.
pub(super) async fn discovery_match(
    client: &reqwest::Client,
    title: &str,
    year: Option<u16>,
    tv: bool,
) -> Result<Option<Value>, SearchError> {
    if !tv && let Some(movie) = year.and_then(|y| film(title, y)) {
        if let Ok(Some(data)) = suggestions(client, &movie.title).await
            && let Some(found) = data["d"]
                .as_array()
                .and_then(|v| v.iter().find(|m| m["id"] == movie.id))
        {
            return Ok(Some(found.clone()));
        }
        // Retain the verified identity even if IMDb suggestions omit an older film.
        return Ok(Some(
            serde_json::json!({"id": movie.id, "l":movie.title, "y":year, "qid":"movie"}),
        ));
    }
    let Some(data) = suggestions(client, title).await? else {
        return Ok(None);
    };
    if let Some(found) = match_title(&data, title, year, tv) {
        return Ok(Some(found.clone()));
    }
    let m = &data["d"][0];
    let Some(label) = m["l"].as_str() else {
        return Ok(None);
    };
    if (!tv && year.is_none())
        || (year.is_none() && data["d"].as_array().is_none_or(|v| v.len() != 1))
        || title.split_whitespace().count() < 2
        || match_title(&data, label, year, tv) != Some(m)
    {
        return Ok(None);
    }
    let kind = if tv { "series" } else { "movie" };
    let mut url = Url::parse(&format!("https://v3-cinemeta.strem.io/catalog/{kind}/top/"))
        .map_err(|_| SearchError::BadResponse)?;
    url.path_segments_mut()
        .map_err(|()| SearchError::BadResponse)?
        .pop_if_empty()
        .push(&format!("search={title}.json"));
    let matches = get(client, url, "Cinemeta").await?;
    let first = &matches["metas"][0];
    Ok((first["id"] == m["id"]
        && first["type"] == kind
        && first["releaseInfo"]
            .as_str()
            .is_some_and(|v| v.get(..4).and_then(|s| s.parse::<u64>().ok()) == m["y"].as_u64()))
    .then(|| m.clone()))
}

pub(super) fn poster_url(m: &Value) -> Option<Url> {
    let image = &m["i"];
    if image["height"].as_u64()? <= image["width"].as_u64()? {
        return None;
    }
    let key = image["imageUrl"]
        .as_str()?
        .strip_prefix("https://m.media-amazon.com/images/M/")?
        .strip_suffix("._V1_.jpg")?;
    if key.is_empty()
        || key.len() > 512
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"@_-".contains(&c))
    {
        return None;
    }
    Url::parse(&format!(
        "https://m.media-amazon.com/images/M/{key}._V1_QL85_UX640_.jpg"
    ))
    .ok()
}

pub(super) async fn image(
    client: &reqwest::Client,
    title: &str,
    year: Option<u16>,
    tv: bool,
) -> Option<Url> {
    poster_url(&discovery_match(client, title, year, tv).await.ok()??)
}

/// Only links from the subtitle service can become selectable; the UI receives an index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caption {
    url: Url,
    /// Language code from OpenSubtitles.
    pub language: String,
    /// Release name for choosing a version, never used as a path.
    pub name: String,
}

fn listed_caption(v: &Value) -> Option<Caption> {
    let url = Url::parse(v["url"].as_str()?).ok()?;
    let shard = url
        .host_str()?
        .strip_prefix("subs")?
        .strip_suffix(".strem.io")?;
    let id = url
        .path()
        .strip_prefix("/en/download/subencoding-stremio-utf8/src-api/file/")?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || shard.len() > 2
        || !shard.bytes().all(|b| b.is_ascii_digit())
        || !(1..=16).contains(&id.len())
        || !id.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let language = v["lang"].as_str()?;
    if language.len() != 3 || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let name = v["subtitleFileName"]
        .as_str()
        .unwrap_or("OpenSubtitles")
        .chars()
        .filter(|c| !c.is_control())
        .take(180)
        .collect();
    Some(Caption {
        url,
        language: language.to_owned(),
        name,
    })
}

/// Searches for a movie or an exact episode. Never send a source URL or filename.
///
/// # Errors
/// Returns an error for unavailable services or malformed responses.
pub async fn captions(
    client: &reqwest::Client,
    title: &str,
    year: Option<u16>,
    episode: Option<(u16, u16)>,
) -> Result<Vec<Caption>, SearchError> {
    let Some(m) = lookup(client, title, year, episode.is_some()).await? else {
        return Ok(Vec::new());
    };
    let id = m["id"].as_str().ok_or(SearchError::BadResponse)?;
    let path = match episode {
        Some((season, number)) => format!("series/{id}:{season}:{number}"),
        None => format!("movie/{id}"),
    };
    let url = Url::parse(&format!(
        "https://opensubtitles-v3.strem.io/subtitles/{path}.json"
    ))
    .map_err(|_| SearchError::BadResponse)?;
    let data = get(client, url, "OpenSubtitles").await?;
    Ok(data["subtitles"]
        .as_array()
        .ok_or(SearchError::BadResponse)?
        .iter()
        .filter_map(listed_caption)
        .take(200)
        .collect())
}

impl Caption {
    /// Fetch a selected UTF-8 subtitle, bounded even if no Content-Length is returned.
    ///
    /// # Errors
    /// Fails for unavailable or oversized tracks.
    pub async fn read(&self, client: &reqwest::Client, max: usize) -> Result<Vec<u8>, SearchError> {
        let unavailable = || {
            SearchError::Unavailable(
                "OpenSubtitles could not load this track. Try another version.".into(),
            )
        };
        let mut response = client
            .get(self.url.clone())
            .timeout(Duration::from_secs(18))
            .send()
            .await
            .map_err(|_| unavailable())?
            .error_for_status()
            .map_err(|_| unavailable())?;
        let mut out = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
            if out.len() + chunk.len() > max {
                return Err(SearchError::TooLarge);
            }
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn filters_lookalikes_and_matches_type_and_year() {
        let data = json!({"d":[
            {"id":"tt000001","l":"North Star","qid":"movie","y":2024},
            {"id":"tt000002","l":"North","qid":"tvSeries","y":2024},
            {"id":"tt000003","l":"North","qid":"movie","y":1998},
            {"id":"tt000004","l":"North","qid":"movie","y":2024}
        ]});
        assert_eq!(
            match_title(&data, "North", Some(2024), false).unwrap()["id"],
            "tt000004"
        );
        assert_eq!(
            match_title(&data, "north", None, true).unwrap()["id"],
            "tt000002"
        );
        assert!(match_title(&data, "North", Some(2023), false).is_none());
        assert!(!valid_title("magnet:?xt=example"));
    }
    #[test]
    fn accepts_only_fixed_art_and_subtitle_hosts() {
        let poster = |s| poster_url(&json!({"i":{"imageUrl":s,"height":900,"width":640}}));
        assert!(poster("https://m.media-amazon.com/images/M/abc@._V1_.jpg").is_some());
        assert!(poster("https://other.invalid/images/M/abc@._V1_.jpg").is_none());
        let link = |domain| {
            listed_caption(
                &json!({"lang":"eng","url":format!("https://{domain}/en/download/subencoding-stremio-utf8/src-api/file/123456")}),
            )
        };
        assert!(link("subs5.strem.io").is_some());
        assert!(link("subs5.strem.io.invalid").is_none());
        assert!(link("subs5.strem.io:8000").is_none());
    }
}
