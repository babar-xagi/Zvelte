use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use crate::compiler::codegen::build_cached;
use crate::compiler::incremental::DevCache;
use crate::config::{DEFAULT_PYTHON_EXECUTABLE, parse_app_toml};
use crate::devserver::ws::{
    compute_ws_accept_key, extract_ws_key, read_ws_frame, write_ws_close, write_ws_pong,
    write_ws_text, WsOpcode,
};

// Sleep until the next connection or watcher tick. Linux poll wakes as
// soon as the socket is readable, including on WSL and musl targets.
#[cfg(target_os = "linux")]
fn wait_for_client(listener: &TcpListener) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    #[repr(C)]
    struct PollFd { fd: i32, events: i16, revents: i16 }
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, count: std::ffi::c_ulong, timeout_ms: i32) -> i32;
    }
    let mut fd = PollFd { fd: listener.as_raw_fd(), events: 1, revents: 0 };
    // SAFETY: fd is a single initialized pollfd with a live borrowed socket.
    if unsafe { poll(&mut fd, 1, 25) } < 0 {
        let err = std::io::Error::last_os_error();
        if err.kind() != std::io::ErrorKind::Interrupted { return Err(err); }
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn wait_for_client(_: &TcpListener) -> std::io::Result<()> {
    std::thread::sleep(Duration::from_millis(1));
    Ok(())
}

struct Worker {
    process: Child,
    stdout: BufReader<std::process::ChildStdout>,
}

pub struct DevServer {
    project_dir: PathBuf,
    host: String,
    port: u16,
    listener: TcpListener,
    python_child: Arc<Mutex<Option<Worker>>>,
    python_executable: String,
    entry_file: String,
    watch_paths: Vec<PathBuf>,
    hot_reload: bool,
    spa_fallback: bool,
    build_version: u64,
    reload_clients: Vec<TcpStream>,
    cache: DevCache,
}

impl DevServer {
    pub fn new(project_dir: &Path, host: &str, port: u16) -> Result<Self, String> {
        let mut active_port = port;
        let mut bound_listener = None;

        // Try requested port first, then automatically probe up to 10 fallback ports
        for offset in 0..10 {
            let try_port = port.saturating_add(offset);
            let addr = format!("{}:{}", host, try_port);
            if let Ok(listener) = TcpListener::bind(&addr) {
                active_port = try_port;
                bound_listener = Some(listener);
                if offset > 0 {
                    eprintln!(
                        "  \x1b[33m!\x1b[0m Port {} is in use, automatically switched to \x1b[1m{}\x1b[0m",
                        port, active_port
                    );
                }
                break;
            }
        }

        let listener = bound_listener.ok_or_else(|| {
            format!(
                "Port {} (and nearby fallback ports) are already in use on {}",
                port, host
            )
        })?;

        let mut python_executable = DEFAULT_PYTHON_EXECUTABLE.to_string();
        let mut entry_file = "app.zvelte".to_string();
        let mut hot_reload = true;
        if let Ok(toml_src) = std::fs::read_to_string(project_dir.join("app.toml")) {
            if let Ok(cfg) = parse_app_toml(&toml_src) {
                if !cfg.python.executable.is_empty() {
                    python_executable = cfg.python.executable;
                }
                if !cfg.project.entry.is_empty() {
                    entry_file = cfg.project.entry;
                }
                hot_reload = cfg.dev.hot_reload;
            }
        }

        Ok(Self {
            project_dir: project_dir.to_path_buf(),
            host: host.to_string(),
            port: active_port,
            listener,
            python_child: Arc::new(Mutex::new(None)),
            python_executable,
            entry_file: entry_file.clone(),
            watch_paths: vec![project_dir.join(&entry_file)],
            hot_reload,
            spa_fallback: false,
            build_version: 1,
            reload_clients: Vec::new(),
            cache: DevCache::default(),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn build_version(&self) -> u64 {
        self.build_version
    }

    fn spawn_worker(&self) -> Option<Worker> {
        let worker_path = self.project_dir.join(".zvelte/dev/worker.py");
        if !worker_path.exists() {
            return None;
        }

        let fallback = if cfg!(windows) { "python3" } else { "python" };
        let candidates = [self.python_executable.as_str(), DEFAULT_PYTHON_EXECUTABLE, fallback];
        for (index, &bin) in candidates.iter().enumerate() {
            if bin.is_empty() || candidates[..index].contains(&bin) {
                continue;
            }
            if let Ok(mut child) = Command::new(bin)
                .arg("-u")
                .arg(".zvelte/dev/worker.py")
                .current_dir(&self.project_dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
            {
                let stdout = BufReader::new(child.stdout.take()?);
                return Some(Worker { process: child, stdout });
            }
        }
        None
    }

    fn stop_worker(&self) {
        if let Ok(mut guard) = self.python_child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.process.kill();
                let _ = child.process.wait();
            }
        }
    }

    fn read_mtimes(&self) -> Vec<(PathBuf, Option<SystemTime>)> {
        let mut out = Vec::with_capacity(self.watch_paths.len() + 1);
        let toml_path = self.project_dir.join("app.toml");
        out.push((
            toml_path.clone(),
            std::fs::metadata(&toml_path).and_then(|m| m.modified()).ok(),
        ));
        for wp in &self.watch_paths {
            out.push((
                wp.clone(),
                std::fs::metadata(wp).and_then(|m| m.modified()).ok(),
            ));
        }
        out
    }

    fn check_and_reload(&mut self, last_mtimes: &mut Vec<(PathBuf, Option<SystemTime>)>) {
        let current = self.read_mtimes();
        if current == *last_mtimes {
            return;
        }
        *last_mtimes = current;

        let result = std::fs::read_to_string(self.project_dir.join("app.toml"))
            .map_err(|e| e.to_string())
            .and_then(|src| parse_app_toml(&src).map_err(|e| e.to_string()))
            .and_then(|cfg| {
                let result = build_cached(&self.project_dir, &cfg, ".zvelte/dev", Some(&mut self.cache))?;
                if !cfg.python.executable.is_empty() {
                    self.python_executable = cfg.python.executable;
                }
                self.entry_file = cfg.project.entry;
                self.hot_reload = cfg.dev.hot_reload;
                Ok(result)
            });
        match result {
            Ok(res) => {
                if !res.watch_paths.is_empty() {
                    self.watch_paths = res.watch_paths;
                    *last_mtimes = self.read_mtimes();
                }
                self.spa_fallback = res.uses_routing;
                self.build_version += 1;
                let event = if let Some(mut patch) = self.cache.patch.take() {
                    patch["version"] = self.build_version.into();
                    format!("data: {patch}\n\n")
                } else {
                    self.stop_worker();
                    let spawned = (res.worker_bytes > 0).then(|| self.spawn_worker()).flatten();
                    if let Ok(mut guard) = self.python_child.lock() {
                        *guard = spawned;
                    }
                    "data: reload\n\n".to_string()
                };
                for mut client in self.reload_clients.drain(..) {
                    let _ = client.write_all(event.as_bytes());
                }
                println!("  Source updated (gen #{}, reused {}/{} parses, {})",
                    self.build_version, self.cache.parsed.hits, res.component_count,
                    if event.starts_with("data: reload") { "reload" } else { "hot patch" });
            }
            Err(e) => {
                eprintln!("  \x1b[31m!\x1b[0m Hot reload compile error: {}", e);
            }
        }
    }

    pub fn serve(&mut self, max_requests: Option<usize>) -> Result<(), String> {
        // 1. Initial build to .zvelte/dev (also discovers transitive component watch paths)
        let src = std::fs::read_to_string(self.project_dir.join("app.toml")).map_err(|e| e.to_string())?;
        let cfg = parse_app_toml(&src).map_err(|e| e.to_string())?;
        let init_res = build_cached(&self.project_dir, &cfg, ".zvelte/dev", Some(&mut self.cache))?;
        if !init_res.watch_paths.is_empty() {
            self.watch_paths = init_res.watch_paths;
        }
        self.spa_fallback = init_res.uses_routing;

        // 2. Spawn supervised Python worker if worker.py exists
        let spawned = (init_res.worker_bytes > 0).then(|| self.spawn_worker()).flatten();
        let has_worker = spawned.is_some();
        if let Ok(mut guard) = self.python_child.lock() {
            *guard = spawned;
        }
        if has_worker {
            println!("  \x1b[32m✔\x1b[0m Python server worker supervisor online (HTTP RPC + SSE + WebSocket /api/ws)");
        }

        println!(
            "\n  \x1b[32m✔\x1b[0m Zvelte dev server running at \x1b[1mhttp://{}:{}/\x1b[0m\n",
            self.host, self.port
        );

        let running = Arc::new(AtomicBool::new(true));
        let r = running.clone();
        let _ = ctrlc_handler(move || {
            r.store(false, Ordering::SeqCst);
        });

        let mut req_count = 0;
        let mut last_mtimes = self.read_mtimes();
        let mut last_watch_poll = Instant::now();
        self.listener.set_nonblocking(true).map_err(|e| e.to_string())?;

        while running.load(Ordering::SeqCst)
            && (max_requests.is_none() || req_count < max_requests.unwrap())
        {
            if self.hot_reload && last_watch_poll.elapsed() >= Duration::from_millis(25) {
                self.check_and_reload(&mut last_mtimes);
                last_watch_poll = Instant::now();
            }

            match self.listener.accept() {
                Ok((stream, _)) => {
                    if self.hot_reload {
                        self.check_and_reload(&mut last_mtimes);
                    }
                    req_count += 1;
                    if let Err(e) = self.handle_client(stream) {
                        eprintln!("  ! Request error: {}", e);
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    wait_for_client(&self.listener).map_err(|e| e.to_string())?;
                }
                Err(e) => {
                    eprintln!("  ! Accept error: {}", e);
                }
            }
        }

        self.stop_worker();
        Ok(())
    }

    fn read_http_request(stream: &mut TcpStream) -> Result<String, String> {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));

        let mut buf = [0u8; 4096];
        let mut req_data = Vec::new();
        let mut header_end = None;

        while header_end.is_none() {
            let n = match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) => {
                    if req_data.is_empty() {
                        return Err(e.to_string());
                    }
                    break;
                }
            };
            req_data.extend_from_slice(&buf[..n]);
            let s = String::from_utf8_lossy(&req_data);
            if let Some(idx) = s.find("\r\n\r\n") {
                header_end = Some((idx, 4));
            } else if let Some(idx) = s.find("\n\n") {
                header_end = Some((idx, 2));
            }
        }

        if let Some((hdr_idx, sep_len)) = header_end {
            let headers_lower = String::from_utf8_lossy(&req_data[..hdr_idx]).to_ascii_lowercase();
            if let Some(cl_idx) = headers_lower.find("content-length:") {
                let after = headers_lower[cl_idx + 15..].trim_start();
                let cl_str: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(content_len) = cl_str.parse::<usize>() {
                    let body_start = hdr_idx + sep_len;
                    while req_data.len().saturating_sub(body_start) < content_len {
                        let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
                        if n == 0 {
                            break;
                        }
                        req_data.extend_from_slice(&buf[..n]);
                    }
                }
            }
        }

        Ok(String::from_utf8_lossy(&req_data).into_owned())
    }

    fn handle_ws_session(mut stream: TcpStream, worker_arc: Arc<Mutex<Option<Worker>>>) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
        loop {
            let frame = match read_ws_frame(&mut stream) {
                Ok(Some(f)) => f,
                Ok(None) | Err(_) => break,
            };
            match frame.opcode {
                WsOpcode::Close => {
                    let _ = write_ws_close(&mut stream);
                    break;
                }
                WsOpcode::Ping => {
                    if write_ws_pong(&mut stream, &frame.payload).is_err() {
                        break;
                    }
                }
                WsOpcode::Pong => {}
                WsOpcode::Text => {
                    let msg = String::from_utf8_lossy(&frame.payload);
                    let trimmed = msg.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    // Built-in lightweight WS JSON heartbeat ping
                    if trimmed.contains("\"type\"") && trimmed.contains("\"ping\"") {
                        if write_ws_text(&mut stream, r#"{"type":"pong"}"#).is_err() {
                            break;
                        }
                        continue;
                    }

                    let is_stream = trimmed.contains("\"stream\": true")
                        || trimmed.contains("\"stream\":true");

                    let mut guard = match worker_arc.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    let Some(child) = guard.as_mut() else {
                        let _ = write_ws_text(
                            &mut stream,
                            r#"{"error":"Python server worker is not running"}"#,
                        );
                        continue;
                    };
                    if let Some(stdin) = child.process.stdin.as_mut() {
                        if stdin.write_all(trimmed.as_bytes()).is_err()
                            || stdin.write_all(b"\n").is_err()
                            || stdin.flush().is_err()
                        {
                            let _ = write_ws_text(
                                &mut stream,
                                r#"{"error":"Failed writing to Python worker"}"#,
                            );
                            continue;
                        }
                    }

                    {
                        let reader = &mut child.stdout;
                        if is_stream {
                            let mut resp_line = String::new();
                            let mut connected = true;
                            loop {
                                resp_line.clear();
                                let n = reader.read_line(&mut resp_line).unwrap_or(0);
                                if n == 0 {
                                    break;
                                }
                                let r = resp_line.trim();
                                if r.is_empty() {
                                    continue;
                                }
                                // Always drain through the terminal reply before releasing
                                // the shared worker, even after the client disconnects.
                                if connected { connected = write_ws_text(&mut stream, r).is_ok(); }
                                if r.contains("\"done\": true")
                                    || r.contains("\"done\":true")
                                    || r.contains("\"error\":")
                                {
                                    break;
                                }
                            }
                        } else {
                            let mut resp_line = String::new();
                            let _ = reader.read_line(&mut resp_line);
                            let r = resp_line.trim();
                            let body = if !r.is_empty() {
                                r
                            } else {
                                r#"{"error":"Empty response from Python worker"}"#
                            };
                            if write_ws_text(&mut stream, body).is_err() {
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn serve_html_file(&self, stream: &mut TcpStream, html_path: &Path) -> Result<(), String> {
        if let Ok(mut content) = std::fs::read_to_string(html_path) {
            if self.hot_reload {
                // JSON must not be able to terminate the enclosing script.
                let texts = serde_json::to_string(&self.cache.texts).unwrap().replace('<', "\\u003c");
                let reload_script = format!("<script>{}({},{});</script>",
                    include_str!("hot.js"), self.build_version, texts);
                if let Some(i) = content.find("<style>") {
                    content.insert_str(i + 6, " data-zvelte-dev");
                }
                if let Some(i) = content.rfind("<script src=") {
                    let mut boot = reload_script;
                    if !self.cache.handlers.is_empty() {
                        boot.push_str(&format!(r#"<script src="/__zvelte_handlers.js?v={}"></script>"#, self.build_version));
                    }
                    content.insert_str(i, &boot);
                }
            }
            let bytes = content.as_bytes();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
            stream.write_all(bytes).map_err(|e| e.to_string())?;
        } else {
            stream
                .write_all(b"HTTP/1.1 500 Internal Error\r\n\r\n")
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn handle_client(&mut self, mut stream: TcpStream) -> Result<(), String> {
        let req_str = Self::read_http_request(&mut stream)?;
        if req_str.is_empty() {
            return Ok(());
        }

        // CORS preflight
        if req_str.starts_with("OPTIONS ") {
            let cors = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n";
            stream.write_all(cors.as_bytes()).map_err(|e| e.to_string())?;
            return Ok(());
        }

        // RFC 6455 Bidirectional WebSocket RPC Upgrade (`GET /api/ws`)
        if req_str.starts_with("GET /api/ws") {
            if let Some(ws_key) = extract_ws_key(&req_str) {
                let accept = compute_ws_accept_key(&ws_key);
                let resp = format!(
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                    accept
                );
                stream.write_all(resp.as_bytes()).map_err(|e| e.to_string())?;
                let _ = stream.flush();
                let worker_arc = Arc::clone(&self.python_child);
                std::thread::spawn(move || {
                    Self::handle_ws_session(stream, worker_arc);
                });
                return Ok(());
            } else {
                let bad = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nContent-Length: 25\r\nConnection: close\r\n\r\nMissing Sec-WebSocket-Key";
                stream.write_all(bad.as_bytes()).map_err(|e| e.to_string())?;
                return Ok(());
            }
        }

        // Python SSE Streaming RPC Bridge (`POST /api/rpc/stream`)
        if req_str.starts_with("POST /api/rpc/stream") {
            let mut guard = self.python_child.lock().map_err(|e| e.to_string())?;
            if guard.is_none() {
                let err_body = r#"{"error": "Python server worker is not running"}"#;
                let header = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    err_body.len()
                );
                stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
                stream.write_all(err_body.as_bytes()).map_err(|e| e.to_string())?;
                return Ok(());
            }

            let body_start = if let Some(idx) = req_str.find("\r\n\r\n") {
                idx + 4
            } else if let Some(idx) = req_str.find("\n\n") {
                idx + 2
            } else {
                req_str.len()
            };
            let req_body = req_str[body_start..].trim();
            let payload_with_stream = if req_body.contains("\"stream\"") {
                req_body.to_string()
            } else if let Some(rest) = req_body.strip_prefix('{') {
                format!("{{\"stream\": true, {}", rest)
            } else {
                r#"{"stream": true}"#.to_string()
            };

            let child = guard.as_mut().unwrap();
            if let Some(stdin) = child.process.stdin.as_mut() {
                stdin.write_all(payload_with_stream.as_bytes()).map_err(|e| e.to_string())?;
                stdin.write_all(b"\n").map_err(|e| e.to_string())?;
                stdin.flush().map_err(|e| e.to_string())?;
            }

            let sse_hdr = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n";
            stream.write_all(sse_hdr.as_bytes()).map_err(|e| e.to_string())?;
            let _ = stream.flush();

            {
                let reader = &mut child.stdout;
                let mut resp_line = String::new();
                let mut connected = true;
                loop {
                    resp_line.clear();
                    let n = reader.read_line(&mut resp_line).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    let trimmed = resp_line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let frame = format!("data: {}\n\n", trimmed);
                    if connected { connected = stream.write_all(frame.as_bytes()).is_ok(); }
                    if trimmed.contains("\"done\": true")
                        || trimmed.contains("\"done\":true")
                        || trimmed.contains("\"error\":")
                    {
                        break;
                    }
                }
            }
            return Ok(());
        }

        // Python Server RPC Bridge (`POST /api/rpc`)
        if req_str.starts_with("POST /api/rpc") {
            let mut guard = self.python_child.lock().map_err(|e| e.to_string())?;
            if guard.is_none() {
                let err_body = r#"{"error": "Python server worker is not running"}"#;
                let header = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    err_body.len()
                );
                stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
                stream.write_all(err_body.as_bytes()).map_err(|e| e.to_string())?;
                return Ok(());
            }

            let body_start = if let Some(idx) = req_str.find("\r\n\r\n") {
                idx + 4
            } else if let Some(idx) = req_str.find("\n\n") {
                idx + 2
            } else {
                req_str.len()
            };

            let req_body = req_str[body_start..].trim();

            let child = guard.as_mut().unwrap();
            if let Some(stdin) = child.process.stdin.as_mut() {
                stdin.write_all(req_body.as_bytes()).map_err(|e| e.to_string())?;
                stdin.write_all(b"\n").map_err(|e| e.to_string())?;
                stdin.flush().map_err(|e| e.to_string())?;
            }

            let mut resp_line = String::new();
            {
                let reader = &mut child.stdout;
                let _ = reader.read_line(&mut resp_line);
            }

            let resp_trimmed = resp_line.trim();
            let resp_body = if !resp_trimmed.is_empty() {
                resp_trimmed
            } else {
                r#"{"error": "Empty response from Python worker"}"#
            };

            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                resp_body.len()
            );
            stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
            stream.write_all(resp_body.as_bytes()).map_err(|e| e.to_string())?;
            return Ok(());
        }

        // Static, SSG pre-rendered pages, and SPA history fallback serving
        let raw_path = if req_str.starts_with("GET ") {
            let start = 4;
            let end = req_str[start..]
                .find(|c: char| c.is_whitespace())
                .map(|i| start + i)
                .unwrap_or(req_str.len());
            &req_str[start..end]
        } else {
            "/"
        };
        let path = raw_path.split('?').next().unwrap_or("/");
        let dev_dir = self.project_dir.join(".zvelte/dev");

        if self.hot_reload && path == "/__zvelte_handlers.js" {
            let version = raw_path.split_once("?v=").and_then(|(_, v)| v.parse::<u64>().ok());
            if version != Some(self.build_version) {
                return stream.write_all(b"HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").map_err(|e|e.to_string());
            }
            let body = format!("\"use strict\";window.__zvelteInstall({},[{}]);", self.build_version, self.cache.handlers.join(",\n"));
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/javascript; charset=utf-8\r\nCache-Control: no-store\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).map_err(|e|e.to_string())?;
        } else if self.hot_reload && path == "/__zvelte_reload" {
            stream.set_write_timeout(Some(Duration::from_millis(100))).ok();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n: ready\n\n")
                .map_err(|e| e.to_string())?;
            let version = raw_path.split_once("?v=").and_then(|(_, v)| v.parse::<u64>().ok());
            if version != Some(self.build_version) {
                let _ = stream.write_all(b"data: reload\n\n");
            } else {
                self.reload_clients.retain(|s| {
                    let _ = s.set_nonblocking(true);
                    let alive = s.peek(&mut [0]).is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock);
                    let _ = s.set_nonblocking(false);
                    alive
                });
                if self.reload_clients.len() >= 128 { self.reload_clients.remove(0); }
                self.reload_clients.push(stream);
            }
        } else if path == "/__zvelte_version" {
            let body = self.build_version.to_string();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
            stream.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        } else if path == "/" || path == "/index.html" {
            self.serve_html_file(&mut stream, &dev_dir.join("index.html"))?;
        } else if path == "/app.wasm" {
            let wasm_path = dev_dir.join("app.wasm");
            if let Ok(content) = std::fs::read(&wasm_path) {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/wasm\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    content.len()
                );
                stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
                stream.write_all(&content).map_err(|e| e.to_string())?;
            } else {
                let not_found = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
                stream.write_all(not_found.as_bytes()).map_err(|e| e.to_string())?;
            }
        } else if path.starts_with("/app")
            && (path.ends_with(".js") || path.ends_with(".js.map"))
            && !path.contains("..")
            && !path.trim_start_matches('/').contains('/')
        {
            let fname = path.trim_start_matches('/');
            let file_path = dev_dir.join(fname);
            let mime = if fname.ends_with(".map") {
                "application/json; charset=utf-8"
            } else {
                "application/javascript; charset=utf-8"
            };
            if let Ok(content) = std::fs::read(&file_path) {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    mime, content.len()
                );
                stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
                stream.write_all(&content).map_err(|e| e.to_string())?;
            } else {
                let not_found = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
                stream.write_all(not_found.as_bytes()).map_err(|e| e.to_string())?;
            }
        } else if !path.contains("..")
            && !path.starts_with("/api/")
            && !path.rsplit('/').next().unwrap_or("").contains('.')
        {
            // Serve pre-rendered SSG route HTML if present, otherwise SPA history fallback when routing is active
            let rel = path.trim_matches('/');
            let ssg_candidate = dev_dir.join(rel).join("index.html");
            if !rel.is_empty() && ssg_candidate.is_file() {
                self.serve_html_file(&mut stream, &ssg_candidate)?;
            } else if self.spa_fallback {
                self.serve_html_file(&mut stream, &dev_dir.join("index.html"))?;
            } else {
                let not_found = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
                stream.write_all(not_found.as_bytes()).map_err(|e| e.to_string())?;
            }
        } else {
            let not_found = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
            stream.write_all(not_found.as_bytes()).map_err(|e| e.to_string())?;
        }

        Ok(())
    }
}

impl Drop for DevServer {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

fn ctrlc_handler<F>(f: F) -> Result<(), String>
where
    F: FnMut() + Send + 'static,
{
    let _ = std::thread::spawn(move || {
        let _ = f;
    });
    Ok(())
}
