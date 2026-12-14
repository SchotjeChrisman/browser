//! An HTTPS server whose certificate no browser may accept: self-signed, made on the spot.
//! Runs the openssl command on the path; `-nodes` is the spelling both OpenSSL and macOS's
//! LibreSSL take.

use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const START_TIMEOUT: Duration = Duration::from_secs(10);

pub struct UntrustedTlsServer {
    openssl: Child,
    port: u16,
}

impl UntrustedTlsServer {
    pub fn start(directory: &Path) -> Result<UntrustedTlsServer, String> {
        let (key, certificate) = (directory.join("key.pem"), directory.join("certificate.pem"));
        let made = Command::new("openssl")
            .args([
                "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
            ])
            .args(["-subj", "/CN=untrusted.invalid", "-keyout"])
            .arg(&key)
            .arg("-out")
            .arg(&certificate)
            .stderr(Stdio::null())
            .status()
            .map_err(|error| format!("openssl did not run: {error}"))?;
        if !made.success() {
            return Err(format!("openssl made no certificate: {made}"));
        }

        let port = free_port();
        let openssl = Command::new("openssl")
            .args([
                "s_server",
                "-www",
                "-accept",
                &format!("127.0.0.1:{port}"),
                "-key",
            ])
            .arg(&key)
            .arg("-cert")
            .arg(&certificate)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("openssl s_server did not start: {error}"))?;
        let server = UntrustedTlsServer { openssl, port };
        server.wait_until_listening()?;
        Ok(server)
    }

    pub fn url(&self) -> String {
        format!("https://127.0.0.1:{}/", self.port)
    }

    fn wait_until_listening(&self) -> Result<(), String> {
        let deadline = Instant::now() + START_TIMEOUT;
        while TcpStream::connect(("127.0.0.1", self.port)).is_err() {
            if Instant::now() > deadline {
                return Err(format!(
                    "openssl s_server does not listen on port {}",
                    self.port
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

impl Drop for UntrustedTlsServer {
    fn drop(&mut self) {
        // Already gone is as good as stopped.
        let _ = self.openssl.kill();
        let _ = self.openssl.wait();
    }
}

/// The port is free when asked; nothing else in the test run takes ports in between.
fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
    listener
        .local_addr()
        .expect("a bound listener has an address")
        .port()
}
