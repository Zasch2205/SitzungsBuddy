use if_addrs::{get_if_addrs, IfAddr};
use serde::Serialize;
use std::{
    io::{BufRead, BufReader, Read},
    net::{Ipv4Addr, SocketAddrV4},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex, RwLock,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewWindow};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const VIEW_HTML: &[u8] = include_bytes!("../lan_view/index.html");
const VIEW_CSS: &[u8] = include_bytes!("../lan_view/view.css");
const VIEW_JS: &[u8] = include_bytes!("../lan_view/view.js");
const LOGO_PNG: &[u8] = include_bytes!("../../src/assets/sitzungsbuddy-logo-original.png");
const MAX_SNAPSHOT_BYTES: usize = 2 * 1024 * 1024;
const TUNNEL_START_TIMEOUT: Duration = Duration::from_secs(45);
const ACCESS_CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Lan,
    Stream,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamAccess {
    url: String,
    access_code: String,
}

#[derive(Default)]
pub struct LanViewManager {
    active: Mutex<Option<ActiveLanView>>,
}

struct ActiveLanView {
    mode: ViewMode,
    url: String,
    origin: String,
    token: String,
    access_code: Option<String>,
    shutdown: Arc<AtomicBool>,
    worker: JoinHandle<()>,
    snapshot: Arc<RwLock<Vec<u8>>>,
    tunnel: Option<ActiveTunnel>,
}

struct ActiveTunnel {
    child: Child,
    public_url: Option<String>,
}

impl LanViewManager {
    fn start(&self) -> Result<String, String> {
        self.start_view(ViewMode::Lan).map(|(url, _)| url)
    }

