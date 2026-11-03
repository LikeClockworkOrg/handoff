//! A brand: the colours, fonts, logo and words an export is made in (docs/plan-branding.md).
//!
//! Every part is optional. A part that is not set stays exactly as that export has always been
//! (the HTML its system fonts and blue, the PDF Noto Sans, the Word file Calibri), so the default
//! brand changes nothing. An export writes the brand it was made in to `brand.json` beside
//! `playbook.json`, with the logo copied to `images/logo.png`, so the video overview and the
//! Follow window, made or opened later and perhaps on another computer, use it too.

use image::Rgba;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub type Rgb = (u8, u8, u8);

/// The file an export keeps its brand in.
pub const FILE: &str = "brand.json";
/// Where an export keeps the brand's logo.
pub const LOGO: &str = "images/logo.png";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brand {
    pub name: String,
    /// Colours as "#RRGGBB".
    pub accent: Option<String>,
    pub text: Option<String>,
    pub muted: Option<String>,
    /// The click marker on screenshots.
    pub marker: Option<String>,
    /// A bundled font's id (see [`FONTS`]) or the path of an imported font file.
    pub heading_font: Option<String>,
    pub body_font: Option<String>,
    /// A PNG or JPEG: an absolute path in a preset, [`LOGO`] in an export's `brand.json`.
    pub logo: Option<String>,
    /// "Recorded 3 Nov by Acme Ltd" instead of "with Handoff".
    pub organisation: Option<String>,
    /// A line of the brand's own, before "Made with Handoff".
    pub footer: Option<String>,
}

/// A bundled font family: its id, the name shown and written into documents, and its faces.
pub struct BundledFont {
    pub id: &'static str,
    pub family: &'static str,
    pub regular: &'static [u8],
    pub bold: &'static [u8],
}

/// The bundled fonts, all under the SIL Open Font Licence (fonts/OFL*.txt).
pub static FONTS: &[BundledFont] = &[
    BundledFont {
        id: "noto-sans",
        family: "Noto Sans",
        regular: include_bytes!("../fonts/NotoSans-Regular.ttf"),
        bold: include_bytes!("../fonts/NotoSans-Bold.ttf"),
    },
    BundledFont {
        id: "noto-serif",
        family: "Noto Serif",
        regular: include_bytes!("../fonts/NotoSerif-Regular.ttf"),
        bold: include_bytes!("../fonts/NotoSerif-Bold.ttf"),
    },
    BundledFont {
        id: "inter",
        family: "Inter",
        regular: include_bytes!("../fonts/Inter-Regular.ttf"),
        bold: include_bytes!("../fonts/Inter-Bold.ttf"),
    },
    BundledFont {
        id: "source-serif-4",
        family: "Source Serif 4",
        regular: include_bytes!("../fonts/SourceSerif4-Regular.ttf"),
        bold: include_bytes!("../fonts/SourceSerif4-Bold.ttf"),
    },
];

/// "#1d4ed8" or "1D4ED8" as a colour.
pub fn rgb(hex: &str) -> Option<Rgb> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// `a` with `t` of `b` mixed in.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

const WHITE: Rgb = (255, 255, 255);
const BLACK: Rgb = (0, 0, 0);

/// WCAG contrast ratio of two colours, 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let lum = |c: Rgb| {
        let ch = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.0) + 0.7152 * ch(c.1) + 0.0722 * ch(c.2)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn bundled(id: &str) -> Option<&'static BundledFont> {
    FONTS.iter().find(|f| f.id == id)
}

/// The family name in a font file's name table.
fn family_in(bytes: &[u8]) -> Option<String> {
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    let names = face.names();
    // Typographic family first (16), then the plain family (1).
    for id in [16, 1] {
        for i in 0..names.len() {
            let n = names.get(i)?;
            if n.name_id == id && n.is_unicode() {
                if let Some(s) = n.to_string() {
                    return Some(s);
                }
            }
        }
    }
    None
}

/// Why a font file cannot be used, or its family name: it must parse, have the Latin letters,
/// and allow embedding (its OS/2 `fsType` must not say restricted).
pub fn check_font(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read the font: {e}"))?;
    let face = ttf_parser::Face::parse(&bytes, 0).map_err(|_| "This is not a font file Handoff can read (use .ttf or .otf).".to_string())?;
    if !('A'..='Z').chain('a'..='z').all(|c| face.glyph_index(c).is_some()) {
        return Err("This font does not have all the Latin letters.".into());
    }
    if face.permissions() == Some(ttf_parser::Permissions::Restricted) {
        return Err("This font's licence does not allow it to be embedded in documents.".into());
    }
    Ok(family_in(&bytes).unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()))
}

