// split run()
mod audio;
mod controls;
mod script;
mod video;
mod window;

use audio::Shared;
use std::sync::Arc;
use video::Video;

const USAGE: &str = "usage: player <file.mp4> [--headless]

keys: space pause, left/right seek 5s, up/down volume, f fullscreen, q/esc quit
--headless: no window or sound card, plays in real time and prints the a/v drift
PLAYER_KEYS=\"2:right;4:space\" presses keys at those times (for testing)";

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {:#}", e);
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", USAGE);
        return Ok(());
    }
    if let Some(bad) = args
        .iter()
        .find(|a| a.starts_with('-') && *a != "--headless")
    {
        anyhow::bail!("unknown option {}\n{}", bad, USAGE);
    }
    let headless = args.iter().any(|a| a == "--headless");
    let Some(path) = args.iter().find(|a| !a.starts_with("--")) else {
        anyhow::bail!("no file given\n{}", USAGE);
    };

    let video = Video::open(path)?;
    let shared = Shared::new();
    let (rate, channels) = match audio::start_decoder(shared.clone(), path) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("no audio ({}), playing silence", e);
            audio::start_silence(shared.clone(), video.duration);
            (44100, 2)
        }
    };

    if headless {
        audio::start_fake_output(shared.clone(), rate, channels);
        run_headless(video, shared);
        return Ok(());
    }
    let _stream = audio::start_output(shared.clone(), rate, channels)?;
    let name = std::path::Path::new(path)
        .file_name()
        .map_or(path.clone(), |n| n.to_string_lossy().into_owned());
    run_window(video, shared, name)
}

fn run_headless(video: Video, shared: Arc<Shared>) {
    if let Ok(keys) = std::env::var("PLAYER_KEYS") {
        let (duration, shared) = (video.duration, shared.clone());
        script::start(&keys, move |k| controls::handle(&shared, &k, duration));
    }

    let start = std::time::Instant::now();
    let stats = video.play(&shared, |_, _| true);
    println!(
        "played in {:?}, dropped {} frames",
        start.elapsed(),
        stats.dropped
    );
    println!("max drift: {:.1} ms", stats.max_drift * 1000.0);
}

fn run_window(video: Video, shared: Arc<Shared>, name: String) -> anyhow::Result<()> {
    let event_loop = winit::event_loop::EventLoop::with_user_event().build()?;
    if let Ok(keys) = std::env::var("PLAYER_KEYS") {
        let proxy = event_loop.create_proxy();
        script::start(&keys, move |k| {
            proxy.send_event(window::UserEvent::Key(k)).ok();
        });
    }
    let (width, height, duration) = (video.width, video.height, video.duration);
    let (proxy, video_shared) = (event_loop.create_proxy(), shared.clone());
    std::thread::spawn(move || {
        let send = |pixels, pts| {
            proxy
                .send_event(window::UserEvent::Frame(window::Frame { pixels, pts }))
                .is_ok()
        };
        video.play(&video_shared, send)
    });
    window::run(event_loop, width, height, name, duration, shared)
}
