// tidy up the decoder loop
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::fs::File;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;

const MAX_QUEUED: usize = 64;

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

impl Shared {
    pub fn new() -> Arc<Shared> {
        Arc::new(Shared {
            queue: Mutex::new(VecDeque::new()),
            clock: AtomicU64::new(0),
            paused: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            seek_to: AtomicI64::new(-1),
        })
    }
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
    fn take_seek(&self) -> Option<f64> {
        let ms = self.seek_to.swap(-1, Ordering::Relaxed);
        (ms >= 0).then(|| ms as f64 / 1000.)
    }
}

fn play_into(s: &Shared, out: &mut [f32], rate: u32, channels: usize) {
    let vol = s.volume();
    let paused = s.paused.load(Ordering::Relaxed);
    let mut q = s.queue.lock().unwrap();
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
        let t = chunk.pts + (chunk.pos / channels) as f64 / rate as f64;
        s.clock.store(t.to_bits(), Ordering::Relaxed);
    }
}

pub fn start_output(s: Arc<Shared>, rate: u32, channels: usize) -> anyhow::Result<cpal::Stream> {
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
        move |data: &mut [f32], _: &cpal::OutputCallbackInfo| play_into(&s, data, rate, channels);
    let stream = device
        .build_output_stream(config, callback, |e| eprintln!("audio error: {}", e), None)
        .context("cant open the sound card (no sound card? try --headless)")?;
    stream.play()?;
    Ok(stream)
}

pub fn start_fake_output(s: Arc<Shared>, rate: u32, channels: usize) {
    let mut buf = vec![0.0; rate as usize * channels / 100];
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(10));
            play_into(&s, &mut buf, rate, channels);
        }
    });
}

pub fn start_silence(s: Arc<Shared>, duration: f64) {
    const FRAMES: usize = 1024;
    let chunk_secs = FRAMES as f64 / 44100.0;
    std::thread::spawn(move || {
        let mut i = 0;
        loop {
            if let Some(t) = s.take_seek() {
                s.queue.lock().unwrap().clear();
                i = (t / chunk_secs) as usize;
            }
            if i as f64 * chunk_secs >= duration || s.queue.lock().unwrap().len() > MAX_QUEUED {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            }
            let chunk = Chunk {
                pts: i as f64 * chunk_secs,
                data: vec![0.0; FRAMES * 2],
                pos: 0,
            };
            s.queue.lock().unwrap().push_back(chunk);
            i += 1;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared_with(chunk: Chunk) -> Arc<Shared> {
        let s = Shared::new();
        s.queue.lock().unwrap().push_back(chunk);
    }
}

pub fn start_decoder(s: Arc<Shared>, path: &str) -> anyhow::Result<(u32, usize)> {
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
    let time_base = track.time_base.context("audio track has no time base")?;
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
    let audio_len = track
        .num_frames
        .map_or(f64::MAX, |n| n as f64 / rate as f64);

    // seeking moves the audio
    std::thread::spawn(move || {
        let mut end = 0.0;
        let mut past_end = false;
        loop {
            if let Some(t) = s.take_seek() {
                let time = symphonia::core::units::Time::try_from_secs_f64(t).unwrap_or_default();
                let mut q = s.queue.lock().unwrap();
                q.clear();
                end = t;
                past_end = t >= audio_len;
                if !past_end
                    && format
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
                }
            }
            if s.queue.lock().unwrap().len() > MAX_QUEUED {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            }
            let packet = if past_end {
                None
            } else {
                format.next_packet().ok().flatten()
            };
            let Some(packet) = packet else {
                let frames = 1024;
                s.queue.lock().unwrap().push_back(Chunk {
                    pts: end,
                    data: vec![0.0; frames * channels],
                    pos: 0,
                });
                end += frames as f64 / rate as f64;
                continue;
            };
            if packet.track_id != track_id {
                continue;
            }
            let Ok(buf) = decoder.decode(&packet) else {
                continue;
            };
            let pts = time_base.calc_time_saturating(packet.pts).as_secs_f64();
            let mut chunk = Chunk {
                pts,
                data: vec![0.0; buf.samples_interleaved()],
                pos: 0,
            };
            buf.copy_to_slice_interleaved(&mut chunk.data);
            end = pts + (chunk.data.len() / channels) as f64 / rate as f64;
            s.queue.lock().unwrap().push_back(chunk);
        }
    });
    Ok((rate, channels))
}
