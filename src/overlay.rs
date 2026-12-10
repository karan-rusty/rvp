pub fn progress_bar(buf: &mut [u32], ww: usize, wh: usize, done: f64) {
    let filled = (done * ww as f64) as usize;
    for y in wh.saturating_sub(6)..wh {
        for x in 0..ww {
            buf[y * ww + x] = if x < filled { 0x00ff4060 } else { 0x00404040 };
        }
    }
}
