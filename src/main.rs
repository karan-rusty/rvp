use std::fs;
mod ppm;
use openh264::formats::YUVSource;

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

    let mut decoder = openh264::decoder::Decoder::new().unwrap();
    let track = mp4.tracks().get(&1).unwrap();
    let mut header = vec![0, 0, 0, 1];
    header.extend_from_slice(track.sequence_parameter_set().unwrap());
    header.extend_from_slice(&[0, 0, 0, 1]);
    header.extend_from_slice(track.picture_parameter_set().unwrap());
    decoder.decode(&header).unwrap();
    let count = mp4.sample_count(1).unwrap();
    let start = std::time::Instant::now();
    for i in 1..=count {
        let sample = mp4.read_sample(1, i).unwrap().unwrap();
        let Ok(Some(frame)) = decoder.decode(&to_annexb(&sample.bytes)) else {
            println!("no frame for sample {}", i);
            continue;
        };
        if i % 100 == 0 {
            let (w, h) = frame.dimensions();
            let (ystride, ustride, vstride) = frame.strides();
            let mut rgb = vec![0u8; w * h * 3];
            for y in 0..h {
                for x in 0..w {
                    let l = frame.y()[y * ystride + x] as f32;
                    // u and v are half size
                    let u = frame.u()[(y / 2) * ustride + x / 2] as f32 - 128.0;
                    let v = frame.v()[(y / 2) * vstride + x / 2] as f32 - 128.0;
                    let r = l + 1.402 * v;
                    let g = l - 0.344 * u - 0.714 * v;
                    let b = l + 1.772 * u;
                    rgb[(y * w + x) * 3] = r.clamp(0.0, 255.0) as u8;
                    rgb[(y * w + x) * 3 + 1] = g.clamp(0.0, 255.0) as u8;
                    rgb[(y * w + x) * 3 + 2] = b.clamp(0.0, 255.0) as u8;
                }
            }
            ppm::save(&format!("frame_{}.ppm", i), w, h, &rgb);
        }
    }
    println!("decoded {} frames in {:?}", count, start.elapsed());
}
