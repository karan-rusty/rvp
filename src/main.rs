use std::fs;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    let data = fs::read(path).unwrap();
    println!("read {} bytes", data.len());
    for i in 0..32 {
        print!("{:02x} ", data[i]);
    }
    println!();
}
