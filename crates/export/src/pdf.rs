//! `guide.pdf`: the guide as a printable A4 document, laid out from the exported `guide.md` and
//! the exported images (already blurred and marked), so the PDF says exactly what the Markdown
//! says. Only the Markdown the exporters write is understood: headings, paragraphs, `- ` lists,
//! `> ` notes, images, `**bold**` and `*muted*` text.

use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use krilla::Document;
use std::path::Path;

static REGULAR: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../fonts/NotoSans-Bold.ttf");

// A4 in points, with margins wide enough for binding.
const PAGE_W: f32 = 595.0;
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 56.0;
const TOP: f32 = 60.0;
const BOTTOM: f32 = 60.0;
const WIDTH: f32 = PAGE_W - 2.0 * MARGIN;
const BODY: f32 = 10.5;
const LEADING: f32 = 1.45;
// Screenshots are embedded at most this many pixels wide: sharp in print, small on disk.
const MAX_IMAGE_PX: u32 = 1600;

const INK: (u8, u8, u8) = (0x1d, 0x1d, 0x1f);
const MUTED: (u8, u8, u8) = (0x6e, 0x6e, 0x73);
// The accent at 9% on white, as the app shows a note.
const NOTE_BG: (u8, u8, u8) = (0xe9, 0xf1, 0xfc);
const RULE: (u8, u8, u8) = (0xd2, 0xd2, 0xd7);

/// The colours a PDF is drawn in: today's by default, a brand's where it sets them.
#[derive(Clone, Copy)]
struct Palette {
    ink: (u8, u8, u8),
    muted: (u8, u8, u8),
    note: (u8, u8, u8),
    rule: (u8, u8, u8),
    heading: (u8, u8, u8),
}

impl Palette {
    fn of(brand: &crate::brand::Brand) -> Palette {
        let ink = brand.text().unwrap_or(INK);
        Palette { ink, muted: brand.muted().unwrap_or(MUTED), note: brand.note_bg().unwrap_or(NOTE_BG), rule: RULE, heading: brand.accent().unwrap_or(ink) }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Block {
    /// The brand's logo, drawn small at the top: `![Logo](images/logo.png)`.
    Logo(String),
    Title(String),
    Heading(String),
    Subheading(String),
    Para { text: String, indent: f32 },
    Bullet(String),
    Note(String),
    Image { src: String, indent: f32 },
}

/// The blocks of a guide.md, in order.
pub(crate) fn blocks(md: &str) -> Vec<Block> {
    let mut out = Vec::new();
    for chunk in md.split("\n\n") {
        let chunk = chunk.trim_end();
        if chunk.trim().is_empty() {
            continue;
        }
        let indent = if chunk.starts_with("   ") { 18.0 } else { 0.0 };
        let t = chunk.trim_start();
        if let Some(h) = t.strip_prefix("### ") {
            out.push(Block::Subheading(h.trim().into()));
        } else if let Some(h) = t.strip_prefix("## ") {
            out.push(Block::Heading(h.trim().into()));
        } else if let Some(h) = t.strip_prefix("# ") {
            out.push(Block::Title(h.trim().into()));
        } else if t.starts_with("> ") {
            let text: Vec<&str> = t.lines().map(|l| l.trim_start_matches('>').trim()).collect();
            out.push(Block::Note(text.join(" ")));
        } else if t.lines().all(|l| l.trim_start().starts_with("- ")) {
            out.extend(t.lines().map(|l| Block::Bullet(l.trim_start()[2..].trim().into())));
        } else if let Some(src) = image_src(t).filter(|_| t.starts_with("![Logo](")) {
            out.push(Block::Logo(src));
        } else if let Some(src) = image_src(t) {
            out.push(Block::Image { src, indent });
        } else {
            let text: Vec<&str> = t.lines().map(str::trim).collect();
            out.push(Block::Para { text: text.join(" "), indent });
        }
    }
    out
}

/// `![alt](src)` alone on its line.
fn image_src(t: &str) -> Option<String> {
    let rest = t.strip_prefix("![")?;
    let open = rest.find("](")?;
    let src = rest[open + 2..].strip_suffix(')')?;
    (!src.contains(char::is_whitespace)).then(|| src.to_string())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Style {
    Plain,
    Bold,
    Muted,
}

/// Words with their style, from `**bold**`, `*muted*` and `` `code` `` (shown plain).
pub(crate) fn words(text: &str, base: Style) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut style = base;
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    let flush = |word: &mut String, style: Style, out: &mut Vec<(String, Style)>| {
        if !word.is_empty() {
            out.push((std::mem::take(word), style));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                flush(&mut word, style, &mut out);
                style = if style == Style::Bold { base } else { Style::Bold };
            }
            '*' => {
                flush(&mut word, style, &mut out);
                style = if style == Style::Muted { base } else { Style::Muted };
            }
            '`' => {}
            c if c.is_whitespace() => {
                flush(&mut word, style, &mut out);
                // A space belongs to the word before it, so styled runs keep their spacing.
                if let Some(last) = out.last_mut() {
                    if !last.0.ends_with(' ') {
                        last.0.push(' ');
                    }
                }
            }
            c => word.push(c),
        }
    }
    flush(&mut word, style, &mut out);
    out
}

struct Fonts {
    regular: Font,
    bold: Font,
    regular_m: ttf_parser::Face<'static>,
    bold_m: ttf_parser::Face<'static>,
}

impl Fonts {
    /// Noto Sans, or the brand's fonts: its body font for text, its heading font for headings
    /// and bold words (else the body family's bold).
    fn load(brand: &crate::brand::Brand) -> anyhow::Result<Self> {
        let regular = brand.body_font_bytes().unwrap_or(REGULAR);
        let bold = brand.heading_font_bytes().or_else(|| brand.body_bold_font_bytes()).unwrap_or(BOLD);
        let font = |b: &'static [u8]| Font::new(b.into(), 0).ok_or_else(|| anyhow::anyhow!("font"));
        Ok(Self {
            regular: font(regular)?,
            bold: font(bold)?,
            regular_m: ttf_parser::Face::parse(regular, 0)?,
            bold_m: ttf_parser::Face::parse(bold, 0)?,
        })
    }

