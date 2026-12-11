//used shared everwhere
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::fs::File;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;

pub struct Chunk {
    pub pts: f64,
    pub data: Vec<f32>,
    pub pos: usize,
}

pub struct Shared {
    queue: Mutex<VecDeque<Chunk>>,
    clock: AtomicU64,
    paused: AtomicBool,
    volume: AtomicU32,
    seek_to: AtomicI64,
}

pub static STATE: Shared = Shared {
    queue: Mutex::new(VecDeque::new()),
    clock: AtomicU64::new(0),
    paused: AtomicBool::new(false),
    volume: AtomicU32::new(0x3f80_0000),
    seek_to: AtomicI64::new(-1),
};

impl Shared {
    pub fn clock(&self) -> f64 {
        f64::from_bits(self.clock.load(Ordering::Relaxed))
    }
    pub fn toggle_pause(&self) {
        self.paused.fetch_xor(true, Ordering::Relaxed);
    }
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }
    pub fn set_volume(&self, v: f32) {
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }

    pub fn seek(&self, t: f64) {
        self.seek_to.store((t * 1000.0) as i64, Ordering::Relaxed);
    }
}

fn play_into(out: &mut [f32], rate: u32, channels: usize) {
    let vol = STATE.volume();
    let paused = STATE.paused.load(Ordering::Relaxed);
    let mut q = STATE.queue.lock().unwrap();
    for s in out.iter_mut() {
        *s = 0.0;
        if paused {
            continue;
        }
        let Some(chunk) = q.front_mut() else { continue };
        *s = chunk.data[chunk.pos] * vol;
        chunk.pos += 1;
        if chunk.pos >= chunk.data.len() {
            q.pop_front();
        }
    }

    if let Some(chunk) = q.front() {
        set_clock(chunk, chunk.pos, rate, channels);
    }
}

pub fn clock() -> f64 {
    STATE.clock()
}

fn set_clock(chunk: &Chunk, idx: usize, rate: u32, channels: usize) {
    let t = chunk.pts + (idx / channels) as f64 / rate as f64;
    STATE.clock.store(t.to_bits(), Ordering::Relaxed);
}

pub fn start_output(rate: u32, channels: usize) -> anyhow::Result<cpal::Stream> {
    use anyhow::Context;
    let device = cpal::default_host()
        .default_output_device()
        .context("no audio output device")?;
    let config = cpal::StreamConfig {
        channels: channels as u16,
        sample_rate: rate,
        buffer_size: cpal::BufferSize::Default,
    };
    let callback =
        move |data: &mut [f32], _: &cpal::OutputCallbackInfo| play_into(data, rate, channels);
    let stream = device
        .build_output_stream(config, callback, |e| eprintln!("audio error: {}", e), None)
        .context("cant open the sound card (no sound card? try --headless)")?;
    stream.play()?;
    Ok(stream)
}

pub fn start_fake_output(rate: u32, channels: usize) {
    let mut buf = vec![0.0; rate as usize * channels / 100];
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(10));
            play_into(&mut buf, rate, channels);
        }
    });
}

pub fn start_silence(duration: f64) {
    std::thread::spawn(move || {
        for i in 0..(duration * 44100.0 / 1024.0) as usize {
            while STATE.queue.lock().unwrap().len() > 64 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let chunk = Chunk {
                pts: i as f64 * 1024.0 / 44100.0,
                data: vec![0.0; 2048],
                pos: 0,
            };
            STATE.queue.lock().unwrap().push_back(chunk);
        }
    });
}

pub fn start_decoder(path: &str) -> anyhow::Result<(u32, usize)> {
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

    // seeking moves the audio
    std::thread::spawn(move || {
        loop {
            let seek = STATE.seek_to.swap(-1, Ordering::Relaxed);
            if seek >= 0 {
                let time =
                    symphonia::core::units::Time::try_from_secs_f64(seek as f64 / 1000.0).unwrap();
                let mut q = STATE.queue.lock().unwrap();
                if format
                    .seek(
                        SeekMode::Accurate,
                        SeekTo::Time {
                            time,
                            track_id: Some(track_id),
                        },
                    )
                    .is_ok()
                {
                    decoder.reset();
                    q.clear();
                }
            }
            if STATE.queue.lock().unwrap().len() > 64 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            }
            let Ok(Some(packet)) = format.next_packet() else {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            };
            {
                if packet.track_id != track_id {
                    continue;
                }
                let Ok(buf) = decoder.decode(&packet) else {
                    continue;
                };
                let mut chunk = Chunk {
                    pts: packet.pts.get() as f64 / rate as f64,
                    data: vec![0.0; buf.samples_interleaved()],
                    pos: 0,
                };
                buf.copy_to_slice_interleaved(&mut chunk.data);
                STATE.queue.lock().unwrap().push_back(chunk);
            }
        }
    });
    Ok((rate, channels))
}
