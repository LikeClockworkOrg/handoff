//! Voice notes: record from the microphone and transcribe on this computer. Audio lives only in
//! memory, and briefly in a temporary file while it is transcribed; only the text is kept.
//!
//! Two transcribers: Apple's Speech framework, on-device only (macOS, the default there), and
//! Whisper through whisper.cpp with a model downloaded once (every platform).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Whisper wants 16 kHz mono.
pub const RATE: u32 = 16_000;
/// Longest note recorded; a note is a sentence or two, not a dictation.
const MAX_SECONDS: usize = 300;

pub const WHISPER_MODEL: &str = "ggml-base.bin";
pub const WHISPER_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin";

/// A recording in progress: the audio stream lives on its own thread (it cannot move between
/// threads on every platform) until `stop` asks for the samples.
pub struct Recorder {
    stop: mpsc::Sender<()>,
    join: JoinHandle<Result<(Vec<f32>, u32), String>>,
}

impl Recorder {
    pub fn start() -> Result<Recorder, String> {
        let (stop, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let join = std::thread::Builder::new()
            .name("handoff-voice".into())
            .spawn(move || record(stop_rx, ready_tx))
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => Ok(Recorder { stop, join }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("The microphone did not start.".into()),
        }
    }

    /// Stop and return the audio as 16 kHz mono.
    pub fn stop(self) -> Result<Vec<f32>, String> {
        let _ = self.stop.send(());
        let (samples, rate) = self.join.join().map_err(|_| "Recording failed.".to_string())??;
        Ok(resample(&samples, rate, RATE))
    }
}

fn record(stop: mpsc::Receiver<()>, ready: mpsc::Sender<Result<(), String>>) -> Result<(Vec<f32>, u32), String> {
    let fail = |msg: String| {
        let _ = ready.send(Err(msg.clone()));
        Err(msg)
    };
    let host = cpal::default_host();
    let Some(device) = host.default_input_device() else {
        return fail("No microphone found.".into());
    };
    let supported = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => return fail(format!("The microphone is not available: {e}")),
    };
    let rate = supported.sample_rate();
    let channels = supported.channels().max(1) as usize;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(rate as usize * 30)));
    let max = rate as usize * MAX_SECONDS;

    fn push<T: Copy>(buf: &Mutex<Vec<f32>>, data: &[T], channels: usize, max: usize, to_f32: fn(T) -> f32) {
        let mut b = buf.lock().unwrap();
        for frame in data.chunks(channels) {
            if b.len() >= max {
                return;
            }
            b.push(frame.iter().map(|s| to_f32(*s)).sum::<f32>() / channels as f32);
        }
    }

    let err_fn = |e: cpal::Error| tracing::warn!(error = %e, "microphone stream error");
    let s = samples.clone();
    let stream = match format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            config,
            move |d: &[f32], _: &_| push(&s, d, channels, max, |v| v),
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            config,
            move |d: &[i16], _: &_| push(&s, d, channels, max, |v| v as f32 / i16::MAX as f32),
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            config,
            move |d: &[u16], _: &_| push(&s, d, channels, max, |v| (v as f32 - 32768.0) / 32768.0),
            err_fn,
            None,
        ),
        other => return fail(format!("Unsupported microphone format {other:?}.")),
    };
    let stream = match stream {
        Ok(s) => s,
        Err(e) => return fail(format!("The microphone could not be opened: {e}")),
    };
    if let Err(e) = stream.play() {
        return fail(format!("The microphone could not start: {e}"));
    }
    let _ = ready.send(Ok(()));
    let _ = stop.recv_timeout(Duration::from_secs(MAX_SECONDS as u64 + 5));
    drop(stream);
    let samples = std::mem::take(&mut *samples.lock().unwrap());
    Ok((samples, rate))
}

/// Linear resampling, plenty for speech recognition.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let len = ((input.len() as f64) / ratio).floor() as usize;
    (0..len)
        .map(|i| {
            let pos = i as f64 * ratio;
            let j = pos.floor() as usize;
            let frac = (pos - j as f64) as f32;
            let a = input[j];
            let b = *input.get(j + 1).unwrap_or(&a);
            a + (b - a) * frac
        })
        .collect()
}

/// Whether the recording has any sound in it. A denied microphone records silence.
pub fn has_sound(samples: &[f32]) -> bool {
    samples.iter().any(|s| s.abs() > 0.01)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn write_wav(path: &Path, samples: &[f32]) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    for s in samples {
        w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())
}

// ---- Whisper ------------------------------------------------------------------------------------

pub fn whisper_model_path(models_dir: &Path) -> PathBuf {
    models_dir.join(WHISPER_MODEL)
}

pub fn transcribe_whisper(models_dir: &Path, samples: &[f32]) -> Result<String, String> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
    let model = whisper_model_path(models_dir);
    if !model.is_file() {
        return Err("The Whisper model is not downloaded yet: get it in Settings, under Voice notes.".into());
    }
    let ctx = WhisperContext::new_with_params(&model, WhisperContextParameters::default())
        .map_err(|e| format!("Loading Whisper failed: {e}"))?;
    let mut state = ctx.create_state().map_err(|e| e.to_string())?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("auto"));
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_special(false);
    params.set_print_timestamps(false);
    state.full(params, samples).map_err(|e| format!("Transcription failed: {e}"))?;
    let text: Vec<String> = state
        .as_iter()
        .filter_map(|seg| seg.to_str_lossy().ok().map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .collect();
    Ok(text.join(" "))
}

