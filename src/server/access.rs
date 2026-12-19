//! Production API admission. Client identity always comes from the socket and
//! authenticated credentials, never from forwarded headers or RPC parameters.
use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header::*},
    response::{IntoResponse, Response},
};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    collections::HashMap,
    net::IpAddr,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
};

pub fn tls(cert: Option<&Path>, key: Option<&Path>) -> Result<Option<TlsAcceptor>, String> {
    let (cert, key) = match (cert, key) {
        (None, None) => return Ok(None),
        (Some(c), Some(k)) => (c, k),
        _ => return Err("provide both --tls-cert and --tls-key".into()),
    };
    let chain = CertificateDer::pem_file_iter(cert)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let key = PrivateKeyDer::from_pem_file(key).map_err(|e| e.to_string())?;
    let mut config = ServerConfig::builder_with_provider(Arc::new(
        tokio_rustls::rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| e.to_string())?
    .with_no_client_auth()
    .with_single_cert(chain, key)
    .map_err(|e| e.to_string())?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Some(TlsAcceptor::from(Arc::new(config))))
}

struct Bucket {
    tokens: f64,
    at: Instant,
}
pub struct Limiter {
    per_second: f64,
    capacity: f64,
    buckets: Mutex<HashMap<IpAddr, Bucket>>,
}
impl Limiter {
    pub fn new(rate: u32, burst: u32) -> Self {
        Self {
            per_second: rate as f64,
            capacity: burst as f64,
            buckets: Mutex::default(),
        }
    }
    pub fn admit(&self, ip: IpAddr) -> bool {
        if self.per_second == 0.0 {
            return true;
        }
        let mut map = self.buckets.lock().unwrap();
        let now = Instant::now();
        if map.len() >= 16384 && !map.contains_key(&ip) {
            // Reclaim only fully replenished buckets. Cap new-key work even
            // under churn by evicting at most one of a small sample.
            let old = map
                .iter()
                .take(32)
                .find(|(_, b)| self.replenished(b, now) >= self.capacity)
                .map(|(k, _)| *k);
            if let Some(k) = old {
                map.remove(&k);
            } else {
                return false;
            }
        }
        let b = map.entry(ip).or_insert(Bucket {
            tokens: self.capacity,
            at: now,
        });
        b.tokens = self.replenished(b, now);
        b.at = now;
        if b.tokens < 1.0 {
            return false;
        }
        b.tokens -= 1.0;
        true
    }
    fn replenished(&self, b: &Bucket, now: Instant) -> f64 {
        (b.tokens + now.duration_since(b.at).as_secs_f64() * self.per_second).min(self.capacity)
    }
}

const PREFIX: &str = "__Host-zvelte=";
const TTL: Duration = Duration::from_secs(3600);
#[derive(Clone)]
pub struct Identity {
    pub name: Option<Arc<str>>,
    session: Option<String>,
}
struct Session {
    name: Arc<str>,
    expires: Instant,
}
pub struct Auth {
    keys: Vec<(Arc<str>, String)>,
    sessions: Mutex<HashMap<String, Session>>,
}
impl Auth {
    pub fn load(path: Option<&Path>) -> Result<Self, String> {
        let mut keys: Vec<(Arc<str>, String)> = Vec::new();
        if let Some(path) = path {
            let text = std::fs::read_to_string(path).map_err(|e| format!("--auth-file: {e}"))?;
            for line in text.lines().filter(|s| !s.is_empty()) {
                let (name, key) = line
                    .split_once(':')
                    .ok_or("expected name:token in auth file")?;
                if !(1..=64).contains(&name.len())
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                    || !(32..=128).contains(&key.len())
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
                    || keys.len() >= 256
                    || keys.iter().any(|(_, k)| k == key)
                {
                    return Err("invalid or duplicate credential in --auth-file".into());
                }
                keys.push((Arc::from(name), key.to_owned()));
            }
            if keys.is_empty() {
                return Err("empty --auth-file".into());
            }
        }
        Ok(Self {
            keys,
            sessions: Mutex::default(),
        })
    }

    pub fn authenticate(&self, headers: &HeaderMap, secure: bool) -> Option<Identity> {
        if self.keys.is_empty() {
            return Some(Identity {
                name: None,
                session: None,
            });
        }
        if let Some(h) = headers.get(AUTHORIZATION) {
            if headers.get_all(AUTHORIZATION).iter().count() != 1 {
                return None;
            }
            let (scheme, value) = h.to_str().ok()?.split_once(' ')?;
            if !scheme.eq_ignore_ascii_case("Bearer") {
                return None;
            }
            let mut found = None;
            for (name, key) in &self.keys {
                if bool::from(key.as_bytes().ct_eq(value.as_bytes())) {
                    found = Some(name.clone());
                }
            }
            return Some(Identity {
                name: Some(found?),
                session: None,
            });
        }
        if !secure || !headers.contains_key(ORIGIN) {
            return None;
        }
        let id = headers
            .get(COOKIE)?
            .to_str()
            .ok()?
            .split(';')
            .find_map(|cookie| cookie.trim().strip_prefix(PREFIX))?;
        let sessions = self.sessions.lock().unwrap();
        let session = sessions.get(id)?;
        (session.expires > Instant::now()).then(|| Identity {
            name: Some(session.name.clone()),
            session: Some(id.into()),
        })
    }
    pub fn valid(&self, identity: &Identity) -> bool {
        identity.session.as_ref().is_none_or(|s| {
            self.sessions
                .lock()
                .unwrap()
                .get(s)
                .is_some_and(|v| v.expires > Instant::now())
        })
    }
    pub fn session(&self, identity: &Identity, logout: bool) -> Response {
        let Some(name) = &identity.name else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let mut sessions = self.sessions.lock().unwrap();
        let (id, age) = if logout {
            if let Some(s) = &identity.session {
                sessions.remove(s);
            }
            (String::new(), 0)
        } else {
            if identity.session.is_some() {
                return StatusCode::FORBIDDEN.into_response();
            }
            let now = Instant::now();
            sessions.retain(|_, s| s.expires > now);
            if sessions.len() >= 4096 {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let mut buf = [0; 32];
            if SystemRandom::new().fill(&mut buf).is_err() {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let id: String = buf.iter().map(|b| format!("{b:02x}")).collect();
            sessions.insert(
                id.clone(),
                Session {
                    name: name.clone(),
                    expires: now + TTL,
                },
            );
            (id, TTL.as_secs())
        };
        let value =
            format!("{PREFIX}{id}; Path=/; Max-Age={age}; Secure; HttpOnly; SameSite=Strict");
        (
            StatusCode::NO_CONTENT,
            [(SET_COOKIE, HeaderValue::from_str(&value).unwrap())],
        )
            .into_response()
    }
}
