pub fn volume_bar(buf: &mut [u32], ww: usize, wh: usize, vol: f32) {
    let top = wh / 4;
    let bottom = wh * 3 / 4;
    let level = bottom - ((bottom - top) as f32 * vol) as usize;
    for y in top..bottom {
        for x in ww.saturating_sub(16)..ww.saturating_sub(8) {
            buf[y * ww + x] = if y >= level { 0x00ffffff } else { 0x00404040 };
        }
    }
}

pub fn progress_bar(buf: &mut [u32], ww: usize, wh: usize, done: f64) {
    let filled = (done * ww as f64) as usize;
    for y in wh.saturating_sub(6)..wh {
        for x in 0..ww {
            buf[y * ww + x] = if x < filled { 0x00ff4060 } else { 0x00404040 };
        }
    }
}
