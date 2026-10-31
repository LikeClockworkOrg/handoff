//! Models Handoff suggests downloading when Ollama has none, or only a small one. Every entry is
//! a text model that handles JSON mode; sizes are the download size from the Ollama library.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct CatalogModel {
    /// Ollama model name, as passed to `ollama pull`.
    pub name: &'static str,
    pub size_bytes: u64,
    /// One line for the person choosing: speed, quality, memory.
    pub note: &'static str,
}

const GB: u64 = 1_000_000_000;

/// Smallest first.
pub const CATALOG: &[CatalogModel] = &[
    CatalogModel {
        name: "llama3.2:3b",
        size_bytes: 2_020 * GB / 1000,
        note: "Fastest, plainer wording. Fine with 8 GB of memory.",
    },
    CatalogModel {
        name: "qwen3:4b",
        size_bytes: 2_500 * GB / 1000,
        note: "Quick, and good enough for most tasks. Fine with 8 GB of memory.",
    },
    CatalogModel {
        name: "qwen3.5:4b",
        size_bytes: 3_320 * GB / 1000,
        note: "Newer generation of the same size, a little slower.",
    },
    CatalogModel {
        name: "qwen3:8b",
        size_bytes: 5_230 * GB / 1000,
        note: "Clearer descriptions, about twice as slow. Wants 16 GB of memory.",
    },
    CatalogModel {
        name: "qwen3.5:9b",
        size_bytes: 6_550 * GB / 1000,
        note: "Newer and larger. Wants 16 GB of memory.",
    },
    CatalogModel {
        name: "qwen3:14b",
        size_bytes: 9_280 * GB / 1000,
        note: "Most careful, slowest. Wants 24 GB of memory or more.",
    },
];

/// The computer's memory in bytes, or `None` when the system does not say.
pub fn memory_bytes() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let mut bytes: u64 = 0;
        let mut len = std::mem::size_of::<u64>();
        let name = std::ffi::CString::new("hw.memsize").ok()?;
        let r = unsafe { libc::sysctlbyname(name.as_ptr(), (&mut bytes as *mut u64).cast(), &mut len, std::ptr::null_mut(), 0) };
        (r == 0 && bytes > 0).then_some(bytes)
    }
    #[cfg(target_os = "linux")]
    {
        let info = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb: u64 = info.lines().find(|l| l.starts_with("MemTotal:"))?.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut s: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some(s.ullTotalPhys)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    None
}

/// The model suggested for this computer, and why, in a sentence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Recommendation {
    /// An Ollama model name, or `apple-on-device`.
    pub model: String,
    pub reason: String,
}

/// Suggest a model for a computer with `memory` bytes, where Apple's on-device model is or is
/// not available. A model needs memory for itself and leaves the rest for the apps the task uses:
/// about twice its size is comfortable.
pub fn recommend(memory: Option<u64>, apple_available: bool) -> Recommendation {
    let gb = memory.map(|b| (b as f64 / (1u64 << 30) as f64).round() as u64);
    let pick = |model: &str, reason: String| Recommendation { model: model.into(), reason };
    match gb {
        Some(g) if apple_available && g < 16 => pick(
            super::apple::APPLE_MODEL,
            format!("With {g} GB of memory, Apple's on-device model is the best fit: it is built into macOS, needs no download, and leaves memory for the apps you record."),
        ),
        Some(g) if g < 8 => pick("llama3.2:3b", format!("With {g} GB of memory, a small model keeps the computer responsive while it writes.")),
        Some(g) if g < 16 => pick("qwen3:4b", format!("With {g} GB of memory, a 4B model writes good steps and leaves room for your other apps.")),
        Some(g) if g < 32 => pick(
            "qwen3:8b",
            format!(
                "With {g} GB of memory, an 8B model fits comfortably and writes clearer steps than smaller ones.{}",
                if apple_available { " Apple's on-device model is the choice with nothing to download." } else { "" }
            ),
        ),
        Some(g) => pick("qwen3:14b", format!("With {g} GB of memory, the largest suggested model fits and writes the most careful steps.")),
        None if apple_available => pick(super::apple::APPLE_MODEL, "Apple's on-device model is built into macOS and needs no download.".into()),
        None => pick("qwen3:4b", "A 4B model writes good steps on most computers.".into()),
    }
}

/// Whether `installed` (as Ollama lists it) is the catalog entry `name`. Ollama reports a bare
/// name with `:latest`.
pub fn is_installed(name: &str, installed: &[String]) -> bool {
    installed.iter().any(|m| {
        m == name || (!name.contains(':') && m.strip_suffix(":latest") == Some(name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_sorted_by_size_and_named_with_tags() {
        assert!(CATALOG.windows(2).all(|w| w[0].size_bytes <= w[1].size_bytes));
        assert!(CATALOG.iter().all(|m| m.name.contains(':') && !m.note.is_empty()));
    }

    #[test]
    fn installed_matches_exact_and_latest() {
        let have = vec!["qwen3:4b".to_string(), "phi4-mini:latest".to_string()];
        assert!(is_installed("qwen3:4b", &have));
        assert!(!is_installed("qwen3:8b", &have));
        assert!(is_installed("phi4-mini", &have));
    }

    #[test]
    fn the_suggestion_follows_the_memory() {
        let gb = |g: u64| Some(g << 30);
        assert_eq!(recommend(gb(8), true).model, "apple-on-device");
        assert_eq!(recommend(gb(8), false).model, "qwen3:4b");
        assert_eq!(recommend(gb(4), false).model, "llama3.2:3b");
        assert_eq!(recommend(gb(16), true).model, "qwen3:8b");
        assert!(recommend(gb(16), true).reason.contains("Apple's on-device model"));
        assert!(!recommend(gb(16), false).reason.contains("Apple"));
        assert_eq!(recommend(gb(64), false).model, "qwen3:14b");
        assert_eq!(recommend(None, false).model, "qwen3:4b");
        // Every suggested Ollama model is one Handoff offers to download.
        for g in [4, 8, 16, 64] {
            let m = recommend(gb(g), false).model;
            assert!(CATALOG.iter().any(|c| c.name == m), "{m}");
        }
    }

    #[test]
    fn this_computer_says_how_much_memory_it_has() {
        assert!(memory_bytes().is_some_and(|b| b > 1 << 30));
    }
}
