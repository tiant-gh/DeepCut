// SPDX-License-Identifier: MIT OR Apache-2.0
//! Completed, managed imports with no torrent metadata. Never resolve these via peers.
use super::{
    Arc, Backed, BoxFuture, EngineError, FileEntry, FileKind, MediaReader, MediaSource, Ordering,
    Path, PathBuf, StreamEngine, TorrentInfo, TorrentState, TorrentStats, io, mime_type,
};

const BLOCK: u32 = 4 * 1024 * 1024;
const MISSING: &str = "This imported file is missing or has changed.";

pub(super) struct LocalFile {
    pub(super) path: PathBuf,
    pub(super) len: u64,
    mime: &'static str,
}

// Check each managed component. The source contains only an ID, never a path.
fn regular(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}

fn folders(dir: &Path) -> bool {
    dir.ancestors()
        .take(3)
        .all(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
}

impl StreamEngine {
    /// Register a single finished local file in DeepCut's download folder.
    ///
    /// # Errors
    /// Rejects missing, changed or unmarked files and malformed identifiers.
    pub fn open_import(&self, hash: &str) -> Result<TorrentInfo, EngineError> {
        let missing = || EngineError::Unsupported(MISSING);
        if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(missing());
        }
        let hash = hash.to_ascii_lowercase();
        let root = self.swarm_dir().join(&hash);
        let dir = root.join("files");
        let marker = root.join(".drift-local");
        if !folders(&dir)
            || !regular(&marker)
            || marker.metadata().map_err(|_| missing())?.len() > 1024
        {
            return Err(missing());
        }
        let spec = std::fs::read_to_string(marker).map_err(|_| missing())?;
        let (size, name) = spec.split_once('\n').ok_or_else(missing)?;
        let len = size.parse::<u64>().map_err(|_| missing())?;
        let kind = FileKind::from_name(name);
        if !kind.is_playable()
            || Path::new(name).file_name() != Some(name.as_ref())
            || name.chars().any(char::is_control)
            || len == 0
            || len > (1_u64 << 42)
        {
            return Err(missing());
        }
        let path = dir.join(name);
        if !regular(&path) || path.metadata().map_err(|_| missing())?.len() != len {
            return Err(missing());
        }
        let mut torrents = self.torrents();
        if let Some(existing) = torrents.values().find(|b| b.info().info_hash == hash) {
            return match existing {
                Backed::Local { info, .. } => Ok(info.clone()),
                _ => Err(EngineError::Unsupported(
                    "This title is already open as a torrent.",
                )),
            };
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let info = TorrentInfo {
            id,
            info_hash: hash,
            name: name.to_owned(),
            piece_len: BLOCK,
            total_len: len,
            files: vec![FileEntry {
                index: 0,
                path: name.to_owned(),
                len,
                offset_in_torrent: 0,
                kind,
            }],
        };
        let media = Arc::new(LocalFile {
            path,
            len,
            mime: mime_type(name),
        });
        torrents.insert(
            id,
            Backed::Local {
                media,
                info: info.clone(),
            },
        );
        Ok(info)
    }
}

impl LocalFile {
    pub(super) fn have(&self) -> Vec<bool> {
        vec![true; usize::try_from(self.len.div_ceil(u64::from(BLOCK))).unwrap_or_default()]
    }
    pub(super) fn stats(&self) -> TorrentStats {
        TorrentStats {
            state: TorrentState::Paused,
            download_bps: 0,
            upload_bps: 0,
            received_bytes: 0,
            uploaded_bytes: 0,
            peers_live: 0,
            peers_connecting: 0,
            peers_seen: 0,
            file_progress: vec![self.len],
            progress_bytes: self.len,
            error: None,
        }
    }
}

impl MediaSource for LocalFile {
    fn byte_len(&self) -> u64 {
        self.len
    }
    fn content_type(&self) -> &str {
        self.mime
    }
    fn open(&self) -> BoxFuture<'static, io::Result<Box<dyn MediaReader>>> {
        let path = self.path.clone();
        let len = self.len;
        Box::pin(async move {
            if !path.parent().is_some_and(folders) || !regular(&path) {
                return Err(io::Error::other(MISSING));
            }
            let file = tokio::fs::File::open(path).await?;
            let meta = file.metadata().await?;
            if !meta.is_file() || meta.len() != len {
                return Err(io::Error::other(MISSING));
            }
            Ok(Box::new(file) as Box<dyn MediaReader>)
        })
    }
}
