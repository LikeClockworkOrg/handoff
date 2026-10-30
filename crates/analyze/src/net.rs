//! Every network request Handoff makes goes through this module, and only two kinds exist:
//!
//! - **Ollama on this computer** (`local_client`): loopback addresses only, no proxy, no
//!   redirects. Screens, notes and prompts only ever travel this way.
//! - **Downloads the person asked for** (`download_client`): the text recognition models and the
//!   Whisper model, from the hosts below and nowhere else, and nothing at all in offline mode.
//!   Nothing about the person's work is sent; these are plain file fetches.
//!
//! A test below fails the build if an HTTP client is created anywhere else, and the macOS
//! end-to-end test watches the app's connections (docs/network.md).

use anyhow::{anyhow, bail};
use reqwest::{redirect, Url};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Hosts a download may come from: the ocrs project's models, and Hugging Face for Whisper.
const DOWNLOAD_HOSTS: &[&str] = &["ocrs-models.s3-accelerate.amazonaws.com", "huggingface.co"];
/// Hugging Face serves its files from its CDN, under hf.co, by redirect.
const DOWNLOAD_HOST_SUFFIXES: &[&str] = &[".hf.co"];

static OFFLINE: AtomicBool = AtomicBool::new(false);

/// The client type the two constructors below return.
pub type Client = reqwest::Client;

/// Offline mode: no downloads at all, including models Ollama would fetch for Handoff.
pub fn set_offline(on: bool) {
    OFFLINE.store(on, Ordering::SeqCst);
}

pub fn offline() -> bool {
    OFFLINE.load(Ordering::SeqCst)
}

pub const OFFLINE_MESSAGE: &str =
    "Offline mode is on, so Handoff downloads nothing. Turn it off in Settings to download, or \
     copy the model file into the models folder.";

fn is_loopback(url: &Url) -> bool {
    url.scheme() == "http"
        && matches!(
            url.host_str(),
            Some("127.0.0.1") | Some("localhost") | Some("[::1]") | Some("::1")
        )
}

fn download_host_allowed(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(|h| {
            DOWNLOAD_HOSTS.contains(&h) || DOWNLOAD_HOST_SUFFIXES.iter().any(|s| h.ends_with(s))
        })
}

/// Fails unless `url` is on this computer.
pub fn check_local(url: &str) -> anyhow::Result<()> {
    let parsed = Url::parse(url).map_err(|e| anyhow!("bad address {url}: {e}"))?;
    if !is_loopback(&parsed) {
        bail!("Handoff only talks to Ollama on this computer, not {url}");
    }
    Ok(())
}

/// Fails unless `url` is an allowed download and offline mode is off.
pub fn check_download(url: &str) -> anyhow::Result<()> {
    if offline() {
        bail!(OFFLINE_MESSAGE);
    }
    let parsed = Url::parse(url).map_err(|e| anyhow!("bad address {url}: {e}"))?;
    if !download_host_allowed(&parsed) {
        bail!("{url} is not one of the places Handoff downloads models from");
    }
    Ok(())
}

/// A client for Ollama on this computer. Use with [`check_local`] on each address.
pub fn local_client(timeout: Option<Duration>, connect: Duration) -> anyhow::Result<reqwest::Client> {
    let mut b = reqwest::Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .connect_timeout(connect);
    if let Some(t) = timeout {
        b = b.timeout(t);
    }
    Ok(b.build()?)
}

/// A client for a download the person asked for. Redirects are followed only to allowed hosts.
/// Use with [`check_download`] on the address.
pub fn download_client(timeout: Option<Duration>) -> anyhow::Result<reqwest::Client> {
    if offline() {
        bail!(OFFLINE_MESSAGE);
    }
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > 5 {
            attempt.error("too many redirects")
        } else if download_host_allowed(attempt.url()) {
            attempt.follow()
        } else {
            let to = attempt.url().host_str().unwrap_or("").to_string();
            attempt.error(format!("refused a redirect to {to}"))
        }
    });
    let mut b = reqwest::Client::builder()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(10));
    if let Some(t) = timeout {
        b = b.timeout(t);
    }
    Ok(b.build()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn local_means_this_computer() {
        assert!(check_local("http://127.0.0.1:11434/api/tags").is_ok());
        assert!(check_local("http://localhost:11434").is_ok());
        assert!(check_local("http://[::1]:11434").is_ok());
        assert!(check_local("http://192.168.1.20:11434").is_err());
        assert!(check_local("https://ollama.com/api/chat").is_err());
        assert!(check_local("http://127.0.0.1.example.com:11434").is_err());
    }

    #[test]
    fn downloads_only_from_the_model_hosts_and_never_offline() {
        assert!(check_download(crate::ocr::DETECTION_URL).is_ok());
        assert!(check_download("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin").is_ok());
        assert!(check_download("https://us.aws.cdn.hf.co/xet-bridge-us/abc").is_ok());
        assert!(check_download("http://huggingface.co/x").is_err(), "plain http");
        assert!(check_download("https://evilhf.co/x").is_err());
        assert!(check_download("https://example.com/model.onnx").is_err());
        set_offline(true);
        let refused = check_download(crate::ocr::DETECTION_URL);
        set_offline(false);
        assert!(refused.is_err());
    }

    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if !matches!(p.file_name().and_then(|n| n.to_str()), Some("target" | "gen" | "node_modules")) {
                    rust_files(&p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// The guarantee in docs/network.md rests on this: no HTTP client is made outside this file.
    #[test]
    fn no_http_client_is_made_anywhere_else() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        for d in ["crates", "src-tauri/src"] {
            rust_files(&root.join(d), &mut files);
        }
        assert!(files.len() > 20, "found the sources");
        let banned = ["reqwest::Client", "Client::builder", "ClientBuilder", "reqwest::get", "reqwest::blocking", "TcpStream", "UdpSocket", "ureq::", "hyper::"];
        let mut hits = Vec::new();
        for f in files {
            if f.ends_with("analyze/src/net.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&f).unwrap();
            for b in banned {
                if text.contains(b) {
                    hits.push(format!("{} uses {b}", f.display()));
                }
            }
        }
        assert!(hits.is_empty(), "network access outside net.rs: {hits:#?}");
    }
}
