// SPDX-License-Identifier: MIT OR Apache-2.0
//! The native route picker and local file stay inside the main player.
use crate::{IpcError, core::AppState};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[repr(i32)]
pub(crate) enum Action {
    Pick,
    Poll,
    Handoff,
    Play,
    Pause,
    Seek,
    Volume,
    Speed,
    Stop,
    Captions,
}

#[derive(Default, Serialize)]
#[repr(C)]
pub(crate) struct Status {
    position: f64,
    state: i32,
    duration: f64,
    missing_track: i32,
}

#[derive(Deserialize)]
pub(crate) struct Control {
    action: Action,
    value: f64,
    x: f64,
    y: f64,
    volume: f64,
    speed: f64,
    #[serde(default)]
    track: u16,
    captions: Option<Captions>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Cue {
    start_ms: u32,
    end_ms: u32,
    text: String,
}

#[derive(Deserialize, PartialEq)]
struct Captions {
    language: String,
    cues: Vec<Cue>,
}

#[cfg(target_os = "macos")]
impl Captions {
    fn language_code(&self) -> &str {
        match self.language.split('-').next().unwrap_or("") {
            "en" => "eng",
            "zh" => "zho",
            "es" => "spa",
            "fr" => "fra",
            "de" => "deu",
            "it" => "ita",
            "ja" => "jpn",
            "ko" => "kor",
            "pt" => "por",
            "ru" => "rus",
            "uk" => "ukr",
            "ar" => "ara",
            code if code.len() == 3 && code.bytes().all(|c| c.is_ascii_lowercase()) => code,
            _ => "und",
        }
    }

    // The parser returns plain text, including line breaks. Keep each cue in
    // exactly one SRT block; never accept a file path or FFmpeg options via IPC.
    fn input(&self) -> Result<std::fs::File, IpcError> {
        use std::io::{Seek, Write};
        fn time(ms: u32) -> String {
            format!(
                "{:02}:{:02}:{:02},{:03}",
                ms / 3600000,
                ms / 60000 % 60,
                ms / 1000 % 60,
                ms % 1000
            )
        }
        let fail = || IpcError::invalid("Couldn’t prepare these subtitles for AirPlay.");
        if self.cues.len() > 50_000 {
            return Err(fail());
        }
        let mut srt = String::new();
        for (index, cue) in self.cues.iter().enumerate() {
            if cue.end_ms <= cue.start_ms || cue.end_ms >= 360_000_000 || cue.text.len() > 65535 {
                return Err(fail());
            }
            let text = cue
                .text
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if text.is_empty() {
                continue;
            }
            let text = text
                .replace(['\0', '\r'], " ")
                .replace('<', "‹")
                .replace('>', "›")
                .replace('{', "｛")
                .replace('}', "｝");
            srt.push_str(&format!(
                "{}\n{} --> {}\n{}\n\n",
                index + 1,
                time(cue.start_ms),
                time(cue.end_ms),
                text
            ));
            if srt.len() > 8 * 1024 * 1024 {
                return Err(fail());
            }
        }
        if srt.is_empty() {
            return Err(fail());
        }
        let mut file = tempfile::tempfile().map_err(|_| fail())?;
        file.write_all(srt.as_bytes()).map_err(|_| fail())?;
        file.rewind().map_err(|_| fail())?;
        Ok(file)
    }
}

#[tauri::command]
pub(crate) async fn airplay_movie(
    state: State<'_, AppState>,
    stream_id: u64,
    control: Control,
) -> Result<Status, IpcError> {
    let unsupported = || IpcError::invalid("AirPlay isn’t available for this video.");
    let norm = |v| (0.0..=1.0).contains(&v);
    if !cfg!(target_os = "macos")
        || control.track > 256
        || (control.captions.is_some() && control.track != 1)
        || !norm(control.x)
        || !norm(control.y)
        || !norm(control.volume)
        || !(0.1..=4.0).contains(&control.speed.abs())
        || !(0.0..=1_000_000.0).contains(&control.value)
        || matches!(control.action, Action::Volume) && !norm(control.value)
        || matches!(control.action, Action::Speed) && !(0.1..=4.0).contains(&control.value)
    {
        return Err(unsupported());
    }
    let core = state.started().ok_or_else(unsupported)?;
    #[cfg(target_os = "macos")]
    {
        if matches!(control.action, Action::Pick | Action::Captions) {
            return pick(core, stream_id, control).await;
        }
        core.with_stream(stream_id, |s| {
            if matches!(control.action, Action::Stop) {
                s.airplay.request.cancel();
            }
        })?;
        Ok(native::send(stream_id, None, control))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (core, stream_id);
        Err(unsupported())
    }
}

#[cfg(target_os = "macos")]
#[derive(Default)]
pub(crate) struct Preparation {
    pub(crate) request: crate::latest::Latest,
    copy: Option<tempfile::TempPath>,
    captions: Option<Captions>,
}

#[cfg(target_os = "macos")]
async fn pick(core: &crate::core::Core, id: u64, mut control: Control) -> Result<Status, IpcError> {
    use std::ffi::CString;
    let captions = control.captions.take();
    let (torrent, file, cached, reuse, (generation, cancelled)) = core.with_stream(id, |s| {
        (
            s.torrent,
            s.file,
            s.airplay.copy.as_ref().map(|p| p.to_path_buf()),
            control.track == 0 || s.airplay.captions == captions,
            s.airplay.request.begin_numbered(),
        )
    })?;
    let saved = core
        .engine
        .file_save_status(torrent, file)
        .await?
        .path
        .ok_or_else(|| {
            IpcError::invalid("AirPlay will be available when this download finishes.")
        })?;
    if !saved.symlink_metadata().is_ok_and(|m| m.is_file())
        || torrentplayer_torrent::FileKind::from_name(&saved.to_string_lossy())
            != torrentplayer_torrent::FileKind::Video
    {
        return Err(IpcError::invalid("This video is no longer available."));
    }
    // Off simply deselects the current track. On a language/timing change
    // remux the existing compatible video instead of encoding it again.
    let input = if captions.is_some() {
        cached.as_deref().unwrap_or(&saved)
    } else {
        &saved
    };
    let copy = if reuse && cached.is_some() {
        None
    } else {
        tokio::select! {
            () = cancelled => return Ok(Status::default()),
            result = prepare(input, captions.as_ref()) => result?,
        }
    };
    let path = copy
        .as_deref()
        .or(cached.as_deref().filter(|_| reuse))
        .unwrap_or(&saved);
    let path = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| IpcError::invalid("Invalid video path."))?;
    let mut previous = None;
    if !core.with_stream(id, |s| {
        if !s.airplay.request.is_current(generation) {
            return false;
        }
        if !reuse || copy.is_some() {
            previous = std::mem::replace(&mut s.airplay.copy, copy);
            s.airplay.captions = captions;
        }
        true
    })? {
        return Ok(Status::default());
    }
    let status = native::send(id, Some(&path), control);
    drop(previous);
    if core.with_stream(id, |_| ()).is_err() {
        native::stop(id);
    }
    Ok(status)
}

