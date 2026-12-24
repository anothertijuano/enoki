//! Turns recognised lines of one page into the Markdown text Micelio keeps,
//! and into the layout blocks (chunks) reported beside it.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// A bounding box in pixels of the upright page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bbox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Bbox {
    fn height(self) -> f32 {
        self.y1 - self.y0
    }
    fn top(self) -> f32 {
        self.y0
    }
    fn left(self) -> f32 {
        self.x0
    }
    fn width(self) -> f32 {
        self.x1 - self.x0
    }
    fn union(self, other: Bbox) -> Bbox {
        Bbox {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// A recognised line. `chars` holds one confidence per character of `text`,
/// used to mark uncertain words; `None` marks nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub bbox: Bbox,
    pub chars: Option<Vec<f32>>,
}

/// The kind of a layout block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Heading,
    List,
    Text,
    Code,
}

/// A layout block: one heading, one list item, one paragraph, or one code
/// block, in reading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub kind: Kind,
    /// The heading level (1 or 2); 0 for non-headings.
    pub level: u8,
    /// The plain text, without Markdown markers.
    pub text: String,
    pub bbox: Bbox,
}

/// A word is uncertain when its least certain character is below this.
const UNCERTAIN: f32 = 0.5;

/// Heading levels as a ratio over the body text height.
const HEADING2: f32 = 1.3;
const HEADING1: f32 = 1.7;

/// A vertical gap larger than this fraction of the body height breaks a paragraph.
const PARAGRAPH_GAP: f32 = 0.75;

/// A line this much wider than the widest is a title or heading that spans columns.
const WIDE: f32 = 0.7;

/// Assembles one page into Markdown, in reading order (tests only).
#[cfg(test)]
pub fn assemble(lines: &[Line]) -> String {
    render(&blocks(lines))
}

/// Groups lines into reading-order blocks, reading each column in full before
/// the next.
pub fn blocks(lines: &[Line]) -> Vec<Block> {
    if lines.is_empty() {
        return Vec::new();
    }
    let all: Vec<&Line> = lines.iter().collect();
    let body = body_height(&all);
    let min_x = lines.iter().map(|l| l.bbox.x0).fold(f32::INFINITY, f32::min);
    let max_x = lines.iter().map(|l| l.bbox.x1).fold(f32::NEG_INFINITY, f32::max);
    let page_width = max_x - min_x;
    let groups = column_groups(lines, page_width);
    if groups.len() <= 1 {
        return blocks_single(&all, body);
    }

    let spanning: Vec<&Line> = lines.iter().filter(|l| l.bbox.width() > WIDE * page_width).collect();
    let mut out = blocks_single(&spanning, body);
    for group in &groups {
        out.extend(blocks_single(group, body));
    }
    out
}

/// Splits lines into columns, left to right. Lines wide enough to span columns
/// are left out; they are read separately.
fn column_groups(lines: &[Line], page_width: f32) -> Vec<Vec<&Line>> {
    let mut narrow: Vec<&Line> = lines.iter().filter(|l| l.bbox.width() <= WIDE * page_width).collect();
    narrow.sort_by(|a, b| a.bbox.left().partial_cmp(&b.bbox.left()).unwrap_or(Ordering::Equal));

    let mut groups: Vec<Vec<&Line>> = Vec::new();
    for line in narrow {
        let mut placed = false;
        for group in &mut groups {
            if group.iter().any(|l| x_overlap(l, line)) {
                group.push(line);
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push(vec![line]);
        }
    }
    groups
}

fn x_overlap(a: &Line, b: &Line) -> bool {
    a.bbox.x1 > b.bbox.x0 && b.bbox.x1 > a.bbox.x0
}

/// Reads a single column top-to-bottom, then left-to-right within a row.
fn blocks_single(lines: &[&Line], body: f32) -> Vec<Block> {
    if lines.is_empty() {
        return Vec::new();
    }
    let mut sorted: Vec<&Line> = lines.to_vec();
    sorted.sort_by(|a, b| {
        a.bbox
            .top()
            .partial_cmp(&b.bbox.top())
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.bbox.left().partial_cmp(&b.bbox.left()).unwrap_or(Ordering::Equal))
    });

    let mut out: Vec<Block> = Vec::new();
    let mut pending: Vec<(&Line, String)> = Vec::new();
    let mut prev_bottom: Option<f32> = None;

    for line in sorted {
        let marked = mark_uncertain(line);
        if let Some(bottom) = prev_bottom {
            if line.bbox.top() - bottom > body * PARAGRAPH_GAP {
                flush(&mut out, &mut pending);
            }
        }
        if let Some(level) = heading_level(line.bbox.height(), body) {
            flush(&mut out, &mut pending);
            out.push(Block { kind: Kind::Heading, level, text: marked, bbox: line.bbox });
        } else if list_marker(&marked) {
            flush(&mut out, &mut pending);
            out.push(Block { kind: Kind::List, level: 0, text: strip_marker(&marked).to_owned(), bbox: line.bbox });
        } else {
            pending.push((line, marked));
        }
        prev_bottom = Some(line.bbox.y1);
    }
    flush(&mut out, &mut pending);
    out
}

