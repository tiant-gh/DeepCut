// SPDX-License-Identifier: MIT OR Apache-2.0
//! Stream-local references. The webview can select an index, never a path or an arbitrary URL.
use super::{MAX_SUBTITLE_BYTES, SubtitleFileDto, is_subtitle_file};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use torrentplayer_media::{MAX_SUBTITLE_FILES, subtitle_files};
use torrentplayer_search::extra::catalog::Caption;

// Well beyond the torrent file limit, still exactly representable as a JS number.
const EXTRA_BASE: usize = 1_000_000;

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Track {
    Nearby(PathBuf),
    Online(Caption),
}

#[derive(Default)]
pub(crate) struct ExtraTracks(Vec<Track>);
impl ExtraTracks {
    pub(super) fn get(&self, index: usize) -> Option<Track> {
        self.0.get(index.checked_sub(EXTRA_BASE)?).cloned()
    }
    pub(super) fn register(
        &mut self,
        tracks: Vec<(Track, SubtitleFileDto)>,
    ) -> Vec<SubtitleFileDto> {
        tracks
            .into_iter()
            .filter_map(|(track, mut dto)| {
                let n = if let Some(n) = self.0.iter().position(|t| *t == track) {
                    n
                } else if self.0.len() < MAX_SUBTITLE_FILES * 4 {
                    self.0.push(track);
                    self.0.len() - 1
                } else {
                    return None;
                };
                dto.file_index = EXTRA_BASE + n;
                Some(dto)
            })
            .collect()
    }
}

pub(super) fn real_dirs(dir: &Path) -> bool {
    dir.ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .all(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
}

fn collect(base: &Path, dir: &Path, stem: &str, depth: usize, files: &mut Vec<(String, u64)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.take(2048).flatten() {
        if files.len() >= MAX_SUBTITLE_FILES {
            break;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') || name.chars().any(char::is_control) {
            continue;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir()
            && ((depth == 0
                && matches!(
                    name.to_ascii_lowercase().as_str(),
                    "subs" | "subtitles" | "sub" | "subtitle" | "subz"
                ))
                || (depth == 1 && name.eq_ignore_ascii_case(stem)))
        {
            collect(base, &path, stem, depth + 1, files);
        } else if kind.is_file()
            && is_subtitle_file(&name)
            && let Ok(meta) = entry.metadata()
            && meta.len() > 0
            && let Some(rel) = path.strip_prefix(base).ok().and_then(Path::to_str)
        {
            files.push((rel.replace(std::path::MAIN_SEPARATOR, "/"), meta.len()));
        }
    }
}

pub(super) fn nearby(video: &Path, videos: usize) -> Vec<(Track, SubtitleFileDto)> {
    let (Some(dir), Some(name), Some(stem)) = (
        video.parent(),
        video.file_name().and_then(|n| n.to_str()),
        video.file_stem().and_then(|n| n.to_str()),
    ) else {
        return vec![];
    };
    if !real_dirs(dir) || !video.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return vec![];
    }
    let mut files = Vec::new();
    collect(dir, dir, stem, 0, &mut files);
    files.sort();
    subtitle_files(
        name,
        videos,
        files.iter().enumerate().map(|(i, (s, _))| (i, s.as_str())),
    )
    .iter()
    .filter(|f| f.matched)
    .map(|f| {
        let mut dto = SubtitleFileDto::from(f);
        dto.length = files[f.index].1;
        (Track::Nearby(dir.join(&f.path)), dto)
    })
    .collect()
}

pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
    if !real_dirs(path.parent()?) || !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_SUBTITLE_BYTES as u64 {
        return None;
    }
    let mut data = Vec::new();
    file.take(MAX_SUBTITLE_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() <= MAX_SUBTITLE_BYTES).then_some(data)
}

pub(super) fn online(list: Vec<Caption>) -> Vec<(Track, SubtitleFileDto)> {
    list.into_iter()
        .map(|c| {
            let lang = torrentplayer_media::language(&c.language);
            let dto = SubtitleFileDto {
                file_index: 0,
                label: lang.map_or_else(|| c.language.to_uppercase(), |l| l.name.to_string()),
                language: Some(lang.map_or_else(|| c.language.clone(), |l| l.code.to_string())),
                file_name: c.name.clone(),
                matched: true,
                length: 0,
                forced: false,
                sdh: false,
            };
            (Track::Online(c), dto)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_siblings_and_subs_in_a_series_without_mixing_episodes() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().canonicalize().unwrap();
        let video = p.join("Sample.S01E01.mp4");
        fs::write(&video, b"sample").unwrap();
        fs::create_dir(p.join("Subs")).unwrap();
        for name in [
            "Sample.S01E01.en.srt",
            "Sample.S01E02.en.srt",
            "Subs/Sample.S01E01.zh-Hans.vtt",
            "Sample.S01E01.exe",
        ] {
            fs::write(p.join(name), b"1\n00:00:01,000 --> 00:00:03,000\nHi").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&video, p.join("Sample.S01E01.fr.srt")).unwrap();
        let mut registry = ExtraTracks::default();
        let rows = registry.register(nearby(&video, 2));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label, "English");
        assert_eq!(rows[1].label, "Chinese (Simplified)");
        fs::write(p.join("Sample.S01E01.de.srt"), b"new").unwrap();
        assert_eq!(
            registry.register(nearby(&video, 2))[1].file_index,
            rows[0].file_index
        );
        let Some(Track::Nearby(path)) = registry.get(rows[0].file_index) else {
            panic!()
        };
        assert_eq!(
            super::super::cues_dto(&read(&path).unwrap())
                .unwrap()
                .cues
                .len(),
            1
        );
        fs::remove_file(&path).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&video, &path).unwrap();
        assert!(read(&path).is_none());
        assert!(registry.get(0).is_none());
    }
}
