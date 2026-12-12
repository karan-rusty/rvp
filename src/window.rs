use crate::audio::Shared;
use crate::controls;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;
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

fn fit(vw: usize, vh: usize, ww: usize, wh: usize) -> (usize, usize, usize, usize) {
    let scale = (ww as f64 / vw as f64).min(wh as f64 / vh as f64);
    let (dw, dh) = ((vw as f64 * scale) as usize, (vh as f64 * scale) as usize);
    (dw, dh, (ww - dw) / 2, (wh - dh) / 2)
}

#[test]
fn fit_letterboxes() {
    assert_eq!(fit(640, 360, 640, 360), (640, 360, 0, 0));
    assert_eq!(fit(640, 360, 1280, 1024), (1280, 720, 0, 152));
    assert_eq!(fit(640, 360, 800, 360), (640, 360, 80, 0));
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
    shared: Arc<Shared>,
}

impl App {
    fn draw(&mut self) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        surface.resize(w, h).unwrap();
        let mut buf = surface.buffer_mut().unwrap();
        buf.fill(0);
        let (ww, wh) = (size.width as usize, size.height as usize);
        let (dw, dh, ox, oy) = fit(self.width, self.height, ww, wh);

        for y in 0..dh {
            let src = &self.current[y * self.height / dh * self.width..][..self.width];
            let dst = &mut buf[(y + oy) * ww + ox..][..dw];
            for (x, px) in dst.iter_mut().enumerate() {
                *px = src[x * self.width / dw];
            }
        }
        buf.present().unwrap();
    }

    fn on_key(&mut self, key: &str, event_loop: &ActiveEventLoop) {
        match key {
            "q" => event_loop.exit(),
            "f" => {
                let Some(window) = &self.window else { return };
                if window.fullscreen().is_some() {
                    window.set_fullscreen(None);
                } else {
                    window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
                }
            }
            _ => controls::handle(&self.shared, key, self.duration),
        }
    }
}

// the video thread sends frames as user events
impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(winit::dpi::PhysicalSize::new(
                self.width as u32,
                self.height as u32,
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
            WindowEvent::RedrawRequested => self.draw(),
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
        if let Some(window) = &self.window {
            window.set_title(
                &format! {"{} - {} / {}", self.title, fmt_time(self.pts), fmt_time(self.duration)},
            );
            window.request_redraw();
        }
    }
}

pub fn run(
    event_loop: EventLoop<UserEvent>,
    width: usize,
    height: usize,
    title: String,
    duration: f64,
    shared: Arc<Shared>,
) -> anyhow::Result<()> {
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
        shared,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}