    fn start_view(&self, mode: ViewMode) -> Result<(String, Option<String>), String> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| "LAN-Freigabe konnte nicht gestartet werden.".to_string())?;

        if let Some(existing) = active.as_ref() {
            if existing.mode != mode {
                return Err(
                    "Eine andere Browserfreigabe ist bereits aktiv. Bitte zuerst beenden."
                        .to_string(),
                );
            }
            return Ok((existing.url.clone(), existing.access_code.clone()));
        }

        // Cloudflare verbindet sich ausschließlich über Loopback. Die separate LAN-Ansicht
        // bleibt auf der privaten Netzwerkschnittstelle erreichbar.
        let bind_ip = match mode {
            ViewMode::Lan => select_lan_address()?,
            ViewMode::Stream => Ipv4Addr::LOCALHOST,
        };
        let server = Server::http(SocketAddrV4::new(bind_ip, 0))
            .map_err(|error| format!("LAN-Freigabe konnte nicht gestartet werden: {error}"))?;
        let port = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| "LAN-Port konnte nicht ermittelt werden.".to_string())?
            .port();

        let mut token_bytes = [0u8; 32];
        getrandom::fill(&mut token_bytes)
            .map_err(|_| "Zugangslink konnte nicht sicher erzeugt werden.".to_string())?;
        let token = token_bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let access_code = match mode {
            ViewMode::Lan => None,
            ViewMode::Stream => Some(generate_access_code()?),
        };
        let origin = format!("http://{bind_ip}:{port}");
        let url = format!("{origin}/{token}/");
        let shutdown = Arc::new(AtomicBool::new(false));
        let snapshot = Arc::new(RwLock::new(b"{}".to_vec()));
        let worker_shutdown = Arc::clone(&shutdown);
        let worker_snapshot = Arc::clone(&snapshot);
        let worker_token = token.clone();
        let worker_access_code = access_code.clone();

        let worker = thread::Builder::new()
            .name("sitzungsbuddy-lan-view".to_string())
            .spawn(move || {
                while !worker_shutdown.load(Ordering::Acquire) {
                    match server.recv_timeout(Duration::from_millis(200)) {
                        Ok(Some(request)) => {
                            if worker_shutdown.load(Ordering::Acquire) {
                                let _ = request.respond(Response::empty(StatusCode(404)));
                                break;
                            }
                            serve_request(
                                request,
                                &worker_token,
                                worker_access_code.as_deref(),
                                &worker_snapshot,
                            );
                        }
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
            })
            .map_err(|_| "LAN-Freigabe konnte nicht gestartet werden.".to_string())?;

        *active = Some(ActiveLanView {
            mode,
            url: url.clone(),
            origin,
            token,
            access_code: access_code.clone(),
            shutdown,
            worker,
            snapshot,
            tunnel: None,
        });
        Ok((url, access_code))
    }

    fn start_stream(&self) -> Result<StreamAccess, String> {
        let (local_url, access_code) = self.start_view(ViewMode::Stream)?;
        let access_code =
            format_access_code(&access_code.ok_or_else(|| "Zugangscode fehlt.".to_string())?);
        let receiver = {
            let mut active = self
                .active
                .lock()
                .map_err(|_| "Streaming konnte nicht gestartet werden.".to_string())?;
            let running = active
                .as_mut()
                .ok_or_else(|| "Lokale Browseransicht ist nicht verfügbar.".to_string())?;
            if let Some(tunnel) = running.tunnel.as_ref() {
                let url = tunnel
                    .public_url
                    .clone()
                    .ok_or_else(|| "Streaming wird bereits gestartet.".to_string());
                return url.map(|url| StreamAccess { url, access_code });
            }

            let (child, receiver) = match spawn_cloudflared(&running.origin) {
                Ok(result) => result,
                Err(error) => {
                    drop(active);
                    let _ = self.stop();
                    return Err(error);
                }
            };
            running.tunnel = Some(ActiveTunnel {
                child,
                public_url: None,
            });
            receiver
        };

        let result = self.await_stream_url(&local_url, receiver);
        if result.is_err() {
            let _ = self.stop();
        }
        result.map(|url| StreamAccess { url, access_code })
    }

    fn await_stream_url(
        &self,
        local_url: &str,
        receiver: Receiver<String>,
    ) -> Result<String, String> {
        let started = Instant::now();
        let mut tunnel_origin = None;
        let mut connected = false;

        while started.elapsed() < TUNNEL_START_TIMEOUT {
            if let Ok(line) = receiver.recv_timeout(Duration::from_millis(300)) {
                tunnel_origin = tunnel_origin.or_else(|| parse_quick_tunnel_origin(&line));
                if line
                    .to_ascii_lowercase()
                    .contains("registered tunnel connection")
                {
                    connected = true;
                }
            }

            let mut active = self
                .active
                .lock()
                .map_err(|_| "Streaming-Status ist nicht verfügbar.".to_string())?;
            let running = active
                .as_mut()
                .filter(|running| running.url == local_url)
                .ok_or_else(|| "Streaming wurde beendet.".to_string())?;
            let tunnel = running
                .tunnel
                .as_mut()
                .ok_or_else(|| "Streaming wurde beendet.".to_string())?;
            if tunnel
                .child
                .try_wait()
                .map_err(|_| "Streaming-Prozess konnte nicht geprüft werden.".to_string())?
                .is_some()
            {
                return Err("Cloudflare-Tunnel wurde beendet. Bitte Netzwerkfreigabe und IT-Richtlinien prüfen.".to_string());
            }

            if connected {
                if let Some(origin) = tunnel_origin.as_ref() {
                    let public_url = format!("{origin}/{}/", running.token);
                    tunnel.public_url = Some(public_url.clone());
                    return Ok(public_url);
                }
            }
        }

        Err("Cloudflare-Tunnel konnte innerhalb von 45 Sekunden keine Verbindung aufbauen. Bitte Firmennetz und Firewall prüfen.".to_string())
    }

    pub fn stop(&self) -> Result<(), String> {
        let running = self
            .active
            .lock()
            .map_err(|_| "LAN-Freigabe konnte nicht beendet werden.".to_string())?
            .take();

        if let Some(mut running) = running {
            running.shutdown.store(true, Ordering::Release);
            if let Some(mut tunnel) = running.tunnel.take() {
                let _ = tunnel.child.kill();
                let _ = tunnel.child.wait();
            }
        }

        Ok(())
    }

    fn update(&self, snapshot: serde_json::Value) -> Result<(), String> {
        let bytes = serde_json::to_vec(&snapshot)
            .map_err(|_| "LAN-Daten konnten nicht verarbeitet werden.".to_string())?;
        if bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err("Agenda ist für die LAN-Ansicht zu groß.".to_string());
        }

        let active = self
            .active
            .lock()
            .map_err(|_| "LAN-Freigabe ist nicht verfügbar.".to_string())?;
        let running = active
            .as_ref()
            .ok_or_else(|| "LAN-Freigabe ist nicht aktiv.".to_string())?;
        if running.worker.is_finished() {
            return Err(
                "LAN-Dienst wurde unerwartet beendet. Bitte Freigabe neu starten.".to_string(),
            );
        }
        *running
            .snapshot
            .write()
            .map_err(|_| "LAN-Daten konnten nicht aktualisiert werden.".to_string())? = bytes;
        Ok(())
    }

    fn copy_link(&self) -> Result<(), String> {
        let url = self
            .active
            .lock()
            .map_err(|_| "LAN-Link ist nicht verfügbar.".to_string())?
            .as_ref()
            .ok_or_else(|| "LAN-Freigabe ist nicht aktiv.".to_string())?
            .url
            .clone();
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|_| "Zwischenablage konnte nicht geöffnet werden.".to_string())?;
        clipboard
            .set_text(url)
            .map_err(|_| "LAN-Link konnte nicht kopiert werden.".to_string())
    }

    fn stream_status(&self) -> Result<Option<StreamAccess>, String> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| "Streaming-Status ist nicht verfügbar.".to_string())?;
        let Some(running) = active.as_mut() else {
            return Ok(None);
        };
        let Some(tunnel) = running.tunnel.as_mut() else {
            return Ok(None);
        };

        let exited = tunnel
            .child
            .try_wait()
            .map_err(|_| "Streaming-Prozess konnte nicht geprüft werden.".to_string())?
            .is_some();
        let url = tunnel.public_url.clone();
        let access_code = running.access_code.as_deref().map(format_access_code);
        drop(active);
        if exited {
            self.stop()?;
            return Ok(None);
        }

        Ok(url
            .zip(access_code)
            .map(|(url, access_code)| StreamAccess { url, access_code }))
    }

    fn copy_stream_link(&self) -> Result<(), String> {
        let access = self
            .stream_status()?
            .ok_or_else(|| "Streaming-Link ist nicht verfügbar.".to_string())?;
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|_| "Zwischenablage konnte nicht geöffnet werden.".to_string())?;
        clipboard
            .set_text(access.url)
            .map_err(|_| "Streaming-Link konnte nicht kopiert werden.".to_string())
    }

    fn copy_stream_access_code(&self) -> Result<(), String> {
        let access = self
            .stream_status()?
            .ok_or_else(|| "Streaming-Zugangscode ist nicht verfügbar.".to_string())?;
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|_| "Zwischenablage konnte nicht geöffnet werden.".to_string())?;
        clipboard
            .set_text(access.access_code)
            .map_err(|_| "Streaming-Zugangscode konnte nicht kopiert werden.".to_string())
    }
}

