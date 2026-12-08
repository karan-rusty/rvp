use std::fs;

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
    match decoder.decode(&to_annexb(&sample.bytes)) {
        Ok(Some(frame)) => println!("got a frame!"),
        Ok(None) => println!("got a fram!"),
        Err(e) => println!("error: {}", e),
    }
}