    fn font(&self, s: Style) -> Font {
        if s == Style::Bold { self.bold.clone() } else { self.regular.clone() }
    }

    fn width(&self, text: &str, s: Style, size: f32) -> f32 {
        let face = if s == Style::Bold { &self.bold_m } else { &self.regular_m };
        let units: u32 = text
            .chars()
            .map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(face.units_per_em() / 2) as u32)
            .sum();
        units as f32 * size / face.units_per_em() as f32
    }
}

type Line = Vec<(String, Style)>;

/// Break styled words into lines no wider than `width`; a word longer than a line is split.
fn wrap(fonts: &Fonts, words: Vec<(String, Style)>, size: f32, width: f32) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![Vec::new()];
    let mut x = 0.0;
    for (word, style) in words {
        let w = fonts.width(word.trim_end(), style, size);
        if x > 0.0 && x + w > width {
            lines.push(Vec::new());
            x = 0.0;
        }
        if w > width {
            // A long address or code: as many characters as fit, then the rest.
            let mut part = String::new();
            for c in word.chars() {
                if !part.is_empty() && fonts.width(&format!("{part}{c}"), style, size) > width - x {
                    lines.last_mut().unwrap().push((std::mem::take(&mut part), style));
                    lines.push(Vec::new());
                    x = 0.0;
                }
                part.push(c);
            }
            x += fonts.width(&part, style, size);
            lines.last_mut().unwrap().push((part, style));
            continue;
        }
        x += fonts.width(&word, style, size);
        lines.last_mut().unwrap().push((word, style));
    }
    lines.retain(|l| !l.is_empty());
    lines
}

fn fill(c: (u8, u8, u8)) -> Fill {
    Fill { paint: rgb::Color::new(c.0, c.1, c.2).into(), opacity: NormalizedF32::ONE, ..Default::default() }
}

