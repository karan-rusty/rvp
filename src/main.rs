use std::fs;

mod mp4box;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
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

    let sample = mp4.read_sample(1, 1).unwrap().unwrap();
    println!("first sample {} bytes", sample.bytes.len());
    let mut decoder = openh264::decoder::Decoder::new().unwrap();
    match decoder.decode(&sample.bytes) {
        Ok(Some(frame)) => println!("got a frame!"),
        Ok(None) => println!("got a fram!"),
        Err(e) => println!("error: {}", e),
    }
}
