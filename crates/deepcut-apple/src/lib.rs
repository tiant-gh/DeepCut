// SPDX-License-Identifier: MIT OR Apache-2.0
//! On-device search and foreground playback. Only DeepCut Personal links this archive.
#![allow(
    unsafe_code,
    reason = "The C ABI is confined to the two documented Swift entry points."
)]

use std::{
    ffi::{CStr, CString, c_char},
    path::PathBuf,
    sync::OnceLock,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{runtime::Runtime, sync::Mutex, time::timeout};
use torrentplayer_search::{EmberglowProvider, Query, SearchProvider as _};
use torrentplayer_stream::{ServerConfig, StreamServer};
use torrentplayer_torrent::{
    Playback, StreamEngine, StreamEngineConfig, TorrentSource, UploadMode,
};

static RUNTIME: OnceLock<std::io::Result<Runtime>> = OnceLock::new();
static SESSION: Mutex<Option<Session>> = Mutex::const_new(None);
static SEARCH: tokio::sync::OnceCell<EmberglowProvider> = tokio::sync::OnceCell::const_new();

struct Session {
    engine: StreamEngine,
    server: StreamServer,
    id: usize,
    playback: Option<Playback>,
    published: Option<u64>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Request {
    Search {
        text: String,
    },
    Open {
        root: PathBuf,
        link: Option<String>,
        torrent: Option<String>,
    },
    Play {
        index: usize,
    },
    Stop,
}

async fn execute(request: Request) -> Result<Value> {
    if let Request::Search { text } = request {
        let provider = SEARCH
            .get_or_try_init(|| async { EmberglowProvider::new() })
            .await?;
        let query = Query::parse(&text)?.with_categories(&[2000, 5000])?;
        let reply = timeout(Duration::from_secs(35), provider.search(&query)).await??;
        let results: Vec<_> = reply
            .results
            .into_iter()
            .filter(|r| !r.adult)
            .take(80)
            .map(|r| json!({"title":r.title,"subtitle":r.reason,"link":r.link}))
            .collect();
        return Ok(json!({"results":results}));
    }
    let mut slot = SESSION.lock().await;
    if let Request::Play { index } = request {
        let session = slot.as_mut().context("No active torrent")?;
        let info = session.engine.info(session.id)?;
        ensure!(
            info.files
                .iter()
                .any(|f| f.index == index && playable(&f.path)),
            "Unsupported video"
        );
        if let Some(id) = session.published.take() {
            session.server.unpublish(id);
        }
        session
            .engine
            .set_upload_mode(session.id, UploadMode::WhileDownloading)?;
        let source = session.engine.media_source(session.id, index).await?;
        session.playback = Some(
            session
                .engine
                .start_playback(session.id, index, Default::default())
                .await?,
        );
        let stream = session.server.publish(source);
        session.published = Some(stream.id);
        return Ok(json!({"url":stream.url}));
    }
    if let Some(prior) = slot.take() {
        drop(prior.server);
        prior.engine.shutdown().await;
    }
    let Request::Open {
        root,
        link,
        torrent,
    } = request
    else {
        return Ok(json!({}));
    };
    ensure!(root.is_absolute(), "Missing application cache");
    let source = if let Some(data) = torrent {
        TorrentSource::from_file_bytes(STANDARD.decode(data)?)?
    } else {
        TorrentSource::parse_link(link.as_deref().unwrap_or_default())?
    };
    let mut config = StreamEngineConfig::new(root);
    config.peer_limit = 16;
    let server = StreamServer::start(ServerConfig::default()).await?;
    let engine = StreamEngine::start(config)
        .await?
        .with_queue_managed_sharing();
    let result = timeout(Duration::from_secs(60), engine.add(source)).await;
    let Ok(Ok(info)) = result else {
        engine.shutdown().await;
        anyhow::bail!("Metadata unavailable")
    };
    let files: Vec<_> = info
        .files
        .iter()
        .filter(|f| playable(&f.path) && f.len > 0)
        .map(|f| json!({"index":f.index,"name":f.path,"bytes":f.len}))
        .collect();
    if files.is_empty() {
        engine.shutdown().await;
        anyhow::bail!("No compatible video")
    }
    *slot = Some(Session {
        engine,
        server,
        id: info.id,
        playback: None,
        published: None,
    });
    Ok(json!({"files":files,"hash":info.info_hash}))
}

fn playable(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "m4v" | "mov"))
}

/// Synchronously execute JSON on Swift's dedicated engine queue. Null means failure.
///
/// # Safety
/// The input must be a valid NUL-terminated string, alive for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn deepcut_call(input: *const c_char) -> *mut c_char {
    std::panic::catch_unwind(|| -> Option<*mut c_char> {
        if input.is_null() {
            return None;
        }
        // SAFETY: the Swift caller holds the buffer in withCString through the entire call.
        let bytes = unsafe { CStr::from_ptr(input) }.to_bytes();
        let request = serde_json::from_slice(bytes).ok()?;
        let runtime = RUNTIME.get_or_init(Runtime::new).as_ref().ok()?;
        let response = runtime.block_on(execute(request)).ok()?;
        Some(CString::new(response.to_string()).ok()?.into_raw())
    })
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

/// Release a non-null response returned by deepcut_call.
///
/// # Safety
/// The caller must pass an unmodified, previously unfreed return value exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn deepcut_free(output: *mut c_char) {
    if !output.is_null() {
        // SAFETY: matches CString::into_raw above; ownership passes back to Rust.
        drop(unsafe { CString::from_raw(output) });
    }
}
