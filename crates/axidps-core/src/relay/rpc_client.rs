//! Healing stats client: one background thread holds the gRPC stream to the arcdps healing
//! stats server (see [`super::evtc_rpc`]) and hands forwarded events to core's loop over a
//! channel, so core never blocks on the network.
//!
//! It is connected while core wants it: sharing on, in a squad or party, and the POV's account
//! and instance id known. It registers (`RegisterSelf`), then sends `SetSelfId` when the
//! instance id changes (a map change). It sends nothing else: addon users list their squad as
//! peers, and the server forwards their heals to every peer registered with the instance id
//! they listed. A lost stream is retried after 1 s, doubling to 30 s.
//!
//! The server keeps one connection per account. If our account is already registered (the
//! player runs the addon too), the server refuses us or later drops one of the two; then this
//! client stays away for [`CLASH_WAIT`] so the two don't take turns pushing each other off.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bytes::Bytes;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::sync::watch;

use super::evtc_rpc::{self, Deframer, Forwarded};
pub use super::sharing::Link;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// HTTP/2 ping this often; a ping unanswered for [`PING_DEAD`] ends the connection.
const PING_EVERY: Duration = Duration::from_secs(30);
const PING_DEAD: Duration = Duration::from_secs(15);
/// How long to stay away after the server says our account is connected elsewhere.
pub const CLASH_WAIT: Duration = Duration::from_secs(30 * 60);
const USER_AGENT: &str = concat!("axidps-core/", env!("CARGO_PKG_VERSION"));

/// Who we are on the server: the POV's account (`:Name.1234`) and instance id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfId {
    pub account: String,
    pub id: u16,
}

const LINK_IDLE: u8 = 0;
const LINK_RECONNECTING: u8 = 1;
const LINK_CONNECTED: u8 = 2;

/// Handle to the healing stats thread. Dropping it stops the thread.
pub struct HealingStats {
    want: watch::Sender<Option<SelfId>>,
    rx: mpsc::Receiver<Forwarded>,
    link: Arc<AtomicU8>,
}

impl HealingStats {
    /// Starts the thread for `url` (`https://host[:port]`, or `http://host:port` for tests).
    pub fn start(url: String) -> HealingStats {
        Self::start_with(url, CLASH_WAIT)
    }

    pub fn start_with(url: String, clash_wait: Duration) -> HealingStats {
        let (want, want_rx) = watch::channel(None);
        let (out, rx) = mpsc::channel();
        let link = Arc::new(AtomicU8::new(LINK_IDLE));
        let state = Arc::clone(&link);
        // Without a thread (or a runtime) it simply stays silent.
        let _ = thread::Builder::new()
            .name("healing-stats".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    eprintln!("healing stats: no runtime");
                    return;
                };
                rt.block_on(run(url, clash_wait, want_rx, out, state));
            });
        HealingStats { want, rx, link }
    }

    /// Connect as `who`, or disconnect (`None`). Only a change does anything.
    pub fn set(&self, who: Option<SelfId>) {
        self.want.send_if_modified(|w| {
            if *w == who {
                return false;
            }
            *w = who;
            true
        });
    }

    pub fn link(&self) -> Link {
        match self.link.load(Ordering::Relaxed) {
            LINK_CONNECTED => Link::Connected,
            LINK_RECONNECTING => Link::Reconnecting,
            _ => Link::Idle,
        }
    }

    /// Events forwarded since the last call. Never blocks.
    pub fn try_recv(&self) -> Vec<Forwarded> {
        self.rx.try_iter().collect()
    }
}

/// How a session ended.
enum End {
    /// Core no longer wants this connection (or wants another account): reconnect at once if
    /// it wants one.
    Unwanted,
    /// The handle was dropped.
    Stop,
}

enum Fail {
    /// Our account is connected from somewhere else.
    Clash(String),
    Other(String),
}

impl From<h2::Error> for Fail {
    fn from(e: h2::Error) -> Self {
        Fail::Other(e.to_string())
    }
}