/// Pages being laid out, top to bottom.
struct Layout<'a> {
    doc: Document,
    fonts: &'a Fonts,
    pal: Palette,
    footer: String,
    // The open page's drawing commands: krilla needs a page's surface finished before the next.
    ops: Vec<Op>,
    pages: usize,
    y: f32,
    outline: Outline,
}

enum Op {
    Text { x: f32, y: f32, text: String, style: Style, size: f32, color: (u8, u8, u8) },
    Rect { x: f32, y: f32, w: f32, h: f32, color: (u8, u8, u8) },
    Image { x: f32, y: f32, w: f32, h: f32, image: Image },
}

impl<'a> Layout<'a> {
    fn space_left(&self) -> f32 {
        PAGE_H - BOTTOM - self.y
    }

    fn new_page(&mut self) {
        self.flush();
        self.y = TOP;
    }

    fn ensure(&mut self, h: f32) {
        if self.space_left() < h && self.y > TOP {
            self.new_page();
        }
    }

    /// Draw the open page, with its footer.
    fn flush(&mut self) {
        if self.ops.is_empty() {
            return;
        }
        self.pages += 1;
        let ops = std::mem::take(&mut self.ops);
        let mut page = self.doc.start_page_with(PageSettings::from_wh(PAGE_W, PAGE_H).unwrap());
        let mut s = page.surface();
        for op in ops {
            draw(&mut s, self.fonts, op);
        }
        let n = self.pages.to_string();
        let foot = 8.0;
        draw(&mut s, self.fonts, Op::Text {
            x: MARGIN,
            y: PAGE_H - 32.0,
            text: self.footer.clone(),
            style: Style::Plain,
            size: foot,
            color: self.pal.muted,
        });
        let w = self.fonts.width(&n, Style::Plain, foot);
        draw(&mut s, self.fonts, Op::Text { x: PAGE_W - MARGIN - w, y: PAGE_H - 32.0, text: n, style: Style::Plain, size: foot, color: self.pal.muted });
        s.finish();
        page.finish();
    }

    /// Text inset on both sides, as inside a box.
    fn text_in(&mut self, text: &str, size: f32, inset: f32) {
        self.text_wrapped(text, Style::Plain, size, self.pal.ink, inset, WIDTH - 2.0 * inset);
    }

    fn text(&mut self, text: &str, base: Style, size: f32, color: (u8, u8, u8), indent: f32) {
        self.text_wrapped(text, base, size, color, indent, WIDTH - indent);
    }

    fn text_wrapped(&mut self, text: &str, base: Style, size: f32, color: (u8, u8, u8), indent: f32, width: f32) {
        let lines = wrap(self.fonts, words(text, base), size, width);
        let lh = size * LEADING;
        for line in lines {
            self.ensure(lh);
            let mut x = MARGIN + indent;
            let baseline = self.y + size;
            // One run per style, so the PDF's text reads in phrases, not single words.
            let mut runs: Vec<(String, Style)> = Vec::new();
            for (word, style) in line {
                match runs.last_mut() {
                    Some((t, s)) if *s == style => t.push_str(&word),
                    _ => runs.push((word, style)),
                }
            }
            for (run, style) in runs {
                let w = self.fonts.width(&run, style, size);
                let c = if style == Style::Muted { self.pal.muted } else { color };
                self.ops.push(Op::Text { x, y: baseline, text: run, style, size, color: c });
                x += w;
            }
            self.y += lh;
        }
    }

    fn bookmark(&mut self, title: &str) {
        // The heading lands on the next page drawn, or on the open one.
        let dest = XyzDestination::new(self.pages, Point::from_xy(0.0, self.y));
        self.outline.push_child(OutlineNode::new(title.to_string(), dest));
    }

    fn image(&mut self, path: &Path, indent: f32) {
        let Some((jpeg, pw, ph)) = print_jpeg(path) else { return };
        let Ok(image) = Image::from_jpeg(jpeg.into(), true) else { return };
        let (w, h) = image_box(pw, ph, indent);
        self.ensure(h + 8.0);
        let x = MARGIN + indent;
        self.y += 2.0;
        self.ops.push(Op::Rect { x: x - 0.75, y: self.y - 0.75, w: w + 1.5, h: h + 1.5, color: self.pal.rule });
        self.ops.push(Op::Image { x, y: self.y, w, h, image });
        self.y += h + 12.0;
    }

