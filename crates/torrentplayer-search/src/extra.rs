// SPDX-License-Identifier: MIT OR Apache-2.0
//! Additional providers. No server-supplied download URLs from Jackett: they can contain
//! private tokens. Only portable magnets and info hashes leave this module.
pub mod catalog;
pub mod discovery;
pub mod ratings;
use crate::{
    IndexerStatus, Query, SearchError, SearchResponse,
    quality::kind_of_category_ids,
    results::{Candidate, MAX_RESPONSE_BYTES, build_response},
};
use serde_json::Value;
use std::time::Duration;
use url::Url;

async fn get(client: &reqwest::Client, url: Url, source: &str) -> Result<Value, SearchError> {
    let unavailable =
        || SearchError::Unavailable(format!("{source} did not respond. Check Search settings."));
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(18))
        .send()
        .await
        .map_err(|_| unavailable())?;
    if !response.status().is_success() {
        return Err(unavailable());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
        if chunk.len() + bytes.len() > MAX_RESPONSE_BYTES {
            return Err(SearchError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| SearchError::BadResponse)
}

/// Look up a poster only when requested. Only a clean title, type and year leave the app.
pub async fn poster(
    client: &reqwest::Client,
    title: &str,
    year: Option<u16>,
    tv: bool,
) -> Option<(&'static str, Vec<u8>)> {
    let title = title.trim();
    if !catalog::valid_title(title) {
        return None;
    }
    if let Some(url) = catalog::image(client, title, year, tv).await
        && let Some(data) = download_image(client, url).await
    {
        return Some(data);
    }
    if title.contains(':') {
        return None;
    }
    let kind = if tv { "TV series" } else { "film" };
    let mut names = Vec::new();
    if let Some(y) = year {
        names.push(format!("{title} ({y} {kind})"));
    }
    names.push(format!("{title} ({kind})"));
    names.push(title.to_string());
    let mut url = Url::parse("https://en.wikipedia.org/w/api.php").ok()?;
    url.query_pairs_mut().extend_pairs([
        ("action", "query"),
        ("titles", names.join("|").as_str()),
        ("prop", "pageimages"),
        ("piprop", "thumbnail"),
        ("pithumbsize", "640"),
        ("pilicense", "any"),
        ("redirects", "1"),
        ("format", "json"),
        ("formatversion", "2"),
    ]);
    let result = get(client, url, "Wikipedia").await.ok()?;
    let pages = result["query"]["pages"].as_array()?;
    let image = names.iter().find_map(|name| {
        pages.iter().find_map(|p| {
            let thumb = &p["thumbnail"];
            if !p["title"].as_str()?.eq_ignore_ascii_case(name)
                || thumb["height"].as_u64()? <= thumb["width"].as_u64()?
            {
                return None;
            }
            thumb["source"].as_str()
        })
    })?;
    let src = Url::parse(image).ok()?;
    if src.scheme() != "https"
        || src.host_str() != Some("upload.wikimedia.org")
        || src.port().is_some()
        || !src.username().is_empty()
        || src.password().is_some()
        || !src.path().starts_with("/wikipedia/")
    {
        return None;
    }
    download_image(client, src).await
}

async fn download_image(client: &reqwest::Client, src: Url) -> Option<(&'static str, Vec<u8>)> {
    let mut response = client
        .get(src)
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mut data = Vec::new();
    while let Some(bytes) = response.chunk().await.ok()? {
        if data.len() + bytes.len() > 1_300_000 {
            return None;
        }
        data.extend_from_slice(&bytes);
    }
    let mime = if data.starts_with(&[255, 216, 255]) {
        "jpeg"
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else {
        return None;
    };
    Some((mime, data))
}

/// Build a cover lookup client without redirects; the caller supplies the network policy.
pub fn poster_client() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent("DeepCut/0.4 (personal desktop media library)")
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(6))
}

fn response(name: &str, items: Vec<Candidate>, adult: bool, converts: bool) -> SearchResponse {
    let status = IndexerStatus {
        id: None,
        name: name.to_owned(),
        results: u32::try_from(items.len()).unwrap_or_default(),
        error: None,
    };
    build_response(items, vec![status], adult, converts)
}
fn license(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if !matches!(
        url.host_str()?,
        "creativecommons.org" | "www.creativecommons.org"
    ) {
        return None;
    }
    let parts: Vec<_> = url.path_segments()?.collect();
    let label = match parts.as_slice() {
        ["publicdomain", "zero", ..] => "CC0",
        ["publicdomain", "mark", ..] => "Public domain",
        ["licenses", "by", ..] => "CC BY",
        ["licenses", "by-sa", ..] => "CC BY-SA",
        _ => return None,
    };
    Some(label.into())
}
fn archive_item(doc: &Value) -> Option<Candidate> {
    let id = doc["identifier"].as_str()?;
    if id.is_empty()
        || id.len() > 128
        || id.starts_with('.')
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return None;
    }
    let kind = match doc["mediatype"].as_str()? {
        "movies" => "Movies",
        "audio" => "Audio",
        _ => return None,
    };
    Some(Candidate {
        title: doc["title"].as_str().unwrap_or(id).into(),
        indexer: Some("Internet Archive".into()),
        category: Some(kind.into()),
        download: Some(format!(
            "https://archive.org/download/{id}/{id}_archive.torrent"
        )),
        details: Some(format!("https://archive.org/details/{id}")),
        published: doc["publicdate"].as_str().map(String::from),
        license: doc["licenseurl"].as_str().and_then(license),
        ..Default::default()
    })
}

