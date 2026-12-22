//! The agent control channel (`--control PORT`, a port tool with no game counterpart): a localhost TCP socket that
//! takes one text command per line and answers each with one line. Its inputs are an extra source merged with the
//! real keyboard, mouse and pads (`Input::script_pad`, `agent_sticks`, `agent_drive`), never replacing them, so the
//! window needs no focus. docs/engine/runtime-model.md "Agent control channel".

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;

/// One command (`parse`).
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// `pad <button> [secs]`: pad 0's button held for `secs` (default 0.1), as the input script's `pad:`.
    Pad(u32, f32),
    /// `key <KeyCode name>`: a key press, released 0.1 s later.
    Key(String),
    /// `script <event>`: one `--input-script` event at once, without its time (`script row:2`, `script click:left`).
    Script(String),
    /// `stick <lx> <ly> <rx> <ry>`: pad 0's sticks (0..255, 128 centre); `stick off` releases them.
    Stick(Option<[u8; 4]>),
    /// `throttle <0..1>`, `steer <-1..1>` (+1 left), `brake <0..1>`: the analog drive; `drive off` releases all three.
    Throttle(f32),
    Steer(f32),
    Brake(f32),
    DriveOff,
    /// `wait <secs>` / `frames <n>`: the reply comes after that much game time / that many frames.
    Wait(f32),
    Frames(u32),
    /// `shot <path>`: the next presented frame saved as a PNG.
    Shot(String),
    /// `envmap <path>`: the car environment map as last drawn, saved as an RGBA PNG.
    EnvMap(String),
    /// `state`: one JSON line.
    State,
    /// `tp x,y,z,h`: the player's car teleported (heading in degrees).
    Tp([f32; 3], f32),
    /// One charge into the player's special ability gauge (GU-160's comparisons).
    Ability,
    /// The player's car set moving forwards at this speed (m/s), wheels untouched (V-04's comparisons).
    Speed(f32),
    /// `tp-racer i x,y,z,h`: opponent `i`'s car teleported (heading in degrees), to place a view's racers for a
    /// comparison with PCSX2 (GU-94).
    /// Opponent i placed (heading degrees); `park` keeps it braked there (no AI goal) until placed again without it.
    TpRacer(usize, [f32; 3], f32, bool),
    /// `powerup k [hit | deflect]`: the player holds powerup type `k` (fired by IN_ZONE), or with `hit` its effect starts
    /// on them, or with `deflect` their Shield turns one back from 5 m behind and 3 m to the right.
    Powerup(u32, PowerupUse),
    Quit,
}

/// What the `powerup` command does with the type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerupUse {
    Hold,
    Hit,
    Deflect,
}

/// The PS2 pad word's bit for a button name (the input script's `pad:` names).
pub fn pad_bit(name: &str) -> Option<u32> {
    Some(match name {
        "l2" => 1,
        "r2" => 2,
        "l1" => 4,
        "r1" => 8,
        "triangle" => 0x10,
        "circle" => 0x20,
        "cross" => 0x40,
        "square" => 0x80,
        "select" => 0x100,
        "l3" => 0x200,
        "r3" => 0x400,
        "start" => 0x800,
        "up" => 0x1000,
        "right" => 0x2000,
        "down" => 0x4000,
        "left" => 0x8000,
        _ => return None,
    })
}

