//! 磁盘缩略图缓存。
//!
//! 缓存文件放在 `%LOCALAPPDATA%\imageviewer\thumbs`，key 由
//! `路径 + 尺寸 + (mtime ^ size)` 计算，避免网络文件夹重复传输。
//! 写入使用临时文件 + rename，读取失败时静默回退到重新解码。

use std::path::{Path, PathBuf};

use crate::renderer::ThumbnailSurface;

const CACHE_SUBDIR: &str = "imageviewer";
const CACHE_LEAF: &str = "thumbs";
const CACHE_MAX_FILES: usize = 4096;

/// 返回磁盘缓存目录（不存在时尝试创建，并按数量上限做一次清理）。
pub fn cache_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(CACHE_SUBDIR).join(CACHE_LEAF);
    let _ = std::fs::create_dir_all(&dir);

    // 每个进程只清理一次，避免启动时反复扫描目录
    static PRUNE_ONCE: std::sync::Once = std::sync::Once::new();
    PRUNE_ONCE.call_once(|| prune(&dir));
    dir
}

fn prune(dir: &Path) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = read_dir
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("png") {
                return None;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|metadata| metadata.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((modified, path))
        })
        .collect();

    if entries.len() <= CACHE_MAX_FILES {
        return;
    }
    entries.sort_by_key(|(modified, _)| *modified);
    let remove_count = entries.len() - CACHE_MAX_FILES / 2;
    for (_, path) in entries.into_iter().take(remove_count) {
        let _ = std::fs::remove_file(path);
    }
}

/// FNV-1a 64 位哈希（无需引入第三方哈希库）。
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 计算缓存文件路径：`<hash(path+size+stamp)>_<size>.png`。
pub fn cache_path(cache_dir: &Path, source: &Path, size: u32, stamp: u64) -> PathBuf {
    let mut key = Vec::with_capacity(source.as_os_str().len() + 16);
    key.extend_from_slice(source.to_string_lossy().as_bytes());
    key.extend_from_slice(&size.to_le_bytes());
    key.extend_from_slice(&stamp.to_le_bytes());
    cache_dir.join(format!("{:016x}_{}.png", fnv1a64(&key), size))
}

/// 读取磁盘缓存；不存在或损坏时返回 `None`。
pub fn load(
    cache_dir: &Path,
    source: &Path,
    size: u32,
    stamp: u64,
) -> Option<ThumbnailSurface> {
    let path = cache_path(cache_dir, source, size, stamp);
    let bytes = std::fs::read(path).ok()?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    Some(ThumbnailSurface {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

/// 写入磁盘缓存（失败静默忽略，不影响主流程）。
pub fn store(
    cache_dir: &Path,
    source: &Path,
    size: u32,
    stamp: u64,
    surface: &ThumbnailSurface,
) {
    let path = cache_path(cache_dir, source, size, stamp);
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }

    let tmp = path.with_extension("png.tmp");
    // 直接编码原始 RGBA，避免 clone 出一份 RgbaImage
    let saved = image::save_buffer_with_format(
        &tmp,
        &surface.rgba,
        surface.width,
        surface.height,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .is_ok();
    if saved {
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_stable_and_sensitive_to_stamp() {
        let dir = Path::new("C:/images");
        let a = cache_path(dir, Path::new("C:/images/a.png"), 128, 1);
        let b = cache_path(dir, Path::new("C:/images/a.png"), 128, 1);
        let c = cache_path(dir, Path::new("C:/images/a.png"), 128, 2);
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn store_and_load_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let surface = ThumbnailSurface {
            width: 2,
            height: 2,
            rgba: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255],
        };
        let source = Path::new("C:/images/a.png");
        store(temp.path(), source, 2, 42, &surface);
        let loaded = load(temp.path(), source, 2, 42).expect("cache hit");
        assert_eq!(loaded.width, 2);
        assert_eq!(loaded.height, 2);
        assert_eq!(loaded.rgba, surface.rgba);

        // 不同 stamp 不应命中
        assert!(load(temp.path(), source, 2, 43).is_none());
    }
}
