use std::fs::File;
use std::io::Write;

pub fn save(path: &str, width: usize, height: usize, rgb: &[u8]) {
    let mut f = File::create(path).unwrap();
    write!(f, "P6\n{} {}\n255\n", width, height).unwrap();
    f.write_all(rgb).unwrap();
}