async fn run(
    url: String,
    clash_wait: Duration,
    mut want: watch::Receiver<Option<SelfId>>,
    out: mpsc::Sender<Forwarded>,
    link: Arc<AtomicU8>,
) {
    let mut backoff = BACKOFF_MIN;
    loop {
        link.store(LINK_IDLE, Ordering::Relaxed);
        if want.wait_for(Option::is_some).await.is_err() {
            return;
        }
        link.store(LINK_RECONNECTING, Ordering::Relaxed);
        let started = tokio::time::Instant::now();
        let result = session(&url, &mut want, &out, &link).await;
        // A connection that lasted was fine: a drop after it starts the backoff over.
        if started.elapsed() > BACKOFF_MAX * 2 {
            backoff = BACKOFF_MIN;
        }
        let wait = match result {
            Ok(End::Stop) => return,
            Ok(End::Unwanted) => {
                backoff = BACKOFF_MIN;
                continue;
            }
            Err(Fail::Clash(m)) => {
                eprintln!(
                    "healing stats: {m}; this account is connected elsewhere, retrying in {} min",
                    clash_wait.as_secs() / 60
                );
                backoff = BACKOFF_MIN;
                clash_wait
            }
            Err(Fail::Other(m)) => {
                eprintln!(
                    "healing stats: {m}; retrying in {} s",
                    backoff.as_secs()
                );
                let w = backoff;
                backoff = (backoff * 2).min(BACKOFF_MAX);
                w
            }
        };
        link.store(LINK_RECONNECTING, Ordering::Relaxed);
        // Wait it out, but stop at once when dropped; a wait with nothing wanted ends early.
        let sleep = tokio::time::sleep(wait);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep => break,
                r = want.changed() => {
                    if r.is_err() {
                        return;
                    }
                    if want.borrow().is_none() {
                        break;
                    }
                }
            }
        }
    }
}

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

async fn connect(url: &http::Uri) -> Result<Box<dyn Io>, Fail> {
    let tls = match url.scheme_str() {
        Some("https") => true,
        Some("http") => false,
        _ => return Err(Fail::Other("url must start with https:// or http://".into())),
    };
    let host = url
        .host()
        .ok_or_else(|| Fail::Other("url has no host".into()))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let port = url.port_u16().unwrap_or(if tls { 443 } else { 80 });
    let tcp = TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| Fail::Other(format!("connect: {e}")))?;
    let _ = tcp.set_nodelay(true);
    if !tls {
        return Ok(Box::new(tcp));
    }
    let roots = tokio_rustls::rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let mut cfg = tokio_rustls::rustls::ClientConfig::builder_with_provider(Arc::new(
        tokio_rustls::rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| Fail::Other(e.to_string()))?
    .with_root_certificates(roots)
    .with_no_client_auth();
    cfg.alpn_protocols = vec![b"h2".to_vec()];
    let name = tokio_rustls::rustls::pki_types::ServerName::try_from(host)
        .map_err(|e| Fail::Other(e.to_string()))?;
    let s = tokio_rustls::TlsConnector::from(Arc::new(cfg))
        .connect(name, tcp)
        .await
        .map_err(|e| Fail::Other(format!("tls: {e}")))?;
    Ok(Box::new(s))
}

/// The gRPC status in response headers or trailers, as an error (`None`: no status, or OK).
fn status(h: &http::HeaderMap) -> Option<Fail> {
    let code = h.get("grpc-status")?.to_str().ok()?.trim().to_owned();
    if code == "0" {
        return None;
    }
    let msg = h
        .get("grpc-message")
        .and_then(|m| m.to_str().ok())
        .unwrap_or("")
        .to_owned();
    // The server's words when an account is already connected, or replaced by a newer one.
    if msg.contains("collision") || msg.contains("superseded") {
        return Some(Fail::Clash(msg));
    }
    Some(Fail::Other(format!("server ended the stream: status {code} {msg}")))
}

async fn session(
    url: &str,
    want: &mut watch::Receiver<Option<SelfId>>,
    out: &mpsc::Sender<Forwarded>,
    link: &AtomicU8,
) -> Result<End, Fail> {
    let uri: http::Uri = url
        .parse()
        .map_err(|e| Fail::Other(format!("bad url: {e}")))?;
    let Some(me) = want.borrow_and_update().clone() else {
        return Ok(End::Unwanted);
    };
    let io = tokio::time::timeout(CONNECT_TIMEOUT, connect(&uri))
        .await
        .map_err(|_| Fail::Other("connect timed out".into()))??;
    let (client, mut conn) = tokio::time::timeout(CONNECT_TIMEOUT, h2::client::handshake(io))
        .await
        .map_err(|_| Fail::Other("handshake timed out".into()))??;
    let mut pinger = conn.ping_pong();
    let driver = tokio::spawn(conn);
    let result = stream(&uri, client, &mut pinger, me, want, out, link).await;
    driver.abort();
    result
}