    /// The brand's logo: at most 36 pt high and a third of the width, no frame.
    fn logo(&mut self, path: &Path) {
        let Some((jpeg, pw, ph)) = print_jpeg(path) else { return };
        let Ok(image) = Image::from_jpeg(jpeg.into(), true) else { return };
        let scale = (36.0 / ph as f32).min(WIDTH / 3.0 / pw as f32);
        let (w, h) = (pw as f32 * scale, ph as f32 * scale);
        self.ops.push(Op::Image { x: MARGIN, y: self.y, w, h, image });
        self.y += h + 14.0;
    }
}

/// A screenshot for a printed or word-processed guide: transparent window corners on white
/// paper, at most `MAX_IMAGE_PX` wide, as JPEG. Returns the bytes and the pixel size.
pub(crate) fn print_jpeg(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let rgba = image::open(path).ok()?.to_rgba8();
    let mut rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = p[3] as u16;
        let on_white = |c: u8| ((c as u16 * a + 255 * (255 - a)) / 255) as u8;
        image::Rgb([on_white(p[0]), on_white(p[1]), on_white(p[2])])
    });
    if rgb.width() > MAX_IMAGE_PX {
        let h = rgb.height() * MAX_IMAGE_PX / rgb.width();
        rgb = image::imageops::resize(&rgb, MAX_IMAGE_PX, h, image::imageops::FilterType::Triangle);
    }
    let (w, h) = rgb.dimensions();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88).encode_image(&rgb).ok()?;
    Some((jpeg, w, h))
}

/// The size a screenshot of `pw` x `ph` pixels is shown at: the text width at most, and short
/// enough that two steps with their screenshots fit on a page.
fn image_box(pw: u32, ph: u32, indent: f32) -> (f32, f32) {
    let scale = ((WIDTH - indent) / pw as f32).min(255.0 / ph as f32).min(1.0);
    (pw as f32 * scale, ph as f32 * scale)
}

/// About how much height a block takes, to keep a step's heading with its screenshot.
fn height(fonts: &Fonts, block: &Block, dir: &Path) -> f32 {
    let lines = |t: &str, style: Style, size: f32, width: f32| wrap(fonts, words(t, style), size, width).len() as f32 * size * LEADING;
    match block {
        Block::Logo(_) => 50.0,
        Block::Title(t) => lines(t, Style::Bold, 22.0, WIDTH) + 6.0,
        Block::Heading(t) => lines(t, Style::Bold, 14.0, WIDTH) + 18.0,
        Block::Subheading(t) => lines(t, Style::Bold, 12.0, WIDTH) + 9.0,
        Block::Para { text, indent } => lines(text, Style::Plain, BODY, WIDTH - indent) + 6.0,
        Block::Bullet(t) => lines(t, Style::Plain, BODY, WIDTH - 14.0) + 2.0,
        Block::Note(t) => lines(t, Style::Plain, BODY, WIDTH - 20.0) + 18.0,
        Block::Image { src, indent } => match image::image_dimensions(dir.join(src)) {
            Ok((pw, ph)) => image_box(pw.min(MAX_IMAGE_PX), ph * pw.min(MAX_IMAGE_PX) / pw.max(1), *indent).1 + 14.0,
            Err(_) => 0.0,
        },
    }
}

fn draw(s: &mut Surface, fonts: &Fonts, op: Op) {
    match op {
        Op::Text { x, y, text, style, size, color } => {
            s.set_fill(Some(fill(color)));
            s.draw_text(Point::from_xy(x, y), fonts.font(style), size, &text, false, TextDirection::Auto);
        }
        Op::Rect { x, y, w, h, color } => {
            let Some(r) = Rect::from_xywh(x, y, w, h) else { return };
            let mut pb = PathBuilder::new();
            pb.push_rect(r);
            if let Some(path) = pb.finish() {
                s.set_fill(Some(fill(color)));
                s.draw_path(&path);
            }
        }
        Op::Image { x, y, w, h, image } => {
            let Some(size) = Size::from_wh(w, h) else { return };
            s.push_transform(&Transform::from_translate(x, y));
            s.draw_image(image, size);
            s.pop();
        }
    }
}

