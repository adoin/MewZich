//! Official-source, on-demand plugin distribution. Never receives a ChKSz key.
use crate::plugin_loader;
use mewzich_core::{
    identity::{valid_id, version_parts},
    plugins::{MAX_MANIFEST_BYTES, Manifest},
};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

pub const REPOSITORY_ID: u64 = 1478676940;
#[derive(Clone, Deserialize)]
pub struct Catalog {
    pub schema_version: u32,
    pub repository_id: u64,
    pub revision: String,
    pub plugins: Vec<Entry>,
}
#[derive(Clone, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub api_version: u32,
    pub platform: String,
    pub sha256: String,
    pub size: u64,
    pub asset_name: String,
    pub release_tag: String,
    pub asset_id: u64,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
    published_at: Option<String>,
}
#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
    size: u64,
}
#[derive(Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub repository_id: u64,
    pub sha256: String,
}
fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent("MewZich/0.1-plugin-market")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let allowed = attempt.url().scheme() == "https"
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "api.github.com"
                            | "github.com"
                            | "objects.githubusercontent.com"
                            | "release-assets.githubusercontent.com"
                    )
                );
            if allowed && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| "无法创建插件市场连接".into())
}
fn get(client: &Client, path: &str, binary: bool, limit: usize) -> Result<Vec<u8>, String> {
    let response = client
        .get(format!(
            "https://api.github.com/repositories/{REPOSITORY_ID}/{path}"
        ))
        .header(
            "Accept",
            if binary {
                "application/octet-stream"
            } else {
                "application/vnd.github+json"
            },
        )
        .send()
        .map_err(|_| "插件市场连接失败或超时")?;
    if !response.status().is_success() {
        return Err(format!(
            "插件市场返回 HTTP {}；可能尚未发行或 GitHub 限流，请稍后手动重试",
            response.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    response
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "读取插件市场响应失败")?;
    if bytes.len() > limit {
        return Err("插件市场响应超过大小上限".into());
    }
    Ok(bytes)
}
fn json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|_| "插件市场元数据格式无效".into())
}
fn checksum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn check_entry(entry: &Entry) -> Result<(), String> {
    if !valid_id(&entry.id)
        || version_parts(&entry.version).is_none()
        || entry.api_version != 1
        || entry.platform != "universal"
        || entry.size == 0
        || entry.size > MAX_MANIFEST_BYTES as u64
        || !valid_digest(&entry.sha256)
        || entry.asset_id == 0
        || entry.name.chars().count() > 48
        || entry.description.chars().count() > 240
    {
        return Err("插件身份、版本、兼容性或摘要无效".into());
    }
    if entry.release_tag != format!("{}/v{}", entry.id, entry.version)
        || entry.asset_name != format!("{}-{}.mew-plugin.json", entry.id, entry.version)
    {
        return Err("插件资产命名与身份不一致".into());
    }
    Ok(())
}
pub fn refresh() -> Result<Catalog, String> {
    let client = client()?;
    let latest = get(&client, "releases/latest", false, 1024 * 1024);
    let release = match latest.and_then(|bytes| json::<Release>(&bytes)) {
        Ok(release)
            if release.tag_name.starts_with("market/") && !release.draft && !release.prerelease =>
        {
            release
        }
        _ => {
            let releases: Vec<Release> = json(&get(
                &client,
                "releases?per_page=100",
                false,
                2 * 1024 * 1024,
            )?)?;
            releases
                .into_iter()
                .filter(|r| r.tag_name.starts_with("market/") && !r.draft && !r.prerelease)
                .max_by(|a, b| a.published_at.cmp(&b.published_at))
                .ok_or("插件市场尚未发布完整快照")?
        }
    };
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == "plugin-market.json" && a.size <= 1024 * 1024)
        .ok_or("市场快照缺少有效目录资产")?;
    let catalog: Catalog = json(&get(
        &client,
        &format!("releases/assets/{}", asset.id),
        true,
        1024 * 1024,
    )?)?;
    if catalog.schema_version != 2
        || catalog.repository_id != REPOSITORY_ID
        || catalog.plugins.len() > 32
        || catalog.revision.len() != 40
        || !catalog.revision.bytes().all(|b| b.is_ascii_hexdigit())
        || release.tag_name != format!("market/{}", catalog.revision)
    {
        return Err("市场版本、仓库身份或源码快照不匹配".into());
    }
    let mut seen = BTreeSet::new();
    for entry in &catalog.plugins {
        check_entry(entry)?;
        if !seen.insert(&entry.id) {
            return Err("市场中有重复插件身份".into());
        }
    }
    Ok(catalog)
}

