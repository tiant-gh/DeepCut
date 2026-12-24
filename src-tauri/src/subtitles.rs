// SPDX-License-Identifier: MIT OR Apache-2.0

//! Subtitles for a stream: the subtitle files in its torrent (matched to the playing video),
//! its embedded tracks (from the container probe), and the cues of one file, downloaded and
//! parsed here so the webview only ever receives plain text. See `torrentplayer_media` for the parsers.

pub(crate) mod sources;
use crate::search::SearchState;
use std::time::Duration;

use serde::Serialize;
use tauri::State;
use tauri::ipc::{InvokeBody, Request};
use torrentplayer_media::{
    MAX_SUBTITLE_BYTES, SubtitleFile, SubtitleTrack, TrackReport, subtitle_files,
};
use torrentplayer_stream::StreamId;
use torrentplayer_torrent::FileKind;
use ts_rs::TS;

use crate::core::AppState;
use crate::error::{ErrorKind, IpcError};

/// How long loading a subtitle file from the torrent may take.
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);

/// A subtitle option for the stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub(crate) struct SubtitleFileDto {
    /// Stream-scoped index for `load_subtitles`.
    pub file_index: usize,
    /// For menus: the language and flags (`English (SDH)`), or the file name.
    pub label: String,
    /// BCP 47 language tag from the file name, if it names one.
    pub language: Option<String>,
    /// The file name (plain text; never render as HTML).
    pub file_name: String,
    /// Whether it belongs to the playing video; the others are "other subtitles".
    pub matched: bool,
    /// Marked `forced` (only foreign-language parts).
    pub forced: bool,
    /// Marked for the deaf and hard of hearing.
    pub sdh: bool,
    /// Size in bytes. Files over 5 MiB cannot be loaded.
    pub length: u64,
}

/// A subtitle track embedded in the video file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub(crate) struct EmbeddedSubtitleDto {
    /// For menus: the track's name, or its language, or `Track N`.
    pub label: String,
    /// BCP 47 language tag, if known.
    pub language: Option<String>,
    /// Format: `text`, `webvtt`, `ass`, `ttml`, `cc`, `image`, or `other`.
    pub codec: String,
    /// Whether it holds text (pictures of text, such as PGS and `VobSub`, are `false`).
    pub text: bool,
    /// Marked default.
    pub default: bool,
    /// Marked forced.
    pub forced: bool,
}

/// The subtitles available for a stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub(crate) struct StreamSubtitles {
    /// Nearby and in-torrent subtitle files: those matching the video first.
    pub files: Vec<SubtitleFileDto>,
    /// Embedded tracks, or `null` while the container header has not been read yet.
    pub embedded: Option<Vec<EmbeddedSubtitleDto>>,
}

/// One cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub(crate) struct CueDto {
    /// Start, in milliseconds.
    pub start_ms: u64,
    /// End, in milliseconds.
    pub end_ms: u64,
    /// Plain text with `\n` line breaks (never render as HTML).
    pub text: String,
}

/// A parsed subtitle file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub(crate) struct SubtitleCues {
    /// `srt`, `webvtt`, or `ass`.
    pub format: String,
    /// Cues in time order (at most 20 000).
    pub cues: Vec<CueDto>,
    /// The file had more cues than that; the rest were dropped.
    pub truncated: bool,
}

impl From<&SubtitleFile> for SubtitleFileDto {
    fn from(file: &SubtitleFile) -> Self {
        Self {
            file_index: file.index,
            label: file.label(),
            language: file.language.map(|l| l.code.to_owned()),
            file_name: file.file_name().to_owned(),
            matched: file.matched,
            forced: file.forced,
            sdh: file.sdh,
            length: 0,
        }
    }
}

/// The embedded subtitle tracks of a probed file.
pub(crate) fn embedded(report: &TrackReport) -> Vec<EmbeddedSubtitleDto> {
    report
        .subtitles
        .iter()
        .enumerate()
        .map(|(i, track)| embedded_track(i, track))
        .collect()
}

fn embedded_track(i: usize, track: &SubtitleTrack) -> EmbeddedSubtitleDto {
    let known = track
        .language
        .as_deref()
        .and_then(torrentplayer_media::language);
    let label = track
        .name
        .clone()
        .or_else(|| known.map(|l| l.name.to_owned()))
        .or_else(|| track.language.clone())
        .unwrap_or_else(|| format!("Track {}", i + 1));
    EmbeddedSubtitleDto {
        label,
        language: known
            .map(|l| l.code.to_owned())
            .or_else(|| track.language.clone()),
        codec: track.codec.id().to_owned(),
        text: track.codec.is_text(),
        default: track.default,
        forced: track.forced,
    }
}

