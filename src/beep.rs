use rodio::source::{SineWave, Source};
use std::time::Duration;

fn main() {
    let sink = rodio::DeviceSinkBuilder::open_default_sink().unwrap();
    let wave = SinkWave::new(440.0)
        .amplify(0.2)
        .take_duration(Duration::from_secs(2));
    sink.mixer().add(wave);
    std::thread::sleep(Duration::from_secs(2));
}
