//! Turning frames into an MP4. One small interface, so the bundled ffmpeg can be replaced by a
//! platform's own encoder later without touching the rest (docs/plan-video.md, "Encode").

use super::frames::{FPS, HEIGHT, WIDTH};
use image::RgbaImage;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

pub trait Encoder {
    /// Add the next frame, `WIDTH`×`HEIGHT`.
    fn push(&mut self, frame: &RgbaImage) -> anyhow::Result<()>;
    /// Finish the file.
    fn finish(self: Box<Self>) -> anyhow::Result<()>;
}

/// The bundled ffmpeg, fed raw frames on its standard input. It writes to a temporary name and
/// the file takes its real name only when complete.
pub struct Ffmpeg {
    child: Child,
    stdin: Option<ChildStdin>,
    part: PathBuf,
    out: PathBuf,
}

/// The arguments ffmpeg is started with: raw RGBA in, H.264 in an MP4 out, nothing else.
pub fn ffmpeg_args(out: &Path) -> Vec<String> {
    let size = format!("{WIDTH}x{HEIGHT}");
    [
        "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
        "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &FPS.to_string(), "-i", "pipe:0",
        "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart", "-f", "mp4",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain([out.display().to_string()])
    .collect()
}

impl Ffmpeg {
    pub fn start(ffmpeg: &Path, out: &Path) -> anyhow::Result<Ffmpeg> {
        let part = out.with_extension("mp4.part");
        let mut cmd = Command::new(ffmpeg);
        cmd.args(ffmpeg_args(&part)).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| anyhow::anyhow!("Could not start the video encoder ({}): {e}", ffmpeg.display()))?;
        let stdin = child.stdin.take();
        Ok(Ffmpeg { child, stdin, part, out: out.to_path_buf() })
    }

    fn failed(&mut self) -> anyhow::Error {
        let mut err = String::new();
        if let Some(mut e) = self.child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.part);
        anyhow::anyhow!("The video encoder stopped: {}", err.trim().lines().last().unwrap_or("no message"))
    }
}

impl Encoder for Ffmpeg {
    fn push(&mut self, frame: &RgbaImage) -> anyhow::Result<()> {
        anyhow::ensure!(frame.dimensions() == (WIDTH, HEIGHT), "a frame of the wrong size");
        let stdin = self.stdin.as_mut().expect("encoder running");
        if stdin.write_all(frame.as_raw()).is_err() {
            return Err(self.failed());
        }
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> anyhow::Result<()> {
        drop(self.stdin.take());
        let status = self.child.wait()?;
        if !status.success() {
            return Err(self.failed());
        }
        std::fs::rename(&self.part, &self.out)?;
        Ok(())
    }
}

impl Drop for Ffmpeg {
    fn drop(&mut self) {
        // Given up on before finishing: stop ffmpeg and leave no half-written file.
        if self.stdin.is_some() {
            drop(self.stdin.take());
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_file(&self.part);
        }
    }
}