#[cfg(target_os = "macos")]
async fn prepare(
    source: &std::path::Path,
    captions: Option<&Captions>,
) -> Result<Option<tempfile::TempPath>, IpcError> {
    use std::{fs::File, process::Stdio, time::Duration};
    use tokio::{io::AsyncReadExt, time::timeout};
    let native = matches!(
        source
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "mp4" | "mov" | "m4v"
    );
    let fail = || {
        IpcError::invalid(
            "Couldn’t prepare this video for AirPlay. Check the format and free disk space.",
        )
    };
    let Some(program) = crate::convert::sidecar() else {
        return if native && captions.is_none() {
            Ok(None)
        } else {
            Err(fail())
        };
    };

    // The subprocess only receives already-open descriptors. No path, HTTP
    // server or playlist resolver; an input cannot open other files or hosts.
    let input = || {
        let mut command = torrentplayer_media::ffmpeg_command(program);
        command
            .stdin(File::open(source).map_err(|_| fail())?)
            .args([
                "-nostdin",
                "-hide_banner",
                "-protocol_whitelist",
                "fd",
                "-format_whitelist",
                "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpegts,flv,asf,mpeg,ogg,mpegvideo",
                "-i",
                "fd:",
            ]);
        Ok::<_, IpcError>(command)
    };
    let mut probe = input()?.stdout(Stdio::null()).spawn().map_err(|_| fail())?;
    let mut log = Vec::new();
    let mut stderr = probe.stderr.take().ok_or_else(fail)?.take(65536);
    timeout(Duration::from_secs(12), stderr.read_to_end(&mut log))
        .await
        .map_err(|_| fail())?
        .map_err(|_| fail())?;
    drop(probe);
    let log = String::from_utf8_lossy(&log);
    let track = |kind: &str| {
        log.lines()
            .filter(|l| l.trim_start().starts_with("Stream #0:") && !l.contains("attached pic"))
            .find_map(|l| l.split_once(kind).map(|(_, v)| v))
    };
    let video = track("Video: ").ok_or_else(fail)?;
    let hevc = video.starts_with("hevc ");
    let passthrough = hevc
        || video.starts_with("h264 ")
            && !video.contains("High 10")
            && !video.contains("4:4:4")
            && !video.contains("4:2:2");
    let audio = track("Audio: ");
    let aac = audio.is_none_or(|a| a.starts_with("aac "));
    if native
        && captions.is_none()
        && passthrough
        && (aac || audio.is_some_and(|a| a.starts_with("ac3 ") || a.starts_with("eac3 ")))
    {
        return Ok(None);
    }
    let (output, path) = tempfile::Builder::new()
        .prefix("DeepCut-")
        .suffix(".mp4")
        .tempfile()
        .map_err(|_| fail())?
        .into_parts();
    let mut command = input()?;
    command.stdout(output).stderr(Stdio::null());
    if let Some(text) = captions {
        // Descriptor 2 is the read-only subtitle input for this quiet process.
        command.stderr(text.input()?).args([
            "-loglevel",
            "quiet",
            "-nostats",
            "-protocol_whitelist",
            "fd",
            "-f",
            "srt",
            "-fd",
            "2",
            "-i",
            "fd:",
        ]);
    }
    command.args([
        "-map",
        "0:V:0",
        "-map",
        "0:a:0?",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
    ]);
    if let Some(text) = captions {
        command.args([
            "-map",
            "1:s:0",
            "-c:s",
            "mov_text",
            "-metadata:s:s:0",
            &format!("language={}", text.language_code()),
            "-disposition:s:0",
            "default",
        ]);
    }
    if passthrough {
        command.args(["-c:v", "copy"]);
        if hevc {
            command.args(["-tag:v", "hvc1"]);
        }
    } else {
        command.args(["-c:v","h264_videotoolbox","-allow_sw","1","-vf",
            "scale=w='min(1920,iw)':h='min(1080,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2,format=yuv420p","-b:v","7M"]);
    }
    if aac {
        command.args(["-c:a", "copy"]);
    } else {
        command.args(["-c:a", "aac", "-ac", "2", "-b:a", "192k"]);
    }
    let status = timeout(
        Duration::from_secs(7200),
        command.args(["-f", "mp4", "fd:"]).status(),
    )
    .await
    .map_err(|_| fail())?
    .map_err(|_| fail())?;
    if !status.success() || !path.metadata().is_ok_and(|m| m.len() > 0) {
        return Err(fail());
    }
    Ok(Some(path))
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub(crate) mod native {
    use super::{Control, Status};
    use std::ffi::{CStr, c_char};

    unsafe extern "C" {
        fn deepcut_airplay(
            stream: u64,
            path: *const c_char,
            action: i32,
            value: f64,
            x: f64,
            y: f64,
            volume: f64,
            speed: f64,
            track: i32,
        ) -> Status;
        fn deepcut_end_airplay(stream: u64);
    }

    pub(crate) fn send(id: u64, path: Option<&CStr>, cmd: Control) -> Status {
        // SAFETY: airplay.m reads the optional C string synchronously and returns only scalars.
        unsafe {
            deepcut_airplay(
                id,
                path.map_or(std::ptr::null(), CStr::as_ptr),
                cmd.action as i32,
                cmd.value,
                cmd.x,
                cmd.y,
                cmd.volume,
                cmd.speed,
                i32::from(cmd.track),
            )
        }
    }

    pub(crate) fn stop(id: u64) {
        // SAFETY: the implementation takes a stream ID by value and releases its own objects.
        unsafe {
            deepcut_end_airplay(id);
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn selected_captions_become_an_apple_text_track() {
        let Some(dir) = std::env::var_os("DEEPCUT_AIRPLAY_SAMPLES") else {
            return;
        };
        let captions = Captions {
            language: "en-US".into(),
            cues: vec![
                Cue {
                    start_ms: 100,
                    end_ms: 5100,
                    text: "Hello there\nTesting & 中文".into(),
                },
                Cue {
                    start_ms: 6100,
                    end_ms: 20100,
                    text: "Hello again".into(),
                },
            ],
        };
        for ext in ["mp4", "mkv"] {
            let source = std::path::Path::new(&dir).join(format!("air-sample.{ext}"));
            let bytes = std::fs::read(&source).unwrap();
            let result = prepare(&source, Some(&captions)).await.unwrap().unwrap();
            let movie = std::fs::read(&result).unwrap();
            for pattern in ["tx3g", "Hello there", "Testing & 中文", "Hello again"] {
                assert!(
                    movie
                        .windows(pattern.len())
                        .any(|w| w == pattern.as_bytes()),
                    "{ext}: {pattern}"
                );
            }
            assert_eq!(bytes, std::fs::read(source).unwrap());
        }
    }

    // Real saved files exercise fd input/output, track mapping, encoder access,
    // and cleanup. Only used when the optional sample directory is provided.
    #[tokio::test]
    async fn prepares_seekable_airplay_files_and_removes_them() {
        let Some(dir) = std::env::var_os("DEEPCUT_AIRPLAY_SAMPLES") else {
            return;
        };
        let dir = std::path::Path::new(&dir);
        for ext in ["mp4", "mkv", "ts", "avi"] {
            let source = dir.join(format!("air-sample.{ext}"));
            let original = std::fs::read(&source).unwrap();
            let result = prepare(&source, None).await.unwrap();
            if ext == "mp4" {
                assert!(result.is_none());
                continue;
            }
            let tmp = result.expect("needs a new container");
            let path = tmp.to_path_buf();
            let bytes = std::fs::read(&path).unwrap();
            for atom in [b"ftyp", b"moov", b"stts", b"avc1", b"mp4a"] {
                assert!(bytes.windows(4).any(|w| w == atom), "{ext}: {atom:?}");
            }
            assert_eq!(original, std::fs::read(&source).unwrap());
            drop(tmp);
            assert!(!path.exists());
        }
    }
}
