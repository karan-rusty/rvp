mod audio;
mod controls;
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

    let shared = audio::Shared::new();
    let (rate, channels) = match audio::start_decoder(shared.clone(), path) {
        Ok(a) => a,
        Err(e) => {
            println!("no audio ({}), playing silence", e);
            audio::start_silence(shared.clone(), video.duration);
            (44100, 2)
        }
    };
    let mut _stream = None; // stops if drop
    if headless {
        audio::start_fake_output(shared.clone(), rate, channels);
    } else {
        _stream = Some(audio::start_output(shared.clone(), rate, channels)?);
    }

    if headless {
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
        return Ok(());
    }
    let event_loop = winit::event_loop::EventLoop::with_user_event()
        .build()
        .unwrap();
    let proxy = event_loop.create_proxy();

    if let Ok(keys) = std::env::var("PLAYER_KEYS") {
        let proxy = event_loop.create_proxy();
        script::start(&keys, move |k| {
            proxy.send_event(window::UserEvent::Key(k)).ok();
        });
    }
    let (width, height, duration) = (video.width, video.height, video.duration);
    let video_shared = shared.clone();
    std::thread::spawn(move || {
        video.play(&video_shared, |pixels, pts| {
            proxy
                .send_event(window::UserEvent::Frame(window::Frame { pixels, pts }))
                .is_ok()
        })
    });
    let name = std::path::Path::new(path)
        .file_name()
        .map_or(path.clone(), |n| n.to_string_lossy().into_owned());
    window::run(event_loop, width, height, name, duration, shared);
    Ok(())
}

// fn run window(video: Video, shared: Arc<Shared>, name: String) -> anyhow::Result<()> {
//     let event_loop = winit::event_loop::EventLoop::with_user_event().build()?;
//     if let Ok(keys) = std::env::var("PLAYER_KEYS") {
//         let proxy = event_loop.create_proxy();
//         script::start(&keys, move |k| {
//             proxy.send_event(window::UserEvent::Key(k)).ok();
//         })
//     }
//     let (width, height, duration) = (video.width, video.height, video.duration);
//     let (proxy, video_shared) = (event_loop.create_proxy(), shared.clone());
//     std::thread::spawn(move || {
//         let send = |pixels, pts| proxy.send_event(window::UserEvent::Frame(window::Frame { pixels, pts })).is_ok();
//         video.play(&video_shared, send)
//     });
//     window::run(event_loop, width, height, name, duration, shared)
// }
