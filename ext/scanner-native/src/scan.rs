//! A capture session, the items it holds, and the plain files it writes out.

use std::fmt::Write as _;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::assemble::{render, Block, Kind};

/// The kind of an item in a capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Scan,
    Image,
    Pdf,
    Note,
}

/// One item in a capture: a camera scan, an imported image, a PDF, or a note.
#[derive(Debug, Clone)]
pub struct Item {
    pub kind: ItemKind,
    pub name: String,
    /// JPEG bytes for scan/image items.
    pub photo: Option<Vec<u8>>,
    /// Recognised blocks for scan/image items.
    pub blocks: Vec<Block>,
    /// The raw markdown for note items (and extracted PDF text, when any).
    pub markdown: Option<String>,
    /// The PDF bytes for pdf items.
    pub pdf: Option<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

impl Item {
    fn scan(name: impl Into<String>, photo: Vec<u8>, blocks: Vec<Block>, width: u32, height: u32) -> Self {
        Item { kind: ItemKind::Scan, name: name.into(), photo: Some(photo), blocks, markdown: None, pdf: None, width, height }
    }

    fn image(name: impl Into<String>, photo: Vec<u8>, blocks: Vec<Block>, width: u32, height: u32) -> Self {
        Item { kind: ItemKind::Image, name: name.into(), photo: Some(photo), blocks, markdown: None, pdf: None, width, height }
    }

    fn note(name: impl Into<String>, markdown: String) -> Self {
        Item { kind: ItemKind::Note, name: name.into(), photo: None, blocks: Vec::new(), markdown: Some(markdown), pdf: None, width: 0, height: 0 }
    }

    fn pdf(name: impl Into<String>, pdf: Vec<u8>, markdown: Option<String>) -> Self {
        Item { kind: ItemKind::Pdf, name: name.into(), photo: None, blocks: Vec::new(), markdown, pdf: Some(pdf), width: 0, height: 0 }
    }

    /// A one-line count of what the item holds, for history cards.
    pub fn summary(&self) -> String {
        match self.kind {
            ItemKind::Scan | ItemKind::Image => {
                if self.blocks.is_empty() {
                    "scan".to_owned()
                } else {
                    format!("{} blocks extracted", self.blocks.len())
                }
            }
            ItemKind::Pdf => "PDF".to_owned(),
            ItemKind::Note => "Markdown note".to_owned(),
        }
    }
}

/// A capture, as a draft or a saved document.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub items: Vec<Item>,
    pub started: u64,
    pub updated: u64,
    pub saved: bool,
    pub folder: Option<String>,
}

impl Session {
    pub fn new() -> Self {
        let now = now();
        Session {
            id: new_id(),
            name: String::new(),
            tags: Vec::new(),
            items: Vec::new(),
            started: now,
            updated: now,
            saved: false,
            folder: None,
        }
    }

    pub fn add_scan(&mut self, photo: Vec<u8>, blocks: Vec<Block>, width: u32, height: u32) {
        let n = self.items.len() + 1;
        self.items.push(Item::scan(format!("Page {n} · Scan"), photo, blocks, width, height));
        self.touch();
    }

    pub fn add_image(&mut self, name: String, photo: Vec<u8>, blocks: Vec<Block>, width: u32, height: u32) {
        self.items.push(Item::image(name, photo, blocks, width, height));
        self.touch();
    }

    pub fn add_note(&mut self, markdown: String) {
        let n = self.items.iter().filter(|i| i.kind == ItemKind::Note).count() + 1;
        self.items.push(Item::note(format!("Note {n}"), markdown));
        self.touch();
    }

    pub fn add_pdf(&mut self, name: String, pdf: Vec<u8>, markdown: Option<String>) {
        self.items.push(Item::pdf(name, pdf, markdown));
        self.touch();
    }

    pub fn remove_item(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
            self.touch();
        }
    }

    pub fn move_item(&mut self, index: usize, dir: i32) {
        let to = if dir < 0 { index.checked_sub(1) } else { index.checked_add(1) };
        if let Some(to) = to {
            if to < self.items.len() && index < self.items.len() {
                self.items.swap(index, to);
                self.touch();
            }
        }
    }

    pub fn touch(&mut self) {
        self.updated = now();
    }
}

