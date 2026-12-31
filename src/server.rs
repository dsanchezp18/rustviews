//! The interface: a page served only to this computer that runs programs.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

const PAGE: &str = include_str!("ui.html");
const MAX_BODY: usize = 1_000_000;

/// Serve the page until the process is stopped. Programs resolve their paths
/// against `folder`.
pub fn serve(folder: &str, port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let address = listener.local_addr()?.to_string();
    println!("rustviews en http://{address}  (Ctrl+C para cerrar)");

    for stream in listener.incoming().flatten() {
        let (folder, address) = (folder.to_string(), address.clone());
        thread::spawn(move || {
            // a browser that drops the connection is not worth reporting
            let _ = answer(stream, &folder, &address);
        });
    }
    Ok(())
}

fn answer(mut stream: TcpStream, folder: &str, address: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);

    let mut request = String::new();
    reader.read_line(&mut request)?;
    let (mut length, mut host, mut from_page) = (0, String::new(), false);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "host" => host = value.trim().to_string(),
                "x-rustviews" => from_page = true,
                _ => {}
            }
        }
    }

    // Programs can read files, so other web sites must not be able to run them.
    // The host check blocks DNS rebinding; the custom header cannot be sent
    // across sites without a permission this server never gives.
    if host != address {
        return respond(&mut stream, "403 Forbidden", "text/plain", "forbidden");
    }
    if request.starts_with("GET / ") {
        return respond(&mut stream, "200 OK", "text/html", PAGE);
    }
    if !from_page || length > MAX_BODY {
        return respond(&mut stream, "403 Forbidden", "text/plain", "forbidden");
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let program = String::from_utf8_lossy(&body);

    let result = match request.split_whitespace().nth(1) {
        Some("/run") => crate::expand(&program, folder)
            .and_then(|commands| crate::execute(&commands, folder)),
        Some("/expand") => crate::expand(&program, folder).map(|commands| commands.join("\n")),
        _ => return respond(&mut stream, "404 Not Found", "text/plain", "not found"),
    };
    match result {
        Ok(output) => respond(&mut stream, "200 OK", "text/plain", &output),
        Err(error) => respond(&mut stream, "400 Bad Request", "text/plain", &error),
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