fn cues_dto(bytes: &[u8]) -> Result<SubtitleCues, IpcError> {
    // The parser's messages are plain sentences without a capital or full stop.
    let parsed = torrentplayer_media::parse_subtitles(bytes)
        .map_err(|error| IpcError::invalid(format!("{}.", capitalize(&error.to_string()))))?;
    Ok(SubtitleCues {
        format: parsed.format.id().to_owned(),
        cues: parsed
            .cues
            .into_iter()
            .map(|c| CueDto {
                start_ms: c.start_ms,
                end_ms: c.end_ms,
                text: c.text,
            })
            .collect(),
        truncated: parsed.truncated,
    })
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Parses on a blocking thread: up to 5 MiB of text takes milliseconds, but not none.
async fn parse_off_thread(bytes: Vec<u8>) -> Result<SubtitleCues, IpcError> {
    tauri::async_runtime::spawn_blocking(move || cues_dto(&bytes))
        .await
        .map_err(|e| IpcError::internal(&e))?
}

/// Lists the subtitles for a stream: subtitle files in its torrent and embedded tracks.
#[tauri::command]
pub(crate) async fn stream_subtitles(
    state: State<'_, AppState>,
    stream_id: StreamId,
) -> Result<StreamSubtitles, IpcError> {
    let core = state.core().await?;
    let (torrent, file, embedded) = core.with_stream(stream_id, |s| {
        (s.torrent, s.file, s.tracks.embedded_subtitles())
    })?;
    let info = core.engine.info(torrent)?;
    let video = info
        .files
        .iter()
        .find(|f| f.index == file)
        .ok_or_else(|| IpcError::new(ErrorKind::NotFound, "Unknown file."))?;
    let videos = info
        .files
        .iter()
        .filter(|f| f.kind == FileKind::Video)
        .count();
    let mut files: Vec<_> = subtitle_files(
        &video.path,
        videos,
        info.files.iter().map(|f| (f.index, f.path.as_str())),
    )
    .iter()
    .map(|found| SubtitleFileDto {
        length: info
            .files
            .iter()
            .find(|f| f.index == found.index)
            .map_or(0, |f| f.len),
        ..SubtitleFileDto::from(found)
    })
    .collect();
    if video.kind == FileKind::Video
        && let Ok(status) = core.engine.file_save_status(torrent, file).await
        && let Some(path) = status.path
    {
        let nearby = tauri::async_runtime::spawn_blocking(move || sources::nearby(&path, videos))
            .await
            .unwrap_or_default();
        let local = core.with_stream(stream_id, |s| s.extra_tracks.register(nearby))?;
        files.retain(|f| {
            !local
                .iter()
                .any(|l| l.file_name == f.file_name && l.length == f.length)
        });
        files.splice(..0, local);
    }
    Ok(StreamSubtitles { files, embedded })
}

/// Sample only a finished file belonging to this stream. Never seek the swarm to scan it.
#[tauri::command]
pub(crate) async fn subtitle_timeline(
    state: State<'_, AppState>,
    stream_id: StreamId,
    duration: Option<f64>,
) -> Result<Vec<(i32, Vec<u8>)>, IpcError> {
    let core = state.core().await?;
    let (torrent, file) = core.with_stream(stream_id, |s| (s.torrent, s.file))?;
    let Some(path) = core.engine.file_save_status(torrent, file).await?.path else {
        return Ok(vec![]);
    };
    #[cfg(windows)]
    {
        if !path.parent().is_some_and(sources::real_dirs)
            || !path.symlink_metadata().is_ok_and(|m| m.is_file())
        {
            return Ok(vec![]);
        }
        let media = core.with_stream(stream_id, |s| std::sync::Arc::clone(&s.source))?;
        Ok(measure_windows(media, duration).await.unwrap_or_default())
    }
    #[cfg(not(windows))]
    {
        let _ = duration;
        tauri::async_runtime::spawn_blocking(move || measure(&path))
            .await
            .map_err(|e| IpcError::internal(&e))
    }
}

/// Keep the playback helper restricted to a short-lived loopback URL for this one
/// finished stream. No filesystem protocol, credential or remote media URL is needed.
#[cfg(windows)]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
async fn measure_windows(
    media: std::sync::Arc<dyn torrentplayer_stream::MediaSource>,
    duration: Option<f64>,
) -> Option<Vec<(i32, Vec<u8>)>> {
    use crate::convert::{Converter, sidecar};
    let seconds = duration.filter(|s| (120.0..=86400.0).contains(s))?;
    let helper = sidecar()?;
    let input = Converter::start(media).await.ok()?;
    let length = (seconds * 10.0) as i32;
    let width = (length / 5).min(1800);
    let mut timeline = Vec::with_capacity(5);
    for section in 0..5 {
        let start = (2 * section + 1) * length / 10 - width / 2;
        let mut command = torrentplayer_media::ffmpeg_command(helper);
        let work = command
            .args([
                "-nostdin",
                "-loglevel",
                "quiet",
                "-ss",
                &format!("{:.1}", f64::from(start) / 10.0),
                "-protocol_whitelist",
                "http,tcp",
                "-format_whitelist",
                "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2",
                "-rw_timeout",
                "5000000",
                "-i",
                &input.input_url,
                "-t",
                &format!("{:.1}", f64::from(width) / 10.0),
                "-map",
                "0:a:0",
                "-ac",
                "1",
                "-ar",
                "8000",
                "-c:a",
                "pcm_s16le",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .output();
        let audio = tokio::time::timeout(Duration::from_secs(15), work)
            .await
            .ok()?
            .ok()?;
        if !audio.status.success() || audio.stdout.len() < (width as usize - 2) * 1600 {
            return None;
        }
        let mut bins: Vec<_> = audio
            .stdout
            .chunks_exact(1600)
            .take(width as usize)
            .map(pcm_level)
            .collect();
        bins.resize(width as usize, 0);
        timeline.push((start, bins));
    }
    Some(timeline)
}

/// Peak 10 ms energy in a 100 ms mono PCM bin, in the same units as the Mac reader.
#[cfg(any(windows, test))]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn pcm_level(bin: &[u8]) -> u8 {
    let peak = bin
        .chunks_exact(160)
        .map(|block| {
            block
                .chunks_exact(2)
                .map(|pair| {
                    let sample = f64::from(i16::from_le_bytes([pair[0], pair[1]]));
                    sample * sample
                })
                .sum::<f64>()
                / 80.0
        })
        .fold(0.0_f64, f64::max);
    (10.0 * (1.0 + peak).log10()) as u8
}

#[test]
fn dialogue_levels_keep_short_bursts_and_ignore_polarity() {
    let mut bin = [0; 1600];
    assert_eq!(pcm_level(&bin), 0);
    for sample in bin[800..960].chunks_exact_mut(2) {
        sample.copy_from_slice(&(-1000_i16).to_le_bytes());
    }
    assert_eq!(pcm_level(&bin), 60);
}

#[cfg(not(any(windows, target_os = "macos")))]
fn measure(_: &std::path::Path) -> Vec<(i32, Vec<u8>)> {
    vec![]
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn measure(path: &std::path::Path) -> Vec<(i32, Vec<u8>)> {
    use std::ffi::{CString, c_char};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn drift_dialogue(
            path: *const c_char,
            starts: *mut i32,
            levels: *mut f32,
            count: i32,
            capacity: i32,
        ) -> i32;
    }
    if !path.parent().is_some_and(sources::real_dirs)
        || !path.symlink_metadata().is_ok_and(|m| m.is_file())
    {
        return vec![];
    }
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
        return vec![];
    };
    const SECTIONS: usize = 5;
    const WIDTH: usize = 1800;
    let mut starts = [0; SECTIONS];
    let mut levels = vec![0_f32; SECTIONS * WIDTH];
    // SAFETY: The nul-terminated path and both buffers live for the whole synchronous
    // call. The reader writes at most SECTIONS starts and SECTIONS * WIDTH bins.
    let width = unsafe {
        drift_dialogue(
            name.as_ptr(),
            starts.as_mut_ptr(),
            levels.as_mut_ptr(),
            SECTIONS as i32,
            WIDTH as i32,
        )
    };
    let Ok(width) = usize::try_from(width) else {
        return vec![];
    };
    if width == 0 || width > WIDTH {
        return vec![];
    }
    starts
        .into_iter()
        .zip(levels.chunks_exact(WIDTH))
        .map(|(start, bins)| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let values = bins[..width].iter().map(|x| *x as u8).collect();
            (start, values)
        })
        .collect()
}

