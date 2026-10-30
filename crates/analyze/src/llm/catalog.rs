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
}
