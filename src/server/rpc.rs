use super::{
    App,
    access::Identity,
    pool::{Failure, Replies},
};
use axum::{
    Extension,
    body::to_bytes,
    extract::{
        Request, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response, Sse, sse::Event},
};
use serde::Deserialize;
use serde_json::{Value, value::RawValue};
use std::{convert::Infallible, time::Duration};
use tokio::time::timeout;
use tokio_stream::{StreamExt, wrappers::ReceiverStream};

const MAX_REQUEST: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call<'a> {
    method: String,
    #[serde(borrow)]
    params: Option<&'a RawValue>,
    #[serde(default)]
    stream: bool,
    id: Option<Value>,
}
impl Call<'_> {
    async fn submit(&self, app: &App, stream: bool, user: &Identity) -> Result<Replies, Failure> {
        let pool = app.pool.as_ref().ok_or(Failure::Unknown)?;
        if !app.methods.contains(&self.method) {
            return Err(Failure::Unknown);
        }
        // Preserve arbitrary integer precision. RawValue has already checked the JSON
        // grammar. Only whitespace outside string literals can contain a literal LF.
        let params = self.params.map_or("[]", RawValue::get);
        let principal = user.name.as_deref().unwrap_or("");
        let mut line = format!(
            "{{\"method\":\"{}\",\"params\":{},\"stream\":{},\"principal\":\"{principal}\"}}",
            self.method, params, stream
        )
        .into_bytes();
        for ch in &mut line {
            if *ch == b'\n' || *ch == b'\r' {
                *ch = b' '
            }
        }
        line.push(b'\n');
        pool.submit(line, stream, app.serial.contains(&self.method))
            .await
    }
}

impl Failure {
    fn json(self) -> &'static str {
        match self {
            Self::Busy => r#"{"error":"Server busy"}"#,
            Self::Timeout => r#"{"error":"RPC timeout"}"#,
            Self::Worker => r#"{"error":"Worker unavailable"}"#,
            Self::Invalid => r#"{"error":"Invalid RPC request"}"#,
            Self::Unknown => r#"{"error":"Unknown method"}"#,
        }
    }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let code = match self {
            Self::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Self::Timeout => StatusCode::GATEWAY_TIMEOUT,
            Self::Worker => StatusCode::BAD_GATEWAY,
            Self::Invalid => StatusCode::BAD_REQUEST,
            Self::Unknown => StatusCode::NOT_FOUND,
        };
        (code, [(CONTENT_TYPE, "application/json")], self.json()).into_response()
    }
}

pub async fn http(
    State(app): State<App>,
    Extension(user): Extension<Identity>,
    req: Request,
) -> Result<Response, Failure> {
    let stream = req.uri().path() == "/api/rpc/stream";
    if !req
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("application/json"))
    {
        return Ok((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            [(CONTENT_TYPE, "application/json")],
            r#"{"error":"Expected application/json"}"#,
        )
            .into_response());
    }
    let body = match timeout(
        Duration::from_secs(5),
        to_bytes(req.into_body(), MAX_REQUEST),
    )
    .await
    {
        Err(_) => return Ok(StatusCode::REQUEST_TIMEOUT.into_response()),
        Ok(Err(_)) => return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response()),
        Ok(Ok(b)) => b,
    };
    let call: Call = serde_json::from_slice(&body).map_err(|_| Failure::Invalid)?;
    if call.stream && !stream {
        return Err(Failure::Invalid);
    }
    let mut rx = call.submit(&app, stream, &user).await?;
    if stream {
        let events = ReceiverStream::new(rx).map(|result| {
            let line = result.unwrap_or_else(|e| e.json().to_owned());
            Ok::<_, Infallible>(Event::default().data(line))
        });
        return Ok(Sse::new(events).into_response());
    }
    let line = timeout(app.limit, rx.recv())
        .await
        .map_err(|_| Failure::Timeout)?
        .ok_or(Failure::Worker)??;
    let status = if line.starts_with("{\"error\":") {
        StatusCode::INTERNAL_SERVER_ERROR
    } else {
        StatusCode::OK
    };
    Ok((status, [(CONTENT_TYPE, "application/json")], line).into_response())
}

pub async fn upgrade(
    State(app): State<App>,
    Extension(user): Extension<Identity>,
    Extension(ip): Extension<std::net::IpAddr>,
    ws: WebSocketUpgrade,
) -> Result<Response, Failure> {
    if app.pool.is_none() {
        return Err(Failure::Unknown);
    }
    let permit = app
        .sockets
        .clone()
        .try_acquire_owned()
        .map_err(|_| Failure::Busy)?;
    Ok(ws
        .max_message_size(MAX_REQUEST)
        .max_frame_size(MAX_REQUEST)
        .on_upgrade(move |socket| async move {
            let _permit = permit;
            let mut shutdown = app.shutdown.clone();
            tokio::select! {_=session(socket,app,user,ip)=>{},_=shutdown.changed()=>{}}
        }))
}

async fn session(mut socket: WebSocket, app: App, user: Identity, ip: std::net::IpAddr) {
    while let Ok(Some(Ok(frame))) = timeout(Duration::from_secs(60), socket.recv()).await {
        let text = match frame {
            Message::Text(t) => t,
            Message::Ping(_) | Message::Pong(_) => continue,
            _ => break,
        };
        if !app.auth.valid(&user) || !app.limiter.admit(ip) {
            break;
        }
        let Ok(call) = serde_json::from_str::<Call>(&text) else {
            break;
        };
        let Some(id @ (Value::Number(_) | Value::String(_))) = call.id.as_ref() else {
            break;
        };
        let id = id.to_string();
        if id.len() > 256 {
            break;
        }
        let send = async {
            match call.submit(&app, call.stream, &user).await {
                Err(e) => reply(&mut socket, e.json(), &id).await?,
                Ok(mut rx) => {
                    while let Some(frame) = rx.recv().await {
                        let s = frame.unwrap_or_else(|e| e.json().to_owned());
                        reply(&mut socket, &s, &id).await?;
                    }
                }
            }
            Ok::<_, axum::Error>(())
        };
        if !matches!(
            timeout(app.limit + Duration::from_secs(1), send).await,
            Ok(Ok(()))
        ) {
            break;
        }
    }
    let _ = socket.send(Message::Close(None)).await;
}

// The server constructs the object envelope. Both fields are validated JSON.
async fn reply(socket: &mut WebSocket, line: &str, id: &str) -> Result<(), axum::Error> {
    let msg = format!("{{\"id\":{id},{}", &line[1..]);
    socket.send(Message::Text(msg.into())).await
}