/// Only requested explicitly, independently of the covers preference.
#[tauri::command]
pub(crate) async fn find_subtitles(
    state: State<'_, AppState>,
    search: State<'_, SearchState>,
    stream_id: StreamId,
    title: String,
    year: Option<u16>,
    episode: Option<(u16, u16)>,
) -> Result<Vec<SubtitleFileDto>, IpcError> {
    let core = state.core().await?;
    core.with_stream(stream_id, |_| ())?;
    let client = search.catalog_client()?;
    let results =
        torrentplayer_search::extra::catalog::captions(&client, &title, year, episode).await?;
    let tracks = sources::online(results);
    core.with_stream(stream_id, |s| s.extra_tracks.register(tracks))
}

/// Load a stream-scoped track, keeping network and file I/O off the playback path.
#[tauri::command]
pub(crate) async fn load_subtitles(
    state: State<'_, AppState>,
    search: State<'_, SearchState>,
    stream_id: StreamId,
    file_index: usize,
) -> Result<SubtitleCues, IpcError> {
    let core = state.core().await?;
    let (torrent, extra) =
        core.with_stream(stream_id, |s| (s.torrent, s.extra_tracks.get(file_index)))?;
    match extra {
        Some(sources::Track::Nearby(path)) => {
            return tauri::async_runtime::spawn_blocking(move || {
                let data = sources::read(&path).ok_or_else(|| {
                    IpcError::invalid(
                        "This subtitle file is no longer available. Reopen the subtitle menu.",
                    )
                })?;
                cues_dto(&data)
            })
            .await
            .map_err(|e| IpcError::internal(&e))?;
        }
        Some(sources::Track::Online(caption)) => {
            let bytes = caption
                .read(&search.catalog_client()?, MAX_SUBTITLE_BYTES)
                .await?;
            return parse_off_thread(bytes).await;
        }
        None => {}
    }
    let info = core.engine.info(torrent)?;
    let entry = info
        .files
        .iter()
        .find(|f| f.index == file_index && is_subtitle_file(&f.path))
        .ok_or_else(|| IpcError::invalid("That is not a subtitle file of this torrent."))?;
    let max = MAX_SUBTITLE_BYTES as u64;
    if entry.len > max {
        return Err(IpcError::invalid(
            "This subtitle file is larger than 5 MiB.",
        ));
    }
    let bytes = tokio::time::timeout(
        LOAD_TIMEOUT,
        core.engine.read_small_file(torrent, file_index, max),
    )
    .await
    .map_err(|_| {
        IpcError::new(
            ErrorKind::Engine,
            "The subtitle file did not download in time. Try again in a moment.",
        )
    })??;
    tracing::info!(
        stream = stream_id,
        file = file_index,
        bytes = bytes.len(),
        "subtitles loaded"
    );
    parse_off_thread(bytes).await
}

