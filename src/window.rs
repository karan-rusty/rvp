use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    frames: Receiver<Vec<u32>>,
    current: Vec<u32>,
    width: usize,
    height: usize,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = Rc::new(
            event_loop
                .create_window(Window::default_attributes())
                .unwrap(),
        );
        let context = softbuffer::Context::new(window.clone()).unwrap();
        self.surface = Some(softbuffer::Surface::new(&context, window.clone()).unwrap());
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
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

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Ok(frame) = self.frames.try_recv() {
            self.current = frame;
            self.window.as_ref().unwrap().request_redraw();
        }
    }
}

pub fn run(frames: Receiver<Vec<u32>>, width: usize, height: usize) {
    let event_loop = EventLoop::new().unwrap();
    let current = vec![0; width * height];
    let mut app = App {
        window: None,
        surface: None,
        frames,
        current,
        width,
        height,
    };
    event_loop.run_app(&mut app).unwrap();
}
