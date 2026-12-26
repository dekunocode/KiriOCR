//! Persistent OCR history store (up to 50 recent items, searchable, instant re-copy & re-format,
//! pinned item protection, and lightweight PNG thumbnails under `%APPDATA%\KiriOCR\thumbs\`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::RgbaImage;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

use crate::formatter::{FormatMode, OcrDocument};
use crate::settings::app_data_dir;

pub const MAX_HISTORY_ITEMS: usize = 50;
pub const THUMB_MAX_SIDE: u32 = 480;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: u64,
    pub timestamp_epoch: u64,
    pub source_label: String,
    pub ocr_language: String,
    pub mode: FormatMode,
    pub document: OcrDocument,
    pub text: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_file: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryStore {
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    /// Allocates the next monotonic entry ID without inserting yet (used to name thumbnail files).
    pub fn peek_next_id(&self) -> u64 {
        self.next_id.max(
            self.entries
                .iter()
                .map(|e| e.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        )
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn push_entry(
        &mut self,
        source_label: impl Into<String>,
        ocr_language: impl Into<String>,
        mode: FormatMode,
        document: OcrDocument,
        text: impl Into<String>,
    ) -> HistoryEntry {
        self.push_entry_with_thumb(source_label, ocr_language, mode, document, text, None)
            .0
    }

    /// Inserts a new unpinned entry, sorts pinned entries above unpinned ones, and enforces the
    /// 50-item cap while protecting pinned entries from rotation.
    /// Returns `(inserted_entry, evicted_thumb_files)` so the caller can delete evicted thumbnails.
    pub fn push_entry_with_thumb(
        &mut self,
        source_label: impl Into<String>,
        ocr_language: impl Into<String>,
        mode: FormatMode,
        document: OcrDocument,
        text: impl Into<String>,
        thumb_file: Option<String>,
    ) -> (HistoryEntry, Vec<String>) {
        let id = self.peek_next_id();
        self.next_id = id.saturating_add(1);

        let entry = HistoryEntry {
            id,
            timestamp_epoch: now_epoch_secs(),
            source_label: source_label.into(),
            ocr_language: ocr_language.into(),
            mode,
            document,
            text: text.into(),
            pinned: false,
            thumb_file,
        };
        self.entries.insert(0, entry.clone());
        self.sort_entries();
        let evicted = self.enforce_cap_protecting(Some(entry.id));
        (entry, evicted)
    }

    /// Keeps pinned entries at the top (newest first), followed by unpinned entries (newest first).
    pub fn sort_entries(&mut self) {
        self.entries.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.id.cmp(&a.id))
        });
    }

    /// Enforces `MAX_HISTORY_ITEMS` by evicting the oldest **unpinned** entries while never
    /// evicting pinned entries (or `protect_id` if provided, e.g. a brand-new capture when all 50
    /// slots are already pinned). Returns thumbnail filenames of evicted entries.
    pub fn enforce_cap(&mut self) -> Vec<String> {
        self.enforce_cap_protecting(None)
    }

    fn enforce_cap_protecting(&mut self, protect_id: Option<u64>) -> Vec<String> {
        let mut evicted_thumbs = Vec::new();
        while self.entries.len() > MAX_HISTORY_ITEMS {
            // Find the oldest unpinned entry (from the tail) that is not protected.
            let victim = self
                .entries
                .iter()
                .rposition(|e| !e.pinned && Some(e.id) != protect_id);
            let Some(idx) = victim else {
                break;
            };
            let removed = self.entries.remove(idx);
            if let Some(tf) = removed.thumb_file {
                evicted_thumbs.push(tf);
            }
        }
        evicted_thumbs
    }

    /// Toggles pin state for `id`, re-sorts entries, and enforces cap if unpinning exceeds limit.
    /// Returns `Some((new_pinned_state, evicted_thumb_files))`.
    pub fn toggle_pin(&mut self, id: u64) -> Option<(bool, Vec<String>)> {
        let new_state = {
            let entry = self.entries.iter_mut().find(|e| e.id == id)?;
            entry.pinned = !entry.pinned;
            entry.pinned
        };
        self.sort_entries();
        let evicted = self.enforce_cap();
        Some((new_state, evicted))
    }

    pub fn update_entry_text(&mut self, id: u64, mode: FormatMode, text: &str) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.mode = mode;
            entry.text = text.to_string();
        }
    }

    pub fn get(&self, id: u64) -> Option<&HistoryEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn remove(&mut self, id: u64) -> bool {
        self.remove_entry(id).is_some()
    }

    pub fn remove_entry(&mut self, id: u64) -> Option<HistoryEntry> {
        let pos = self.entries.iter().position(|e| e.id == id)?;
        Some(self.entries.remove(pos))
    }

    /// Removes all unpinned entries (protecting pinned ones) and returns removed thumbnail files.
    /// If only pinned entries remain, returns `(false, vec![])` so the caller knows nothing unpinned
    /// was left to clear.
    pub fn clear_unpinned(&mut self) -> (bool, Vec<String>) {
        let mut removed_thumbs = Vec::new();
        let before = self.entries.len();
        self.entries.retain(|e| {
            if e.pinned {
                true
            } else {
                if let Some(tf) = &e.thumb_file {
                    removed_thumbs.push(tf.clone());
                }
                false
            }
        });
        (self.entries.len() != before, removed_thumbs)
    }

    pub fn filter(&self, query: &str) -> Vec<&HistoryEntry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|e| {
                e.text.to_lowercase().contains(&q)
                    || e.source_label.to_lowercase().contains(&q)
                    || e.ocr_language.to_lowercase().contains(&q)
            })
            .collect()
    }
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn history_path() -> PathBuf {
    app_data_dir().join("history.json")
}

