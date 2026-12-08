use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    current: Vec<u32>,
    width: usize,
    height: usize,
    title: String,
    player: std::sync::Arc<rodio::Player>,
}

// the video thread sends frames as user events
impl ApplicationHandler<Vec<u32>> for App {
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
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    Key::Character(c) if c == "q" => event_loop.exit(),
                    Key::Named(NamedKey::Space) => {
                        if self.player.is_paused() {
                            self.player.play();
                        } else {
                            self.player.pause();
                        }
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        self.player
                            .set_volume((self.player.volume() + 0.1).min(1.0));
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        self.player
                            .set_volume((self.player.volume() - 0.1).max(0.0));
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                let size = self.window.as_ref().unwrap().inner_size();
                let surface = self.surface.as_mut().unwrap();
                let w = NonZeroU32::new(size.width).unwrap();
                let h = NonZeroU32::new(size.height).unwrap();
                surface.resize(w, h).unwrap();
                let mut buf = surface.buffer_mut().unwrap();
                buf.fill(0);
                let rows = self.height.min(size.height as usize);
                let cols = self.width.min(size.width as usize);
                for y in 0..rows {
                    let dst = y * size.width as usize;
                    buf[dst..dst + cols]
                        .copy_from_slice(&self.current[y * self.width..y * self.width + cols]);
                }
                buf.present().unwrap();
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, frame: Vec<u32>) {
        self.current = frame;
        self.window.as_ref().unwrap().request_redraw();
    }
}

pub fn run(
    event_loop: EventLoop<Vec<u32>>,
    width: usize,
    height: usize,
    title: String,
    player: std::sync::Arc<rodio::Player>,
) {
    let current = vec![0; width * height];
    let mut app = App {
        window: None,
        surface: None,
        current,
        width,
        height,
        title,
        player,
    };
    event_loop.run_app(&mut app).unwrap();
}