/// Search only records which list a BitTorrent download.
pub async fn archive(
    client: &reqwest::Client,
    query: &Query,
    limit: u32,
    adult: bool,
    converts: bool,
) -> Result<SearchResponse, SearchError> {
    let media = match query.categories() {
        [] => "mediatype:(movies OR audio)",
        [2000] => "mediatype:movies",
        [3000] => "mediatype:audio",
        _ => return Ok(response("Internet Archive", vec![], adult, converts)),
    };
    let words = query.as_str().replace(['\\', '"'], " ");
    let mut q = format!(
        "title:(\"{words}\") AND {media} AND format:\"Archive BitTorrent\" AND NOT access-restricted-item:true"
    );
    if !adult {
        q.push_str(" AND NOT subject:(adult OR pornography OR xxx)");
    }
    let mut url = Url::parse("https://archive.org/advancedsearch.php")
        .map_err(|_| SearchError::BadResponse)?;
    url.query_pairs_mut()
        .append_pair("q", &q)
        .append_pair("fl[]", "identifier,title,licenseurl,publicdate,mediatype")
        .append_pair("rows", &limit.to_string())
        .append_pair("output", "json");
    let json = get(client, url, "Internet Archive").await?;
    let docs = json["response"]["docs"]
        .as_array()
        .ok_or(SearchError::BadResponse)?;
    Ok(response(
        "Internet Archive",
        docs.iter().take(500).filter_map(archive_item).collect(),
        adult,
        converts,
    ))
}

fn jackett_item(doc: &Value) -> Option<Candidate> {
    let categories: Vec<u64> = doc["Category"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    let count = |key: &str| doc[key].as_u64().and_then(|n| u32::try_from(n).ok());
    Some(Candidate {
        title: doc["Title"].as_str()?.to_owned(),
        indexer: Some(format!(
            "Jackett · {}",
            doc["Tracker"].as_str().unwrap_or("Local")
        )),
        category: categories.first().map(ToString::to_string),
        category_kind: kind_of_category_ids(categories.iter().copied()),
        adult: categories.iter().any(|n| (6000..7000).contains(n)),
        magnet: doc["MagnetUri"]
            .as_str()
            .or_else(|| doc["Link"].as_str().filter(|s| s.starts_with("magnet:")))
            .map(String::from),
        infohash: doc["InfoHash"].as_str().map(String::from),
        size: doc["Size"].as_u64(),
        seeders: count("Seeders"),
        peers: count("Peers"),
        published: doc["PublishDate"].as_str().map(String::from),
        ..Default::default()
    })
}
/// Query an explicitly enabled loopback Jackett instance. Never proxy or follow redirects.
pub async fn jackett(
    query: &Query,
    key: &str,
    adult: bool,
    converts: bool,
) -> Result<SearchResponse, SearchError> {
    jackett_request(query.as_str(), query.categories(), key, adult, converts).await
}

/// Use Jackett's category feed without sending a keyword. Only public magnet links
/// and hashes are kept; the local API key stays on the loopback connection.
/// # Errors
/// Returns an error if Jackett is unavailable or the response is malformed.
pub async fn jackett_recent(
    tv: bool,
    key: &str,
    converts: bool,
) -> Result<SearchResponse, SearchError> {
    jackett_request("", &[if tv { 5000 } else { 2000 }], key, false, converts).await
}

async fn jackett_request(
    text: &str,
    categories: &[u32],
    key: &str,
    adult: bool,
    converts: bool,
) -> Result<SearchResponse, SearchError> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| SearchError::BadResponse)?;
    let mut url = Url::parse("http://127.0.0.1:9117/api/v2.0/indexers/all/results")
        .map_err(|_| SearchError::BadResponse)?;
    url.query_pairs_mut()
        .append_pair("apikey", key)
        .append_pair("query", text);
    for id in categories {
        url.query_pairs_mut()
            .append_pair("category[]", &id.to_string());
    }
    let json = get(&client, url, "Local Jackett").await?;
    let rows = json["Results"].as_array().ok_or(SearchError::BadResponse)?;
    Ok(response(
        "Local Jackett",
        rows.iter().take(3000).filter_map(jackett_item).collect(),
        adult,
        converts,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn constructs_only_archive_owned_links() {
        assert!(archive_item(&json!({"identifier":"../other","mediatype":"movies"})).is_none());
        let a=archive_item(&json!({"identifier":"sintel_HD","mediatype":"movies","licenseurl":"https://creativecommons.org/licenses/by/4.0/"})).unwrap();
        assert_eq!(
            a.download.as_deref(),
            Some("https://archive.org/download/sintel_HD/sintel_HD_archive.torrent")
        );
        assert_eq!(a.license.as_deref(), Some("CC BY"));
        assert!(license("https://creativecommons.org/licenses/by-nc/4.0/").is_none());
    }
    #[test]
    fn local_download_tokens_never_become_result_links() {
        let doc = json!({"Title":"Short","Category":[2000,6000],"InfoHash":"a".repeat(40),"Link":"http://127.0.0.1:9117/?apikey=private"});
        let a = jackett_item(&doc).unwrap();
        assert!(
            response("Local", vec![a.clone()], false, false)
                .results
                .is_empty()
        );
        let r = response("Local", vec![a], true, false);
        assert!(r.results[0].link.starts_with("magnet:"));
        assert!(!format!("{r:?}").contains("private"));
    }
}
