//! Rozmowa między oknem SnapCiach a programem w tle (agentem).
//! Agent słucha na 127.0.0.1 (tylko ten komputer); port i jednorazowy klucz zapisuje
//! w %LOCALAPPDATA%\SnapCiach\agent.port. Każda wiadomość to jedna linia tekstu.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

/// Polecenie od okna. Agent musi odpowiedzieć przez `reply`.
pub struct Request {
    pub cmd: String,
    pub reply: mpsc::Sender<String>,
}

fn port_file() -> std::path::PathBuf {
    crate::config::data_dir().join("agent.port")
}

pub fn random_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    let a = h.finish();
    let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
    h2.write_u64(a);
    format!("{:016x}{:016x}", a, h2.finish())
}

/// Uruchamia serwer agenta w tle.
pub fn serve(on_request: impl Fn(Request) + Send + Sync + 'static) -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let token = random_token();
    std::fs::create_dir_all(crate::config::data_dir())?;
    std::fs::write(port_file(), format!("{port} {token}"))?;

    let on_request = std::sync::Arc::new(on_request);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let token = token.clone();
            let on_request = on_request.clone();
            std::thread::spawn(move || {
                let _ = handle(stream, &token, &*on_request);
            });
        }
    });
    Ok(())
}

fn handle(stream: TcpStream, token: &str, on_request: &(dyn Fn(Request) + Send + Sync)) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let line = line.trim();
    let Some((tok, cmd)) = line.split_once(' ') else { return Ok(()) };
    if tok != token {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    on_request(Request { cmd: cmd.to_string(), reply: tx });
    let answer = rx.recv_timeout(Duration::from_secs(30 * 60)).unwrap_or_else(|_| "err brak odpowiedzi".into());
    let mut w = stream;
    writeln!(w, "{answer}")?;
    w.flush()
}

/// Wysyła polecenie do agenta i czeka na odpowiedź.
pub fn send(cmd: &str, timeout: Duration) -> Result<String, String> {
    let s = std::fs::read_to_string(port_file()).map_err(|_| "agent nie działa".to_string())?;
    let (port, token) = s.trim().split_once(' ').ok_or("zły plik agent.port")?;
    let port: u16 = port.parse().map_err(|_| "zły port")?;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
    writeln!(stream, "{token} {cmd}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| e.to_string())?;
    Ok(line.trim().to_string())
}

pub fn agent_alive() -> bool {
    send("ping", Duration::from_secs(2)).is_ok_and(|r| r == "pong")
}

/// Upewnia się, że agent działa (jeśli nie — uruchamia go i czeka do ~5 s).
pub fn ensure_agent() -> bool {
    if agent_alive() {
        return true;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--agent").spawn();
    }
    for _ in 0..25 {
        std::thread::sleep(Duration::from_millis(200));
        if agent_alive() {
            return true;
        }
    }
    false
}