async fn stream(
    uri: &http::Uri,
    client: h2::client::SendRequest<Bytes>,
    pinger: &mut Option<h2::PingPong>,
    mut me: SelfId,
    want: &mut watch::Receiver<Option<SelfId>>,
    out: &mpsc::Sender<Forwarded>,
    link: &AtomicU8,
) -> Result<End, Fail> {
    let mut client = client.ready().await?;
    let authority = uri
        .authority()
        .map(|a| a.as_str())
        .unwrap_or_default()
        .to_owned();
    let req = http::Request::post(format!(
        "{}://{authority}{}",
        uri.scheme_str().unwrap_or("https"),
        evtc_rpc::PATH
    ))
    .header("content-type", "application/grpc")
    .header("te", "trailers")
    .header("user-agent", USER_AGENT)
    .body(())
    .map_err(|e| Fail::Other(e.to_string()))?;
    let (response, mut send) = client.send_request(req, false)?;
    let send_blob = |send: &mut h2::SendStream<Bytes>, blob: Vec<u8>| {
        send.send_data(
            Bytes::from(evtc_rpc::frame(&evtc_rpc::message(&blob))),
            false,
        )
    };
    let register = evtc_rpc::register_self(me.id, &me.account)
        .ok_or_else(|| Fail::Other("account name too long".into()))?;
    send_blob(&mut send, register)?;
    link.store(LINK_CONNECTED, Ordering::Relaxed);
    eprintln!("healing stats: connected");

    // Headers come when the server first writes, which may be much later.
    tokio::pin!(response);
    let mut body: Option<h2::RecvStream> = None;
    let mut frames = Deframer::default();
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            r = &mut response, if body.is_none() => {
                let (parts, b) = r?.into_parts();
                if parts.status != http::StatusCode::OK {
                    return Err(Fail::Other(format!("http status {}", parts.status)));
                }
                if let Some(f) = status(&parts.headers) {
                    return Err(f);
                }
                body = Some(b);
            }
            d = async { body.as_mut().unwrap().data().await }, if body.is_some() => {
                let Some(d) = d else {
                    let trailers = body.as_mut().unwrap().trailers().await?;
                    return Err(trailers
                        .as_ref()
                        .and_then(status)
                        .unwrap_or_else(|| Fail::Other("server ended the stream".into())));
                };
                let d = d?;
                let _ = body.as_mut().unwrap().flow_control().release_capacity(d.len());
                frames.push(&d);
                while let Some(m) = frames.next_frame() {
                    let m = m.map_err(Fail::Other)?;
                    if let Some(f) = evtc_rpc::parse_message(&m).and_then(evtc_rpc::parse_blob)
                        && out.send(f).is_err()
                    {
                        return Ok(End::Stop);
                    }
                }
            }
            r = want.changed() => {
                if r.is_err() {
                    return Ok(End::Stop);
                }
                let w = want.borrow_and_update().clone();
                match w {
                    Some(w) if w.account == me.account => {
                        if w.id != me.id {
                            send_blob(&mut send, evtc_rpc::set_self_id(w.id))?;
                        }
                        me = w;
                    }
                    _ => return Ok(End::Unwanted),
                }
            }
            _ = ping.tick() => {
                if let Some(p) = pinger.as_mut() {
                    tokio::time::timeout(PING_DEAD, p.ping(h2::Ping::opaque()))
                        .await
                        .map_err(|_| Fail::Other("no answer to ping".into()))??;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relay::evtc_rpc::CbtEvent;
    use std::time::Instant;
    use tokio::net::TcpListener;

    /// A fake server: reads blobs from each stream, answers through `script`.
    struct Fake {
        port: u16,
        got: mpsc::Receiver<Vec<u8>>,
    }

    /// What the fake server does after the client's first blob.
    #[derive(Clone)]
    enum Script {
        /// Forward one heal event from sender 10, then keep the stream open.
        Forward,
        /// End the stream with this grpc-message.
        Refuse(&'static str),
    }

    fn forwarded_blob() -> Vec<u8> {
        let ev = CbtEvent {
            time: 77,
            value: 500,
            src_instid: 10,
            dst_instid: 11,
            ..Default::default()
        };
        let mut b = vec![1, 0, 0, 0, 5, 0, 0, 0];
        b.extend_from_slice(&ev.to_bytes());
        b.extend_from_slice(&10u16.to_le_bytes());
        b
    }

    fn fake(script: Script) -> Fake {
        let (tx, got) = mpsc::channel();
        let (ptx, prx) = mpsc::channel();
        thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
                ptx.send(l.local_addr().unwrap().port()).unwrap();
                loop {
                    let (s, _) = l.accept().await.unwrap();
                    let tx = tx.clone();
                    let script = script.clone();
                    tokio::spawn(async move {
                        let mut conn = h2::server::handshake(s).await.unwrap();
                        while let Some(Ok((req, mut respond))) = conn.accept().await {
                            assert_eq!(req.uri().path(), evtc_rpc::PATH);
                            let tx = tx.clone();
                            let script = script.clone();
                            tokio::spawn(async move {
                                let mut body = req.into_body();
                                let mut frames = Deframer::default();
                                let mut answered = false;
                                let mut keep = None;
                                while let Some(Ok(d)) = body.data().await {
                                    let _ = body.flow_control().release_capacity(d.len());
                                    frames.push(&d);
                                    while let Some(Ok(m)) = frames.next_frame() {
                                        let blob = evtc_rpc::parse_message(&m).unwrap().to_vec();
                                        let _ = tx.send(blob);
                                        if answered {
                                            continue;
                                        }
                                        answered = true;
                                        let resp = http::Response::builder()
                                            .status(200)
                                            .header("content-type", "application/grpc");
                                        match &script {
                                            Script::Forward => {
                                                let mut s = respond
                                                    .send_response(resp.body(()).unwrap(), false)
                                                    .unwrap();
                                                let f = evtc_rpc::frame(&evtc_rpc::message(
                                                    &forwarded_blob(),
                                                ));
                                                s.send_data(Bytes::from(f), false).unwrap();
                                                keep = Some(s);
                                            }
                                            Script::Refuse(msg) => {
                                                let resp = resp
                                                    .header("grpc-status", "3")
                                                    .header("grpc-message", *msg);
                                                respond
                                                    .send_response(resp.body(()).unwrap(), true)
                                                    .unwrap();
                                            }
                                        }
                                    }
                                }
                                drop(keep);
                            });
                        }
                    });
                }
            });
        });
        Fake {
            port: prx.recv().unwrap(),
            got,
        }
    }

    fn me(id: u16) -> Option<SelfId> {
        Some(SelfId {
            account: ":Me.1234".into(),
            id,
        })
    }

    fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> T {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = f() {
                return v;
            }
            assert!(Instant::now() < until, "timed out");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn registers_and_receives_forwarded_heals() {
        let s = fake(Script::Forward);
        let c = HealingStats::start(format!("http://127.0.0.1:{}", s.port));
        // Not wanted: nothing happens.
        thread::sleep(Duration::from_millis(100));
        assert!(s.got.try_recv().is_err());
        assert_eq!(c.link(), Link::Idle);

        c.set(me(42));
        let first = s.got.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(first, evtc_rpc::register_self(42, ":Me.1234").unwrap());
        let got = wait_for(|| c.try_recv().pop());
        assert_eq!(got.sender, 10);
        assert_eq!(got.ev.value, 500);
        assert_eq!(c.link(), Link::Connected);

        // A map change: the new instance id, on the same stream.
        c.set(me(43));
        let next = s.got.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(next, evtc_rpc::set_self_id(43));

        // Not wanted any more: idle.
        c.set(None);
        wait_for(|| (c.link() == Link::Idle).then_some(()));
    }

    #[test]
    fn a_clash_waits_before_retrying() {
        let s = fake(Script::Refuse("account name collision"));
        let c = HealingStats::start_with(
            format!("http://127.0.0.1:{}", s.port),
            Duration::from_secs(60),
        );
        c.set(me(42));
        s.got.recv_timeout(Duration::from_secs(5)).unwrap();
        // An ordinary failure would retry after 1 s; a clash waits much longer.
        assert!(s.got.recv_timeout(Duration::from_millis(1500)).is_err());
        assert_eq!(c.link(), Link::Reconnecting);
    }

    #[test]
    fn other_failures_retry_soon() {
        let s = fake(Script::Refuse("incorrect version"));
        let c = HealingStats::start(format!("http://127.0.0.1:{}", s.port));
        c.set(me(42));
        s.got.recv_timeout(Duration::from_secs(5)).unwrap();
        s.got.recv_timeout(Duration::from_secs(3)).unwrap();
    }
}