/// Why a logo cannot be used: it must be a PNG or JPEG that opens.
pub fn check_logo(path: &Path) -> Result<(), String> {
    match image::ImageFormat::from_path(path) {
        Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg) => {}
        _ => return Err("The logo must be a PNG or JPEG.".into()),
    }
    image::open(path).map(|_| ()).map_err(|_| "The logo could not be opened.".into())
}

/// The bytes of a font choice, bold or regular face: a bundled family's face, or an imported
/// file. Kept for the life of the program (the PDF writer's font measuring needs that): an
/// imported file is read once, so each distinct font costs its size once.
fn font_bytes(spec: &str, bold: bool) -> Option<&'static [u8]> {
    if let Some(f) = bundled(spec) {
        return Some(if bold { f.bold } else { f.regular });
    }
    static LOADED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, &'static [u8]>>> = std::sync::OnceLock::new();
    let mut loaded = LOADED.get_or_init(Default::default).lock().unwrap();
    if let Some(b) = loaded.get(spec) {
        return Some(b);
    }
    let bytes = std::fs::read(spec).ok().filter(|b| ttf_parser::Face::parse(b, 0).is_ok())?;
    let kept: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    loaded.insert(spec.to_string(), kept);
    Some(kept)
}

fn family_of(spec: &str) -> Option<String> {
    match bundled(spec) {
        Some(f) => Some(f.family.to_string()),
        None => std::fs::read(spec).ok().and_then(|b| family_in(&b)),
    }
}

impl Brand {
    pub fn is_default(&self) -> bool {
        Brand { name: self.name.clone(), ..Brand::default() } == *self
    }

    pub fn accent(&self) -> Option<Rgb> {
        self.accent.as_deref().and_then(rgb)
    }
    pub fn text(&self) -> Option<Rgb> {
        self.text.as_deref().and_then(rgb)
    }
    pub fn muted(&self) -> Option<Rgb> {
        self.muted.as_deref().and_then(rgb)
    }
    /// The accent at 9 % on white: a note's box.
    pub fn note_bg(&self) -> Option<Rgb> {
        self.accent().map(|a| mix(WHITE, a, 0.09))
    }
    /// The accent lightened for a dark background.
    pub fn dark_accent(&self) -> Option<Rgb> {
        self.accent().map(|a| mix(a, WHITE, 0.35))
    }
    /// The click marker's colour, or the default red.
    pub fn marker(&self) -> Rgba<u8> {
        match self.marker.as_deref().and_then(rgb) {
            Some((r, g, b)) => Rgba([r, g, b, 255]),
            None => crate::annotate::MARKER,
        }
    }
    /// Whether the marker is the default red, which the guides name ("marked in red").
    pub fn marker_is_red(&self) -> bool {
        self.marker() == crate::annotate::MARKER
    }