fn generate_access_code() -> Result<String, String> {
    let mut random = [0u8; 10];
    getrandom::fill(&mut random)
        .map_err(|_| "Zugangscode konnte nicht sicher erzeugt werden.".to_string())?;
    Ok(random
        .iter()
        .map(|byte| ACCESS_CODE_ALPHABET[(byte & 31) as usize] as char)
        .collect())
}

fn format_access_code(code: &str) -> String {
    format!("{}-{}", &code[..5], &code[5..])
}

fn cloudflared_command() -> Command {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let user_binary = std::path::PathBuf::from(home).join(".local/bin/cloudflared");
            if user_binary.is_file() {
                return Command::new(user_binary);
            }
        }
    }

    #[cfg(target_os = "macos")]
    for path in [
        "/opt/homebrew/bin/cloudflared",
        "/usr/local/bin/cloudflared",
    ] {
        if std::path::Path::new(path).is_file() {
            return Command::new(path);
        }
    }

    Command::new("cloudflared")
}

fn forward_cloudflared_output<R: Read + Send + 'static>(
    stream: R,
    sender: Sender<String>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut sender = Some(sender);
        for line in BufReader::new(stream).lines() {
            match line {
                Ok(line) => {
                    // Nach dem Start wird der Empfänger freigegeben. Die Pipes müssen
                    // trotzdem offen bleiben, damit spätere cloudflared-Logs den
                    // Tunnelprozess nicht mit einem Broken-Pipe-Fehler beenden.
                    if let Some(channel) = sender.as_ref() {
                        if channel.send(line).is_err() {
                            sender = None;
                        }
                    }
                }
                _ => break,
            }
        }
    })
}

fn spawn_cloudflared(origin: &str) -> Result<(Child, Receiver<String>), String> {
    let mut child = cloudflared_command()
        .args(["tunnel", "--no-autoupdate", "--url", origin])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                "cloudflared ist nicht installiert. Bitte die offizielle Cloudflare-Version installieren (macOS: brew install cloudflared; Windows: winget install Cloudflare.cloudflared).".to_string()
            } else {
                "cloudflared konnte nicht gestartet werden.".to_string()
            }
        })?;

    let (sender, receiver) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        let _ = forward_cloudflared_output(stdout, sender.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        let _ = forward_cloudflared_output(stderr, sender);
    }
    Ok((child, receiver))
}

