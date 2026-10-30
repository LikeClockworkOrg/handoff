//! Where Handoff keeps its data, and moving it somewhere else (for example an external drive).
//!
//! The chosen folder is recorded in a small pointer file in the platform app-data folder, which
//! never moves; the database cannot hold it because the database is what moves. A move copies
//! the data, and the old copy is deleted on the next start, only once the new folder has opened.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const POINTER_FILE: &str = "storage-location.json";

/// Environment variable that points Handoff at another data folder for this process only, so a
/// test run (or a second profile) starts from an empty store without touching the real one. It
/// wins over the pointer file.
pub const DATA_DIR_ENV: &str = "HANDOFF_DATA_DIR";

/// Everything Handoff writes into its data folder. Moves copy these and cleanup removes only
/// these, never the folder itself or anything else a person put there.
const DATA_ENTRIES: &[&str] = &["handoff.db", "handoff.db-wal", "handoff.db-shm", "runs", "models"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    /// The data folder, when it is not the default.
    pub data_dir: Option<PathBuf>,
    /// The previous data folder, to delete once `data_dir` has opened.
    pub cleanup: Option<PathBuf>,
    /// The drive `data_dir` is on, so the folder is found again after the drive is renamed
    /// (which changes its mount point).
    #[serde(default)]
    pub volume: Option<VolumeRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeRef {
    pub uuid: String,
    /// The data folder's path inside the volume.
    pub relative: PathBuf,
}

pub fn read_pointer(default_dir: &Path) -> Pointer {
    std::fs::read(default_dir.join(POINTER_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn write_pointer(default_dir: &Path, pointer: &Pointer) -> std::io::Result<()> {
    std::fs::create_dir_all(default_dir)?;
    let tmp = default_dir.join(format!("{POINTER_FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(pointer)?)?;
    std::fs::rename(tmp, default_dir.join(POINTER_FILE))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub dir: PathBuf,
    /// The chosen folder when it cannot be reached (a drive that is not connected); `dir` is then
    /// the default folder and recording is refused until it is back.
    pub unavailable: Option<PathBuf>,
    /// Set by `HANDOFF_DATA_DIR`; the location cannot be changed from Settings.
    pub env_override: bool,
    /// The folder was found on its drive under a new mount point; the pointer needs updating.
    pub relocated: bool,
}

/// `find_volume` maps a volume UUID to where that volume is mounted now.
pub fn resolve(
    env: Option<PathBuf>,
    default_dir: &Path,
    pointer: &Pointer,
    find_volume: impl Fn(&str) -> Option<PathBuf>,
) -> Resolved {
    let at = |dir: PathBuf, unavailable: Option<PathBuf>, relocated: bool| Resolved {
        dir,
        unavailable,
        env_override: false,
        relocated,
    };
    if let Some(dir) = env {
        return Resolved {
            env_override: true,
            ..at(dir, None, false)
        };
    }
    match &pointer.data_dir {
        Some(dir) if dir.is_dir() => at(dir.clone(), None, false),
        Some(dir) => {
            let moved = pointer
                .volume
                .as_ref()
                .and_then(|v| find_volume(&v.uuid).map(|mount| mount.join(&v.relative)))
                .filter(|d| d.is_dir());
            match moved {
                Some(d) => at(d, None, true),
                None => at(default_dir.to_path_buf(), Some(dir.clone()), false),
            }
        }
        None => at(default_dir.to_path_buf(), None, false),
    }
}

/// The volume holding `path`, when it is a separate drive (not the startup disk).
#[cfg(target_os = "macos")]
pub fn volume_ref(path: &Path) -> Option<VolumeRef> {
    // diskutil wants the mount point, not a folder inside the volume.
    let (uuid, mount) = volume_info(&mount_point(path)?)?;
    if mount == Path::new("/") {
        return None;
    }
    Some(VolumeRef {
        uuid,
        relative: path.strip_prefix(&mount).ok()?.to_path_buf(),
    })
}

/// Where the volume with this UUID is mounted now, among the drives under `/Volumes`.
#[cfg(target_os = "macos")]
pub fn find_volume(uuid: &str) -> Option<PathBuf> {
    std::fs::read_dir("/Volumes").ok()?.flatten().find_map(|e| {
        let p = e.path();
        let is_link = std::fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(true);
        if is_link {
            return None;
        }
        volume_info(&p).filter(|(u, _)| u == uuid).map(|(_, mount)| mount)
    })
}

/// The mount point of the file system holding `path`.
#[cfg(target_os = "macos")]
fn mount_point(path: &Path) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let name = unsafe { std::ffi::CStr::from_ptr(s.f_mntonname.as_ptr()) };
    Some(PathBuf::from(name.to_str().ok()?))
}

#[cfg(target_os = "macos")]
fn volume_info(path: &Path) -> Option<(String, PathBuf)> {
    let out = std::process::Command::new("/usr/sbin/diskutil")
        .args(["info", "-plist"])
        .arg(path)
        .output()
        .ok()?;
    let xml = String::from_utf8(out.stdout).ok()?;
    Some((plist_string(&xml, "VolumeUUID")?, PathBuf::from(plist_string(&xml, "MountPoint")?)))
}

#[cfg(not(target_os = "macos"))]
pub fn volume_ref(_path: &Path) -> Option<VolumeRef> {
    None
}

#[cfg(not(target_os = "macos"))]
pub fn find_volume(_uuid: &str) -> Option<PathBuf> {
    None
}

/// The `<string>` value following `<key>key</key>` in an XML property list.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist_string(xml: &str, key: &str) -> Option<String> {
    let after = &xml[xml.find(&format!("<key>{key}</key>"))?..];
    let start = after.find("<string>")? + "<string>".len();
    let end = after[start..].find("</string>")? + start;
    Some(after[start..end].trim().to_string())
}

/// The folder data goes into when someone picks `chosen`: a folder that already is a Handoff
/// data folder (or is named Handoff) is used as is, anything else gets a `Handoff` folder inside,
/// so picking a drive does not scatter files over its top level.
pub fn target_for(chosen: &Path) -> PathBuf {
    if chosen.join("handoff.db").exists() || chosen.file_name().is_some_and(|n| n == "Handoff") {
        chosen.to_path_buf()
    } else {
        chosen.join("Handoff")
    }
}

/// Copy Handoff's files (not the database, which is copied through SQLite) from `src` to `dst`.
/// Returns how many files were copied.
pub fn copy_files(src: &Path, dst: &Path) -> std::io::Result<u64> {
    let mut n = 0;
    for entry in ["runs", "models"] {
        let from = src.join(entry);
        if from.is_dir() {
            n += copy_tree(&from, &dst.join(entry))?;
        }
    }
    Ok(n)
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<u64> {
    std::fs::create_dir_all(dst)?;
    let mut n = 0;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            n += copy_tree(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Files under `runs` and `models`, for checking a copy.
pub fn count_files(dir: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        std::fs::read_dir(p)
            .map(|rd| {
                rd.flatten()
                    .map(|e| match e.file_type() {
                        Ok(t) if t.is_dir() => walk(&e.path()),
                        Ok(_) => 1,
                        Err(_) => 0,
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    walk(&dir.join("runs")) + walk(&dir.join("models"))
}

/// Delete Handoff's own files from `dir`, leaving the folder and anything else in it.
pub fn remove_data(dir: &Path) -> std::io::Result<()> {
    for entry in DATA_ENTRIES {
        let p = dir.join(entry);
        if p.is_dir() {
            std::fs::remove_dir_all(&p)?;
        } else if p.exists() {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Volume {
    pub name: String,
    pub path: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

/// External drives a person might store recordings on: everything mounted under `/Volumes` on
/// macOS (the startup disk's own entry is a symlink and is skipped), and under `/media/$USER` or
/// `/run/media/$USER` on Linux. Elsewhere the folder dialog is the only way to choose.
pub fn volumes() -> Vec<Volume> {
    let roots: Vec<PathBuf> = if cfg!(target_os = "macos") {
        vec![PathBuf::from("/Volumes")]
    } else if cfg!(target_os = "linux") {
        let user = std::env::var("USER").unwrap_or_default();
        vec![
            PathBuf::from("/media").join(&user),
            PathBuf::from("/run/media").join(&user),
        ]
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let is_link = std::fs::symlink_metadata(&path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(true);
            if is_link || !path.is_dir() {
                continue;
            }
            let Some((free_bytes, total_bytes)) = space(&path) else { continue };
            out.push(Volume {
                name: e.file_name().to_string_lossy().to_string(),
                path: path.display().to_string(),
                free_bytes,
                total_bytes,
            });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Free and total bytes of the file system holding `path`.
#[cfg(target_os = "macos")]
pub fn space(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // statfs, not statvfs: macOS's statvfs has 32-bit block counts.
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let b = s.f_bsize as u64;
    Some((s.f_bavail * b, s.f_blocks * b))
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn space(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let f = s.f_frsize as u64;
    Some((s.f_bavail as u64 * f, s.f_blocks as u64 * f))
}

#[cfg(not(unix))]
pub fn space(_path: &Path) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_wins_then_pointer_then_default() {
        let default = PathBuf::from("/default");
        let here = tempfile::tempdir().unwrap();
        let pointer = Pointer {
            data_dir: Some(here.path().to_path_buf()),
            ..Default::default()
        };
        let r = resolve(Some("/env".into()), &default, &pointer, |_| None);
        assert_eq!(r.dir, PathBuf::from("/env"));
        assert!(r.env_override);

        let r = resolve(None, &default, &pointer, |_| None);
        assert_eq!(r.dir, here.path());
        assert_eq!(r.unavailable, None);

        let r = resolve(None, &default, &Pointer::default(), |_| None);
        assert_eq!(r.dir, default);
    }

    #[test]
    fn missing_drive_falls_back_and_says_so() {
        let default = PathBuf::from("/default");
        let gone = PathBuf::from("/Volumes/Not Connected/Handoff");
        let pointer = Pointer {
            data_dir: Some(gone.clone()),
            ..Default::default()
        };
        let r = resolve(None, &default, &pointer, |_| None);
        assert_eq!(r.dir, default);
        assert_eq!(r.unavailable, Some(gone));
    }

    #[test]
    fn renamed_drive_is_found_by_uuid() {
        let drive = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(drive.path().join("Handoff")).unwrap();
        let pointer = Pointer {
            data_dir: Some("/Volumes/Old Name/Handoff".into()),
            cleanup: None,
            volume: Some(VolumeRef {
                uuid: "ABC".into(),
                relative: "Handoff".into(),
            }),
        };
        let mount = drive.path().to_path_buf();
        let r = resolve(None, Path::new("/default"), &pointer, |u| (u == "ABC").then(|| mount.clone()));
        assert_eq!(r.dir, drive.path().join("Handoff"));
        assert!(r.relocated);
        assert_eq!(r.unavailable, None);

        let r = resolve(None, Path::new("/default"), &pointer, |_| None);
        assert_eq!(r.unavailable, Some(PathBuf::from("/Volumes/Old Name/Handoff")));
    }

    #[test]
    fn plist_values_are_read() {
        let xml = "<dict><key>MountPoint</key>\n<string>/Volumes/Globx</string>\n<key>VolumeUUID</key><string>5A34-58</string></dict>";
        assert_eq!(plist_string(xml, "VolumeUUID").as_deref(), Some("5A34-58"));
        assert_eq!(plist_string(xml, "MountPoint").as_deref(), Some("/Volumes/Globx"));
        assert_eq!(plist_string(xml, "Missing"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mount_point_of_a_folder_is_its_volume() {
        assert_eq!(mount_point(Path::new("/")), Some(PathBuf::from("/")));
        // Any external drive that happens to be mounted: a folder on it resolves to its root.
        for v in volumes() {
            let root = PathBuf::from(&v.path);
            if let Some(sub) = std::fs::read_dir(&root).ok().and_then(|mut rd| {
                rd.find_map(|e| e.ok().map(|e| e.path()).filter(|p| p.is_dir()))
            }) {
                assert_eq!(mount_point(&sub), Some(root));
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn startup_disk_is_not_a_volume_ref() {
        assert_eq!(volume_ref(&std::env::temp_dir()), None);
    }

    #[test]
    fn picking_a_drive_makes_a_handoff_folder() {
        let drive = tempfile::tempdir().unwrap();
        assert_eq!(target_for(drive.path()), drive.path().join("Handoff"));
        let named = drive.path().join("Handoff");
        assert_eq!(target_for(&named), named);
        let existing = drive.path().join("Old data");
        std::fs::create_dir_all(&existing).unwrap();
        std::fs::write(existing.join("handoff.db"), b"").unwrap();
        assert_eq!(target_for(&existing), existing);
    }

    #[test]
    fn pointer_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_pointer(dir.path()), Pointer::default());
        let p = Pointer {
            data_dir: Some("/Volumes/External/Handoff".into()),
            cleanup: Some("/old".into()),
            volume: Some(VolumeRef {
                uuid: "5A345810".into(),
                relative: "Handoff".into(),
            }),
        };
        write_pointer(dir.path(), &p).unwrap();
        assert_eq!(read_pointer(dir.path()), p);
    }

    #[test]
    fn copy_then_cleanup_touches_only_handoff_files() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(src.path().join("runs/1")).unwrap();
        std::fs::write(src.path().join("runs/1/0001.webp"), b"img").unwrap();
        std::fs::create_dir_all(src.path().join("models")).unwrap();
        std::fs::write(src.path().join("models/text.rten"), b"m").unwrap();
        std::fs::write(src.path().join("handoff.db"), b"db").unwrap();
        std::fs::write(src.path().join(POINTER_FILE), b"{}").unwrap();
        std::fs::write(src.path().join("notes.txt"), b"mine").unwrap();

        assert_eq!(copy_files(src.path(), dst.path()).unwrap(), 2);
        assert_eq!(count_files(dst.path()), 2);
        assert_eq!(std::fs::read(dst.path().join("runs/1/0001.webp")).unwrap(), b"img");

        remove_data(src.path()).unwrap();
        assert!(!src.path().join("runs").exists());
        assert!(!src.path().join("models").exists());
        assert!(!src.path().join("handoff.db").exists());
        assert!(src.path().join(POINTER_FILE).exists(), "pointer kept");
        assert!(src.path().join("notes.txt").exists(), "other files kept");
    }

    #[cfg(unix)]
    #[test]
    fn space_of_temp_dir_is_known() {
        let (free, total) = space(&std::env::temp_dir()).unwrap();
        assert!(total > 0 && free <= total);
    }
}
