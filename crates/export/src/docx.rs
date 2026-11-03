//! `guide.docx` and `guide-for-notion.zip`: the guide in the forms other tools import.
//!
//! The Word file is what Confluence, SharePoint and Google Docs import with their pictures:
//! headings stay headings, notes are shaded, screenshots are embedded as JPEG. It is laid out
//! from the exported `guide.md` and `images/`, like the PDF, so the three say the same. The zip
//! holds `guide.md` and its images as Notion's Markdown import (and other wikis) expect them.

use crate::html::esc;
use crate::pdf::{blocks, print_jpeg, words, Block, Style};
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;

// Word measures drawings in EMU: 914,400 to the inch, 9,525 to a 96 dpi pixel.
const EMU_PER_PX: u64 = 9_525;
const MAX_W_EMU: u64 = 5_943_600; // 6.5 in, the text width on A4 and Letter with 1 in margins
const MAX_H_EMU: u64 = 3_657_600; // 4 in, so a step's text and picture share a page

/// Text runs of a paragraph: `**bold**`, `*muted*`, the rest plain.
fn runs(text: &str, base: Style) -> String {
    let mut out = String::new();
    let mut cur: Option<(String, Style)> = None;
    for (w, s) in words(text, base) {
        match &mut cur {
            Some((t, cs)) if *cs == s => t.push_str(&w),
            _ => {
                if let Some((t, cs)) = cur.take() {
                    out.push_str(&run(&t, cs));
                }
                cur = Some((w, s));
            }
        }
    }
    if let Some((t, cs)) = cur {
        out.push_str(&run(&t, cs));
    }
    out
}

fn run(text: &str, s: Style) -> String {
    let props = match s {
        Style::Bold => "<w:rPr><w:b/></w:rPr>",
        Style::Muted => "<w:rPr><w:color w:val=\"6E6E73\"/></w:rPr>",
        Style::Plain => "",
    };
    format!("<w:r>{props}<w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(text))
}

fn para(style: Option<&str>, extra: &str, body: &str) -> String {
    let style = style.map(|s| format!("<w:pStyle w:val=\"{s}\"/>")).unwrap_or_default();
    format!("<w:p><w:pPr>{style}{extra}</w:pPr>{body}</w:p>")
}

fn indent(twips: u32) -> String {
    if twips == 0 { String::new() } else { format!("<w:ind w:left=\"{twips}\"/>") }
}

fn drawing(n: usize, cx: u64, cy: u64) -> String {
    format!(
        "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
<wp:docPr id=\"{n}\" name=\"Screenshot {n}\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"image{n}.jpeg\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"img{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
    )
}

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
<w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="40"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="280" w:after="100"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="30"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="220" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="25"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Note"><w:name w:val="Note"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="E9F1FC"/><w:ind w:left="120" w:right="120"/></w:pPr></w:style>
</w:styles>"#;

/// The styles in a brand's fonts and colours; today's exactly for the default brand. Word names
/// the fonts rather than embedding them: the reader's Word uses them when installed, else its
/// fallback (the PDF is the exact copy).
fn styles(brand: &crate::brand::Brand) -> String {
    let hex = |c: (u8, u8, u8)| format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2);
    let fonts = |f: &str| format!("<w:rFonts w:ascii=\"{0}\" w:hAnsi=\"{0}\" w:cs=\"{0}\"/>", esc(f));
    let mut s = STYLES.to_string();
    if let Some(body) = brand.body_family() {
        s = s.replace(&fonts("Calibri"), &fonts(&body));
    }
    if let Some(text) = brand.text() {
        s = s.replace("<w:sz w:val=\"22\"/></w:rPr></w:rPrDefault>", &format!("<w:color w:val=\"{}\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault>", hex(text)));
    }
    let heading_font = brand.heading_family().map(|f| fonts(&f)).unwrap_or_default();
    let heading_colour = brand.accent().map(|a| format!("<w:color w:val=\"{}\"/>", hex(a))).unwrap_or_default();
    if !heading_font.is_empty() || !heading_colour.is_empty() {
        for size in ["40", "30", "25"] {
            // Headings 1 and 2 in the accent; a step's heading (3) in the text colour.
            let colour = if size == "25" { "" } else { heading_colour.as_str() };
            s = s.replace(&format!("<w:rPr><w:b/><w:sz w:val=\"{size}\"/></w:rPr>"), &format!("<w:rPr>{heading_font}<w:b/>{colour}<w:sz w:val=\"{size}\"/></w:rPr>"));
        }
    }
    if let Some(note) = brand.note_bg() {
        s = s.replace("w:fill=\"E9F1FC\"", &format!("w:fill=\"{}\"", hex(note)));
    }
    s
}

