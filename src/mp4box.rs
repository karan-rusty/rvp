pub struct Mp4Box {
    pub typ: String,
    pub start: usize,
    pub end: usize,
    pub children: Vec<Mp4Box>,
}

const CONTAINERS: [&str; 5] = ["moov", "trak", "mdia", "minf", "stbl"];

pub fn read_u32(data: &[u8], pos: usize) -> u32 {
    u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
}

pub fn parse(data: &[u8], mut pos: usize, end: usize) -> Vec<Mp4Box> {
    let mut boxes = Vec::new();
    while pos < end {
        let mut size = read_u32(data, pos) as usize;
        let typ = String::from_utf8_lossy(&data[pos + 4..pos + 8]).to_string();
        let mut header = 8;
        if size == 1 {
            size = u64::from_be_bytes(data[pos + 8..pos + 16].try_into().unwrap()) as usize;
            header = 16;
        } else if size == 0 {
            size = end - pos;
        }
        let mut b = Mp4Box {
            typ,
            start: pos + header,
            end: pos + size,
            children: vec![],
        };
        if CONTAINERS.contains(&b.typ.as_str()) {
            b.children = parse(data, b.start, b.end);
        }
        boxes.push(b);
        pos += size;
    }
    boxes
}

pub fn dump(boxes: &[Mp4Box], depth: usize) {
    for b in boxes {
        println!("{}{} {}", "  ".repeat(depth), b.typ, b.end - b.start);
        dump(&b.children, depth + 1);
    }
}