fn parse_quick_tunnel_origin(line: &str) -> Option<String> {
    line.split_whitespace().find_map(|part| {
        let candidate = part.trim_matches(|character: char| {
            !character.is_ascii_alphanumeric()
                && character != ':'
                && character != '/'
                && character != '.'
                && character != '-'
        });
        let host = candidate.strip_prefix("https://")?.trim_end_matches('/');
        let subdomain = host.strip_suffix(".trycloudflare.com")?;
        if subdomain.is_empty()
            || !subdomain
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-')
        {
            return None;
        }

        Some(format!("https://{host}"))
    })
}

fn select_lan_address() -> Result<Ipv4Addr, String> {
    get_if_addrs()
        .map_err(|_| "Netzwerkadressen konnten nicht gelesen werden.".to_string())?
        .into_iter()
        .filter_map(|interface| {
            let IfAddr::V4(address) = interface.addr else {
                return None;
            };
            if !address.ip.is_private() {
                return None;
            }

            let name = interface.name.to_lowercase();
            let preference = if name.contains("wi-fi") || name.contains("wlan") || name == "en0" {
                3
            } else if name.starts_with("en") || name.contains("ethernet") {
                2
            } else if name.starts_with("utun") || name.starts_with("tun") || name.contains("vpn") {
                0
            } else {
                1
            };
            Some((preference, address.ip))
        })
        .max_by_key(|(preference, _)| *preference)
        .map(|(_, address)| address)
        .ok_or_else(|| {
            "Keine private IPv4-Adresse gefunden. Bitte WLAN oder Firmennetz prüfen.".to_string()
        })
}

fn access_code_matches(expected: &str, actual: &str) -> bool {
    if expected.len() != actual.len() {
        return false;
    }
    let difference = expected
        .bytes()
        .zip(actual.bytes())
        .fold(0u8, |difference, (left, right)| difference | (left ^ right));
    difference == 0
}

fn serve_request(
    request: Request,
    token: &str,
    access_code: Option<&str>,
    snapshot: &Arc<RwLock<Vec<u8>>>,
) {
    let prefix = format!("/{token}/");
    let url = request.url();
    let state_path = format!("{prefix}state");
    let permitted_path = url == prefix
        || url == format!("{prefix}view.css")
        || url == format!("{prefix}view.js")
        || url == format!("{prefix}logo.png")
        || url == state_path;
    let authorized = access_code.is_none_or(|expected| {
        request
            .headers()
            .iter()
            .find(|header| header.field.equiv("X-Sitzungsbuddy-Code"))
            .is_some_and(|header| access_code_matches(expected, header.value.as_str()))
    });
    let (status, mime, body): (u16, &str, Vec<u8>) = if !permitted_path {
        (404, "text/plain; charset=utf-8", b"Nicht gefunden".to_vec())
    } else if request.method() != &Method::Get {
        (
            405,
            "text/plain; charset=utf-8",
            b"Nicht verfuegbar".to_vec(),
        )
    } else if url == state_path && !authorized {
        (
            401,
            "text/plain; charset=utf-8",
            b"Zugangscode erforderlich".to_vec(),
        )
    } else if url == prefix {
        (200, "text/html; charset=utf-8", VIEW_HTML.to_vec())
    } else if url == format!("{prefix}view.css") {
        (200, "text/css; charset=utf-8", VIEW_CSS.to_vec())
    } else if url == format!("{prefix}view.js") {
        (200, "text/javascript; charset=utf-8", VIEW_JS.to_vec())
    } else if url == format!("{prefix}logo.png") {
        (200, "image/png", LOGO_PNG.to_vec())
    } else {
        (
            200,
            "application/json; charset=utf-8",
            snapshot
                .read()
                .map(|value| value.clone())
                .unwrap_or_default(),
        )
    };

    let mut response = Response::from_data(body).with_status_code(StatusCode(status));
    for (name, value) in [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
        (
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        ),
    ] {
        response.add_header(Header::from_bytes(name, value).expect("fester HTTP-Header"));
    }
    let _ = request.respond(response);
}