fn flush(out: &mut Vec<Block>, pending: &mut Vec<(&Line, String)>) {
    if pending.is_empty() {
        return;
    }
    let mut text = String::new();
    let mut bbox = pending[0].0.bbox;
    for (i, (line, marked)) in pending.iter().enumerate() {
        if i > 0 {
            text.push(' ');
        }
        text.push_str(marked);
        bbox = bbox.union(line.bbox);
    }
    out.push(Block { kind: Kind::Text, level: 0, text, bbox });
    pending.clear();
}

/// Renders blocks as Markdown.
pub fn render(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block.kind {
            Kind::Heading => {
                out.push_str(&"#".repeat(block.level as usize));
                out.push(' ');
                out.push_str(&block.text);
                out.push_str("\n\n");
            }
            Kind::List => {
                out.push_str("- ");
                out.push_str(&block.text);
                out.push('\n');
            }
            Kind::Text => {
                out.push_str(&block.text);
                out.push_str("\n\n");
            }
            Kind::Code => {
                out.push_str("```\n");
                out.push_str(&block.text);
                out.push_str("\n```\n\n");
            }
        }
    }
    out.trim_end().to_owned()
}

fn body_height(lines: &[&Line]) -> f32 {
    let mut heights: Vec<f32> = lines.iter().map(|l| l.bbox.height()).collect();
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    heights[heights.len() / 4]
}

fn heading_level(height: f32, body: f32) -> Option<u8> {
    if height >= body * HEADING1 {
        Some(1)
    } else if height >= body * HEADING2 {
        Some(2)
    } else {
        None
    }
}

fn list_marker(text: &str) -> bool {
    let t = text.trim_start();
    if let Some(rest) = t.strip_prefix(['-', '*', '•', '·', '–']) {
        return rest.starts_with(' ');
    }
    let bytes = t.as_bytes();
    bytes.len() >= 2
        && (bytes[0].is_ascii_digit() || bytes[0].is_ascii_alphabetic())
        && (bytes[1] == b'.' || bytes[1] == b')')
}

fn strip_marker(text: &str) -> &str {
    let t = text.trim_start();
    t.find(' ').map(|i| &t[i + 1..]).unwrap_or(t).trim_start()
}

/// Wraps each uncertain word in `{?word?}`. `chars` is parallel to `text.chars()`.
fn mark_uncertain(line: &Line) -> String {
    let Some(chars) = &line.chars else {
        return line.text.clone();
    };
    if chars.len() != line.text.chars().count() {
        return line.text.clone();
    }
    let mut out = String::new();
    let mut word = String::new();
    let mut at = 0;
    let mut running = 0;
    for ch in line.text.chars() {
        if ch.is_whitespace() {
            if !word.is_empty() {
                out.push_str(&maybe_uncertain(&word, &chars[at..running]));
                word.clear();
            }
            out.push(ch);
        } else {
            if word.is_empty() {
                at = running;
            }
            word.push(ch);
        }
        running += 1;
    }
    if !word.is_empty() {
        out.push_str(&maybe_uncertain(&word, &chars[at..running]));
    }
    out
}

