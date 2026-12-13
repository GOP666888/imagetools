use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

/// 缩略图缓存键：只由路径 + 尺寸决定，查询时不再访问文件系统
/// （SMB/UNC 下每次 `metadata` 都是一次网络往返）。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThumbnailKey {
    pub path: PathBuf,
    pub size: u32,
}

#[derive(Debug, Clone)]
pub struct CachedThumbnail {
    pub key: ThumbnailKey,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug)]
struct CacheEntry {
    image: Arc<CachedThumbnail>,
    last_used: u64,
}

/// 缩略图内存 LRU 缓存。
///
/// * `get` / `contains` 只做内存查询，绝不触发 I/O；
/// * 真正的解码在后台线程完成，通过 `insert` 写回；
/// * 条目以 `Arc` 共享，命中时不再整块克隆 RGBA（修 P2-3）。
#[derive(Debug)]
pub struct ThumbnailCache {
    capacity: usize,
    tick: u64,
    entries: HashMap<ThumbnailKey, CacheEntry>,
}

impl ThumbnailCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(8),
            tick: 0,
            entries: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.tick = 0;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, path: &Path, size: u32) -> bool {
        self.entries
            .contains_key(&ThumbnailKey { path: path.to_path_buf(), size })
    }

    /// 内存命中：更新 LRU 时间并返回共享引用，不做任何文件系统访问。
    pub fn get(&mut self, path: &Path, size: u32) -> Option<Arc<CachedThumbnail>> {
        self.tick = self.tick.saturating_add(1);
        let key = ThumbnailKey { path: path.to_path_buf(), size };
        let entry = self.entries.get_mut(&key)?;
        entry.last_used = self.tick;
        Some(Arc::clone(&entry.image))
    }

    /// 写入后台线程解码完成的缩略图，并按容量淘汰最久未使用的条目。
    pub fn insert(&mut self, image: CachedThumbnail) {
        self.tick = self.tick.saturating_add(1);
        let key = image.key.clone();
        self.entries.insert(
            key,
            CacheEntry {
                image: Arc::new(image),
                last_used: self.tick,
            },
        );
        self.evict_if_needed();
    }

    fn evict_if_needed(&mut self) {
        while self.entries.len() > self.capacity {
            let Some(key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.entries.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_respects_capacity_floor() {
        let cache = ThumbnailCache::new(1);
        assert!(cache.capacity >= 8);
    }

    #[test]
    fn insert_and_get_roundtrip_without_io() {
        let mut cache = ThumbnailCache::new(8);
        let key = ThumbnailKey { path: PathBuf::from("a.png"), size: 64 };
        cache.insert(CachedThumbnail {
            key: key.clone(),
            width: 4,
            height: 4,
            rgba: vec![0; 4 * 4 * 4],
        });

        assert!(cache.contains(Path::new("a.png"), 64));
        assert!(cache.get(Path::new("a.png"), 64).is_some());
        // 尺寸不同不命中
        assert!(!cache.contains(Path::new("a.png"), 128));
        assert!(cache.get(Path::new("a.png"), 128).is_none());
        // 不存在的路径不命中
        assert!(cache.get(Path::new("missing.png"), 64).is_none());
    }

    #[test]
    fn eviction_keeps_capacity() {
        let mut cache = ThumbnailCache::new(8);
        for index in 0..20u32 {
            let path = PathBuf::from(format!("{index}.png"));
            cache.insert(CachedThumbnail {
                key: ThumbnailKey { path, size: 64 },
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            });
        }
        assert_eq!(cache.len(), 8);
    }
}
