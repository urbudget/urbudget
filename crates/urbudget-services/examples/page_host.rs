//! Answers the desktop page's `engine_call` over HTTP, so its production build runs in an ordinary
//! browser: `scripts/screenshots/capture-desktop.mjs` takes the Microsoft Store captures that way.
//! It listens on this computer only and keeps its library in the folder it is given.
//!
//!     cargo run --manifest-path crates/Cargo.toml -p urbudget-services --example page_host -- <folder> <port>

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;

use urbudget_services::runtime::Runtime;

fn answer(runtime: &Runtime, mut stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let call: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    let params = match &call["params"] {
        serde_json::Value::Object(_) => call["params"].clone(),
        _ => serde_json::json!({}),
    };
    let reply = runtime.answer_now(call["method"].as_str().unwrap_or(""), params).to_string();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
        reply.len()
    )
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(folder), Some(port)) = (args.next(), args.next()) else {
        panic!("page_host <folder> <port>");
    };
    std::fs::create_dir_all(&folder).expect("the library folder");
    let runtime: &'static Runtime = Box::leak(Box::new(Runtime::new(Path::new(&folder)).expect("the engine")));
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).expect("the port");
    println!("ready");
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            let _ = answer(runtime, stream);
        });
    }
}
