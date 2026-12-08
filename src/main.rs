use std::fs;

mod mp4box;
use mp4box::{Mp4Box, read_u32};

fn find<'a>(boxes: &'a [Mp4Box], typ: &str) -> Option<&'a Mp4Box> {
    boxes.iter().find(|b| b.typ == typ)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    let data = fs::read(path).unwrap();
    println!("read {} bytes", data.len());
    let boxes = mp4box::parse(&data, 0, data.len());
    mp4box::dump(&boxes, 0);

    let moov = find(&boxes, "moov").unwrap();
    let mvhd = find(&moov.children, "mvhd").unwrap();
    let p = mvhd.start;
    let (timescale, duration) = if data[p] == 1 {
        (
            read_u32(&data, p + 20),
            u64::from_be_bytes(data[p + 24..p + 32].try_into().unwrap()),
        )
    } else {
        (read_u32(&data, p + 12), read_u32(&data, p + 16) as u64)
    };
    println!("duration: {} seconds", duration as f64 / timescale as f64);

    for trak in moov.children.iter().filter(|b| b.typ == "trak") {
        let stbl = find(&trak.children, "mdia")
            .and_then(|b| find(&b.children, "minf"))
            .and_then(|b| find(&b.children, "stbl"))
            .unwrap();
        let stsd = find(&stbl.children, "stbl").unwrap();
        let codec = String::from_utf8_lossy(&data[stsd.start + 12..stsd.start + 16]);
        println!("track codec: {}", codec);
    }
}