/// Lay out `md` (images under `dir`) as a Word document in `brand` and write it to `out`.
pub(crate) fn write(md: &str, dir: &Path, out: &Path, brand: &crate::brand::Brand) -> anyhow::Result<()> {
    let mut body = String::new();
    let mut images: Vec<Vec<u8>> = Vec::new();
    let mut titles = 0;
    for b in blocks(md) {
        match b {
            Block::Logo(src) => {
                // At most 1 cm high and a third of the width.
                let Some((jpeg, w, h)) = print_jpeg(&dir.join(&src)) else { continue };
                let cy = 360_000u64.min(h as u64 * EMU_PER_PX);
                let cx = (w as u64 * cy / h.max(1) as u64).min(MAX_W_EMU / 3);
                let cy = cy.min(h as u64 * cx / w.max(1) as u64);
                images.push(jpeg);
                body.push_str(&para(None, "", &drawing(images.len(), cx, cy)));
            }
            Block::Title(t) => {
                // A pack holds several guides: each starts a page.
                let brk = if titles > 0 { "<w:pageBreakBefore/>" } else { "" };
                titles += 1;
                body.push_str(&para(Some("Heading1"), brk, &runs(&t, Style::Plain)));
            }
            Block::Heading(t) => body.push_str(&para(Some("Heading2"), "", &runs(&t, Style::Plain))),
            Block::Subheading(t) => body.push_str(&para(Some("Heading3"), "", &runs(&t, Style::Plain))),
            Block::Para { text, indent: i } => body.push_str(&para(None, &indent(if i > 0.0 { 360 } else { 0 }), &runs(&text, Style::Plain))),
            Block::Bullet(t) => body.push_str(&para(None, "<w:ind w:left=\"360\" w:hanging=\"240\"/>", &(run("• ", Style::Plain) + &runs(&t, Style::Plain)))),
            Block::Note(t) => body.push_str(&para(Some("Note"), "", &runs(&t, Style::Plain))),
            Block::Image { src, indent: i } if src.ends_with(".gif") => body.push_str(&para(
                None,
                &indent(if i > 0.0 { 360 } else { 0 }),
                &run("A short animation of this step is in guide.html.", Style::Muted),
            )),
            Block::Image { src, indent: i } => {
                let Some((jpeg, w, h)) = print_jpeg(&dir.join(&src)) else { continue };
                let (mut cx, mut cy) = (w as u64 * EMU_PER_PX, h as u64 * EMU_PER_PX);
                let max_w = MAX_W_EMU - if i > 0.0 { 228_600 } else { 0 };
                if cx > max_w {
                    cy = cy * max_w / cx;
                    cx = max_w;
                }
                if cy > MAX_H_EMU {
                    cx = cx * MAX_H_EMU / cy;
                    cy = MAX_H_EMU;
                }
                images.push(jpeg);
                body.push_str(&para(None, &indent(if i > 0.0 { 360 } else { 0 }), &drawing(images.len(), cx, cy)));
            }
        }
    }
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><w:body>{body}\
<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>\
</w:body></w:document>"
    );
    // Muted words in the brand's secondary colour.
    let document = match brand.muted() {
        Some(m) => document.replace("<w:color w:val=\"6E6E73\"/>", &format!("<w:color w:val=\"{:02X}{:02X}{:02X}\"/>", m.0, m.1, m.2)),
        None => document,
    };
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"styles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
    );
    for n in 1..=images.len() {
        rels.push_str(&format!(
            "<Relationship Id=\"img{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image{n}.jpeg\"/>"
        ));
    }
    rels.push_str("</Relationships>");

    let mut z = zip::ZipWriter::new(std::fs::File::create(out)?);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut file = |name: &str, bytes: &[u8]| -> anyhow::Result<()> {
        z.start_file(name, opts)?;
        z.write_all(bytes)?;
        Ok(())
    };
    file(
        "[Content_Types].xml",
        b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
</Types>",
    )?;
    file(
        "_rels/.rels",
        b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"doc\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
</Relationships>",
    )?;
    file("word/document.xml", document.as_bytes())?;
    file("word/styles.xml", styles(brand).as_bytes())?;
    file("word/_rels/document.xml.rels", rels.as_bytes())?;
    for (i, img) in images.iter().enumerate() {
        file(&format!("word/media/image{}.jpeg", i + 1), img)?;
    }
    z.finish()?;
    Ok(())
}