fn new_id() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{now:x}")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The `_chunks.json` label for a block's kind.
pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Heading => "heading",
        Kind::Text => "paragraph",
        Kind::List => "list",
        Kind::Code => "code",
    }
}

/// Renders blocks as a simple HTML fragment (headings, lists, paragraphs, code).
pub fn render_html(blocks: &[Block]) -> String {
    let mut out = String::new();
    let mut list_open = false;
    for block in blocks {
        match block.kind {
            Kind::Heading => {
                if list_open {
                    out.push_str("</ul>\n");
                    list_open = false;
                }
                let level = block.level.max(1);
                let _ = write!(out, "<h{level}>{}</h{level}>\n", escape(&block.text));
            }
            Kind::List => {
                if !list_open {
                    out.push_str("<ul>\n");
                    list_open = true;
                }
                let _ = write!(out, "<li>{}</li>\n", escape(&block.text));
            }
            Kind::Text => {
                if list_open {
                    out.push_str("</ul>\n");
                    list_open = false;
                }
                let _ = write!(out, "<p>{}</p>\n", escape(&block.text));
            }
            Kind::Code => {
                if list_open {
                    out.push_str("</ul>\n");
                    list_open = false;
                }
                let _ = write!(out, "<pre><code>{}</code></pre>\n", escape(&block.text));
            }
        }
    }
    if list_open {
        out.push_str("</ul>\n");
    }
    out.trim_end().to_owned()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The text of one item, as Markdown.
fn item_markdown(item: &Item) -> String {
    match item.kind {
        ItemKind::Scan | ItemKind::Image => render(&item.blocks),
        ItemKind::Note | ItemKind::Pdf => item.markdown.clone().unwrap_or_default(),
    }
}

/// The joined Markdown of every item, scans read in order.
pub fn joined_markdown(session: &Session) -> String {
    let scan_count = session.items.iter().filter(|i| matches!(i.kind, ItemKind::Scan | ItemKind::Image)).count();
    let mut out = String::new();
    let mut page = 0;
    for (i, item) in session.items.iter().enumerate() {
        let text = item_markdown(item).trim().to_owned();
        if text.is_empty() {
            continue;
        }
        if i > 0 {
            out.push_str("\n\n");
        }
        match item.kind {
            ItemKind::Scan | ItemKind::Image if scan_count > 1 => {
                page += 1;
                let _ = write!(out, "--- page {} ---\n\n{}", page, text);
            }
            _ => out.push_str(&text),
        }
    }
    out.trim_end().to_owned()
}

/// The chunks of every item, in reading order across the session.
fn chunks_json(session: &Session) -> serde_json::Value {
    let pages: Vec<serde_json::Value> = session
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let chunks: Vec<serde_json::Value> = match item.kind {
                ItemKind::Scan | ItemKind::Image => item
                    .blocks
                    .iter()
                    .enumerate()
                    .map(|(j, b)| {
                        json!({
                            "id": j + 1,
                            "type": kind_label(b.kind),
                            "text": b.text,
                            "bbox": [b.bbox.x0, b.bbox.y0, b.bbox.x1, b.bbox.y1],
                        })
                    })
                    .collect(),
                ItemKind::Note | ItemKind::Pdf => vec![json!({
                    "id": 1,
                    "type": "paragraph",
                    "text": item.markdown.clone().unwrap_or_default(),
                })],
            };
            json!({ "page": i + 1, "chunks": chunks })
        })
        .collect();
    json!({ "pages": pages })
}

/// The session metadata.
fn metadata_json(session: &Session, name: &str) -> serde_json::Value {
    json!({
        "name": name,
        "model": "PP-OCRv6-tiny",
        "tags": session.tags,
        "pages": session.items.iter().enumerate().map(|(i, p)| json!({
            "page": i + 1,
            "kind": format!("{:?}", p.kind).to_lowercase(),
            "width": p.width,
            "height": p.height,
            "lines": p.blocks.len(),
        })).collect::<Vec<_>>(),
    })
}

