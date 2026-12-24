//! The app's Rust, an nshm of its own (`nsh.json` `"dependencies"`): what
//! `App.tsx` imports from `scanner-native`. Their TypeScript declarations are
//! generated from these types into `.nsh/types/scanner-native.d.ts`.

mod assemble;
mod ocr;
mod scan;
mod storage;
mod store;

use std::fs;
use std::sync::{Mutex, OnceLock};

use nsh_core::prelude::*;

use crate::assemble::{blocks, Block, Bbox, Kind};
use crate::ocr::{Orient, Recognizer};
use crate::scan::{Item, Session};

/// What the nshm exports to TSX, imported from `scanner-native`.
#[native_module("scanner-native")]
fn native(registry: &mut Registry) {
    registry.module::<Ocr>();
}

/// On-device text recognition and the capture session, exposed to TSX.
#[module]
pub struct Ocr;

static RECOGNIZER: OnceLock<Mutex<Recognizer>> = OnceLock::new();
static ORIENT: OnceLock<Mutex<Orient>> = OnceLock::new();
static SESSION: Mutex<Session> = Mutex::new(Session {
    id: String::new(),
    name: String::new(),
    tags: Vec::new(),
    items: Vec::new(),
    started: 0,
    updated: 0,
    saved: false,
    folder: None,
});
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

struct Pending {
    image: image::RgbImage,
    /// The clockwise rotation applied so far, in degrees.
    orientation: u32,
}

/// The current capture, for the preview screen.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Preview {
    /// A `data:image/jpeg;base64,…` URI of the page.
    pub data_uri: String,
    /// The clockwise rotation applied, in degrees.
    pub orientation: u32,
}

/// One block of recognised text, for the block editor.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BlockIO {
    /// `"heading"`, `"paragraph"`, `"list"`, or `"code"`.
    pub kind: String,
    /// The heading level (1 or 2); 0 otherwise.
    pub level: u32,
    /// The block's text, without Markdown markers.
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// One item of a session, for the UI.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ItemView {
    /// `"scan"`, `"image"`, `"pdf"`, or `"note"`.
    pub kind: String,
    pub name: String,
    pub blocks: Vec<BlockIO>,
    /// The note text (or PDF text when extracted).
    pub markdown: String,
    /// A `data:image/jpeg;base64,…` thumbnail for scan/image items.
    pub photo_uri: String,
    pub has_photo: bool,
    pub summary: String,
}

/// The current capture session, for the UI.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SessionView {
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub saved: bool,
    pub folder: String,
    pub items: Vec<ItemView>,
}

/// One entry of the history list.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HistoryEntry {
    pub id: String,
    pub name: String,
    pub saved: bool,
    pub folder: String,
    pub updated: u64,
    pub tags: Vec<String>,
    pub snippet: String,
    pub item_count: u32,
    pub kinds: String,
}

fn recognizer() -> &'static Mutex<Recognizer> {
    RECOGNIZER.get_or_init(|| {
        static DET: &[u8] = include_bytes!("../models/pp-ocrv6_tiny_det.onnx");
        static REC: &[u8] = include_bytes!("../models/pp-ocrv6_tiny_rec.onnx");
        static DICT: &str = include_str!("../models/ppocrv6_tiny_dict.txt");
        let recognizer = Recognizer::new(DET, REC, DICT).expect("failed to load the OCR models");
        Mutex::new(recognizer)
    })
}

fn orient() -> &'static Mutex<Orient> {
    ORIENT.get_or_init(|| {
        static ORI: &[u8] = include_bytes!("../models/pp-lcnet_x1_0_doc_ori.onnx");
        let orient = Orient::new(ORI).expect("failed to load the orientation model");
        Mutex::new(orient)
    })
}

fn with_session(f: impl FnOnce(&mut Session)) {
    let mut session = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut session);
}

