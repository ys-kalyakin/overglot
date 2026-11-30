//! A fake `translateLocally -p` for protocol, sidecar, and translator tests.
//! It speaks Firefox native messaging and never touches a model or the network.

use std::{
    fs,
    io::{BufReader, Write},
    path::PathBuf,
    time::Duration,
};

use overglot_bergamot::{read_message, write_message};
use serde_json::{Value, json};

struct Args {
    crash_after: Option<usize>,
    fail_pair: Option<String>,
    partial_frame_once: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        crash_after: None,
        fail_pair: None,
        partial_frame_once: None,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--crash-after" => {
                args.crash_after = arguments.next().and_then(|value| value.parse().ok());
            }
            "--fail-pair" => args.fail_pair = arguments.next(),
            "--partial-frame-once" => {
                args.partial_frame_once = arguments.next().map(PathBuf::from);
            }
            "--version" => {
                let _ = arguments.next();
            }
            _ => {}
        }
    }
    args
}

fn main() {
    let args = parse_args();
    let mut reader = BufReader::new(std::io::stdin().lock());
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut served = 0usize;
    loop {
        let request: Value = match read_message(&mut reader) {
            Ok(request) => request,
            Err(_) => return,
        };
        let id = request
            .get("id")
            .and_then(Value::as_i64)
            .unwrap_or_default() as i32;
        let data = request.get("data").cloned().unwrap_or(Value::Null);
        let source = data.get("src").and_then(Value::as_str).unwrap_or("");
        let target = data.get("trg").and_then(Value::as_str).unwrap_or("");
        let text = data.get("text").and_then(Value::as_str).unwrap_or("");
        let pair = format!("{source}-{target}");
        if let Some(marker) = &args.partial_frame_once
            && !marker.exists()
        {
            let _ = fs::write(marker, b"stalled");
            out.write_all(&1024u32.to_le_bytes()).unwrap();
            out.write_all(br#"{"id":7,"success":true,"data":{"target":{"text":"partial"#)
                .unwrap();
            out.flush().unwrap();
            loop {
                std::thread::sleep(Duration::from_secs(60));
            }
        }
        if args.crash_after.is_some_and(|limit| served >= limit) {
            std::process::exit(1);
        }
        let reply = if args.fail_pair.as_deref() == Some(pair.as_str()) {
            json!({
                "id": id,
                "success": false,
                "error": format!("fake engine failed for the {pair} pair")
            })
        } else {
            served += 1;
            json!({
                "id": id,
                "success": true,
                "data": {"target": {"text": format!("[fake:{source}->{target}] {text}")}}
            })
        };
        if write_message(&mut out, &reply).is_err() {
            return;
        }
    }
}
