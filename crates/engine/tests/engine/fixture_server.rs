//! Serves the fixture folder over HTTP on this machine, so pages get a real origin (cookies
//! need one) and a load can be made slow.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A path under this prefix is answered late, with the file named after the prefix.
const SLOW_PREFIX: &str = "slow/";
const SLOW_ANSWER_DELAY: Duration = Duration::from_millis(1500);

pub struct FixtureServer {
    address: SocketAddr,
}

impl FixtureServer {
    pub fn start(root: PathBuf) -> FixtureServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
        let address = listener
            .local_addr()
            .expect("a bound listener has an address");
        std::thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let root = root.clone();
                std::thread::spawn(move || answer(connection, &root));
            }
        });
        FixtureServer { address }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}/{path}", self.address)
    }
}

fn answer(mut connection: TcpStream, root: &Path) {
    let mut request_line = String::new();
    let mut reader = BufReader::new(&connection);
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let is_header =
        |line: &std::io::Result<String>| line.as_ref().is_ok_and(|line| !line.is_empty());
    reader.lines().take_while(is_header).for_each(drop);

    // "GET /page.html?query HTTP/1.1"
    let target = request_line.split(' ').nth(1).unwrap_or_default();
    let path = target
        .split('?')
        .next()
        .unwrap_or_default()
        .trim_start_matches('/');
    let file = match path.strip_prefix(SLOW_PREFIX) {
        Some(file) => {
            std::thread::sleep(SLOW_ANSWER_DELAY);
            file
        }
        None => path,
    };
    let response = match std::fs::read(root.join(file)) {
        Ok(body) if !file.contains("..") => found(content_type(file), &body),
        _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
    };
    // The browser may have gone away; there is nobody to tell.
    let _ = connection.write_all(&response);
}

fn found(content_type: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}