/// One line into a command.
pub fn parse(line: &str) -> Result<Command, String> {
    let mut w = line.split_whitespace();
    let verb = w.next().ok_or("empty command")?.to_ascii_lowercase();
    let args: Vec<&str> = w.collect();
    let f = |i: usize| -> Result<f32, String> { args.get(i).ok_or(format!("{verb}: missing argument {}", i + 1))?.parse::<f32>().map_err(|e| format!("{verb}: {e}")) };
    Ok(match verb.as_str() {
        "pad" => {
            let name = args.first().ok_or("pad: missing button")?;
            let bit = pad_bit(&name.to_ascii_lowercase()).ok_or(format!("pad: unknown button {name:?}"))?;
            Command::Pad(bit, if args.len() > 1 { f(1)? } else { 0.1 })
        }
        "key" => Command::Key(args.first().ok_or("key: missing KeyCode")?.to_string()),
        "script" if args.is_empty() => return Err("script: missing event".into()),
        "script" => Command::Script(args.join(" ")),
        "stick" if args.first() == Some(&"off") => Command::Stick(None),
        "stick" => {
            let mut v = [128u8; 4];
            for (i, s) in v.iter_mut().enumerate() {
                *s = f(i)?.clamp(0.0, 255.0) as u8;
            }
            Command::Stick(Some(v))
        }
        "throttle" => Command::Throttle(f(0)?),
        "steer" => Command::Steer(f(0)?),
        "brake" => Command::Brake(f(0)?),
        "drive" if args.first() == Some(&"off") => Command::DriveOff,
        "wait" => Command::Wait(f(0)?.max(0.0)),
        "frames" => Command::Frames(f(0)?.max(0.0) as u32),
        "shot" if args.is_empty() => return Err("shot: missing path".into()),
        "shot" => Command::Shot(args.join(" ")),
        "envmap" if args.is_empty() => return Err("envmap: missing path".into()),
        "envmap" => Command::EnvMap(args.join(" ")),
        "state" => Command::State,
        "tp" => {
            let v: Vec<f32> = args.join("").split(',').map(|x| x.trim().parse::<f32>()).collect::<Result<_, _>>().map_err(|e| format!("tp: {e}"))?;
            if v.len() != 4 {
                return Err("tp: want x,y,z,heading".into());
            }
            Command::Tp([v[0], v[1], v[2]], v[3])
        }
        "speed" => Command::Speed(f(0)?),
        "ability" => Command::Ability,
        "powerup" => {
            let kind = args.first().and_then(|k| k.parse::<u32>().ok()).filter(|&k| k < 13).ok_or("powerup: want 0..12 [hit | deflect]")?;
            Command::Powerup(kind, match args.get(1).copied() {
                None => PowerupUse::Hold,
                Some("hit") => PowerupUse::Hit,
                Some("deflect") => PowerupUse::Deflect,
                Some(a) => return Err(format!("powerup: unexpected {a}")),
            })
        }
        "tp-racer" => {
            let (i, rest) = args.split_first().ok_or("tp-racer: want i x,y,z,heading [park]")?;
            let park = rest.last() == Some(&"park");
            let rest = if park { &rest[..rest.len() - 1] } else { rest };
            let i = i.parse::<usize>().map_err(|e| format!("tp-racer: {e}"))?;
            let v: Vec<f32> = rest.join("").split(',').map(|x| x.trim().parse::<f32>()).collect::<Result<_, _>>().map_err(|e| format!("tp-racer: {e}"))?;
            if v.len() != 4 {
                return Err("tp-racer: want i x,y,z,heading".into());
            }
            Command::TpRacer(i, [v[0], v[1], v[2]], v[3], park)
        }
        "quit" => Command::Quit,
        _ => return Err(format!("unknown command {verb:?}")),
    })
}

/// A command with the channel its one reply line goes back on.
pub struct Request {
    pub cmd: Result<Command, String>,
    pub reply: mpsc::Sender<String>,
}

/// Listens on 127.0.0.1:`port` (localhost only) in a thread; each connection's lines arrive as requests, each answered
/// before the next is read.
pub fn listen(port: u16) -> std::io::Result<mpsc::Receiver<Request>> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || serve(stream, tx));
        }
    });
    Ok(rx)
}

fn serve(stream: TcpStream, tx: mpsc::Sender<Request>) {
    let Ok(mut out) = stream.try_clone() else { return };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        if line.trim().is_empty() {
            continue;
        }
        let (rtx, rrx) = mpsc::channel();
        if tx.send(Request { cmd: parse(&line), reply: rtx }).is_err() {
            return;
        }
        let reply = rrx.recv().unwrap_or_else(|_| "error: the game closed".into());
        if writeln!(out, "{}", reply.replace('\n', " ")).is_err() {
            return;
        }
    }
}