// ---- Apple Speech -------------------------------------------------------------------------------

#[cfg(target_os = "macos")]
pub fn transcribe_apple(tmp_dir: &Path, samples: &[f32]) -> Result<String, String> {
    use block2::RcBlock;
    use objc2::AnyThread;
    use objc2_foundation::{NSError, NSString, NSURL};
    use objc2_speech::{
        SFSpeechRecognitionResult, SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus,
        SFSpeechURLRecognitionRequest,
    };

    // Permission: ask once, wait for the answer.
    let status = unsafe { SFSpeechRecognizer::authorizationStatus() };
    let status = if status == SFSpeechRecognizerAuthorizationStatus::NotDetermined {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(Some(tx));
        let block = RcBlock::new(move |s: SFSpeechRecognizerAuthorizationStatus| {
            if let Some(tx) = tx.lock().unwrap().take() {
                let _ = tx.send(s);
            }
        });
        unsafe { SFSpeechRecognizer::requestAuthorization(&block) };
        rx.recv_timeout(Duration::from_secs(120))
            .map_err(|_| "No answer to the Speech Recognition prompt.".to_string())?
    } else {
        status
    };
    if status != SFSpeechRecognizerAuthorizationStatus::Authorized {
        return Err("Speech Recognition is off for Handoff. Turn it on in System Settings, Privacy & Security, Speech Recognition, or choose Whisper in Settings.".into());
    }

    let recognizer = unsafe { SFSpeechRecognizer::new() };
    if !unsafe { recognizer.isAvailable() } {
        return Err("Apple speech recognition is not available right now. Try again, or choose Whisper in Settings.".into());
    }
    if !unsafe { recognizer.supportsOnDeviceRecognition() } {
        return Err("Apple cannot recognise speech on this Mac for your language without sending it to Apple. Choose Whisper in Settings.".into());
    }

    std::fs::create_dir_all(tmp_dir).map_err(|e| e.to_string())?;
    let wav = tmp_dir.join(format!("voice-{}.wav", handoff_capture::now_ms()));
    write_wav(&wav, samples)?;
    let result = (|| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&wav.to_string_lossy()));
        let request = unsafe { SFSpeechURLRecognitionRequest::initWithURL(SFSpeechURLRecognitionRequest::alloc(), &url) };
        unsafe {
            request.setRequiresOnDeviceRecognition(true);
            request.setShouldReportPartialResults(false);
        }
        let (tx, rx) = mpsc::channel::<Result<String, String>>();
        let tx = Mutex::new(Some(tx));
        let handler = RcBlock::new(move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
            let outcome = unsafe {
                if let Some(r) = result.as_ref() {
                    if !r.isFinal() {
                        return;
                    }
                    Ok(r.bestTranscription().formattedString().to_string())
                } else if let Some(e) = error.as_ref() {
                    Err(format!("Speech recognition failed: {}", e.localizedDescription()))
                } else {
                    return;
                }
            };
            if let Some(tx) = tx.lock().unwrap().take() {
                let _ = tx.send(outcome);
            }
        });
        let _task = unsafe { recognizer.recognitionTaskWithRequest_resultHandler(&request, &handler) };
        rx.recv_timeout(Duration::from_secs(120))
            .map_err(|_| "Speech recognition did not finish.".to_string())?
    })();
    let _ = std::fs::remove_file(&wav);
    result
}

#[cfg(not(target_os = "macos"))]
pub fn transcribe_apple(_tmp_dir: &Path, _samples: &[f32]) -> Result<String, String> {
    Err("Apple speech recognition is only on macOS.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_duration_and_shape() {
        let input: Vec<f32> = (0..48_000).map(|i| (i as f32 / 48_000.0)).collect();
        let out = resample(&input, 48_000, RATE);
        assert_eq!(out.len(), 16_000, "one second stays one second");
        assert!((out[8_000] - 0.5).abs() < 0.01, "a ramp stays a ramp");
        assert_eq!(resample(&input[..10], 16_000, 16_000).len(), 10);
        assert!(resample(&[], 44_100, RATE).is_empty());
    }

    #[test]
    fn silence_is_detected() {
        assert!(!has_sound(&vec![0.0; 1000]));
        assert!(has_sound(&[0.0, 0.2, -0.1]));
    }

    #[test]
    fn wav_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        write_wav(&path, &[0.0, 0.5, -0.5]).unwrap();
        let r = hound::WavReader::open(&path).unwrap();
        assert_eq!((r.spec().sample_rate, r.spec().channels, r.len()), (RATE, 1, 3));
    }

    #[test]
    fn missing_whisper_model_says_how_to_get_it() {
        let dir = tempfile::tempdir().unwrap();
        let e = transcribe_whisper(dir.path(), &[0.0; 100]).unwrap_err();
        assert!(e.contains("Settings"));
    }
}
