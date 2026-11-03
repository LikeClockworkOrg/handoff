//! Brands (docs/plan-branding.md): saved presets of colours, fonts, a logo and a few words for
//! exports. A preset's logo and imported fonts are copied into `brands/<id>/` in the data folder,
//! so an export never depends on the file it was chosen from.

use super::err;
use crate::AppState;
use base64::Engine;
use handoff_export::brand::{self, Brand, FONTS};
use handoff_store::Store;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::State;

#[derive(Debug, Clone, Serialize)]
pub struct Preset {
    pub id: i64,
    pub name: String,
    pub brand: Brand,
    /// Hard-to-read colours, for the settings.
    pub warnings: Vec<String>,
    /// The imported fonts' family names, as the settings show them.
    pub heading_family: Option<String>,
    pub body_family: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FontChoice {
    pub id: String,
    pub family: String,
}

/// A brand file in the shared library folder, offered to import.
#[derive(Debug, Clone, Serialize)]
pub struct SharedBrand {
    pub path: String,
    pub name: String,
    /// A preset of the same name is here already.
    pub imported: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Brands {
    pub presets: Vec<Preset>,
    pub shared: Vec<SharedBrand>,
    /// The preset exports use unless another is chosen; `None` is Handoff's own look.
    pub default_id: Option<i64>,
    pub fonts: Vec<FontChoice>,
}

fn preset(id: i64, name: String, settings: &str) -> Preset {
    let mut b: Brand = serde_json::from_str(settings).unwrap_or_default();
    b.name = name.clone();
    Preset { id, name, warnings: b.warnings(), heading_family: b.heading_family(), body_family: b.body_family(), brand: b }
}

fn default_id(store: &Store) -> Option<i64> {
    store.setting("brand").ok().flatten().and_then(|v| v.parse().ok())
}

/// The brand an export is made in: the one chosen, else the default preset, else Handoff's.
pub(crate) fn resolve(store: &Store, chosen: Option<i64>) -> Brand {
    chosen
        .or_else(|| default_id(store))
        .and_then(|id| store.brand(id).ok().flatten())
        .map(|r| preset(r.id, r.name, &r.settings).brand)
        .unwrap_or_default()
}

#[tauri::command]
pub fn brands(state: State<AppState>) -> Result<Brands, String> {
    let store = state.store.lock().unwrap();
    let presets: Vec<Preset> = store.brands().map_err(err)?.into_iter().map(|r| preset(r.id, r.name, &r.settings)).collect();
    // Brand files at the top of the shared library, so a team uses one brand.
    let mut shared = Vec::new();
    if let Some(dir) = store.setting("shared_library").ok().flatten().filter(|d| !d.is_empty()) {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some(brand::FILE_EXT) {
                continue;
            }
            let name = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|v| v["brand"]["name"].as_str().map(String::from))
                .unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
            let imported = presets.iter().any(|p| p.name.eq_ignore_ascii_case(&name));
            shared.push(SharedBrand { path: path.display().to_string(), name, imported });
        }
        shared.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(Brands {
        presets,
        shared,
        default_id: default_id(&store),
        fonts: FONTS.iter().map(|f| FontChoice { id: f.id.into(), family: f.family.into() }).collect(),
    })
}

/// Copy `src` into the preset's folder (unless it is there already) and return the copy's path.
fn keep(dir: &Path, src: &str, name: &str) -> Result<String, String> {
    let src = Path::new(src);
    if src.starts_with(dir) {
        return Ok(src.display().to_string());
    }
    std::fs::create_dir_all(dir).map_err(err)?;
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("bin").to_lowercase();
    let dest = dir.join(format!("{name}.{ext}"));
    std::fs::copy(src, &dest).map_err(|e| format!("Could not copy {}: {e}", src.display()))?;
    Ok(dest.display().to_string())
}

fn is_bundled(spec: &str) -> bool {
    FONTS.iter().any(|f| f.id == spec)
}

/// Save a preset (a new one when `id` is none): checks its logo and imported fonts and copies
/// them into the data folder.
#[tauri::command]
pub fn save_brand(state: State<AppState>, id: Option<i64>, brand: Brand) -> Result<Preset, String> {
    let store = state.store.lock().unwrap();
    let name = if brand.name.trim().is_empty() { "My brand".to_string() } else { brand.name.trim().to_string() };
    let id = match id {
        Some(id) => id,
        None => store.add_brand(&name, "{}").map_err(err)?,
    };
    let dir = store.data_dir().join("brands").join(id.to_string());
    let mut b = brand.clone();
    b.name = name.clone();
    for c in [&mut b.accent, &mut b.text, &mut b.muted, &mut b.marker] {
        if let Some(v) = c.as_deref() {
            *c = if v.trim().is_empty() { None } else { Some(brand::hex(brand::rgb(v).ok_or_else(|| format!("{v} is not a colour (use #RRGGBB)."))?)) };
        }
    }
    for (spec, which) in [(&mut b.heading_font, "heading"), (&mut b.body_font, "body")] {
        if let Some(s) = spec.clone().filter(|s| !s.is_empty() && !is_bundled(s)) {
            brand::check_font(Path::new(&s))?;
            *spec = Some(keep(&dir, &s, &format!("{which}-font"))?);
        } else if spec.as_deref() == Some("") {
            *spec = None;
        }
    }
    if let Some(l) = b.logo.clone().filter(|l| !l.is_empty()) {
        brand::check_logo(Path::new(&l))?;
        b.logo = Some(keep(&dir, &l, "logo")?);
    } else {
        b.logo = None;
    }
    for t in [&mut b.organisation, &mut b.footer] {
        if t.as_deref().is_some_and(|s| s.trim().is_empty()) {
            *t = None;
        }
    }
    let settings = serde_json::to_string(&b).map_err(err)?;
    store.update_brand(id, &name, &settings).map_err(err)?;
    tracing::info!(id, "brand saved");
    Ok(preset(id, name, &settings))
}

#[tauri::command]
pub fn delete_brand(state: State<AppState>, id: i64) -> Result<(), String> {
    let store = state.store.lock().unwrap();
    store.delete_brand(id).map_err(err)?;
    let _ = std::fs::remove_dir_all(store.data_dir().join("brands").join(id.to_string()));
    Ok(())
}

/// The preset exports use by default; none for Handoff's own look.
#[tauri::command]
pub fn set_default_brand(state: State<AppState>, id: Option<i64>) -> Result<(), String> {
    let store = state.store.lock().unwrap();
    store.set_setting("brand", &id.map(|i| i.to_string()).unwrap_or_default()).map_err(err)
}

/// A font file's family name, or why it cannot be used.
#[tauri::command]
pub fn check_brand_font(path: String) -> Result<String, String> {
    brand::check_font(Path::new(&path))
}

/// A logo as a data URL for the settings' preview, or why it cannot be used.
#[tauri::command]
pub fn brand_logo_preview(path: String) -> Result<String, String> {
    brand::check_logo(Path::new(&path))?;
    let img = image::open(&path).map_err(err)?.thumbnail(480, 160);
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(err)?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

#[derive(Debug, Clone, Deserialize)]
pub struct SampleRequest {
    pub brand: Brand,
}

/// A one-page sample guide as a PDF in the brand, opened in the computer's PDF viewer.
#[tauri::command]
pub fn brand_sample_pdf(state: State<AppState>, request: SampleRequest) -> Result<String, String> {
    let dir: PathBuf = state.store.lock().unwrap().data_dir().join("brands").join("sample");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = handoff_export::brand_sample(&dir, &request.brand).map_err(err)?;
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(err)?;
    Ok(path.display().to_string())
}

/// Save a preset as a `.handoff-brand` file at `dest`, its logo and imported fonts inside it.
#[tauri::command]
pub fn export_brand_file(state: State<AppState>, id: i64, dest: String) -> Result<String, String> {
    let store = state.store.lock().unwrap();
    let row = store.brand(id).map_err(err)?.ok_or("This brand is not there any more.")?;
    let b = preset(row.id, row.name, &row.settings).brand;
    let mut dest = PathBuf::from(dest);
    if dest.extension().and_then(|e| e.to_str()) != Some(brand::FILE_EXT) {
        dest.set_extension(brand::FILE_EXT);
    }
    std::fs::write(&dest, b.to_file().map_err(err)?).map_err(err)?;
    tracing::info!(id, "brand file saved");
    Ok(dest.display().to_string())
}

/// Add the brand in a `.handoff-brand` file as a preset (replacing one of the same name).
#[tauri::command]
pub fn import_brand_file(state: State<AppState>, path: String) -> Result<Preset, String> {
    let store = state.store.lock().unwrap();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not read the brand file: {e}"))?;
    let staging = store.data_dir().join("brands").join("importing");
    let _ = std::fs::remove_dir_all(&staging);
    let mut b = Brand::from_file(&text, &staging).map_err(err)?;
    if b.name.trim().is_empty() {
        b.name = Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Imported brand".into());
    }
    let existing = store.brands().map_err(err)?.into_iter().find(|r| r.name.eq_ignore_ascii_case(b.name.trim())).map(|r| r.id);
    let id = match existing {
        Some(id) => id,
        None => store.add_brand(&b.name, "{}").map_err(err)?,
    };
    // Its files move from the staging folder into the preset's own.
    let dir = store.data_dir().join("brands").join(id.to_string());
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(err)?;
    for spec in [&mut b.logo, &mut b.heading_font, &mut b.body_font] {
        if let Some(p) = spec.clone().filter(|p| Path::new(p).starts_with(&staging)) {
            let dest = dir.join(Path::new(&p).file_name().unwrap_or_default());
            std::fs::rename(&p, &dest).map_err(err)?;
            *spec = Some(dest.display().to_string());
        }
    }
    let _ = std::fs::remove_dir_all(&staging);
    let settings = serde_json::to_string(&b).map_err(err)?;
    store.update_brand(id, &b.name, &settings).map_err(err)?;
    tracing::info!(id, "brand imported");
    Ok(preset(id, b.name.trim().to_string(), &settings))
}
