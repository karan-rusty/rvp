use crate::audio;

pub fn handle(key: &str, duration: f64) {
    let s = &audio::STATE;
    match key {
        "space" => s.toggle_pause(),
        "up" => s.set_volume(change_volume(s.volume(), 0.1)),
        "down" => s.set_volume(change_volume(s.volume(), -0.1)),
        "right" => s.seek(seek_target(s.clock(), 5.0, duration)),
        "left" => s.seek(seek_target(s.clock(), -5.0, duration)),
        _ => {}
    }
}

pub fn seek_target(now: f64, delta: f64, duration: f64) -> f64 {
    (now + delta).clamp(0.0, duration)
}

fn change_volume(vol: f32, delta: f32) -> f32 {
    (vol + delta).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_stays_inside_the_video() {
        assert_eq!(seek_target(10.0, 5.0, 60.0), 15.0);
        assert_eq!(seek_target(2.0, -5.0, 60.0), 0.0);
        assert_eq!(seek_target(58.0, 5.0, 60.0), 60.0);
    }

    #[test]
    fn volume_stays_between_0_and_1() {
        assert_eq!(change_volume(0.95, 0.1), 1.0);
        assert_eq!(change_volume(0.05, -0.1), 0.0);
        assert!((change_volume(0.5, 0.1) - 0.6).abs() < 1e-6);
    }
}