    /// The heading font's face: a bundled family's bold, or the imported file.
    pub fn heading_font_bytes(&self) -> Option<&'static [u8]> {
        font_bytes(self.heading_font.as_deref()?, true)
    }
    /// The body font's regular face.
    pub fn body_font_bytes(&self) -> Option<&'static [u8]> {
        font_bytes(self.body_font.as_deref()?, false)
    }
    /// Bold within body text: the body family's bold when bundled, else the heading font.
    pub fn body_bold_font_bytes(&self) -> Option<&'static [u8]> {
        let body = self.body_font.as_deref()?;
        match bundled(body) {
            Some(f) => Some(f.bold),
            None => self.heading_font_bytes().or_else(|| font_bytes(body, false)),
        }
    }
    pub fn heading_family(&self) -> Option<String> {
        family_of(self.heading_font.as_deref()?)
    }
    pub fn body_family(&self) -> Option<String> {
        family_of(self.body_font.as_deref()?)
    }

    /// "with Handoff" or "by Acme Ltd", after "Recorded 3 Nov".
    pub fn credit(&self) -> String {
        match self.organisation.as_deref().map(str::trim).filter(|o| !o.is_empty()) {
            Some(o) => format!("by {o}"),
            None => "with Handoff".to_string(),
        }
    }
    /// The brand's own footer line, if any, with a full stop and a space, before "Made with Handoff".
    pub fn footer_lead(&self) -> String {
        match self.footer.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
            Some(f) if f.ends_with(['.', '!', '?']) => format!("{f} "),
            Some(f) => format!("{f}. "),
            None => String::new(),
        }
    }

    /// Readability warnings for the settings: text and accent on white, the marker on light and
    /// dark screenshots.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(t) = self.text().filter(|&t| contrast(t, WHITE) < 4.5) {
            out.push(format!("The text colour is hard to read on white ({:.1}:1; 4.5:1 or more reads well).", contrast(t, WHITE)));
        }
        if let Some(a) = self.accent().filter(|&a| contrast(a, WHITE) < 3.0) {
            out.push(format!("The accent colour is faint on white ({:.1}:1): headings and step numbers will be hard to see.", contrast(a, WHITE)));
        }
        if let Some((r, g, b)) = self.marker.as_deref().and_then(rgb) {
            let m = (r, g, b);
            if contrast(m, WHITE) < 3.0 || contrast(m, BLACK) < 3.0 {
                out.push("The click marker may not stand out on very light or very dark screenshots.".into());
            }
        }
        out
    }

    /// Write this brand into an export folder: the logo as `images/logo.png` and `brand.json`.
    /// Returns the brand as the export knows it (logo relative to the folder). Nothing is written
    /// for the default brand.
    pub fn write_into(&self, dir: &Path) -> anyhow::Result<Brand> {
        let mut out = self.clone();
        let _ = std::fs::remove_file(dir.join(LOGO));
        out.logo = None;
        if let Some(src) = self.logo.as_deref().filter(|p| Path::new(p).exists()) {
            let img = image::open(src)?;
            std::fs::create_dir_all(dir.join("images"))?;
            img.save_with_format(dir.join(LOGO), image::ImageFormat::Png)?;
            out.logo = Some(LOGO.to_string());
        }
        if out.is_default() {
            let _ = std::fs::remove_file(dir.join(FILE));
        } else {
            std::fs::write(dir.join(FILE), serde_json::to_string_pretty(&out)?)?;
        }
        Ok(out)
    }

    /// The brand an export was made in, the logo as an absolute path; the default when it has none.
    pub fn read_from(dir: &Path) -> Brand {
        let mut b: Brand = std::fs::read_to_string(dir.join(FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        b.logo = b.logo.map(|l| dir.join(l)).filter(|p| p.exists()).map(|p| p.display().to_string());
        b
    }

    /// How the guides name the click marks: "marked in red", or just "marked" in another colour.
    pub fn marked(&self) -> &'static str {
        if self.marker_is_red() { "marked in red" } else { "marked" }
    }

    /// The logo line at the top of an export's Markdown (which the PDF and Word file are laid out
    /// from), when the export has the logo in [`LOGO`].
    pub fn md_logo(&self) -> String {
        if self.logo.as_deref() == Some(LOGO) { format!("![Logo]({LOGO})\n\n") } else { String::new() }
    }

    /// The logo, if set and readable.
    pub fn logo_path(&self) -> Option<PathBuf> {
        self.logo.as_deref().map(PathBuf::from).filter(|p| p.exists())
    }
}

/// The extension of a brand file, to share a brand between computers.
pub const FILE_EXT: &str = "handoff-brand";

/// A brand as one file: its settings, and its logo and imported fonts embedded.
#[derive(Debug, Serialize, Deserialize)]
struct BrandFile {
    format: String,
    version: u32,
    brand: Brand,
    /// File name to base64 contents: `logo.png`, `heading-font.ttf`, `body-font.otf`.
    files: std::collections::BTreeMap<String, String>,
}

impl Brand {
    /// This brand as the text of a `.handoff-brand` file.
    pub fn to_file(&self) -> anyhow::Result<String> {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut files = std::collections::BTreeMap::new();
        let mut brand = self.clone();
        let mut embed = |spec: &mut Option<String>, name: &str| -> anyhow::Result<()> {
            if let Some(p) = spec.clone().filter(|p| bundled(p).is_none()) {
                let ext = Path::new(&p).extension().and_then(|e| e.to_str()).unwrap_or("bin").to_lowercase();
                let file = format!("{name}.{ext}");
                files.insert(file.clone(), b64.encode(std::fs::read(&p)?));
                *spec = Some(file);
            }
            Ok(())
        };
        embed(&mut brand.logo, "logo")?;
        embed(&mut brand.heading_font, "heading-font")?;
        embed(&mut brand.body_font, "body-font")?;
        Ok(serde_json::to_string_pretty(&BrandFile { format: FILE_EXT.into(), version: 1, brand, files })?)
    }