pub fn read_active(directory: &Path) -> Result<(Installed, String), String> {
    let info = fs::symlink_metadata(directory).map_err(|_| "无法读取插件存储目录")?;
    if !info.is_dir() || info.file_type().is_symlink() {
        return Err("插件存储目录不可使用符号链接".into());
    }
    let bytes = limited_file(&directory.join("active.json"), 4096)?;
    let active: Installed = json(&bytes)?;
    if !valid_id(&active.id)
        || version_parts(&active.version).is_none()
        || !valid_digest(&active.sha256)
        || directory.file_name().and_then(|n| n.to_str()) != Some(active.id.as_str())
        || active.repository_id != REPOSITORY_ID
    {
        return Err("插件安装记录身份或来源无效".into());
    }
    let bytes = limited_file(
        &directory.join(format!("{}.mew-plugin.json", active.version)),
        MAX_MANIFEST_BYTES,
    )?;
    if checksum(&bytes) != active.sha256 {
        return Err("已安装插件的 SHA-256 校验失败".into());
    }
    let source = String::from_utf8(bytes).map_err(|_| "插件清单不是 UTF-8")?;
    let manifest = Manifest::parse(&source)?;
    if manifest.id != active.id || manifest.version != active.version {
        return Err("插件清单与安装记录不一致".into());
    }
    Ok((active, source))
}
fn limited_file(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let info = fs::symlink_metadata(path).map_err(|_| "无法读取插件文件")?;
    if !info.is_file() || info.file_type().is_symlink() || info.len() > limit as u64 {
        return Err("插件文件类型或大小无效".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "无法读取插件文件")?;
    if bytes.len() > limit {
        return Err("插件文件超过上限".into());
    }
    Ok(bytes)
}
pub fn install(entry: &Entry) -> Result<(), String> {
    check_entry(entry)?;
    let root = plugin_loader::directory()?;
    fs::create_dir_all(&root).map_err(|_| "无法创建插件目录")?;
    // A manually installed plugin keeps its source. Require explicit removal first.
    for file in fs::read_dir(&root)
        .map_err(|_| "无法读取插件目录")?
        .take(256)
        .filter_map(Result::ok)
    {
        if file
            .file_name()
            .to_string_lossy()
            .ends_with(".mew-plugin.json")
            && let Ok(bytes) = limited_file(&file.path(), MAX_MANIFEST_BYTES)
            && let Ok(source) = String::from_utf8(bytes)
            && Manifest::parse(&source).is_ok_and(|m| m.id == entry.id)
        {
            return Err("同 ID 的本地插件已存在，请先移除本地清单再选择市场来源".into());
        }
    }
    let directory = root.join(&entry.id);
    match fs::symlink_metadata(&directory) {
        Ok(info) => {
            if !info.is_dir() || info.file_type().is_symlink() {
                return Err("插件存储目录不可使用符号链接".into());
            }
            // Failed first installs may leave an empty directory without active.json.
            let empty = fs::read_dir(&directory)
                .map_err(|_| "无法读取插件版本目录")?
                .next()
                .transpose()
                .map_err(|_| "无法读取插件版本目录")?
                .is_none();
            if !empty {
                let (active, _) = read_active(&directory)?;
                if version_parts(&entry.version) < version_parts(&active.version) {
                    return Err("市场不会自动降级插件".into());
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("无法读取插件存储目录".into()),
    }
    // Do not create a version directory until the download has passed validation.
    let client = client()?;
    let release: Release = json(&get(
        &client,
        &format!("releases/tags/{}", entry.release_tag.replace('/', "%2F")),
        false,
        1024 * 1024,
    )?)?;
    if release.draft || release.prerelease || release.tag_name != entry.release_tag {
        return Err("插件发行状态无效".into());
    }
    let asset = release
        .assets
        .iter()
        .find(|a| a.id == entry.asset_id && a.name == entry.asset_name && a.size == entry.size)
        .ok_or("插件资产不属于指定发行或大小不匹配")?;
    let bytes = get(
        &client,
        &format!("releases/assets/{}", asset.id),
        true,
        MAX_MANIFEST_BYTES,
    )?;
    if bytes.len() as u64 != entry.size || checksum(&bytes) != entry.sha256 {
        return Err("插件下载大小或 SHA-256 校验失败".into());
    }
    let source = std::str::from_utf8(&bytes).map_err(|_| "插件清单不是 UTF-8")?;
    let manifest = Manifest::parse(source)?;
    if manifest.id != entry.id
        || manifest.version != entry.version
        || manifest.api_version != entry.api_version
    {
        return Err("插件清单身份与市场目录不一致".into());
    }
    if !directory.exists() {
        fs::create_dir(&directory).map_err(|_| "无法创建插件版本目录")?;
    }
    let destination = directory.join(format!("{}.mew-plugin.json", entry.version));
    if destination.exists() {
        if limited_file(&destination, MAX_MANIFEST_BYTES)? != bytes {
            return Err("已存在同版本的不同内容，拒绝覆盖".into());
        }
    } else {
        let mut file =
            tempfile::NamedTempFile::new_in(&directory).map_err(|_| "无法创建插件临时文件")?;
        file.write_all(&bytes).map_err(|_| "无法保存插件")?;
        file.persist_noclobber(destination)
            .map_err(|_| "无法保存不可变插件版本")?;
    }
    let active = Installed {
        id: entry.id.clone(),
        version: entry.version.clone(),
        repository_id: REPOSITORY_ID,
        sha256: entry.sha256.clone(),
    };
    let mut file =
        tempfile::NamedTempFile::new_in(&directory).map_err(|_| "无法保存插件激活记录")?;
    serde_json::to_writer(file.as_file_mut(), &active).map_err(|_| "无法保存插件激活记录")?;
    file.flush().map_err(|_| "无法刷新插件激活记录")?;
    file.persist(directory.join("active.json"))
        .map_err(|_| "无法激活插件；原版本仍保留")?;
    Ok(())
}