fn maybe_uncertain(word: &str, conf: &[f32]) -> String {
    let least = conf.iter().copied().fold(1.0, f32::min);
    if least < UNCERTAIN && word.chars().any(|c| c.is_alphanumeric()) {
        format!("{{?{word}?}}")
    } else {
        word.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: f32, height: f32, chars: Option<Vec<f32>>) -> Line {
        Line {
            text: text.to_owned(),
            bbox: Bbox { x0: 10.0, y0: y, x1: 200.0, y1: y + height },
            chars,
        }
    }

    fn line_at(text: &str, x: f32, w: f32, y: f32, height: f32) -> Line {
        Line {
            text: text.to_owned(),
            bbox: Bbox { x0: x, y0: y, x1: x + w, y1: y + height },
            chars: None,
        }
    }

    #[test]
    fn sorts_lines_top_to_bottom() {
        let lines = vec![line("second", 100.0, 20.0, None), line("first", 10.0, 20.0, None)];
        assert_eq!(assemble(&lines), "first\n\nsecond");
    }

    #[test]
    fn keeps_wrapped_lines_in_order_within_a_paragraph() {
        let lines = vec![line("wrapped second", 34.0, 20.0, None), line("first line", 10.0, 20.0, None)];
        assert_eq!(assemble(&lines), "first line wrapped second");
    }

    #[test]
    fn tall_line_is_a_heading() {
        let lines = vec![line("Title", 10.0, 40.0, None), line("Body text.", 60.0, 20.0, None)];
        assert_eq!(assemble(&lines), "# Title\n\nBody text.");
    }

    #[test]
    fn joins_paragraph_lines() {
        let lines = vec![
            line("The first half of the", 10.0, 20.0, None),
            line("sentence wraps.", 34.0, 20.0, None),
        ];
        assert_eq!(assemble(&lines), "The first half of the sentence wraps.");
    }

    #[test]
    fn list_items_stay_separate() {
        let lines = vec![
            line("First item", 10.0, 20.0, None),
            line("- second", 34.0, 20.0, None),
            line("1) third", 58.0, 20.0, None),
        ];
        assert_eq!(assemble(&lines), "First item\n\n- second\n- third");
    }

    #[test]
    fn marks_uncertain_words() {
        let text = "plant the tomatos";
        let conf = vec![
            0.9, 0.9, 0.9, 0.9, 0.9, // plant
            0.9,                       // space
            0.9, 0.9, 0.9,             // the
            0.9,                       // space
            0.2, 0.9, 0.9, 0.9, 0.9, 0.9, 0.9, // tomatos
        ];
        let lines = vec![line(text, 10.0, 20.0, Some(conf))];
        assert_eq!(assemble(&lines), "plant the {?tomatos?}");
    }

    #[test]
    fn mismatched_confidence_marks_nothing() {
        let lines = vec![line("word", 10.0, 20.0, Some(vec![0.1]))];
        assert_eq!(assemble(&lines), "word");
    }

    #[test]
    fn empty_page_is_empty() {
        assert_eq!(assemble(&[]), "");
    }

    #[test]
    fn blocks_carry_kind_and_box() {
        let lines = vec![
            line("Title", 10.0, 40.0, None),
            line("- one", 60.0, 20.0, None),
            line("Some body text", 84.0, 20.0, None),
        ];
        let blocks = blocks(&lines);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].kind, Kind::Heading);
        assert_eq!(blocks[0].level, 1);
        assert_eq!(blocks[1].kind, Kind::List);
        assert_eq!(blocks[1].text, "one");
        assert_eq!(blocks[2].kind, Kind::Text);
        assert_eq!(blocks[2].text, "Some body text");
    }

    #[test]
    fn reads_two_columns_in_order() {
        let lines = vec![
            line_at("Alpha one", 10.0, 190.0, 10.0, 20.0),
            line_at("Alpha two", 10.0, 190.0, 40.0, 20.0),
            line_at("Beta one", 400.0, 190.0, 10.0, 20.0),
            line_at("Beta two", 400.0, 190.0, 40.0, 20.0),
        ];
        assert_eq!(assemble(&lines), "Alpha one Alpha two\n\nBeta one Beta two");
    }

    #[test]
    fn a_wide_title_reads_before_columns() {
        let lines = vec![
            line_at("A full width title", 10.0, 580.0, 10.0, 40.0),
            line_at("Alpha one", 10.0, 190.0, 60.0, 20.0),
            line_at("Alpha two", 10.0, 190.0, 90.0, 20.0),
            line_at("Beta one", 400.0, 190.0, 60.0, 20.0),
            line_at("Beta two", 400.0, 190.0, 90.0, 20.0),
        ];
        assert_eq!(
            assemble(&lines),
            "# A full width title\n\nAlpha one Alpha two\n\nBeta one Beta two"
        );
    }
}
