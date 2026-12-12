# rust video player

A small video player for mp4 files. It plays H.264 video with AAC sound.

## Build

You need Rust. On Linux you also need the ALSA headers for sound
(`libasound2-dev` on Debian/Ubuntu, `alsa-lib` on Arch).

```
cargo build --release
```

## Play a video

```
./target/release/player video.mp4
```

Or build and play in one step:

```
cargo run --release -- video.mp4
```

The window opens at the video's size. If the file has no sound track,
the video still plays, just silently.

## Keys

| key | what it does |
| --- | --- |
| space | pause / play |
| left / right | jump back / forward 5 seconds |
| up / down | volume up / down |
| f | fullscreen on / off |
| q or esc | quit |

`player --help` prints the same list.

## When it won't play

- `cant open video.mp4`: the path is wrong.
- `not a valid mp4`: the file isn't an mp4.
- `no h264 video track in this file`: the video uses another codec
  (H.265, VP9, AV1...). Convert it first:
  `ffmpeg -i in.mkv -c:v libx264 -c:a aac out.mp4`
- `no audio output device`: no sound card was found.club.app
