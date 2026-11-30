//! Authenticated, opt-in loopback control transport. No GUI dependencies.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub const MAX_MESSAGE: u64 = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub command: String,
    #[serde(default = "empty_params")]
    pub params: Value,
}

fn empty_params() -> Value {
    json!({})
}

pub struct PendingRequest {
    pub request: Request,
    pub reply: SyncSender<Result<Value, String>>,
}

pub struct ControlServer {
    pub address: SocketAddr,
    pub requests: Receiver<PendingRequest>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    key_path: PathBuf,
}

impl ControlServer {
    pub fn bind(port: u16, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))?;
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let mut random = [0_u8; 32];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        let key: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let key_path = key_path(address.port())?;
        if let Some(parent) = key_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = tempfile::NamedTempFile::new_in(
            key_path
                .parent()
                .ok_or_else(|| io::Error::other("Invalid key path"))?,
        )?;
        file.write_all(key.as_bytes())?;
        file.persist(&key_path).map_err(|error| error.error)?;
        let (sender, requests) = mpsc::sync_channel(16);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let worker = thread::spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let result = serve_request(&mut stream, &key, &sender, &wake);
                        if let Err(error) = result {
                            let _ = write_line(
                                &mut stream,
                                &json!({"ok":false,"error":error.to_string()}),
                            );
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20))
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            address,
            requests,
            stop,
            worker: Some(worker),
            key_path,
        })
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = fs::remove_file(&self.key_path);
    }
}

fn serve_request(
    stream: &mut TcpStream,
    key: &str,
    sender: &SyncSender<PendingRequest>,
    wake: &impl Fn(),
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let value = read_line(stream)?;
    let supplied = value.get("key").and_then(Value::as_str).unwrap_or_default();
    if !equal_key(key.as_bytes(), supplied.as_bytes()) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Unauthorized control request",
        ));
    }
    let request: Request = serde_json::from_value(
        json!({"command":value.get("command"),"params":value.get("params").cloned().unwrap_or_else(empty_params)}),
    )?;
    let (reply, receiver) = mpsc::sync_channel(1);
    sender
        .try_send(PendingRequest { request, reply })
        .map_err(io::Error::other)?;
    wake();
    let answer = receiver
        .recv_timeout(Duration::from_secs(5))
        .map_err(io::Error::other)?;
    write_line(
        stream,
        &match answer {
            Ok(result) => json!({"ok":true,"result":result}),
            Err(error) => json!({"ok":false,"error":error}),
        },
    )
}

fn equal_key(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0_u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

pub fn call(address: SocketAddr, request: &Request) -> Result<Value, String> {
    if !address.ip().is_loopback() {
        return Err("Control connections must use a loopback address".into());
    }
    let key = std::env::var("TEXTCRAFT_CONTROL_KEY")
        .ok()
        .or_else(|| {
            key_path(address.port())
                .ok()
                .and_then(|path| fs::read_to_string(path).ok())
        })
        .ok_or("No control key found; start TextCraft with --control first")?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))
        .map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|error| error.to_string())?;
    write_line(
        &mut stream,
        &json!({"key":key.trim(),"command":request.command,"params":request.params}),
    )
    .map_err(|error| error.to_string())?;
    let answer = read_line(&mut stream)
        .map_err(|error| format!("Control reply failed; command may already have run: {error}"))?;
    if answer.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(answer.get("result").cloned().unwrap_or(Value::Null))
    } else {
        Err(answer
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Invalid control response")
            .to_owned())
    }
}

pub fn key_path(port: u16) -> io::Result<PathBuf> {
    let root = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }
    .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No settings directory available"))?;
    Ok(root.join("textcraft").join(format!("control-{port}.key")))
}

fn read_line(stream: &mut TcpStream) -> io::Result<Value> {
    let mut line = Vec::new();
    let mut limited = std::io::Read::take(BufReader::new(stream), MAX_MESSAGE + 1);
    limited.read_until(b'\n', &mut line)?;
    if line.len() as u64 > MAX_MESSAGE || !line.ends_with(b"\n") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Control message exceeds limit or is incomplete",
        ));
    }
    serde_json::from_slice(&line).map_err(io::Error::other)
}

fn write_line(stream: &mut TcpStream, value: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    if bytes.len() as u64 >= MAX_MESSAGE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Control response exceeds 1 MiB",
        ));
    }
    stream.write_all(&bytes)?;
    stream.write_all(b"\n")
}
