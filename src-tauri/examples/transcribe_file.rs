//! Transcribe a WAV file with Handoff's own transcribers, to check them without a microphone:
//!
//! ```sh
//! say -o note.wav --data-format=LEI16@16000 "Only approve if the PO number matches"
//! cargo run --release -p handoff --example transcribe_file -- whisper <models-dir> note.wav
//! cargo run --release -p handoff --example transcribe_file -- apple <tmp-dir> note.wav
//! ```

use handoff_lib::voice;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, engine, dir, wav] = args.as_slice() else {
        return Err("usage: transcribe_file <whisper|apple> <models-or-tmp-dir> <file.wav>".into());
    };
    let mut reader = hound::WavReader::open(wav).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => reader
            .samples::<i32>()
            .filter_map(Result::ok)
            .map(|s| s as f32 / (1i64 << (spec.bits_per_sample - 1)) as f32)
            .collect(),
        hound::SampleFormat::Float => reader.samples::<f32>().filter_map(Result::ok).collect(),
    };
    let mono: Vec<f32> = raw.chunks(channels).map(|c| c.iter().sum::<f32>() / channels as f32).collect();
    let samples = voice::resample(&mono, spec.sample_rate, voice::RATE);
    let started = std::time::Instant::now();
    let text = match engine.as_str() {
        "apple" => voice::transcribe_apple(std::path::Path::new(dir), &samples)?,
        _ => voice::transcribe_whisper(std::path::Path::new(dir), &samples)?,
    };
    println!("{text}");
    eprintln!("{:.1} s of audio transcribed in {:.1} s", samples.len() as f32 / voice::RATE as f32, started.elapsed().as_secs_f32());
    Ok(())
}