/// `guide.md` and the images it uses, zipped as Notion's Markdown import takes them.
pub(crate) fn write_markdown_zip(dir: &Path, out: &Path) -> anyhow::Result<()> {
    let md = std::fs::read_to_string(dir.join("guide.md"))?;
    let mut z = zip::ZipWriter::new(std::fs::File::create(out)?);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("guide.md", opts)?;
    z.write_all(md.as_bytes())?;
    for b in blocks(&md) {
        // Screenshots, and the brand's logo, which the Markdown shows too.
        if let Block::Image { src, .. } | Block::Logo(src) = b {
            if let Ok(bytes) = std::fs::read(dir.join(&src)) {
                // Screenshots are already compressed: stored as they are.
                z.start_file(src.as_str(), SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored))?;
                z.write_all(&bytes)?;
            }
        }
    }
    z.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn guide_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("images")).unwrap();
        image::RgbImage::from_pixel(1200, 800, image::Rgb([200, 220, 240]))
            .save(dir.path().join("images/step-01.webp"))
            .unwrap();
        std::fs::write(
            dir.path().join("guide.md"),
            "# Pay <invoices> & more\n\n**Usually takes 5 min.**\n\n## Steps\n\n### 1. Open the portal (1 min)\n\n> **Why:** month end\n\n![Step 1](images/step-01.webp)\n\n- Safari (3 screenshots)\n",
        )
        .unwrap();
        dir
    }

    fn entry(path: &Path, name: &str) -> Vec<u8> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut f = z.by_name(name).unwrap();
        let mut out = Vec::new();
        f.read_to_end(&mut out).unwrap();
        out
    }

    #[test]
    fn word_document_has_headings_notes_and_the_picture() {
        let dir = guide_dir();
        let md = std::fs::read_to_string(dir.path().join("guide.md")).unwrap();
        let out = dir.path().join("guide.docx");
        write(&md, dir.path(), &out, &Default::default()).unwrap();
        let doc = String::from_utf8(entry(&out, "word/document.xml")).unwrap();
        assert!(doc.contains("<w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t xml:space=\"preserve\">Pay &lt;invoices&gt; &amp; more</w:t>"));
        assert!(doc.contains("<w:pStyle w:val=\"Heading3\"/>"));
        assert!(doc.contains("<w:pStyle w:val=\"Note\"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">Why: </w:t>"));
        // 1200 by 800 px at 96 dpi is too big for the page: shrunk to 4 in tall, keeping its shape.
        assert!(doc.contains("<wp:extent cx=\"5486400\" cy=\"3657600\"/>"), "{doc}");
        let jpeg = entry(&out, "word/media/image1.jpeg");
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        let rels = String::from_utf8(entry(&out, "word/_rels/document.xml.rels")).unwrap();
        assert!(rels.contains("Target=\"media/image1.jpeg\""));
    }

    #[test]
    fn notion_zip_holds_the_markdown_and_its_images() {
        let dir = guide_dir();
        let out = dir.path().join("guide-for-notion.zip");
        write_markdown_zip(dir.path(), &out).unwrap();
        assert!(String::from_utf8(entry(&out, "guide.md")).unwrap().contains("![Step 1](images/step-01.webp)"));
        assert_eq!(entry(&out, "images/step-01.webp"), std::fs::read(dir.path().join("images/step-01.webp")).unwrap());
    }
}
