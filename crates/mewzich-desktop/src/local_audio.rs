use crate::storage::Download;
use mewzich_core::{Platform, Track, lyrics::Lyrics};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub fn import(paths: Vec<PathBuf>) -> Result<Vec<Download>, String> {
    if paths.is_empty() || paths.len() > 256 {
        return Err("一次可导入 1–256 个本地音频文件".into());
    }
    let mut imports = Vec::new();
    for path in paths {
        let path = path.canonicalize().map_err(|_| "所选本地文件不存在")?;
        let metadata = fs::metadata(&path).map_err(|_| "无法读取本地音频文件")?;
        if !metadata.is_file() || metadata.len() == 0 {
            return Err("请选择非空的本地音频文件".into());
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("音频文件名无法读取")?;
        let (singer, title) = name
            .split_once(" - ")
            .map(|(a, t)| (a.to_owned(), t.to_owned()))
            .unwrap_or_else(|| ("本地音频".into(), name.to_owned()));
        let id = format!("{:x}", Sha256::digest(path.to_string_lossy().as_bytes()));
        imports.push(Download {
            track: Track {
                id,
                platform: Platform::Local,
                name: title,
                singer,
                album: String::new(),
                duration_secs: None,
            },
            path,
        });
    }
    Ok(imports)
}
pub fn lyrics(audio: &Path) -> Result<Lyrics, String> {
    let read = |extension: &str| -> Result<String, String> {
        let path = audio.with_extension(extension);
        if !path.exists() {
            return Ok(String::new());
        }
        let mut text = String::new();
        fs::File::open(path)
            .and_then(|file| file.take(1024 * 1024 + 1).read_to_string(&mut text))
            .map_err(|_| "无法读取本地歌词，需为 UTF-8 文本")?;
        if text.len() > 1024 * 1024 {
            return Err("本地歌词文件超过 1 MiB".into());
        }
        Ok(text.trim_start_matches('\u{feff}').to_owned())
    };
    Ok(Lyrics::select(&read("yrc")?, &read("lrc")?, "", ""))
}