/// A JSON string literal.
pub fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The surface texture read back as RGBA rows (BGRA formats swapped), for `shot`. The surface needs COPY_SRC.
pub fn read_frame(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> anyhow::Result<(Vec<u8>, u32, u32)> {
    let (width, height) = (texture.width(), texture.height());
    let row = (width * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("control shot"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) } },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| anyhow::anyhow!("device poll: {e:?}"))?;
    rx.recv()?.map_err(|e| anyhow::anyhow!("map readback: {e:?}"))?;
    let data = slice.get_mapped_range().map_err(|e| anyhow::anyhow!("map range: {e:?}"))?;
    let bgra = matches!(texture.format(), wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        for px in data[y * row as usize..][..width as usize * 4].chunks_exact(4) {
            out.extend_from_slice(&if bgra { [px[2], px[1], px[0], 255] } else { [px[0], px[1], px[2], 255] });
        }
    }
    Ok((out, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_command() {
        assert_eq!(parse("pad cross"), Ok(Command::Pad(0x40, 0.1)));
        assert_eq!(parse("PAD start 0.5"), Ok(Command::Pad(0x800, 0.5)));
        assert_eq!(parse("key Enter"), Ok(Command::Key("Enter".into())));
        assert_eq!(parse("stick 0 128 255 128"), Ok(Command::Stick(Some([0, 128, 255, 128]))));
        assert_eq!(parse("stick off"), Ok(Command::Stick(None)));
        assert_eq!(parse("throttle 1"), Ok(Command::Throttle(1.0)));
        assert_eq!(parse("steer -0.5"), Ok(Command::Steer(-0.5)));
        assert_eq!(parse("brake 0.25"), Ok(Command::Brake(0.25)));
        assert_eq!(parse("drive off"), Ok(Command::DriveOff));
        assert_eq!(parse("wait 1.5"), Ok(Command::Wait(1.5)));
        assert_eq!(parse("frames 3"), Ok(Command::Frames(3)));
        assert_eq!(parse("shot C:/x y.png"), Ok(Command::Shot("C:/x y.png".into())));
        assert_eq!(parse("state"), Ok(Command::State));
        assert_eq!(parse("tp -150, 7, 208, 90"), Ok(Command::Tp([-150.0, 7.0, 208.0], 90.0)));
        assert_eq!(parse("speed 62"), Ok(Command::Speed(62.0)));
        assert_eq!(parse("ability"), Ok(Command::Ability));
        assert_eq!(parse("tp-racer 2 -150,7,208,90"), Ok(Command::TpRacer(2, [-150.0, 7.0, 208.0], 90.0, false)));
        assert_eq!(parse("tp-racer 0 -675.34,0.02,-253.87,104.7 park"), Ok(Command::TpRacer(0, [-675.34, 0.02, -253.87], 104.7, true)));
        assert_eq!(parse("powerup 6"), Ok(Command::Powerup(6, PowerupUse::Hold)));
        assert_eq!(parse("powerup 1 hit"), Ok(Command::Powerup(1, PowerupUse::Hit)));
        assert!(parse("powerup 13").is_err());
        assert!(parse("tp-racer x 1,2,3,4").is_err());
        assert_eq!(parse("quit"), Ok(Command::Quit));
    }

    #[test]
    fn rejects_bad_lines() {
        assert!(parse("").is_err());
        assert!(parse("pad x").is_err());
        assert!(parse("stick 1 2").is_err());
        assert!(parse("shot").is_err());
        assert_eq!(parse("envmap a.png"), Ok(Command::EnvMap("a.png".into())));
        assert!(parse("envmap").is_err());
        assert!(parse("tp 1,2,3").is_err());
        assert!(parse("fly").is_err());
    }

    #[test]
    fn json_strings_escape() {
        assert_eq!(json_str("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }
}