/// A name for the capture, from its title or the clock.
pub fn title(session: &Session) -> String {
    let t = session.name.trim();
    if !t.is_empty() {
        return t.chars().take(40).collect();
    }
    format!("scan-{}", session.started)
}

/// The files of a session: their name relative to the output directory, and
/// their bytes.
pub fn output_files(session: &Session) -> Vec<(String, Vec<u8>)> {
    let name = title(session);
    let markdown = joined_markdown(session);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    files.push((format!("{name}.md"), format!("{markdown}\n").into_bytes()));

    let mut html = String::new();
    for item in &session.items {
        match item.kind {
            ItemKind::Scan | ItemKind::Image => html.push_str(&render_html(&item.blocks)),
            ItemKind::Note | ItemKind::Pdf => {
                let _ = write!(html, "<p>{}</p>\n", escape(item.markdown.as_deref().unwrap_or_default()));
            }
        }
        html.push('\n');
    }
    files.push((format!("{name}.html"), html.into_bytes()));
    files.push((
        format!("{name}_chunks.json"),
        format!("{}\n", serde_json::to_string_pretty(&chunks_json(session)).unwrap()).into_bytes(),
    ));
    files.push((
        format!("{name}_metadata.json"),
        format!("{}\n", serde_json::to_string_pretty(&metadata_json(session, &name)).unwrap()).into_bytes(),
    ));
    for (i, item) in session.items.iter().enumerate() {
        if let Some(photo) = &item.photo {
            files.push((format!("page-{}.jpg", i + 1), photo.clone()));
        }
        if let Some(pdf) = &item.pdf {
            files.push((format!("document-{}.pdf", i + 1), pdf.clone()));
        }
    }
    files
}

/// Writes the session to `dir` and returns the directory written (tests only).
#[cfg(test)]
pub fn write_output(dir: &Path, session: &Session) -> std::io::Result<PathBuf> {
    let name = title(session);
    let target = dir.join(&name);
    fs::create_dir_all(&target)?;

    for (relative, bytes) in output_files(session) {
        fs::write(target.join(&relative), bytes)?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::{Bbox, Block, Kind};

    fn block(kind: Kind, level: u8, text: &str) -> Block {
        Block { kind, level, text: text.to_owned(), bbox: Bbox { x0: 0.0, y0: 0.0, x1: 10.0, y1: 10.0 } }
    }

    fn session() -> Session {
        let mut s = Session::new();
        s.name = "Title".to_owned();
        s
    }

    #[test]
    fn renders_html_with_code() {
        let blocks = vec![
            block(Kind::Heading, 1, "Title"),
            block(Kind::List, 0, "one"),
            block(Kind::Text, 0, "A <b>paragraph</b>"),
            block(Kind::Code, 0, "let x = 1;"),
        ];
        assert_eq!(
            render_html(&blocks),
            "<h1>Title</h1>\n<ul>\n<li>one</li>\n</ul>\n<p>A &lt;b&gt;paragraph&lt;/b&gt;</p>\n<pre><code>let x = 1;</code></pre>"
        );
    }

    #[test]
    fn joins_scan_and_note() {
        let mut s = session();
        s.add_scan(vec![], vec![block(Kind::Text, 0, "page one")], 1, 1);
        s.add_note("a note\nwith two lines".to_owned());
        assert_eq!(joined_markdown(&s), "page one\n\na note\nwith two lines");
    }

    #[test]
    fn writes_all_output_files() {
        let mut s = session();
        s.add_scan(vec![1, 2, 3], vec![block(Kind::Heading, 1, "Title")], 1, 1);
        s.add_note("second page".to_owned());
        let dir = std::env::temp_dir().join(format!("scan-test-{}", std::process::id()));
        let out = write_output(&dir, &s).unwrap();
        let name = "Title";
        for file in [
            format!("{name}.md"),
            format!("{name}.html"),
            format!("{name}_chunks.json"),
            format!("{name}_metadata.json"),
            "page-1.jpg".to_owned(),
        ] {
            assert!(out.join(&file).is_file(), "missing {file}");
        }
        let md = std::fs::read_to_string(out.join(format!("{name}.md"))).unwrap();
        assert!(md.contains("# Title") && md.contains("second page"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