    /// The brand in a `.handoff-brand` file's text, its files written into `dir`.
    pub fn from_file(text: &str, dir: &Path) -> anyhow::Result<Brand> {
        use base64::Engine;
        let f: BrandFile = serde_json::from_str(text).map_err(|_| anyhow::anyhow!("This is not a Handoff brand file."))?;
        anyhow::ensure!(f.format == FILE_EXT, "This is not a Handoff brand file.");
        let mut brand = f.brand;
        std::fs::create_dir_all(dir)?;
        for spec in [&mut brand.logo, &mut brand.heading_font, &mut brand.body_font] {
            if let Some(name) = spec.clone().filter(|n| bundled(n).is_none()) {
                // Only a plain file name from the brand file's own list.
                let data = f.files.get(&name).filter(|_| !name.contains(['/', '\\']) && !name.starts_with('.'));
                *spec = match data {
                    Some(data) => {
                        let path = dir.join(&name);
                        std::fs::write(&path, base64::engine::general_purpose::STANDARD.decode(data)?)?;
                        Some(path.display().to_string())
                    }
                    None => None,
                };
            }
        }
        if let Some(logo) = &brand.logo {
            check_logo(Path::new(logo)).map_err(|e| anyhow::anyhow!(e))?;
        }
        for font in [&brand.heading_font, &brand.body_font].into_iter().flatten().filter(|f| bundled(f).is_none()) {
            check_font(Path::new(font)).map_err(|e| anyhow::anyhow!(e))?;
        }
        Ok(brand)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_mix_and_contrast() {
        assert_eq!(rgb("#1d4ed8"), Some((0x1d, 0x4e, 0xd8)));
        assert_eq!(rgb("1D4ED8"), Some((0x1d, 0x4e, 0xd8)));
        assert_eq!(rgb("#12345"), None);
        assert_eq!(rgb("red"), None);
        assert_eq!(hex((0x1d, 0x4e, 0xd8)), "#1d4ed8");
        assert_eq!(mix((0, 0, 0), (255, 255, 255), 0.5), (128, 128, 128));
        assert!((contrast(BLACK, WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(WHITE, WHITE) - 1.0).abs() < 0.01);
    }

    #[test]
    fn the_default_brand_sets_nothing() {
        let b = Brand::default();
        assert!(b.is_default());
        assert_eq!((b.accent(), b.note_bg(), b.heading_font_bytes(), b.body_family()), (None, None, None, None));
        assert_eq!(b.credit(), "with Handoff");
        assert_eq!(b.footer_lead(), "");
        assert!(b.marker_is_red());
        assert!(b.warnings().is_empty());
        assert!(Brand { name: "Handoff".into(), ..Brand::default() }.is_default(), "a name alone is still the default look");
    }

    #[test]
    fn a_brand_derives_its_tints_and_words() {
        let b = Brand {
            accent: Some("#0a7c3e".into()),
            organisation: Some(" Acme Ltd ".into()),
            footer: Some("Internal use only".into()),
            marker: Some("#ff00ff".into()),
            ..Brand::default()
        };
        assert_eq!(b.note_bg(), Some(mix(WHITE, (0x0a, 0x7c, 0x3e), 0.09)));
        assert_eq!(b.credit(), "by Acme Ltd");
        assert_eq!(b.footer_lead(), "Internal use only. ");
        assert_eq!(b.marker(), Rgba([255, 0, 255, 255]));
        assert!(!b.marker_is_red());
    }

    #[test]
    fn bundled_fonts_give_both_faces_and_their_names() {
        for f in FONTS {
            let b = Brand { heading_font: Some(f.id.into()), body_font: Some(f.id.into()), ..Brand::default() };
            assert!(ttf_parser::Face::parse(b.heading_font_bytes().unwrap(), 0).is_ok(), "{}", f.id);
            assert!(ttf_parser::Face::parse(b.body_font_bytes().unwrap(), 0).is_ok(), "{}", f.id);
            assert_ne!(b.heading_font_bytes(), b.body_font_bytes(), "{}: bold and regular differ", f.id);
            assert_eq!(b.body_family().as_deref(), Some(f.family));
            assert_eq!(family_in(f.regular).as_deref(), Some(f.family), "the file's own name matches");
        }
    }

    #[test]
    fn imported_fonts_and_logos_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let font = dir.path().join("Brand.ttf");
        std::fs::write(&font, FONTS[2].regular).unwrap();
        assert_eq!(check_font(&font).as_deref(), Ok("Inter"));
        let junk = dir.path().join("junk.ttf");
        std::fs::write(&junk, b"not a font").unwrap();
        assert!(check_font(&junk).is_err());
        let logo = dir.path().join("logo.png");
        image::RgbaImage::from_pixel(40, 20, Rgba([10, 20, 30, 255])).save(&logo).unwrap();
        assert!(check_logo(&logo).is_ok());
        assert!(check_logo(&dir.path().join("logo.gif")).is_err());
    }

    #[test]
    fn an_export_keeps_its_brand_and_logo() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src-logo.jpg");
        image::RgbImage::from_pixel(40, 20, image::Rgb([200, 30, 30])).save(&src).unwrap();
        let out = dir.path().join("export");
        std::fs::create_dir_all(&out).unwrap();
        let b = Brand { name: "Acme".into(), accent: Some("#0a7c3e".into()), logo: Some(src.display().to_string()), ..Brand::default() };
        let written = b.write_into(&out).unwrap();
        assert_eq!(written.logo.as_deref(), Some(LOGO));
        assert!(out.join(LOGO).exists() && out.join(FILE).exists());
        let read = Brand::read_from(&out);
        assert_eq!(read.accent.as_deref(), Some("#0a7c3e"));
        assert_eq!(read.logo_path(), Some(out.join(LOGO)));
        // Exported again with the default brand: no brand.json, no logo left behind.
        Brand::default().write_into(&out).unwrap();
        assert!(!out.join(FILE).exists() && !out.join(LOGO).exists());
        assert_eq!(Brand::read_from(&out), Brand::default());
    }

