//! The video overview (docs/plan-video.md): a short MP4 that flies through an exported guide,
//! made only from the exported folder (its `playbook.json`, its blurred screenshots and clips),
//! never from the recording.
//!
//! Plan (the timeline, [`timeline`]) and frames ([`frames`]) are plain code; the captions
//! ([`captions`]) may come from the local model, in one call made by the app; the frames go to
//! an [`encode::Encoder`], for now the bundled ffmpeg.

pub mod captions;
pub mod encode;
pub mod frames;
pub mod timeline;

use crate::follow::Guide;
use std::path::{Path, PathBuf};

pub const FILE: &str = "overview.mp4";
/// Where `guide.html` gets the video: after its heading.
const HTML_MARK: &str = "<!-- handoff:overview -->";

/// Make `overview.mp4` in the guide's folder with these captions (one per page), using the
/// ffmpeg at `ffmpeg`. `progress(step, steps)` as each step is drawn. Then `guide.html`, when
/// the folder has one, shows the video at the top.
pub fn make(guide: &Guide, captions: &[String], ffmpeg: &Path, progress: impl FnMut(usize, usize)) -> anyhow::Result<PathBuf> {
    let dir = Path::new(&guide.dir);
    let out = dir.join(FILE);
    let overview = timeline::plan(guide, captions);
    let mut encoder: Box<dyn encode::Encoder> = Box::new(encode::Ffmpeg::start(ffmpeg, &out)?);
    frames::render(&overview, |f| encoder.push(f), progress)?;
    encoder.finish()?;
    show_in_html(dir)?;
    Ok(out)
}

/// The video element `guide.html` shows.
pub fn html_video() -> String {
    format!(
        "{HTML_MARK}\n<video class=\"overview\" src=\"{FILE}\" controls preload=\"metadata\" playsinline \
         style=\"width:100%;max-width:960px;border-radius:8px;margin:0 0 16px\" \
         aria-label=\"A short video of the steps\"></video>\n"
    )
}

/// Put the video at the top of `guide.html` (after the heading), once.
pub fn show_in_html(dir: &Path) -> anyhow::Result<()> {
    let path = dir.join("guide.html");
    let Ok(html) = std::fs::read_to_string(&path) else { return Ok(()) };
    if html.contains(&format!("src=\"{FILE}\"")) {
        return Ok(());
    }
    let Some(at) = html.find("</h1>").map(|i| i + "</h1>".len()) else { return Ok(()) };
    let updated = format!("{}\n{}{}", &html[..at], html_video(), &html[at..]);
    std::fs::write(&path, updated)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_page_gets_the_video_once_under_its_heading() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("guide.html"), "<html><body>\n<h1>Pay invoices</h1>\n<p>Steps</p></body></html>").unwrap();
        show_in_html(dir.path()).unwrap();
        show_in_html(dir.path()).unwrap();
        let html = std::fs::read_to_string(dir.path().join("guide.html")).unwrap();
        assert_eq!(html.matches("<video").count(), 1);
        assert!(html.find("</h1>").unwrap() < html.find("<video").unwrap());
        assert!(html.find("<video").unwrap() < html.find("<p>Steps").unwrap());
    }
}
