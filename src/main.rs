// keep aspect ratio
use std::fs;

mod audio;
mod window;

use openh264::formats::YUVSource;

fn to_annexb(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&data[i + 4..i + 4 + len]);
        i += 4 + len;
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    if args.iter().any(|a| a == "--headless") {
        let (samples, rate, channels) = audio::decode_all(path);
        println!(
            "{} samples, {} hz, {} channels",
            samples.len(),
            rate,
            channels
        );
        return;
    }

    let f = fs::File::open(path).unwrap();
    let size = f.metadata().unwrap().len();
    let mut mp4 = mp4::Mp4Reader::read_header(std::io::BufReader::new(f), size).unwrap();
    println!("duration {:?}", mp4.duration());
    for track in mp4.tracks().values() {
        println!(
            "track {} {:?} {} samples",
            track.track_id(),
            track.media_type().unwrap(),
            track.sample_count()
        );
    }

    let audio_out = rodio::DeviceSinkBuilder::open_default_sink().unwrap();
    let player = std::sync::Arc::new(rodio::Player::connect_new(audio_out.mixer()));
    player.append(rodio::Decoder::try_from(fs::File::open(path).unwrap()).unwrap());

    let mut decoder = openh264::decoder::Decoder::new().unwrap();
    let track = mp4
        .tracks()
        .values()
        .find(|t| t.media_type().unwrap() == mp4::MediaType::H264)
        .unwrap();
    let video_id = track.track_id();
    let mut header = vec![0, 0, 0, 1];
    header.extend_from_slice(track.sequence_parameter_set().unwrap());
    header.extend_from_slice(&[0, 0, 0, 1]);
    header.extend_from_slice(track.picture_parameter_set().unwrap());
    decoder.decode(&header).unwrap();
    let timescale = track.timescale();
    let width = track.width() as usize;
    let height = track.height() as usize;
    let count = mp4.sample_count(video_id).unwrap();
    let duration = mp4.duration().as_secs_f64();
    let event_loop = winit::event_loop::EventLoop::with_user_event()
        .build()
        .unwrap();
    let proxy = event_loop.create_proxy();
    let clock = player.clone();

    if let Ok(keys) = std::env::var("PLAYER_KEYS") {
        let proxy = event_loop.create_proxy();
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            for item in keys.split(';') {
                let (t, key) = item.split_once(':').unwrap();
                let t: f64 = t.parse().unwrap();
                std::thread::sleep(
                    std::time::Duration::from_secs_f64(t).saturating_sub(start.elapsed()),
                );
                proxy
                    .send_event(window::UserEvent::Key(key.to_string()))
                    .ok();
            }
        });
    }
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let mut buffer = vec![0u32; width * height];
        let mut rgb = vec![0u8; width * height * 3];
        let fps = count as f64 / duration;
        let mut i = 1;
        let mut catching_up = false;
        while i <= count {
            let sample = mp4.read_sample(video_id, i).unwrap().unwrap();
            let now = clock.get_pos().as_secs_f64();
            let pts = sample.start_time as f64 / timescale as f64;
            if !catching_up && (now - pts).abs() > 1.0 {
                i = ((now * fps) as u32 + 1).min(count);
                while i > 1 && !mp4.read_sample(video_id, i).unwrap().unwrap().is_sync {
                    i -= i;
                }
                catching_up = true;
                continue;
            }
            if pts >= now {
                catching_up = false;
            }
            let Ok(Some(frame)) = decoder.decode(&to_annexb(&sample.bytes)) else {
                println!("no frame for sample {}", i);
                continue;
            };
            frame.write_rgb8(&mut rgb);
            for p in 0..width * height {
                buffer[p] = (rgb[p * 3] as u32) << 16
                    | (rgb[p * 3 + 1] as u32) << 8
                    | rgb[p * 3 + 2] as u32;
            }
            // wait unti it's time to show this frame
            let mut seeked_back = false;
            while clock.get_pos().as_secs_f64() < pts {
                if clock.get_pos().as_secs_f64() < pts - 1.0 {
                    seeked_back = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if seeked_back {
                i -= 1;
                continue;
            }
            if proxy
                .send_event(window::UserEvent::Frame(window::Frame {
                    pixels: buffer.clone(),
                    pts,
                }))
                .is_err()
            {
                break; // window is gone
            }
        }
        println!("decoded {} frames in {:?}", count, start.elapsed());
    });
    window::run(event_loop, width, height, path.clone(), duration, player);
}
