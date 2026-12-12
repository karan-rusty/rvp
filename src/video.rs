// headless with seeks
use crate::audio::Shared;
use anyhow::Context;
use std::fs::File;
use std::io::BufReader;

pub struct Video {
    mp4: mp4::Mp4Reader<BufReader<File>>,
    decoder: openh264::decoder::Decoder,
    track_id: u32,
    timescale: u32,
    pub width: usize,
    pub height: usize,
    count: u32,
    pub duration: f64,
    keyframes: Vec<u32>,
    stts: Vec<(u32, u32)>,
}

impl Video {
    pub fn open(path: &str) -> anyhow::Result<Video> {
        let f = File::open(path).with_context(|| format!("cant open {}", path))?;
        let size = f.metadata()?.len();
        let mp4 =
            mp4::Mp4Reader::read_header(BufReader::new(f), size).context("not a valid mp4")?;
        let track = mp4
            .tracks()
            .values()
            .find(|t| matches!(t.media_type(), Ok(mp4::MediaType::H264)))
            .context("no h264 video track in this file")?;

        let mut decoder = openh264::decoder::Decoder::new()?;
        let mut header = vec![0, 0, 0, 1];
        header.extend_from_slice(track.sequence_parameter_set()?);
        header.extend_from_slice(&[0, 0, 0, 1]);
        header.extend_from_slice(track.picture_parameter_set()?);
        decoder
            .decode(&header)
            .context("decoder didnt like the sps/pps")?;

        let stss = track.trak.mdia.minf.stbl.stss.as_ref();
        let keyframes = stss.map(|s| s.entries.clone()).unwrap_or_default();
        let stts = track
            .trak
            .mdia
            .minf
            .stbl
            .stts
            .entries
            .iter()
            .map(|e| (e.sample_count, e.sample_delta))
            .collect();
        let (track_id, timescale, count) =
            (track.track_id(), track.timescale(), track.sample_count());
        let (width, height) = (track.width() as usize, track.height() as usize);
        let duration = mp4.duration().as_secs_f64();
        Ok(Video {
            mp4,
            decoder,
            track_id,
            timescale,
            width,
            height,
            count,
            duration,
            keyframes,
            stts,
        })
    }

    fn seek_sample(&self, t: f64) -> u32 {
        let ts = (t.max(0.0) * self.timescale as f64) as u64;
        keyframe_before(&self.keyframes, sample_at(&self.stts, ts).min(self.count))
    }

    pub fn play(mut self, shared: &Shared, mut show: impl FnMut(Vec<u32>, f64) -> bool) -> Stats {
        let mut stats = Stats::default();
        let mut rgb = vec![0u8; self.width * self.height * 3];
        let mut i = 1;
        let mut catching_up = false;
        while i <= self.count {
            let Ok(Some(sample)) = self.mp4.read_sample(self.track_id, i) else {
                break;
            };
            let pts = sample.start_time as f64 / self.timescale as f64;
            let now = shared.clock();
            if !catching_up && (now - pts).abs() > 1.0 {
                i = self.seek_sample(now);
                catching_up = true;
                continue;
            }
            i += 1;
            catching_up &= pts < now;
            let Ok(Some(frame)) = self.decoder.decode(&to_annexb(&sample.bytes)) else {
                continue;
            };
            if is_late(shared, pts) {
                stats.dropped += 1;
                continue;
            }
            frame.write_rgb8(&mut rgb);
            let pixels = rgb
                .chunks_exact(3)
                .map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32)
                .collect();
            if !wait_until(shared, pts) {
                i -= 1;
                continue;
            }
            if is_late(shared, pts) {
                stats.dropped += 1;
                continue;
            }
            stats.max_drift = stats.max_drift.max((shared.clock() - pts).abs());
            if !show(pixels, pts) {
                break;
            }
        }
        stats
    }
}

#[derive(Default)]
pub struct Stats {
    pub max_drift: f64,
    pub dropped: u32,
}

fn is_late(shared: &Shared, pts: f64) -> bool {
    pts < shared.clock() - 0.05
}

fn wait_until(shared: &Shared, pts: f64) -> bool {
    while shared.clock() < pts {
        if shared.clock() < pts - 1.0 {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    true
}

fn sample_at(stts: &[(u32, u32)], ts: u64) -> u32 {
    let mut sample = 1;
    let mut start = 0;
    for &(count, delta) in stts {
        let run = count as u64 * delta as u64;
        if ts < start + run {
            return sample + ((ts - start) / delta as u64) as u32;
        }
        start += run;
        sample += count;
    }
    (sample - 1).max(1)
}

fn keyframe_before(keyframes: &[u32], i: u32) -> u32 {
    match keyframes.binary_search(&i) {
        _ if keyframes.is_empty() => i,
        Ok(_) => i,
        Err(0) => 1,
        Err(n) => keyframes[n - 1],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframe_before_finds_the_previous_keyframe() {
        let keys = [1, 61, 121];
        assert_eq!(keyframe_before(&keys, 1), 1);
        assert_eq!(keyframe_before(&keys, 60), 1);
        assert_eq!(keyframe_before(&keys, 61), 61);
        assert_eq!(keyframe_before(&keys, 200), 121);
    }

    #[test]
    fn sample_at_walks_the_stts_runs() {
        let stts = [(10, 100), (5, 200)];
        assert_eq!(sample_at(&stts, 0), 1);
        assert_eq!(sample_at(&stts, 99), 1);
        assert_eq!(sample_at(&stts, 100), 2);
    }

    #[test]
    fn no_stss_means_every_frame_is_a_keyframe() {
        assert_eq!(keyframe_before(&[], 42), 42);
    }

    #[test]
    fn annexb_replaces_lengths_with_start_codes() {
        let avcc = [0, 0, 0, 2, 0xAA, 0xBB, 0, 0, 0, 1, 0xcc];
        assert_eq!(
            to_annexb(&avcc),
            vec![0, 0, 0, 1, 0xAA, 0xBB, 0, 0, 0, 1, 0xCC]
        );
    }

    #[test]
    fn annexb_doesnt_panic_on_truncated_data() {
        assert_eq!(to_annexb(&[0, 0, 0, 9, 0xAA]), vec![0, 0, 0, 1, 0xAA]);
    }
}

pub fn to_annexb(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 <= data.len() {
        let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&data[i + 4..(i + 4 + len).min(data.len())]);
        i += 4 + len;
    }
    out
}