fn require_main_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("LAN-Freigabe ist nur im Hauptfenster verfügbar.".to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn start_lan_view(
    window: WebviewWindow,
    manager: State<'_, LanViewManager>,
) -> Result<String, String> {
    require_main_window(&window)?;
    manager.start()
}

#[tauri::command]
pub fn stop_lan_view(
    window: WebviewWindow,
    manager: State<'_, LanViewManager>,
) -> Result<(), String> {
    require_main_window(&window)?;
    manager.stop()
}

#[tauri::command]
pub fn update_lan_view(
    window: WebviewWindow,
    manager: State<'_, LanViewManager>,
    snapshot: serde_json::Value,
) -> Result<(), String> {
    require_main_window(&window)?;
    manager.update(snapshot)
}

#[tauri::command]
pub fn copy_lan_view_link(
    window: WebviewWindow,
    manager: State<'_, LanViewManager>,
) -> Result<(), String> {
    require_main_window(&window)?;
    manager.copy_link()
}

#[tauri::command]
pub async fn start_stream_view(window: WebviewWindow) -> Result<StreamAccess, String> {
    require_main_window(&window)?;
    let app_handle = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_handle.state::<LanViewManager>().start_stream()
    })
    .await
    .map_err(|_| "Streaming konnte nicht gestartet werden.".to_string())?
}

#[tauri::command]
pub fn stream_view_status(
    window: WebviewWindow,
    manager: State<'_, LanViewManager>,
) -> Result<Option<StreamAccess>, String> {
    require_main_window(&window)?;
    manager.stream_status()
}

#[tauri::command]
pub fn copy_stream_view_link(
    window: WebviewWindow,
    manager: State<'_, LanViewManager>,
) -> Result<(), String> {
    require_main_window(&window)?;
    manager.copy_stream_link()
}

#[tauri::command]
pub fn copy_stream_view_code(
    window: WebviewWindow,
    manager: State<'_, LanViewManager>,
) -> Result<(), String> {
    require_main_window(&window)?;
    manager.copy_stream_access_code()
}

#[cfg(test)]
mod tests {
    use super::{forward_cloudflared_output, LanViewManager, ViewMode};
    use std::{
        io::{Read, Write},
        net::TcpStream,
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc, Arc,
        },
        time::Duration,
    };

    struct ChunkedReader {
        chunks: std::vec::IntoIter<Vec<u8>>,
        chunks_read: Arc<AtomicUsize>,
    }

    impl Read for ChunkedReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let Some(chunk) = self.chunks.next() else {
                return Ok(0);
            };
            buffer[..chunk.len()].copy_from_slice(&chunk);
            self.chunks_read.fetch_add(1, Ordering::SeqCst);
            Ok(chunk.len())
        }
    }

    #[test]
    fn cloudflared_output_is_drained_after_startup_receiver_closes() {
        let chunks_read = Arc::new(AtomicUsize::new(0));
        let reader = ChunkedReader {
            chunks: vec![
                b"Tunnel gestartet\n".to_vec(),
                b"Tunnel meldet sich spaeter\n".to_vec(),
            ]
            .into_iter(),
            chunks_read: Arc::clone(&chunks_read),
        };
        let (sender, receiver) = mpsc::channel();
        drop(receiver);

        forward_cloudflared_output(reader, sender).join().unwrap();

        assert_eq!(chunks_read.load(Ordering::SeqCst), 2);
    }

    fn get_state(url: &str, code: Option<&str>) -> String {
        let location = url.strip_prefix("http://").unwrap();
        let (authority, token_path) = location.split_once('/').unwrap();
        let mut stream = TcpStream::connect(authority).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let code_header = code
            .map(|value| format!("X-Sitzungsbuddy-Code: {value}\r\n"))
            .unwrap_or_default();
        write!(
            stream,
            "GET /{token_path}state HTTP/1.1\r\nHost: {authority}\r\n{code_header}Connection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn streaming_state_requires_code_and_stays_on_loopback() {
        let manager = LanViewManager::default();
        let (url, code) = manager.start_view(ViewMode::Stream).unwrap();
        assert!(url.starts_with("http://127.0.0.1:"));
        manager
            .update(serde_json::json!({ "rows": [], "meetingTitle": "Vertraulich" }))
            .unwrap();

        let missing = get_state(&url, None);
        assert!(missing.starts_with("HTTP/1.1 401"));
        assert!(!missing.contains("Vertraulich"));

        let wrong = get_state(&url, Some("AAAAAAAAAA"));
        assert!(wrong.starts_with("HTTP/1.1 401"));

        let valid = get_state(&url, code.as_deref());
        assert!(valid.starts_with("HTTP/1.1 200"));
        assert!(valid.contains("Vertraulich"));
        manager.stop().unwrap();
    }
}
