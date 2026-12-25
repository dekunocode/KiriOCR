//! Persistent OCR history store (up to 50 recent items, searchable, instant re-copy & re-format).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::formatter::{FormatMode, OcrDocument};
use crate::settings::app_data_dir;

pub const MAX_HISTORY_ITEMS: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: u64,
    pub timestamp_epoch: u64,
    pub source_label: String,
    pub ocr_language: String,
    pub mode: FormatMode,
    pub document: OcrDocument,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryStore {
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn push_entry(
        &mut self,
        source_label: impl Into<String>,
        ocr_language: impl Into<String>,
        mode: FormatMode,
        document: OcrDocument,
        text: impl Into<String>,
    ) -> HistoryEntry {
        let id = self.next_id.max(
            self.entries
                .iter()
                .map(|e| e.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        );
        self.next_id = id.saturating_add(1);

        let entry = HistoryEntry {
            id,
            timestamp_epoch: now_epoch_secs(),
            source_label: source_label.into(),
            ocr_language: ocr_language.into(),
            mode,
            document,
            text: text.into(),
        };
        self.entries.insert(0, entry.clone());
        if self.entries.len() > MAX_HISTORY_ITEMS {
            self.entries.truncate(MAX_HISTORY_ITEMS);
        }
        entry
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

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    pub fn clear(&mut self) {
        self.entries.clear();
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

pub fn load_history() -> HistoryStore {
    load_history_from(&history_path())
}

pub fn load_history_from(path: &Path) -> HistoryStore {
    let Ok(raw) = fs::read_to_string(path) else {
        return HistoryStore::default();
    };
    let mut store = serde_json::from_str::<HistoryStore>(&raw).unwrap_or_default();
    if store.entries.len() > MAX_HISTORY_ITEMS {
        store.entries.truncate(MAX_HISTORY_ITEMS);
    }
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

        let _ = fs::remove_dir_all(&dir);
    }
}