pub fn thumbs_dir() -> PathBuf {
    app_data_dir().join("thumbs")
}

fn is_safe_thumb_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\', '\0'])
        && !name.contains("..")
        && name.ends_with(".png")
}

pub fn thumb_path_in(dir: &Path, thumb_file: &str) -> Option<PathBuf> {
    is_safe_thumb_filename(thumb_file).then(|| dir.join(thumb_file))
}

pub fn thumb_path(thumb_file: &str) -> Option<PathBuf> {
    thumb_path_in(&thumbs_dir(), thumb_file)
}

/// Saves a lightweight resized PNG thumbnail (`<= 480px` long side) under `dir` atomically.
pub fn save_thumbnail_in(dir: &Path, entry_id: u64, img: &RgbaImage) -> Result<String, String> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err("Cannot save thumbnail for empty image.".into());
    }
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create thumbs directory: {e}"))?;

    let resized = if w > THUMB_MAX_SIDE || h > THUMB_MAX_SIDE {
        let scale = (THUMB_MAX_SIDE as f32 / w as f32).min(THUMB_MAX_SIDE as f32 / h as f32);
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        image::imageops::resize(img, nw, nh, FilterType::Triangle)
    } else {
        img.clone()
    };

    let filename = format!("thumb_{entry_id}.png");
    let final_path = dir.join(&filename);
    let tmp_path = dir.join(format!("thumb_{entry_id}.png.tmp"));

    resized
        .save_with_format(&tmp_path, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode thumbnail PNG: {e}"))?;
    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    if let Err(err) = fs::rename(&tmp_path, &final_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to finalize thumbnail PNG: {err}"));
    }
    Ok(filename)
}

pub fn save_thumbnail(entry_id: u64, img: &RgbaImage) -> Result<String, String> {
    save_thumbnail_in(&thumbs_dir(), entry_id, img)
}

pub fn delete_thumbnail_in(dir: &Path, thumb_file: &str) {
    if let Some(path) = thumb_path_in(dir, thumb_file) {
        let _ = fs::remove_file(path);
    }
}

pub fn delete_thumbnails(thumb_files: &[String]) {
    let dir = thumbs_dir();
    for tf in thumb_files {
        delete_thumbnail_in(&dir, tf);
    }
}

/// Removes any orphan PNG or `.tmp` files in `dir` that are not referenced by `entries`.
pub fn cleanup_orphan_thumbnails_in(dir: &Path, entries: &[HistoryEntry]) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let live: HashSet<&str> = entries
        .iter()
        .filter_map(|e| e.thumb_file.as_deref())
        .collect();
    for item in read_dir.flatten() {
        let path = item.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if (name.ends_with(".png") || name.ends_with(".png.tmp")) && !live.contains(name) {
            let _ = fs::remove_file(&path);
        }
    }
}

pub fn cleanup_orphan_thumbnails(entries: &[HistoryEntry]) {
    cleanup_orphan_thumbnails_in(&thumbs_dir(), entries);
}

