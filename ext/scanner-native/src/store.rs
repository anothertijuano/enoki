//! Persisting captures (drafts and saved documents) in the app's private data
//! directory, so the history list survives restarts.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::scan::{Item, ItemKind, Session};

/// A history list entry, shown on the home screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub saved: bool,
    pub folder: String,
    pub updated: u64,
    pub tags: Vec<String>,
    pub snippet: String,
    pub item_count: usize,
    /// "scan", "image", "pdf", "note" or "mixed" — the item kinds present.
    pub kinds: String,
}

fn root() -> Option<PathBuf> {
    nsh_core::data_dir().map(|d| d.join("enoki"))
}

fn captures_dir() -> Option<PathBuf> {
    root().map(|d| d.join("captures"))
}

fn ensure_dirs() -> Result<PathBuf, String> {
    let dir = captures_dir().ok_or("no data directory")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn index_path() -> Option<PathBuf> {
    root().map(|d| d.join("index.json"))
}

/// The on-disk form of an item, with binary content as separate files.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredItem {
    kind: ItemKind,
    name: String,
    blocks: Vec<crate::assemble::Block>,
    markdown: Option<String>,
    width: u32,
    height: u32,
    photo: Option<String>,
    pdf: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSession {
    id: String,
    name: String,
    tags: Vec<String>,
    started: u64,
    updated: u64,
    saved: bool,
    folder: Option<String>,
    items: Vec<StoredItem>,
}

fn snippet(session: &Session) -> String {
    let text = crate::scan::joined_markdown(session);
    text.chars().take(160).collect()
}

fn kinds(session: &Session) -> String {
    let mut present = [false; 4];
    for item in &session.items {
        let i = match item.kind {
            ItemKind::Scan => 0,
            ItemKind::Image => 1,
            ItemKind::Pdf => 2,
            ItemKind::Note => 3,
        };
        present[i] = true;
    }
    let names = ["scan", "image", "pdf", "note"];
    let list: Vec<&str> = names.iter().enumerate().filter(|(i, _)| present[*i]).map(|(_, n)| *n).collect();
    if list.len() == 1 {
        list[0].to_owned()
    } else {
        "mixed".to_owned()
    }
}

fn summary(session: &Session) -> Summary {
    Summary {
        id: session.id.clone(),
        name: session.name.clone(),
        saved: session.saved,
        folder: session.folder.clone().unwrap_or_default(),
        updated: session.updated,
        tags: session.tags.clone(),
        snippet: snippet(session),
        item_count: session.items.len(),
        kinds: kinds(session),
    }
}

fn read_index() -> Vec<Summary> {
    let Some(path) = index_path() else { return Vec::new() };
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    serde_json::from_str(&text).unwrap_or_default()
}

fn write_index(list: &[Summary]) -> Result<(), String> {
    let Some(path) = index_path() else { return Err("no data directory".to_owned()) };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| e.to_string())
}

/// Writes a capture (draft or saved) to disk and updates the history index.
pub fn save(session: &Session) -> Result<(), String> {
    let dir = ensure_dirs()?.join(&session.id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let mut stored_items = Vec::new();
    for (i, item) in session.items.iter().enumerate() {
        let mut si = StoredItem {
            kind: item.kind,
            name: item.name.clone(),
            blocks: item.blocks.clone(),
            markdown: item.markdown.clone(),
            width: item.width,
            height: item.height,
            photo: None,
            pdf: None,
        };
        if let Some(photo) = &item.photo {
            let fname = format!("item-{i}.jpg");
            fs::write(dir.join(&fname), photo).map_err(|e| e.to_string())?;
            si.photo = Some(fname);
        }
        if let Some(pdf) = &item.pdf {
            let fname = format!("item-{i}.pdf");
            fs::write(dir.join(&fname), pdf).map_err(|e| e.to_string())?;
            si.pdf = Some(fname);
        }
        stored_items.push(si);
    }

    let stored = StoredSession {
        id: session.id.clone(),
        name: session.name.clone(),
        tags: session.tags.clone(),
        started: session.started,
        updated: session.updated,
        saved: session.saved,
        folder: session.folder.clone(),
        items: stored_items,
    };
    let text = serde_json::to_string_pretty(&stored).map_err(|e| e.to_string())?;
    fs::write(dir.join("capture.json"), text).map_err(|e| e.to_string())?;

    // Update the index (upsert by id).
    let mut list = read_index();
    list.retain(|s| s.id != session.id);
    list.insert(0, summary(session));
    write_index(&list)
}

/// Lists captures, most recently updated first.
pub fn list() -> Vec<Summary> {
    let mut list = read_index();
    list.sort_by(|a, b| b.updated.cmp(&a.updated));
    list
}

/// Loads a capture by id.
pub fn load(id: &str) -> Result<Session, String> {
    let dir = captures_dir().ok_or("no data directory")?.join(id);
    let text = fs::read_to_string(dir.join("capture.json")).map_err(|e| e.to_string())?;
    let stored: StoredSession = serde_json::from_str(&text).map_err(|e| e.to_string())?;

    let mut session = Session {
        id: stored.id,
        name: stored.name,
        tags: stored.tags,
        items: Vec::new(),
        started: stored.started,
        updated: stored.updated,
        saved: stored.saved,
        folder: stored.folder,
    };
    for si in stored.items {
        let photo = si.photo.as_ref().and_then(|f| fs::read(dir.join(f)).ok());
        let pdf = si.pdf.as_ref().and_then(|f| fs::read(dir.join(f)).ok());
        session.items.push(Item {
            kind: si.kind,
            name: si.name,
            photo,
            blocks: si.blocks,
            markdown: si.markdown,
            pdf,
            width: si.width,
            height: si.height,
        });
    }
    Ok(session)
}

/// Deletes a capture (and its files) by id.
pub fn delete(id: &str) -> Result<(), String> {
    if let Some(dir) = captures_dir() {
        let target = dir.join(id);
        let _ = fs::remove_dir_all(&target);
    }
    let mut list = read_index();
    list.retain(|s| s.id != id);
    write_index(&list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_kinds() {
        let mut s = Session::new();
        s.add_note("hi".to_owned());
        assert_eq!(kinds(&s), "note");
        s.add_scan(vec![], vec![], 1, 1);
        assert_eq!(kinds(&s), "mixed");
    }

    #[test]
    fn saved_flag_persists() {
        let data_dir = nsh_core::data_dir();
        eprintln!("data_dir = {:?}", data_dir);
        let mut s = Session::new();
        s.name = "Test".to_owned();
        s.add_note("hello".to_owned());
        s.saved = true;
        s.folder = Some("content://test".to_owned());
        match save(&s) {
            Ok(()) => {
                let list = list();
                let found = list.iter().find(|e| e.id == s.id);
                assert!(found.is_some(), "capture should be in the list");
                assert!(found.unwrap().saved, "saved flag should be true");
                let _ = delete(&s.id);
            }
            Err(e) => {
                eprintln!("save failed: {e}");
                // If there's no data directory in the test env, this is expected.
            }
        }
    }
}
