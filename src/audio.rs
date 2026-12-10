use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::Receiver;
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

pub fn start_output(
    rx: Receiver<Vec<f32>>,
    rate: u32,
    channels: usize,
) -> anyhow::Result<cpal::Stream> {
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
    let mut chunk: Vec<f32> = Vec::new();
    let mut idx = 0;
    let callback = move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
        let vol = f32::from_bits(VOLUME.load(Ordering::Relaxed));
        for s in data.iter_mut() {
            *s = 0.0;
            if PAUSED.load(Ordering::Relaxed) {
                continue;
            }
            if idx >= chunk.len() {
                let Ok(c) = rx.try_recv() else { continue };
                chunk = c;
                idx = 0;
            }
            *s = chunk[idx] * vol;
            idx += 1;
            POS.fetch_add(1, Ordering::Relaxed);
        }
    };
    let stream = device
        .build_output_stream(config, callback, |e| println!("audio error: {}", e), None)
        .context("cant open the sound card (no sound card? try --headless")?;
    stream.play()?;
    Ok(stream)
}

pub fn start_fake_output(rx: Receiver<Vec<f32>>, rate: u32, channels: usize) {
    unsafe {
        RATE = rate;
        CHANNELS = channels;
    }
    std::thread::spawn(move || {
        let mut left = 0;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(10));
            if PAUSED.load(Ordering::Relaxed) {
                continue;
            }
            let mut want = rate as usize * channels / 100;
            while want > 0 {
                if left == 0 {
                    let Ok(c) = rx.recv() else { return }; // decoder finished
                    left = c.len();
                }
                let n = want.min(left);
                left -= n;
                want -= n;
                POS.fetch_add(n, Ordering::Relaxed);
            }
        }
    });
}

pub fn start_decoder(
    path: &str,
) -> anyhow::Result<(crossbeam_channel::Receiver<Vec<f32>>, u32, usize)> {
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
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .context("audio track has no codec params")?;
    let rate = params.sample_rate.context("unknown sample rate")?;
    let channels = params
        .channels
        .as_ref()
        .context("unknown channels")?
        .count();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())?;

    let (tx, rx) = crossbeam_channel::bounded(64);
    std::thread::spawn(move || {
        while let Ok(Some(packet)) = format.next_packet() {
            if packet.track_id != track_id {
                continue;
            }
            let Ok(buf) = decoder.decode(&packet) else {
                continue;
            };
            let mut chunk = vec![0.0; buf.samples_interleaved()];
            buf.copy_to_slice_interleaved(&mut chunk);
            if tx.send(chunk).is_err() {
                break;
            }
        }
    });
    Ok((rx, rate, channels))
}