/// Parses a subtitle file the user chose (sent as the raw request body).
#[tauri::command]
pub(crate) async fn parse_subtitles(request: Request<'_>) -> Result<SubtitleCues, IpcError> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(IpcError::invalid(
            "Expected the subtitle file as raw bytes.",
        ));
    };
    if bytes.len() > MAX_SUBTITLE_BYTES {
        return Err(IpcError::invalid(
            "This subtitle file is larger than 5 MiB.",
        ));
    }
    parse_off_thread(bytes.clone()).await
}

fn is_subtitle_file(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        torrentplayer_media::SUBTITLE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
    })
}

#[cfg(test)]
mod tests {
    use torrentplayer_media::{Container, SubtitleCodec};

    use super::*;

    #[test]
    fn parses_into_plain_cues() {
        let cues = cues_dto(b"1\n00:00:01,000 --> 00:00:02,000\n<b>Hi</b>\n").unwrap();
        assert_eq!(cues.format, "srt");
        assert_eq!(
            cues.cues,
            [CueDto {
                start_ms: 1000,
                end_ms: 2000,
                text: "Hi".to_owned(),
            }]
        );
        let error = cues_dto(b"not subtitles").unwrap_err();
        assert_eq!(error.kind, ErrorKind::InvalidArgument);
        assert_eq!(
            error.message,
            "This is not an SRT, WebVTT, ASS, or SSA subtitle file."
        );
        let json = serde_json::to_value(&cues).unwrap();
        assert_eq!(json["cues"][0]["startMs"], 1000);
    }

    #[test]
    fn labels_embedded_tracks() {
        let track = |codec, language: Option<&str>, name: Option<&str>| SubtitleTrack {
            codec,
            language: language.map(str::to_owned),
            name: name.map(str::to_owned),
            default: false,
            forced: false,
        };
        let report = TrackReport {
            duration_ms: None,
            container: Container::Matroska,
            audio: Vec::new(),
            subtitles: vec![
                track(SubtitleCodec::Text, Some("fre"), None),
                track(SubtitleCodec::Image, Some("xyz"), Some("Commentary")),
                track(SubtitleCodec::Ass, None, None),
            ],
        };
        let got: Vec<(String, Option<String>, bool)> = embedded(&report)
            .into_iter()
            .map(|e| (e.label, e.language, e.text))
            .collect();
        assert_eq!(
            got,
            [
                ("French".to_owned(), Some("fr".to_owned()), true),
                ("Commentary".to_owned(), Some("xyz".to_owned()), false),
                ("Track 3".to_owned(), None, true),
            ]
        );
        assert!(is_subtitle_file("a/b.SRT") && !is_subtitle_file("a/b.sub"));
    }
}