/// Lay out `md` (with its images under `dir`) as a PDF and write it to `out`.
pub(crate) fn write(md: &str, dir: &Path, title: &str, out: &Path, brand: &crate::brand::Brand) -> anyhow::Result<()> {
    let fonts = Fonts::load(brand)?;
    let pal = Palette::of(brand);
    let mut doc = Document::new();
    doc.set_metadata(Metadata::new().title(title.to_string()).creator("Handoff".to_string()));
    // The page footer: the brand's own line when it has one, else the guide's title.
    let footer = match brand.footer.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        Some(f) => f.to_string(),
        None => title.to_string(),
    };
    let mut l = Layout {
        doc,
        fonts: &fonts,
        pal,
        footer: footer.chars().take(90).collect(),
        ops: Vec::new(),
        pages: 0,
        y: TOP,
        outline: Outline::new(),
    };
    let all = blocks(md);
    // From each step's heading through its first screenshot: kept together on a page.
    let keep: Vec<f32> = (0..all.len())
        .map(|k| {
            if !matches!(all[k], Block::Subheading(_)) {
                return 0.0;
            }
            let mut h = 0.0;
            for b in &all[k..] {
                if !std::ptr::eq(b, &all[k]) && matches!(b, Block::Subheading(_) | Block::Heading(_)) {
                    break;
                }
                h += height(&fonts, b, dir);
                if matches!(b, Block::Image { .. }) {
                    break;
                }
            }
            h
        })
        .collect();
    let mut after_logo = false;
    for (k, block) in all.into_iter().enumerate() {
        let was_after_logo = std::mem::replace(&mut after_logo, matches!(block, Block::Logo(_)));
        match block {
            Block::Logo(src) => l.logo(&dir.join(src)),
            Block::Title(t) => {
                // A pack holds several guides: each starts a page (the logo stays with the first).
                if (l.y > TOP || !l.ops.is_empty()) && !was_after_logo {
                    l.new_page();
                }
                l.bookmark(&t);
                l.text(&t, Style::Bold, 22.0, pal.heading, 0.0);
                l.y += 6.0;
            }
            Block::Heading(t) => {
                l.ensure(90.0);
                l.y += 10.0;
                l.bookmark(&t);
                l.text(&t, Style::Bold, 14.0, pal.heading, 0.0);
                l.ops.push(Op::Rect { x: MARGIN, y: l.y, w: WIDTH, h: 0.6, color: pal.rule });
                l.y += 8.0;
            }
            Block::Subheading(t) => {
                // A step's title stays with the start of the step, up to its screenshot.
                l.ensure(if keep[k] < PAGE_H - TOP - BOTTOM { keep[k] } else { 140.0 });
                l.y += 6.0;
                l.bookmark(&t);
                l.text(&t, Style::Bold, 12.0, pal.ink, 0.0);
                l.y += 3.0;
            }
            Block::Para { text, indent } => {
                l.text(&text, Style::Plain, BODY, pal.ink, indent);
                l.y += 6.0;
            }
            Block::Bullet(text) => {
                l.ensure(BODY * LEADING);
                l.ops.push(Op::Text { x: MARGIN + 2.0, y: l.y + BODY, text: "•".into(), style: Style::Plain, size: BODY, color: pal.muted });
                l.text(&text, Style::Plain, BODY, pal.ink, 14.0);
                l.y += 2.0;
            }
            Block::Note(text) => {
                // On a tinted box, kept on one page unless it is longer than a page.
                let (pad, inset) = (6.0, 10.0);
                let lines = wrap(&fonts, words(&text, Style::Plain), BODY, WIDTH - 2.0 * inset).len();
                let h = lines as f32 * BODY * LEADING + 2.0 * pad;
                if h < PAGE_H - TOP - BOTTOM {
                    l.ensure(h);
                    l.ops.push(Op::Rect { x: MARGIN, y: l.y, w: WIDTH, h, color: pal.note });
                }
                l.y += pad;
                l.text_in(&text, BODY, inset);
                l.y += pad + 6.0;
            }
            // A clip plays in the web guide; on paper, say so.
            Block::Image { src, indent } if src.ends_with(".gif") => {
                l.text("*A short animation of this step is in guide.html.*", Style::Plain, BODY, pal.ink, indent);
                l.y += 6.0;
            }
            Block::Image { src, indent } => l.image(&dir.join(src), indent),
        }
    }
    l.flush();
    let Layout { mut doc, outline, .. } = l;
    doc.set_outline(outline);
    let pdf = doc.finish().map_err(|e| anyhow::anyhow!("writing the PDF: {e:?}"))?;
    std::fs::write(out, pdf)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_markdown_the_exporters_write() {
        let md = "# Pay invoices\n\n**Usually takes 5 min.**\n\n## Steps\n\n### 1. Open the portal (1 min)\n\nGo to the portal.\n\n> **Why:** month end\n\n![Step 1](images/step-01.webp)\n\n- Safari (3 screenshots)\n- Mail (1 screenshot)\n\n   ![Pay](images/step-02.webp)\n";
        assert_eq!(
            blocks(md),
            vec![
                Block::Title("Pay invoices".into()),
                Block::Para { text: "**Usually takes 5 min.**".into(), indent: 0.0 },
                Block::Heading("Steps".into()),
                Block::Subheading("1. Open the portal (1 min)".into()),
                Block::Para { text: "Go to the portal.".into(), indent: 0.0 },
                Block::Note("**Why:** month end".into()),
                Block::Image { src: "images/step-01.webp".into(), indent: 0.0 },
                Block::Bullet("Safari (3 screenshots)".into()),
                Block::Bullet("Mail (1 screenshot)".into()),
                Block::Image { src: "images/step-02.webp".into(), indent: 18.0 },
            ]
        );
    }

    #[test]
    fn styles_bold_and_muted_runs() {
        let w = words("**Why:** month *end*", Style::Plain);
        assert_eq!(
            w,
            vec![("Why: ".into(), Style::Bold), ("month ".into(), Style::Plain), ("end".into(), Style::Muted)]
        );
    }

    #[test]
    fn wraps_within_the_width_and_splits_long_words() {
        let fonts = Fonts::load(&Default::default()).unwrap();
        let text = "Open the Supplier Portal and approve each invoice that is due this month ".repeat(3)
            + &"x".repeat(200);
        for line in wrap(&fonts, words(&text, Style::Plain), BODY, 200.0) {
            let w: f32 = line.iter().map(|(t, s)| fonts.width(t.trim_end(), *s, BODY)).sum();
            assert!(w <= 200.5, "line {w} wide: {line:?}");
        }
    }

    #[test]
    fn writes_a_pdf_with_its_images() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("images")).unwrap();
        image::RgbImage::from_pixel(1200, 800, image::Rgb([200, 220, 240]))
            .save(dir.path().join("images/step-01.webp"))
            .unwrap();
        let md = "# Pay invoices\n\n## Steps\n\n".to_string()
            + &(1..=6).map(|i| format!("### {i}. Step (1 min)\n\nDo it.\n\n> **Why:** only when the invoice is over 500 pounds, and the supplier is new this month.\n\n![Step](images/step-01.webp)\n\n")).collect::<String>();
        let out = dir.path().join("guide.pdf");
        write(&md, dir.path(), "Pay invoices", &out, &Default::default()).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        if let Ok(keep) = std::env::var("HANDOFF_PDF_SAMPLE") {
            std::fs::copy(&out, keep).unwrap();
        }
        assert!(bytes.starts_with(b"%PDF-"));
        // Six screenshots, two to a page at most, so at least three pages.
        let pages = bytes.windows(11).filter(|w| &w[..10] == b"/Type/Page" && w[10] != b's').count();
        assert!(pages >= 3, "{pages} pages");
    }
}
