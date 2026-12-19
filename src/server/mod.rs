//! HTTP/1.1 origin server for trusted, precompiled Zvelte releases.
mod access;
mod assets;
mod pool;
mod rpc;

use crate::config::toml_parser::parse_app_toml;
use assets::Assets;
use axum::{
    Extension, Router,
    extract::{Request, State},
    http::{Method, StatusCode, Uri, header::*},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use hyper::{
    server::conn::http1,
    service::{Service, service_fn},
};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use pool::{Launch, Pool};
use std::{
    collections::HashSet,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{Semaphore, watch},
    task::JoinSet,
    time::{sleep, timeout},
};

const HELP: &str = "zvelte start [dir] [options]
  --host IP         Bind address (127.0.0.1)
  --port PORT       Exact port (3000)
  --workers N       Python processes (1-32, default up to 4)
  --allow a,b       Explicit public RPC functions, required for worker builds
  --timeout-ms N    RPC deadline (10-300000, default 30000)
  --origin URL      Exact public browser origin, e.g. https://app.example.org
  --tls-cert PATH   PEM server certificate chain
  --tls-key PATH    PEM private key
  --auth-file PATH  API credentials, one name:token per line
  --serialize a,b   Dispatch these methods one at a time across the worker pool
  --rate-limit N    API calls per second per peer IP (default off)
  --burst N         Token bucket capacity (default same as rate)
Run zvelte build first. Non-loopback RPC requires TLS, authentication and rate limiting.";

struct Options {
    cert: Option<PathBuf>,
    key: Option<PathBuf>,
    credentials: Option<PathBuf>,
    rate: u32,
    burst: u32,
    root: PathBuf,
    addr: SocketAddr,
    workers: usize,
    methods: Vec<String>,
    serial: HashSet<String>,
    limit: Duration,
    origin: Option<String>,
}
impl Options {
    fn parse(args: &[String]) -> Result<Self, String> {
        let (mut cert, mut key_file, mut credentials) = (None, None, None);
        let (mut rate, mut burst) = (0u32, None);
        let mut root = None;
        let mut host: IpAddr = IpAddr::from([127, 0, 0, 1]);
        let mut port = 3000u16;
        let mut workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let mut methods = Vec::new();
        let mut serial = HashSet::new();
        let mut millis = 30000u64;
        let mut origin = None;
        let mut args = args.iter();
        while let Some(key) = args.next() {
            if !key.starts_with('-') && root.is_none() {
                root = Some(PathBuf::from(key));
                continue;
            }
            let v = args
                .next()
                .ok_or_else(|| format!("missing value for {key}"))?;
            match key.as_str() {
                "--tls-cert" => cert = Some(PathBuf::from(v)),
                "--tls-key" => key_file = Some(PathBuf::from(v)),
                "--auth-file" => credentials = Some(PathBuf::from(v)),
                "--rate-limit" | "--burst" => {
                    let n = v
                        .parse::<u32>()
                        .ok()
                        .filter(|n| (1..=1_000_000).contains(n))
                        .ok_or("rate and burst must be 1-1000000")?;
                    if key == "--burst" {
                        burst = Some(n)
                    } else {
                        rate = n
                    }
                }
                "--host" => host = v.parse().map_err(|_| "expected IP address")?,
                "--port" => port = v.parse().map_err(|_| "invalid port")?,
                "--workers" => workers = v.parse().map_err(|_| "invalid worker count")?,
                "--timeout-ms" => millis = v.parse().map_err(|_| "invalid timeout")?,
                "--serialize" => serial.extend(v.split(',').map(str::to_owned)),
                "--allow" => {
                    for name in v.split(',') {
                        if !name.starts_with(|c: char| c.is_ascii_alphabetic())
                            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                            || matches!(name, "main" | "handle_rpc" | "handle_rpc_stream")
                        {
                            return Err(format!("invalid public function: {name}"));
                        }
                        methods.push(name.to_owned());
                    }
                }
                "--origin" => {
                    let uri = v.parse::<Uri>().map_err(|_| "invalid origin")?;
                    if !matches!(uri.scheme_str(), Some("http" | "https"))
                        || uri.host().is_none()
                        || uri.path() != "/"
                        || uri.query().is_some()
                        || v.contains('@')
                    {
                        return Err("expected an HTTP(S) origin without a path".into());
                    }
                    origin = Some(v.trim_end_matches('/').to_owned());
                }
                _ => return Err(format!("unknown start option: {key}")),
            }
        }
        if !(1..=32).contains(&workers) || !(10..=300000).contains(&millis) {
            return Err("expected 1-32 workers and 10-300000 ms timeout".into());
        }
        if burst.is_some() && rate == 0 {
            return Err("--burst needs --rate-limit".into());
        }
        if !serial.iter().all(|name| methods.contains(name)) {
            return Err("all --serialize methods must be in --allow".into());
        }
        Ok(Self {
            serial,
            cert,
            key: key_file,
            credentials,
            rate,
            burst: burst.unwrap_or(rate),
            root: root.unwrap_or_else(|| ".".into()),
            addr: SocketAddr::new(host, port),
            workers,
            methods,
            limit: Duration::from_millis(millis),
            origin,
        })
    }
}
type App = Arc<Context>;
struct Context {
    auth: access::Auth,
    limiter: access::Limiter,
    secure: bool,
    assets: Assets,
    pool: Option<Pool>,
    methods: HashSet<String>,
    serial: HashSet<String>,
    origin: Option<String>,
    sockets: Arc<Semaphore>,
    shutdown: watch::Receiver<bool>,
    limit: Duration,
}

pub fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|s| s == "--help" || s == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let opts = Options::parse(args)?;
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(opts.workers.min(4))
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(serve(opts))
}