fn snapshot<R>(f: impl FnOnce(&Session) -> R) -> R {
    let session = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    f(&session)
}

/// Rotates clockwise by `degrees` (a multiple of 90).
fn rotate_cw(img: &image::RgbImage, degrees: u32) -> image::RgbImage {
    match degrees % 360 {
        90 => image::imageops::rotate90(img),
        180 => image::imageops::rotate180(img),
        270 => image::imageops::rotate270(img),
        _ => img.clone(),
    }
}

fn encode_jpeg(img: &image::RgbImage) -> Vec<u8> {
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Jpeg)
        .expect("encode jpeg");
    buf
}

fn data_uri(img: &image::RgbImage) -> String {
    use base64::Engine;
    let bytes = encode_jpeg(img);
    format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn jpeg_data_uri(bytes: &[u8]) -> String {
    use base64::Engine;
    format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn preview(pending: &Pending) -> Preview {
    Preview { data_uri: data_uri(&pending.image), orientation: pending.orientation }
}

fn recognize_jpeg(jpeg: &[u8]) -> Result<(Vec<Block>, u32, u32), String> {
    let recognizer = recognizer().lock().unwrap();
    let (lines, width, height) = recognizer.recognize_sized(jpeg)?;
    Ok((blocks(&lines), width, height))
}

/// Trims the near-white margins around a page, keeping a little padding.
fn trim_margins(img: &image::RgbImage) -> image::RgbImage {
    use image::GenericImageView;
    let (w, h) = img.dimensions();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0u32, 0u32);
    let mut found = false;
    for (x, y, p) in img.enumerate_pixels() {
        let brightness = (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
        if brightness < 240 {
            found = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if !found {
        return img.clone();
    }
    let pad = 8u32;
    min_x = min_x.saturating_sub(pad);
    min_y = min_y.saturating_sub(pad);
    max_x = (max_x + pad).min(w - 1);
    max_y = (max_y + pad).min(h - 1);
    let cw = max_x - min_x + 1;
    let ch = max_y - min_y + 1;
    if cw == 0 || ch == 0 {
        return img.clone();
    }
    img.view(min_x, min_y, cw, ch).to_image()
}

/// Paints a white circle at normalized (`x`, `y`), radius about 3% of width.
fn paint_white(img: &mut image::RgbImage, x: f32, y: f32) {
    let (w, h) = img.dimensions();
    let cx = (x.clamp(0.0, 1.0) * w as f32) as i32;
    let cy = (y.clamp(0.0, 1.0) * h as f32) as i32;
    let r = (0.03 * w as f32).max(6.0) as i32;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                let px = cx + dx;
                let py = cy + dy;
                if px >= 0 && py >= 0 && px < w as i32 && py < h as i32 {
                    img.put_pixel(px as u32, py as u32, image::Rgb([255, 255, 255]));
                }
            }
        }
    }
}

/// Extracts the text of a PDF (best effort), or an error when it has none or
/// cannot be read.
fn extract_pdf_text(bytes: &[u8]) -> Result<String, String> {
    let doc = lopdf::Document::load_mem(bytes).map_err(|e| e.to_string())?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    doc.extract_text(&pages).map_err(|e| e.to_string())
}

/// Orients raw photo bytes upright and returns their JPEG.
fn upright_jpeg(photo: Vec<u8>) -> Result<Vec<u8>, String> {
    let image = image::load_from_memory(&photo).map_err(|e| e.to_string())?.to_rgb8();
    let detected = orient().lock().unwrap().angle(&image)?;
    let upright = rotate_cw(&image, (360 - detected) % 360);
    Ok(encode_jpeg(&upright))
}

fn block_to_io(b: &Block) -> BlockIO {
    BlockIO {
        kind: scan::kind_label(b.kind).to_owned(),
        level: b.level as u32,
        text: b.text.clone(),
        x0: b.bbox.x0,
        y0: b.bbox.y0,
        x1: b.bbox.x1,
        y1: b.bbox.y1,
    }
}

fn io_to_block(io: &BlockIO) -> Block {
    Block {
        kind: match io.kind.as_str() {
            "heading" => Kind::Heading,
            "list" => Kind::List,
            "code" => Kind::Code,
            _ => Kind::Text,
        },
        level: io.level as u8,
        text: io.text.clone(),
        bbox: Bbox { x0: io.x0, y0: io.y0, x1: io.x1, y1: io.y1 },
    }
}

fn item_view(item: &Item) -> ItemView {
    ItemView {
        kind: format!("{:?}", item.kind).to_lowercase(),
        name: item.name.clone(),
        blocks: item.blocks.iter().map(block_to_io).collect(),
        markdown: item.markdown.clone().unwrap_or_default(),
        photo_uri: item.photo.as_deref().map(jpeg_data_uri).unwrap_or_default(),
        has_photo: item.photo.is_some(),
        summary: item.summary(),
    }
}

fn session_view(session: &Session) -> SessionView {
    SessionView {
        id: session.id.clone(),
        name: session.name.clone(),
        tags: session.tags.clone(),
        saved: session.saved,
        folder: session.folder.clone().unwrap_or_default(),
        items: session.items.iter().map(item_view).collect(),
    }
}

fn history_entry(s: &store::Summary) -> HistoryEntry {
    HistoryEntry {
        id: s.id.clone(),
        name: s.name.clone(),
        saved: s.saved,
        folder: s.folder.clone(),
        updated: s.updated,
        tags: s.tags.clone(),
        snippet: s.snippet.clone(),
        item_count: s.item_count as u32,
        kinds: s.kinds.clone(),
    }
}

#[module]
impl Ocr {
    /// The current session, in full, for the UI.
    pub fn state() -> SessionView {
        snapshot(session_view)
    }

    /// Starts a new, empty capture session.
    pub fn new_capture() -> SessionView {
        *PENDING.lock().unwrap() = None;
        *SESSION.lock().unwrap() = Session::new();
        snapshot(session_view)
    }

    /// Loads a draft or saved capture by id.
    pub fn load_capture(id: String) -> Result<SessionView, String> {
        let session = store::load(&id)?;
        *SESSION.lock().unwrap() = session;
        *PENDING.lock().unwrap() = None;
        Ok(snapshot(session_view))
    }

    /// Opens the camera, captures a page, turns it upright automatically, and
    /// returns a preview. Rejects with `cancelled` when the user backs out.
    pub async fn capture() -> Result<Preview, String> {
        let mut request = nsh_extra::camera::PhotoRequest::default();
        request.max_dimension = Some(nsh_core::geometry::DevicePixels(2048));
        let photo = nsh_extra::camera::take_photo(request).await.map_err(|e| e.to_string())?;
        let Some(photo) = photo else {
            return Err("cancelled".to_owned());
        };
        let bytes: Vec<u8> = photo.data.as_ref().to_vec();

        blocking(move || -> Result<Preview, String> {
            let image = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgb8();
            let detected = orient().lock().unwrap().angle(&image)?;
            let upright = rotate_cw(&image, (360 - detected) % 360);
            let orientation = (360 - detected) % 360;
            let pending = Pending { image: upright, orientation };
            let out = preview(&pending);
            *PENDING.lock().unwrap() = Some(pending);
            Ok(out)
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Rotates the pending capture 90° clockwise and returns the new preview.
    pub async fn rotate() -> Result<Preview, String> {
        blocking(move || -> Result<Preview, String> {
            let mut guard = PENDING.lock().unwrap();
            let Some(pending) = guard.as_mut() else {
                return Err("no capture to rotate".to_owned());
            };
            pending.image = rotate_cw(&pending.image, 90);
            pending.orientation = (pending.orientation + 90) % 360;
            Ok(preview(pending))
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Discards the pending capture.
    pub fn discard() {
        *PENDING.lock().unwrap() = None;
    }

    /// Trims the blank margins around the pending capture (auto-crop).
    pub async fn auto_crop() -> Result<Preview, String> {
        blocking(move || -> Result<Preview, String> {
            let mut guard = PENDING.lock().unwrap();
            let Some(pending) = guard.as_mut() else {
                return Err("no capture to crop".to_owned());
            };
            pending.image = trim_margins(&pending.image);
            Ok(preview(pending))
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Paints a white brush stroke at normalized (`x`, `y`) over the pending
    /// capture, to erase a mark. Cheap (in-memory); call `refresh` to re-encode.
    pub fn erase(x: f32, y: f32) {
        let mut guard = PENDING.lock().unwrap();
        if let Some(pending) = guard.as_mut() {
            paint_white(&mut pending.image, x, y);
        }
    }

    /// Re-encodes the pending capture and returns its preview.
    pub fn refresh() -> Result<Preview, String> {
        let guard = PENDING.lock().unwrap();
        let Some(pending) = guard.as_ref() else {
            return Err("no capture".to_owned());
        };
        Ok(preview(pending))
    }

    /// Reads the pending capture, OCRs it, adds it to the session as a scan,
    /// and returns the updated session.
    pub async fn commit() -> Result<SessionView, String> {
        let (jpeg, blocks, width, height) = blocking(move || -> Result<(Vec<u8>, Vec<Block>, u32, u32), String> {
            let image = PENDING.lock().unwrap().take().ok_or("no capture to use")?.image;
            let jpeg = encode_jpeg(&image);
            let (blocks, width, height) = recognize_jpeg(&jpeg)?;
            Ok((jpeg, blocks, width, height))
        })
        .await
        .map_err(|e| e.to_string())??;

        with_session(|s| {
            s.add_scan(jpeg, blocks, width, height);
            let _ = store::save(s);
        });
        Ok(snapshot(session_view))
    }

    /// Adds a markdown note to the session.
    pub fn add_note(text: String) -> SessionView {
        with_session(|s| {
            s.add_note(text);
            let _ = store::save(s);
        });
        snapshot(session_view)
    }

    /// OCRs an imported image (a scan someone else made) and adds it to the
    /// session.
    pub async fn ocr_image(bytes: Vec<u8>, name: String) -> Result<SessionView, String> {
        let (upright, blocks, width, height) = blocking(move || -> Result<(Vec<u8>, Vec<Block>, u32, u32), String> {
            let upright = upright_jpeg(bytes)?;
            let (blocks, width, height) = recognize_jpeg(&upright)?;
            Ok((upright, blocks, width, height))
        })
        .await
        .map_err(|e| e.to_string())??;

        with_session(|s| {
            s.add_image(name, upright, blocks, width, height);
            let _ = store::save(s);
        });
        Ok(snapshot(session_view))
    }

    /// Attaches an imported PDF to the session, extracting its text (when it
    /// has any) so it becomes searchable and editable.
    pub fn attach_pdf(bytes: Vec<u8>, name: String) -> SessionView {
        let markdown = extract_pdf_text(&bytes).ok().filter(|t| !t.trim().is_empty());
        with_session(|s| {
            s.add_pdf(name, bytes, markdown);
            let _ = store::save(s);
        });
        snapshot(session_view)
    }

    /// Sets the document name.
    pub fn set_name(name: String) -> SessionView {
        with_session(|s| {
            s.name = name;
            s.touch();
            let _ = store::save(s);
        });
        snapshot(session_view)
    }

    /// Adds a tag (deduplicated).
    pub fn add_tag(tag: String) -> SessionView {
        with_session(|s| {
            let tag = tag.trim().trim_start_matches('#').to_owned();
            if !tag.is_empty() && !s.tags.contains(&tag) {
                s.tags.push(tag);
                s.touch();
                let _ = store::save(s);
            }
        });
        snapshot(session_view)
    }

    /// Removes a tag.
    pub fn remove_tag(tag: String) -> SessionView {
        with_session(|s| {
            s.tags.retain(|t| t != &tag);
            s.touch();
            let _ = store::save(s);
        });
        snapshot(session_view)
    }

    /// Removes an item by index.
    pub fn remove_item(index: u32) -> SessionView {
        with_session(|s| {
            s.remove_item(index as usize);
            let _ = store::save(s);
        });
        snapshot(session_view)
    }

    /// Moves an item up (`dir` -1) or down (`dir` 1).
    pub fn move_item(index: u32, dir: i32) -> SessionView {
        with_session(|s| {
            s.move_item(index as usize, dir);
            let _ = store::save(s);
        });
        snapshot(session_view)
    }

    /// Replaces an item's blocks with the corrected ones from the block editor.
    pub fn set_item_blocks(index: u32, blocks: Vec<BlockIO>) -> SessionView {
        with_session(|s| {
            if let Some(item) = s.items.get_mut(index as usize) {
                item.blocks = blocks.iter().map(io_to_block).collect();
                s.touch();
                let _ = store::save(s);
            }
        });
        snapshot(session_view)
    }

    /// Sets an item's markdown text (a note, or a PDF's text).
    pub fn set_item_markdown(index: u32, markdown: String) -> SessionView {
        with_session(|s| {
            if let Some(item) = s.items.get_mut(index as usize) {
                item.markdown = Some(markdown);
                s.touch();
                let _ = store::save(s);
            }
        });
        snapshot(session_view)
    }

    /// Persists the current session as a draft and returns it.
    pub fn save_draft() -> SessionView {
        with_session(|s| {
            s.touch();
            let _ = store::save(s);
        });
        snapshot(session_view)
    }

    /// Asks where to put the files, writes them there, and marks the capture
    /// saved. Rejects with `cancelled` when the user backs out of the picker.
    pub async fn finish() -> Result<SessionView, String> {
        let uri = storage::pick_folder().await?;
        let uri2 = uri.clone();
        let name = blocking(move || -> Result<String, String> {
            let (name, files) = snapshot(|s| (scan::title(s), scan::output_files(s)));
            storage::save_to_tree(&uri2, &name, &files)?;
            Ok(name)
        })
        .await
        .map_err(|e| e.to_string())??;

        with_session(|s| {
            s.name = if s.name.trim().is_empty() { name } else { s.name.clone() };
            s.saved = true;
            s.folder = Some(uri);
            s.touch();
            let _ = store::save(s);
        });
        Ok(snapshot(session_view))
    }

    /// Writes the capture's text files and opens the native share sheet.
    pub async fn export() -> Result<String, String> {
        let (name, files) = snapshot(|s| (scan::title(s), scan::output_files(s)));
        let dir = nsh_core::data_dir()
            .ok_or("no data directory")?
            .join("enoki")
            .join("export");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut paths = Vec::new();
        for (fname, bytes) in &files {
            if fname.ends_with(".md") || fname.ends_with(".html") {
                let p = dir.join(fname);
                fs::write(&p, bytes).map_err(|e| e.to_string())?;
                paths.push(p);
            }
        }
        let mut req = nsh_extra::share::ShareRequest::new().title(name.clone());
        for p in paths {
            req = req.file(p);
        }
        nsh_extra::share::show(req).await.map_err(|e| e.to_string())?;
        Ok(name)
    }

    /// The history list: drafts and saved captures, most recent first.
    pub fn history() -> Vec<HistoryEntry> {
        store::list().iter().map(history_entry).collect()
    }

    /// Deletes a capture from history.
    pub fn delete_capture(id: String) -> Vec<HistoryEntry> {
        let _ = store::delete(&id);
        store::list().iter().map(history_entry).collect()
    }
}
