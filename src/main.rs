mod audio;
mod overlay;
mod script;
mod video;
mod window;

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

    let video = video::Video::open(path)?;

    let (rate, channels) = match audio::start_decoder(path) {
        Ok(a) => a,
        Err(e) => {
            println!("no audio ({}), playing silence", e);
            audio::start_silence(video.duration);
            (44100, 2)
        }
    };
    let mut _stream = None; // stops if drop
    if headless {
        audio::start_fake_output(rate, channels);
    } else {
        _stream = Some(audio::start_output(rate, channels)?);
    }

    if headless {
        let start = std::time::Instant::now();
        let stats = video.play(|_, _| true);
        println!(
            "played in {:?}, dropped {} frames",
            start.elapsed(),
            stats.dropped
        );
        println!("max drift: {:.1} ms", stats.max_drift * 1000.0);
        return Ok(());
    }
    let event_loop = winit::event_loop::EventLoop::with_user_event()
        .build()
        .unwrap();
    let proxy = event_loop.create_proxy();

    if let Ok(keys) = std::env::var("PLAYER_KEYS") {
        script::start(&keys, event_loop.create_proxy());
    }
    let (width, height, duration) = (video.width, video.height, video.duration);
    std::thread::spawn(move || {
        video.play(|pixels, pts| {
            proxy
                .send_event(window::UserEvent::Frame(window::Frame { pixels, pts }))
                .is_ok()
        })
    });
    window::run(event_loop, width, height, path.clone(), duration);
    Ok(())
}
