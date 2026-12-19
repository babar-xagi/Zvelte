use crate::config::types::AppConfig;
use axum::{
    body::Bytes,
    http::{HeaderMap, StatusCode, header::*},
    response::{IntoResponse, Response},
};
use flate2::{Compression, write::GzEncoder};
use std::{collections::HashMap, fs, io::Write, path::Path};

struct Asset {
    raw: Bytes,
    gzip: Option<Bytes>,
    mime: &'static str,
    immutable: bool,
}

pub struct Assets {
    files: HashMap<String, Asset>,
    history: bool,
    pub rpc: bool,
}

impl Assets {
    pub fn load(root: &Path, cfg: &AppConfig) -> Result<Self, String> {
        let manifest = fs::read_to_string(root.join(".zvelte-build"))
            .map_err(|_| "missing production build, run zvelte build first")?;
        let lines: Vec<_> = manifest.lines().collect();
        let ["zvelte-v1", name, rpc, wasm, router, "true"] = lines.as_slice() else {
            return Err("invalid build or missing native library, run zvelte build".into());
        };
        let hashed = name
            .strip_prefix("app.")
            .and_then(|n| n.strip_suffix(".js"))
            .is_some_and(|h| h.len() == 8 && h.bytes().all(|c| c.is_ascii_hexdigit()));
        if !hashed && *name != "app.js" {
            return Err("unexpected bundle name".into());
        }
        let mut files = HashMap::new();
        let mut budget = 128 * 1024 * 1024usize;
        let mut add = |rel: &str, mime, immutable| -> Result<(), String> {
            let path = root
                .join(rel)
                .canonicalize()
                .map_err(|e| format!("{rel}: {e}"))?;
            if !path.starts_with(root) || !path.is_file() {
                return Err("invalid asset path".into());
            }
            let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
            if size > budget as u64 {
                return Err("static asset cache exceeds 128 MiB".into());
            }
            let raw = fs::read(&path).map_err(|e| e.to_string())?;
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&raw).map_err(|e| e.to_string())?;
            let compressed = encoder.finish().map_err(|e| e.to_string())?;
            let gzip = (compressed.len() < raw.len()).then(|| Bytes::from(compressed));
            budget = budget
                .checked_sub(raw.len() + gzip.as_ref().map_or(0, Bytes::len))
                .ok_or("static asset cache exceeds 128 MiB")?;
            files.insert(
                format!("/{rel}"),
                Asset {
                    raw: raw.into(),
                    gzip,
                    mime,
                    immutable,
                },
            );
            Ok(())
        };
        let html = "text/html; charset=utf-8";
        add("index.html", html, false)?;
        add(name, "text/javascript; charset=utf-8", hashed)?;
        if *wasm == "true" {
            add("app.wasm", "application/wasm", false)?
        }
        for route in &cfg.routing.prerender {
            let rel = route.trim().trim_matches('/');
            if rel.is_empty() {
                continue;
            }
            if rel.contains("..") || rel.contains('\\') || rel.contains(':') {
                return Err("invalid prerender route".into());
            }
            add(&format!("{rel}/index.html"), html, false)?;
        }
        Ok(Self {
            files,
            history: *router == "true" && cfg.routing.mode == "history",
            rpc: *rpc == "true",
        })
    }

    // No request path is ever resolved against the filesystem.
    pub fn serve(&self, path: &str, headers: &HeaderMap) -> Response {
        let path = path.trim_end_matches('/');
        let asset = self.files.get(path).or_else(|| {
            if path.contains('.')
                || path.contains('%')
                || path.contains('\\')
                || path.starts_with("/__")
                || path == "/api"
                || path.starts_with("/api/")
            {
                return None;
            }
            self.files.get(&format!("{path}/index.html")).or_else(|| {
                if self.history {
                    self.files.get("/index.html")
                } else {
                    None
                }
            })
        });
        let Some(asset) = asset else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let gzip = asset.gzip.as_ref().filter(|_| accepts_gzip(headers));
        let mut response = gzip.unwrap_or(&asset.raw).clone().into_response();
        let h = response.headers_mut();
        h.insert(CONTENT_TYPE, asset.mime.parse().unwrap());
        h.insert(VARY, "Accept-Encoding".parse().unwrap());
        h.insert(
            CACHE_CONTROL,
            if asset.immutable {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            }
            .parse()
            .unwrap(),
        );
        if gzip.is_some() {
            h.insert(CONTENT_ENCODING, "gzip".parse().unwrap());
        }
        response
    }
}

fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(ACCEPT_ENCODING)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split(','))
        .any(|v| {
            let mut parts = v.split(';');
            parts.next().unwrap().trim().eq_ignore_ascii_case("gzip")
                && parts.all(|p| {
                    p.trim()
                        .strip_prefix("q=")
                        .and_then(|v| v.parse::<f32>().ok())
                        .is_some_and(|q| q > 0. && q <= 1.)
                })
        })
}
