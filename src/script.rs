use crate::window::UserEvent;
use winit::event_loop::EventLoopProxy;

pub fn parse(keys: &str) -> Vec<(f64, String)> {
    keys.split(';')
        .filter_map(|item| {
            let (t, key) = item.split_once(':')?;
            Some((t.trim().parse().ok()?, key.trim().to_string()))
        })
        .collect()
}

pub fn start(keys: &str, proxy: EventLoopProxy<UserEvent>) {
    let keys = parse(keys);
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        for (t, key) in keys {
            std::thread::sleep(
                std::time::Duration::from_secs_f64(t).saturating_sub(start.elapsed()),
            );
            proxy.send_event(UserEvent::Key(key)).ok();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keys() {
        let keys = parse("1:right; 2.5:space");
        assert_eq!(
            keys,
            vec![(1.0, "right".to_string()), (2.5, "space".to_string())]
        );
    }

    #[test]
    fn skips_garbage() {
        assert_eq!(parse("nope;3:q;x:y"), vec![(3.0, "q".to_string())]);
    }
}
