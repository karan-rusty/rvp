use std::fs;

fn read_u32(data: &[u8], pos: usize) -> u32 {
    u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
}

fn print_boxes(data: &[u8], depth: usize) {
    let mut pos = 0;
    while pos < data.len() {
        let mut size = read_u32(data, pos) as usize;
        let typ = String::from_utf8_lossy(&data[pos + 4..pos + 8]).to_string();
        let mut header = 8;
        if size == 1 {
            size = u64::from_be_bytes(data[pos + 8..pos + 16].try_into().unwrap()) as usize;
            header = 16;
        } else if size == 0 {
            size = data.len() - pos;
        }
        println!("{}{} {}", "  ".repeat(depth), typ, size);
        if typ == "mvhd" {
            let version = data[pos + 8];
            let (timescale, duration) = if version == 1 {
                let ts = read_u32(data, pos + 8 + 20);
                let d = u64::from_be_bytes(data[pos + 8 + 24..pos + 8 + 32].try_into().unwrap());
                (ts, d)
            } else {
                (
                    read_u32(data, pos + 8 + 12),
                    read_u32(data, pos + 8 + 16) as u64,
                )
            };
            println!("duration: {} seconds", duration as f64 / timescale as f64);
        }
        if typ == "stsd" {
            let codec = String::from_utf8_lossy(&data[pos + 8 + 12..pos + 8 + 16]);
            println!("{}codex: {}", "  ".repeat(depth), codec);
        }
        if typ == "moov" || typ == "trak" || typ == "mdia" || typ == "minf" || typ == "stbl" {
            print_boxes(&data[pos + header..pos + size], depth + 1);
        }
        pos += size;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    let data = fs::read(path).unwrap();
    println!("read {} bytes", data.len());
    print_boxes(&data, 0);
}
