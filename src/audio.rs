use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::fs::File;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

pub static POS: AtomicUsize = AtomicUsize::new(0);
pub static PAUSED: AtomicBool = AtomicBool::new(false);
pub static VOLUME: AtomicU32 = AtomicU32::new(0x3f80_0000);
pub static mut RATE: u32 = 44100;
pub static mut CHANNELS: usize = 2;

pub fn clock() -> f64 {
    unsafe { POS.load(Ordering::Relaxed) as f64 / CHANNELS as f64 / RATE as f64 }
}

pub fn start_output(samples: Vec<f32>, rate: u32, channels: usize) -> anyhow::Result<cpal::Stream> {
    use anyhow::Context;
    unsafe {
        RATE = rate;
        CHANNELS = channels;
    }
    let device = cpal::default_host()
        .default_output_device()
        .context("no audio output device")?;
    let config = cpal::StreamConfig {
        channels: channels as u16,
        sample_rate: rate,
        buffer_size: cpal::BufferSize::Default,
    };
    let callback = move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
        let vol = f32::from_bits(VOLUME.load(Ordering::Relaxed));
        for s in data.iter_mut() {
            let pos = POS.load(Ordering::Relaxed);
            if PAUSED.load(Ordering::Relaxed) || pos >= samples.len() {
                *s = 0.0;
                continue;
            }
            *s = samples[pos] * vol;
            POS.store(pos + 1, Ordering::Relaxed);
        }
    };
    let stream = device
        .build_output_stream(config, callback, |e| println!("audio error: {}", e), None)
        .context("cant open the sound card (no sound card? try --headless")?;
    stream.play()?;
    Ok(stream)
}

pub fn start_fake_output(len: usize, rate: u32, channels: usize) {
    unsafe {
        RATE = rate;
        CHANNELS = channels;
    }
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(10));
            if !PAUSED.load(Ordering::Relaxed) {
                let pos = POS.load(Ordering::Relaxed) + rate as usize * channels / 100;
                POS.store(pos.min(len), Ordering::Relaxed);
                if pos >= len {
                    break;
                }
            }
        }
    });
}

pub fn decode_all(path: &str) -> anyhow::Result<(Vec<f32>, u32, usize)> {
    use anyhow::Context;
    let mss = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut format = symphonia::default::get_probe().probe(
        &Hint::new(),
        mss,
        Default::default(),
        Default::default(),
    )?;
    let track = format
        .default_track(TrackType::Audio)
        .context("no audio track")?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().unwrap().audio().unwrap();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .unwrap();

    let mut samples = Vec::new();
    let mut tmp: Vec<f32> = Vec::new();
    let mut rate = 0;
    let mut channels = 0;
    while let Some(packet) = format.next_packet()? {
        if packet.track_id != track_id {
            continue;
        }
        let buf = decoder.decode(&packet)?;
        rate = buf.spec().rate();
        channels = buf.spec().channels().count();
        tmp.resize(buf.samples_interleaved(), 0.0);
        buf.copy_to_slice_interleaved(&mut tmp);
        samples.extend_from_slice(&tmp);
    }
    Ok((samples, rate, channels))
}
