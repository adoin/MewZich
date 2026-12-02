use directories::ProjectDirs;
use mewzich_core::plugins::{MAX_MANIFEST_BYTES, MAX_PLUGINS, Registry};
use std::{fs, io::Read, path::PathBuf};

pub fn directory() -> Result<PathBuf, String> {
    ProjectDirs::from("com", "mewzich", "MewZich")
        .map(|p| p.data_local_dir().join("plugins"))
        .ok_or("无法找到用户插件目录".into())
}
pub fn load() -> Registry {
    let mut registry = Registry::default();
    let directory = match directory() {
        Ok(p) => p,
        Err(error) => {
            registry.errors.push(error);
            return registry;
        }
    };
    if fs::create_dir_all(&directory).is_err() {
        registry.errors.push("无法创建用户插件目录".into());
        return registry;
    }
    let entries = match fs::read_dir(directory) {
        Ok(e) => e,
        Err(_) => {
            registry.errors.push("无法读取用户插件目录".into());
            return registry;
        }
    };
    let mut entries: Vec<_> = entries.take(256).filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if registry.plugins.len() >= MAX_PLUGINS {
            registry.errors.push("最多加载 32 个插件".into());
            break;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let label = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() && path.join("active.json").exists() {
            match crate::market::read_active(&path) {
                Ok((_, source)) => registry.add(&source, &label),
                Err(error) => registry.errors.push(format!("{label}: {error}")),
            }
        } else if kind.is_file() && label.ends_with(".mew-plugin.json") {
            let source = fs::File::open(&path).and_then(|f| {
                let mut data = String::new();
                f.take((MAX_MANIFEST_BYTES + 1) as u64)
                    .read_to_string(&mut data)?;
                Ok(data)
            });
            match source {
                Ok(source) => registry.add(&source, &label),
                Err(_) => registry.errors.push(format!("{label}: 无法读取清单")),
            }
        }
    }
    registry
}
