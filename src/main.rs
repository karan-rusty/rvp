use anyhow::Context;
use std::fs;

mod audio;
mod window;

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
    if let Err(e) = run() {
        eprintln!("error: {:#}", e);
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1) else {
        eprintln!("usage: {} <file.mp4> [--headless]", args[0]);
        std::process::exit(1);
    };
    let headless = args.iter().any(|a| a == "--headless");

    let f = fs::File::open(path).with_context(|| format!("cant open {}", path))?;
    let size = f.metadata()?.len();
    let mp4 =
        mp4::Mp4Reader::read_header(std::io::BufReader::new(f), size).context("not a valid mp4")?;
    println!("duration {:?}", mp4.duration());
    for track in mp4.tracks().values() {
        println!(
            "track {} {:?} {} samples",
            track.track_id(),
            track.media_type().unwrap(),
            track.sample_count()
        );
    }

    let (audio_rx, rate, channels) = match audio::start_decoder(path) {
        Ok(a) => a,
        Err(e) => {
            println!("no audio ({}), playing silence", e);
            let chunks = (mp4.duration().as_secs_f64() * 44100.0 / 1024.0) as usize;
            let (tx, rx) = crossbeam_channel::bounded(64);
            let silence = move |i| audio::Chunk {
                pts: i as f64 * 1024.0 / 44100.0,
                data: vec![0.0; 2028],
                pos: 0,
            };
            std::thread::spawn(move || (0..chunks).all(|i| tx.send(silence(i)).is_ok()));
            (rx, 44100, 2)
        }
    };
    let mut _stream = None; // stops if drop
    if headless {
        audio::start_fake_output(audio_rx, rate, channels);
    } else {
        _stream = Some(audio::start_output(audio_rx, rate, channels)?);
    }

    let mut decoder = openh264::decoder::Decoder::new()?;
    let track = mp4
        .tracks()
        .values()
        .find(|t| matches!(t.media_type(), Ok(mp4::MediaType::H264)))
        .context("no h264 video track in this file")?;
    let video_id = track.track_id();
    let mut header = vec![0, 0, 0, 1];
    header.extend_from_slice(track.sequence_parameter_set()?);
    header.extend_from_slice(&[0, 0, 0, 1]);
    header.extend_from_slice(track.picture_parameter_set()?);
    decoder
        .decode(&header)
        .context("decoder didnt like the sps/pps")?;
    let timescale = track.timescale();
    let width = track.width() as usize;
    let height = track.height() as usize;
    let count = mp4.sample_count(video_id)?;
    let duration = mp4.duration().as_secs_f64();
    if headless {
        play_video(
            mp4, decoder, video_id, timescale, width, height, count, duration, None,
        );
        return Ok(());
    }
    let event_loop = winit::event_loop::EventLoop::with_user_event()
        .build()
        .unwrap();
    let proxy = event_loop.create_proxy();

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
        play_video(
            mp4,
            decoder,
            video_id,
            timescale,
            width,
            height,
            count,
            duration,
            Some(proxy),
        )
    });
    window::run(event_loop, width, height, path.clone(), duration);
    Ok(())
}

fn play_video(
    mut mp4: mp4::Mp4Reader<std::io::BufReader<fs::File>>,
    mut decoder: openh264::decoder::Decoder,
    video_id: u32,
    timescale: u32,
    width: usize,
    height: usize,
    count: u32,
    duration: f64,
    proxy: Option<winit::event_loop::EventLoopProxy<window::UserEvent>>,
) {
    let start = std::time::Instant::now();
    let mut buffer = vec![0u32; width * height];
    let mut rgb = vec![0u8; width * height * 3];
    let fps = count as f64 / duration;
    let mut i = 1;
    let mut catching_up = false;
    let mut max_drift: f64 = 0.0;
    while i <= count {
        let sample = mp4.read_sample(video_id, i).unwrap().unwrap();
        let now = audio::clock();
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
            buffer[p] =
                (rgb[p * 3] as u32) << 16 | (rgb[p * 3 + 1] as u32) << 8 | rgb[p * 3 + 2] as u32;
        }
        // wait unti it's time to show this frame
        let mut seeked_back = false;
        while audio::clock() < pts {
            if audio::clock() < pts - 1.0 {
                seeked_back = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if seeked_back {
            i -= 1;
            continue;
        }
        max_drift = max_drift.max((audio::clock() - pts).abs());
        if let Some(proxy) = &proxy {
            if proxy
                .send_event(window::UserEvent::Frame(window::Frame {
                    pixels: buffer.clone(),
                    pts,
                }))
                .is_err()
            {
                break;
            }
        }
    }
    println!("decoded {} frames in {:?}", count, start.elapsed());
    println!("max drift: {:.1} ms", max_drift * 1000.0);
}