pub fn load_history() -> HistoryStore {
    let store = load_history_from(&history_path());
    cleanup_orphan_thumbnails(&store.entries);
    store
}

pub fn load_history_from(path: &Path) -> HistoryStore {
    let Ok(raw) = fs::read_to_string(path) else {
        return HistoryStore::default();
    };
    let mut store = serde_json::from_str::<HistoryStore>(&raw).unwrap_or_default();
    store.sort_entries();
    let _ = store.enforce_cap();
    store
}

pub fn save_history(store: &HistoryStore) -> Result<(), String> {
    save_history_to(&history_path(), store)
}

pub fn save_history_to(path: &Path, store: &HistoryStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create history directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(store)
        .map_err(|e| format!("Failed to serialize history: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Failed to write temp history: {e}"))?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to replace history file: {err}"));
    }
    Ok(())
}

/// Formats a compact relative timestamp (e.g. `たった今`, `5分前`, `2時間前` / `Just now`, `5m ago`).
pub fn format_relative_time(timestamp_epoch: u64, now_epoch: u64, is_ja: bool) -> String {
    let diff = now_epoch.saturating_sub(timestamp_epoch);
    if diff < 60 {
        if is_ja {
            "たった今".into()
        } else {
            "Just now".into()
        }
    } else if diff < 3600 {
        let m = diff / 60;
        if is_ja {
            format!("{m}分前")
        } else {
            format!("{m}m ago")
        }
    } else if diff < 86_400 {
        let h = diff / 3600;
        if is_ja {
            format!("{h}時間前")
        } else {
            format!("{h}h ago")
        }
    } else {
        let d = diff / 86_400;
        if is_ja {
            format!("{d}日前")
        } else {
            format!("{d}d ago")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_dir(label: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kiriocr_history_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn enforces_max_cap_and_filters_case_insensitively() {
        let mut store = HistoryStore::default();
        for i in 0..60 {
            store.push_entry(
                format!("src-{i}"),
                "ja",
                FormatMode::Standard,
                OcrDocument::default(),
                format!("Item number {i} 東京"),
            );
        }
        assert_eq!(store.entries.len(), MAX_HISTORY_ITEMS);
        // Most recent item is first
        assert!(store.entries[0].text.contains("59"));

        let hits = store.filter("ITEM NUMBER 55");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source_label, "src-55");

        let jp_hits = store.filter("東京");
        assert_eq!(jp_hits.len(), MAX_HISTORY_ITEMS);

        let id = hits[0].id;
        assert!(store.remove(id));
        assert!(store.get(id).is_none());
        assert_eq!(store.entries.len(), MAX_HISTORY_ITEMS - 1);
    }

    #[test]
    fn persists_and_reloads_history_cleanly() {
        let dir = unique_dir("persist");
        let path = dir.join("history.json");

        let mut store = HistoryStore::default();
        store.push_entry(
            "invoice.png",
            "ja",
            FormatMode::TableTsv,
            OcrDocument::default(),
            "品名\t金額",
        );
        save_history_to(&path, &store).unwrap();

        let loaded = load_history_from(&path);
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].source_label, "invoice.png");
        assert_eq!(loaded.entries[0].mode, FormatMode::TableTsv);
        assert_eq!(loaded.entries[0].text, "品名\t金額");
        assert!(!loaded.entries[0].pinned);
        assert!(loaded.entries[0].thumb_file.is_none());

        // Legacy JSON without `pinned` / `thumb_file` / `image_width` deserializes cleanly
        let legacy_json = r#"{
            "next_id": 2,
            "entries": [{
                "id": 1,
                "timestamp_epoch": 1700000000,
                "source_label": "legacy.png",
                "ocr_language": "ja",
                "mode": "standard",
                "document": {"language": "ja", "lines": []},
                "text": "レガシー履歴"
            }]
        }"#;
        fs::write(&path, legacy_json).unwrap();
        let legacy = load_history_from(&path);
        assert_eq!(legacy.entries.len(), 1);
        assert_eq!(legacy.entries[0].text, "レガシー履歴");
        assert!(!legacy.entries[0].pinned);
        assert_eq!(legacy.entries[0].document.image_width, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pinned_entries_stay_on_top_survive_50_item_rotation_and_clean_evicted_thumbs() {
        let dir = unique_dir("pin_thumbs");
        let thumbs = dir.join("thumbs");
        let img = RgbaImage::from_pixel(64, 48, image::Rgba([40, 120, 220, 255]));

        let mut store = HistoryStore::default();

        // Push 2 early items and pin them both.
        let mut pinned_ids = Vec::new();
        for i in 0..2 {
            let next_id = store.peek_next_id();
            let tf = save_thumbnail_in(&thumbs, next_id, &img).unwrap();
            let (entry, evicted) = store.push_entry_with_thumb(
                format!("pinned-{i}"),
                "PP-OCRv6",
                FormatMode::Standard,
                OcrDocument::default(),
                format!("Important note {i}"),
                Some(tf),
            );
            assert!(evicted.is_empty());
            let (is_pinned, _) = store.toggle_pin(entry.id).unwrap();
            assert!(is_pinned);
            pinned_ids.push(entry.id);
        }

        // Push 60 more unpinned items with thumbnails -> 12 unpinned items should be evicted.
        let mut total_evicted = 0usize;
        for i in 0..60 {
            let next_id = store.peek_next_id();
            let tf = save_thumbnail_in(&thumbs, next_id, &img).unwrap();
            let (_entry, evicted) = store.push_entry_with_thumb(
                format!("shot-{i}"),
                "PP-OCRv6",
                FormatMode::Standard,
                OcrDocument::default(),
                format!("Unpinned item {i}"),
                Some(tf),
            );
            for ev in &evicted {
                delete_thumbnail_in(&thumbs, ev);
            }
            total_evicted += evicted.len();
        }

        assert_eq!(store.entries.len(), MAX_HISTORY_ITEMS);
        assert_eq!(total_evicted, 12);

        // Both pinned items remain at the very top and their thumbnails still exist on disk.
        assert!(store.entries[0].pinned);
        assert!(store.entries[1].pinned);
        for pid in &pinned_ids {
            let e = store.get(*pid).expect("pinned entry must survive rotation");
            let tf = e.thumb_file.as_deref().unwrap();
            assert!(thumbs.join(tf).is_file());
        }

        // Disk thumbnail count matches live entries exactly (no leaked files).
        let disk_pngs = fs::read_dir(&thumbs)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("png"))
            .count();
        assert_eq!(disk_pngs, MAX_HISTORY_ITEMS);

        // Clear unpinned keeps pinned items and deletes all unpinned thumbnails.
        let (cleared, removed_thumbs) = store.clear_unpinned();
        assert!(cleared);
        assert_eq!(removed_thumbs.len(), MAX_HISTORY_ITEMS - 2);
        for tf in &removed_thumbs {
            delete_thumbnail_in(&thumbs, tf);
        }
        assert_eq!(store.entries.len(), 2);

        // Orphan cleanup removes stray files without touching live pinned thumbnails.
        fs::write(thumbs.join("thumb_orphan.png"), b"junk").unwrap();
        cleanup_orphan_thumbnails_in(&thumbs, &store.entries);
        assert!(!thumbs.join("thumb_orphan.png").exists());
        assert!(thumbs.join(store.entries[0].thumb_file.as_deref().unwrap()).is_file());

        // Path traversal filenames are rejected by thumb_path_in.
        assert!(thumb_path_in(&thumbs, "../evil.png").is_none());
        assert!(thumb_path_in(&thumbs, "sub/thumb_1.png").is_none());
        assert!(thumb_path_in(&thumbs, "thumb_1.exe").is_none());
        assert!(thumb_path_in(&thumbs, "thumb_1.png").is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_50_pinned_entries_still_protect_pins_and_keep_latest_capture() {
        let mut store = HistoryStore::default();
        for i in 0..MAX_HISTORY_ITEMS {
            let e = store.push_entry(
                format!("pin-{i}"),
                "PP-OCRv6",
                FormatMode::Standard,
                OcrDocument::default(),
                format!("Pinned {i}"),
            );
            store.toggle_pin(e.id).unwrap();
        }
        assert_eq!(store.entries.len(), MAX_HISTORY_ITEMS);
        let (newest, evicted) = store.push_entry_with_thumb(
            "fresh",
            "PP-OCRv6",
            FormatMode::Standard,
            OcrDocument::default(),
            "Brand new OCR",
            None,
        );
        assert!(evicted.is_empty());
        assert!(store.get(newest.id).is_some());
        assert_eq!(store.entries.iter().filter(|e| e.pinned).count(), MAX_HISTORY_ITEMS);
    }
}