    #[test]
    fn a_brand_file_carries_its_logo_and_fonts() {
        let dir = tempfile::tempdir().unwrap();
        let logo = dir.path().join("acme.png");
        image::RgbaImage::from_pixel(40, 20, Rgba([10, 124, 62, 255])).save(&logo).unwrap();
        let font = dir.path().join("Brand.ttf");
        std::fs::write(&font, FONTS[2].bold).unwrap();
        let b = Brand {
            name: "Acme".into(),
            accent: Some("#0a7c3e".into()),
            heading_font: Some(font.display().to_string()),
            body_font: Some("noto-serif".into()),
            logo: Some(logo.display().to_string()),
            ..Brand::default()
        };
        let text = b.to_file().unwrap();
        assert!(!text.contains(&dir.path().display().to_string()), "no paths of this computer in the file");
        let other = tempfile::tempdir().unwrap();
        let back = Brand::from_file(&text, other.path()).unwrap();
        assert_eq!((back.name.as_str(), back.accent.as_deref(), back.body_font.as_deref()), ("Acme", Some("#0a7c3e"), Some("noto-serif")));
        assert_eq!(std::fs::read(back.heading_font.unwrap()).unwrap(), FONTS[2].bold);
        assert!(check_logo(Path::new(&back.logo.unwrap())).is_ok());
        assert!(Brand::from_file("{}", other.path()).is_err());
        // A file naming a path outside its own list is not followed.
        let sneaky = text.replace("\"logo.png\"", "\"../logo.png\"");
        assert!(Brand::from_file(&sneaky, other.path()).map(|b| b.logo.is_none()).unwrap_or(true));
    }

    #[test]
    fn warnings_point_out_hard_to_read_colours() {
        let b = Brand { text: Some("#bbbbbb".into()), accent: Some("#ffee88".into()), marker: Some("#f2f2f2".into()), ..Brand::default() };
        assert_eq!(b.warnings().len(), 3);
        let fine = Brand { text: Some("#111111".into()), accent: Some("#0a7c3e".into()), marker: Some("#dc2626".into()), ..Brand::default() };
        assert!(fine.warnings().is_empty(), "{:?}", fine.warnings());
    }
}