async fn serve(opts: Options) -> Result<(), String> {
    let root = opts.root.canonicalize().map_err(|e| e.to_string())?;
    let cfg =
        parse_app_toml(&std::fs::read_to_string(root.join("app.toml")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let dist = root
        .join(if cfg.build.output.is_empty() {
            "dist"
        } else {
            &cfg.build.output
        })
        .canonicalize()
        .map_err(|e| format!("run zvelte build first: {e}"))?;
    let assets = Assets::load(&dist, &cfg)?;
    let tls = access::tls(opts.cert.as_deref(), opts.key.as_deref())?;
    let secure = tls.is_some();
    if assets.rpc
        && !opts.addr.ip().is_loopback()
        && (!secure || opts.credentials.is_none() || opts.rate == 0)
    {
        return Err("non-loopback RPC requires TLS, --auth-file and --rate-limit".into());
    }
    let auth = access::Auth::load(opts.credentials.as_deref())?;
    let listener = TcpListener::bind(opts.addr)
        .await
        .map_err(|e| format!("bind {}: {e}", opts.addr))?;
    let mut actors = JoinSet::new();
    let pool = if assets.rpc {
        if opts.methods.is_empty() {
            return Err("worker build requires --allow function1,function2".into());
        }
        let script = dist
            .join("worker.py")
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !script.starts_with(&dist) {
            return Err("worker outside production build".into());
        }
        let launch = Launch {
            root,
            script,
            python: cfg.python.executable,
            methods: opts.methods.clone(),
        };
        Some(Pool::start(launch, opts.workers, opts.limit, &mut actors).await?)
    } else {
        if !opts.methods.is_empty() {
            return Err("no RPC worker in this build".into());
        }
        None
    };
    let (shutdown, stop) = watch::channel(false);
    let sockets = Arc::new(Semaphore::new(256));
    let app = Arc::new(Context {
        auth,
        secure,
        limiter: access::Limiter::new(opts.rate, opts.burst),
        assets,
        pool,
        methods: opts.methods.into_iter().collect(),
        serial: opts.serial,
        sockets: sockets.clone(),
        origin: opts.origin,
        limit: opts.limit,
        shutdown: stop.clone(),
    });
    let router = Router::new()
        .route("/healthz", get(|| async { "ok\n" }))
        .route(
            "/readyz",
            get(|State(app): State<App>| async move {
                if app.pool.as_ref().is_none_or(Pool::ready) {
                    StatusCode::OK
                } else {
                    StatusCode::SERVICE_UNAVAILABLE
                }
            }),
        )
        .route("/api/session", post(session).delete(session))
        .route("/api/rpc", post(rpc::http))
        .route("/api/rpc/stream", post(rpc::http))
        .route("/api/ws", get(rpc::upgrade))
        .fallback(get(|State(app): State<App>, req: Request| async move {
            app.assets.serve(req.uri().path(), req.headers())
        }))
        .layer(middleware::from_fn_with_state(app.clone(), security))
        .with_state(app);
    let service = TowerToHyperService::new(router);
    let mut connections = JoinSet::new();
    let scheme = if secure { "https" } else { "http" };
    println!(
        "Zvelte production listening on {scheme}://{} ({} Python workers)",
        listener.local_addr().map_err(|e| e.to_string())?,
        actors.len()
    );
    let signal = shutdown_signal();
    tokio::pin!(signal);
    loop {
        tokio::select! {
            _=&mut signal=>break,
            Some(_)=connections.join_next(),if !connections.is_empty()=>{},
            result=listener.accept()=>{
                let Ok((socket,peer))=result else{
                    eprintln!("zvelte: accept failed, retrying");
                    sleep(Duration::from_millis(100)).await;
                    continue
                };
                let Ok(permit)=sockets.clone().try_acquire_owned() else{continue};
                let _=socket.set_nodelay(true);
                let svc=service.clone();
                let done=stop.clone();
                let tls=tls.clone();
                connections.spawn(async move {
                    let _permit=permit;
                    let svc=service_fn(move |mut request:hyper::Request<hyper::body::Incoming>| {
                        request.extensions_mut().insert(peer.ip().to_canonical());
                        svc.call(request)
                    });
                    if let Some(tls)=tls {
                        if let Ok(Ok(stream))=timeout(Duration::from_secs(5),tls.accept(socket)).await {
                            connection(stream,svc,done).await;
                        }
                    } else {
                        connection(socket,svc,done).await;
                    }
                });
            }
        }
    }
    drop(listener);
    let _ = shutdown.send(true);
    drop(service);
    let _ = timeout(Duration::from_secs(10), async {
        while connections.join_next().await.is_some() {}
        while actors.join_next().await.is_some() {}
    })
    .await;
    connections.shutdown().await;
    actors.shutdown().await;
    Ok(())
}

async fn connection<T, S>(socket: T, svc: S, mut done: watch::Receiver<bool>)
where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    S: Service<
            hyper::Request<hyper::body::Incoming>,
            Response = Response,
            Error = std::convert::Infallible,
        > + Send
        + 'static,
    S::Future: Send,
{
    let conn = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(10))
        .max_buf_size(32768)
        .serve_connection(TokioIo::new(socket), svc)
        .with_upgrades();
    tokio::pin!(conn);
    tokio::select! {
        _=&mut conn=>{},
        _=done.changed()=>{conn.as_mut().graceful_shutdown();let _=conn.await;},
        _=sleep(Duration::from_secs(600))=>{},
    }
}

async fn session(
    State(app): State<App>,
    Extension(user): Extension<access::Identity>,
    method: Method,
) -> Response {
    if !app.secure {
        return StatusCode::NOT_FOUND.into_response();
    }
    app.auth.session(&user, method == Method::DELETE)
}

async fn security(State(app): State<App>, mut req: Request, next: Next) -> Response {
    let api = req.uri().path().starts_with("/api/");
    if api {
        let Some(&ip) = req.extensions().get::<IpAddr>() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        if !app.limiter.admit(ip) {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                [
                    (RETRY_AFTER, "1"),
                    (CACHE_CONTROL, "no-store"),
                    (CONTENT_TYPE, "application/json"),
                ],
                r#"{"error":"Rate limit exceeded"}"#,
            )
                .into_response();
        }
    }
    if api && let Some(origin) = req.headers().get(ORIGIN) {
        let host = req.headers().get(HOST).and_then(|v| v.to_str().ok());
        let valid = origin.to_str().is_ok_and(|s| match &app.origin {
            Some(expected) => s == expected,
            None => host.is_some_and(|h| {
                s.strip_prefix(if app.secure { "https://" } else { "http://" }) == Some(h)
                    && (h.parse::<SocketAddr>().is_ok()
                        || h.parse::<IpAddr>().is_ok()
                        || h.split(':').next() == Some("localhost"))
            }),
        });
        if !valid || req.headers().get_all(ORIGIN).iter().count() != 1 {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    if api {
        let Some(identity) = app.auth.authenticate(req.headers(), app.secure) else {
            return (
                StatusCode::UNAUTHORIZED,
                [
                    (WWW_AUTHENTICATE, "Bearer"),
                    (CACHE_CONTROL, "no-store"),
                    (CONTENT_TYPE, "application/json"),
                ],
                r#"{"error":"Authentication required"}"#,
            )
                .into_response();
        };
        req.extensions_mut().insert(identity);
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    if api {
        h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("cannot install SIGTERM handler");
        tokio::select! {_=term.recv()=>{},_=tokio::signal::ctrl_c()=>{}}
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
