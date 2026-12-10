use crate::{audio, overlay};
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

pub struct Frame {
    pub pixels: Vec<u32>,
    pub pts: f64,
}

pub enum UserEvent {
    Frame(Frame),
    Key(String),
}

fn fmt_time(secs: f64) -> String {
    let s = secs as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    current: Vec<u32>,
    pts: f64,
    width: usize,
    height: usize,
    title: String,
    duration: f64,
    last_key: std::time::Instant,
}

impl App {
    fn on_key(&mut self, key: &str, event_loop: &ActiveEventLoop) {
        self.last_key = std::time::Instant::now();
        use std::sync::atomic::Ordering::Relaxed;
        let vol = f32::from_bits(audio::VOLUME.load(Relaxed));
        match key {
            "q" => event_loop.exit(),
            "space" => audio::PAUSED.store(!audio::PAUSED.load(Relaxed), Relaxed),
            "up" => audio::VOLUME.store((vol + 0.1).min(1.0).to_bits(), Relaxed),
            "down" => audio::VOLUME.store((vol - 0.1).max(0.0).to_bits(), Relaxed),
            "right" => audio::SEEK_TO.store(
                ((audio::clock() + 5.0).min(self.duration) * 1000.0) as i64,
                Relaxed,
            ),
            "left" => {
                audio::SEEK_TO.store(((audio::clock() - 5.0).max(0.0) * 1000.0) as i64, Relaxed)
            }
            "f" => {
                let window = self.window.as_ref().unwrap();
                if window.fullscreen().is_some() {
                    window.set_fullscreen(None);
                } else {
                    window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
                }
            }
            _ => {}
        }
    }
}

// the video thread sends frames as user events
impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(winit::dpi::PhysicalSize::new(
                self.width as f32,
                self.height as f32,
            ));
        let window = Rc::new(event_loop.create_window(attrs).unwrap());
        let context = softbuffer::Context::new(window.clone()).unwrap();
        self.surface = Some(softbuffer::Surface::new(&context, window.clone()).unwrap());
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let key = match event.logical_key {
                    Key::Named(NamedKey::Escape) => "q".to_string(),
                    Key::Named(NamedKey::Space) => "space".to_string(),
                    Key::Named(NamedKey::ArrowUp) => "up".to_string(),
                    Key::Named(NamedKey::ArrowDown) => "down".to_string(),
                    Key::Named(NamedKey::ArrowRight) => "right".to_string(),
                    Key::Named(NamedKey::ArrowLeft) => "left".to_string(),
                    Key::Character(c) => c.to_string(),
                    _ => return,
                };
                self.on_key(&key, event_loop);
            }
            WindowEvent::RedrawRequested => {
                let size = self.window.as_ref().unwrap().inner_size();
                let surface = self.surface.as_mut().unwrap();
                let w = NonZeroU32::new(size.width).unwrap();
                let h = NonZeroU32::new(size.height).unwrap();
                surface.resize(w, h).unwrap();
                let mut buf = surface.buffer_mut().unwrap();
                buf.fill(0);
                let (ww, wh) = (size.width as usize, size.height as usize);
                let scale = (ww as f64 / self.width as f64).min(wh as f64 / self.height as f64);
                let dw = (self.width as f64 * scale) as usize;
                let dh = (self.height as f64 * scale) as usize;
                let ox = (ww - dw) / 2;
                let oy = (wh - dh) / 2;
                for y in 0..dh {
                    for x in 0..dw {
                        let vx = x * self.width / dw;
                        let vy = y * self.height / dh;
                        buf[(y + oy) * ww + x + ox] = self.current[vy * self.width + vx];
                    }
                }
                overlay::progress_bar(&mut buf, ww, wh, self.pts / self.duration);
                let vol = f32::from_bits(audio::VOLUME.load(std::sync::atomic::Ordering::Relaxed));
                overlay::volume_bar(&mut buf, ww, wh, vol);
                buf.present().unwrap();
            }
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        let frame = match event {
            UserEvent::Frame(f) => f,
            UserEvent::Key(k) => return self.on_key(&k, event_loop),
        };
        self.current = frame.pixels;
        self.pts = frame.pts;
        let title = format!(
            "{} - {} / {}",
            self.title,
            fmt_time(self.pts),
            fmt_time(self.duration)
        );
        self.window.as_ref().unwrap().set_title(&title);
        self.window.as_ref().unwrap().request_redraw();
    }
}

pub fn run(
    event_loop: EventLoop<UserEvent>,
    width: usize,
    height: usize,
    title: String,
    duration: f64,
) {
    let current = vec![0; width * height];
    let mut app = App {
        window: None,
        surface: None,
        current,
        pts: 0.0,
        width,
        height,
        title,
        duration,
        last_key: std::time::Instant::now(),
    };
    event_loop.run_app(&mut app).unwrap();
}
