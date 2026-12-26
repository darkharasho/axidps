//! Healing stats client: one background thread holds the gRPC stream to the arcdps healing
//! stats server (see [`super::evtc_rpc`]) and hands forwarded events to core's loop over a
//! channel, so core never blocks on the network.
//!
//! It is connected while core wants it: sharing on, in a squad or party, and the POV's account
//! and instance id known. It registers (`RegisterSelf`), then sends `SetSelfId` when the
//! instance id changes (a map change). Addon users list their squad as peers, and the server
//! forwards their heals to every peer registered with the instance id they listed. In turn this
//! client lists core's peers (`AddPeer`/`RemovePeer`) and sends core's events (`CombatEvent`),
//! so the server forwards ours to them. A lost stream is retried after 1 s, doubling to 30 s.
//!
//! The server keeps one connection per account. If our account is already registered (the
//! player runs the addon too), the server refuses us or later drops one of the two; then this
//! client stays away for [`CLASH_WAIT`] so the two don't take turns pushing each other off.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bytes::Bytes;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::sync::watch;

use super::evtc_rpc::{self, CbtEvent, Deframer, Forwarded};
pub use super::sharing::Link;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// Budget for small-DATA-frame overhead; see [`session`].
const DATA_FRAME_BUDGET: usize = 1 << 20;
/// How long to stay away after the server says our account is connected elsewhere.
pub const CLASH_WAIT: Duration = Duration::from_secs(30 * 60);

/// How the connection is watched. A stalled connection loses every heal sent while it lasts
/// (the server keeps nothing for us), so it must be noticed quickly. One night a player's
/// connection stalled about once a minute; with a 30 s ping and 15 s grace it was dead most of
/// the time and only a few percent of addon users' heals arrived (2026-12-20).
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// HTTP/2 ping this often while heals are coming in. The server (gRPC defaults) counts a
    /// ping as abuse only when it has sent nothing since the last one, so pinging this fast
    /// is allowed exactly while it sends.
    pub busy_ping: Duration,
    /// Ping this often when nothing came since the last ping: slow, to stay under the server's
    /// limit for pings without data.
    pub idle_ping: Duration,
    /// A ping unanswered this long ends the connection.
    pub dead: Duration,
    /// How long to stay away after the server says our account is connected elsewhere.
    pub clash_wait: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            busy_ping: Duration::from_secs(5),
            idle_ping: Duration::from_secs(30),
            dead: Duration::from_secs(5),
            clash_wait: CLASH_WAIT,
        }
    }
}
/// Events waiting to be sent; more are dropped (only while the stream is stuck or down).
const OUT_QUEUE: usize = 1024;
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

/// Peers to list, by account: their instance ids.
pub type Peers = BTreeMap<String, u16>;

/// Handle to the healing stats thread. Dropping it stops the thread.
pub struct HealingStats {
    want: watch::Sender<Option<SelfId>>,
    peers: watch::Sender<Peers>,
    events: tokio::sync::mpsc::Sender<CbtEvent>,
    rx: mpsc::Receiver<Forwarded>,
    link: Arc<AtomicU8>,
    sessions: Arc<AtomicU64>,
}

/// The thread's ends of the handle's channels.
struct Ends {
    want: watch::Receiver<Option<SelfId>>,
    peers: watch::Receiver<Peers>,
    events: tokio::sync::mpsc::Receiver<CbtEvent>,
    out: mpsc::Sender<Forwarded>,
    link: Arc<AtomicU8>,
    sessions: Arc<AtomicU64>,
    timing: Timing,
}

impl HealingStats {
    /// Starts the thread for `url` (`https://host[:port]`, or `http://host:port` for tests).
    pub fn start(url: String) -> HealingStats {
        Self::start_with(url, Timing::default())
    }

    pub fn start_with(url: String, timing: Timing) -> HealingStats {
        let (want, want_rx) = watch::channel(None);
        let (peers, peers_rx) = watch::channel(Peers::new());
        let (events, events_rx) = tokio::sync::mpsc::channel(OUT_QUEUE);
        let (out, rx) = mpsc::channel();
        let link = Arc::new(AtomicU8::new(LINK_IDLE));
        let sessions = Arc::new(AtomicU64::new(0));
        let ends = Ends {
            want: want_rx,
            peers: peers_rx,
            events: events_rx,
            out,
            link: Arc::clone(&link),
            sessions: Arc::clone(&sessions),
            timing,
        };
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
                rt.block_on(run(url, ends));
            });
        HealingStats {
            want,
            peers,
            events,
            rx,
            link,
            sessions,
        }
    }

    /// The peers to list: the server forwards our events to them. Only a change does anything.
    pub fn set_peers(&self, peers: Peers) {
        self.peers.send_if_modified(|p| {
            if *p == peers {
                return false;
            }
            *p = peers;
            true
        });
    }

    /// Send one of our events, if connected; never blocks. Events from before a (re)connect are
    /// not sent.
    pub fn send(&self, ev: CbtEvent) {
        let _ = self.events.try_send(ev);
    }

    /// How many times it has registered: a change means a new stream, whose peers have not seen
    /// our earlier events.
    pub fn sessions(&self) -> u64 {
        self.sessions.load(Ordering::Relaxed)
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

async fn run(url: String, mut ends: Ends) {
    let link = Arc::clone(&ends.link);
    let clash_wait = ends.timing.clash_wait;
    let mut backoff = BACKOFF_MIN;
    loop {
        link.store(LINK_IDLE, Ordering::Relaxed);
        if ends.want.wait_for(Option::is_some).await.is_err() {
            return;
        }
        link.store(LINK_RECONNECTING, Ordering::Relaxed);
        let started = tokio::time::Instant::now();
        let result = session(&url, &mut ends).await;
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
                r = ends.want.changed() => {
                    if r.is_err() {
                        return;
                    }
                    if ends.want.borrow().is_none() {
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

async fn session(url: &str, ends: &mut Ends) -> Result<End, Fail> {
    let uri: http::Uri = url
        .parse()
        .map_err(|e| Fail::Other(format!("bad url: {e}")))?;
    let Some(me) = ends.want.borrow_and_update().clone() else {
        return Ok(End::Unwanted);
    };
    let io = tokio::time::timeout(CONNECT_TIMEOUT, connect(&uri))
        .await
        .map_err(|_| Fail::Other("connect timed out".into()))??;
    // Each forwarded event is its own small DATA frame. h2's default budget for those
    // (about 32 KB of framing overhead) is spent by a few hundred heals in a busy fight,
    // and h2 then closes the connection itself with `too_many_data_frames`. Flow control
    // already caps what can be buffered (a 64 KB window of ~80-byte frames costs well under
    // 1 MB), so this budget never trips for real traffic.
    let handshake = h2::client::Builder::new()
        .data_frame_budget(DATA_FRAME_BUDGET)
        .handshake(io);
    let (client, mut conn) = tokio::time::timeout(CONNECT_TIMEOUT, handshake)
        .await
        .map_err(|_| Fail::Other("handshake timed out".into()))??;
    let mut pinger = conn.ping_pong();
    let driver = tokio::spawn(conn);
    let result = stream(&uri, client, &mut pinger, me, ends).await;
    driver.abort();
    result
}

async fn stream(
    uri: &http::Uri,
    client: h2::client::SendRequest<Bytes>,
    pinger: &mut Option<h2::PingPong>,
    mut me: SelfId,
    ends: &mut Ends,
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
    let register = evtc_rpc::register_self(me.id, &me.account)
        .ok_or_else(|| Fail::Other("account name too long".into()))?;
    send_blob(&mut send, register)?;
    // Events queued while there was no stream are stale.
    while ends.events.try_recv().is_ok() {}
    let mut listed = list_peers(&mut send, &Peers::new(), &mut ends.peers)?;
    ends.link.store(LINK_CONNECTED, Ordering::Relaxed);
    ends.sessions.fetch_add(1, Ordering::Relaxed);
    eprintln!("healing stats: connected");

    // Headers come when the server first writes, which may be much later.
    tokio::pin!(response);
    let mut body: Option<h2::RecvStream> = None;
    let mut frames = Deframer::default();
    let timing = ends.timing;
    // Pings: one at a time, read alongside everything else so a slow answer never holds up
    // the heals behind it. `got_data`: something came since the last ping went out.
    let mut got_data = false;
    let mut last_ping = tokio::time::Instant::now();
    let mut waiting: Option<tokio::time::Instant> = None;
    loop {
        let next_ping = last_ping
            + if got_data {
                timing.busy_ping
            } else {
                timing.idle_ping
            };
        tokio::select! {
            () = tokio::time::sleep_until(next_ping), if waiting.is_none() && pinger.is_some() => {
                if let Some(p) = pinger.as_mut() {
                    p.send_ping(h2::Ping::opaque())?;
                }
                let now = tokio::time::Instant::now();
                last_ping = now;
                got_data = false;
                waiting = Some(now + timing.dead);
            }
            pong = std::future::poll_fn(|cx| match pinger.as_mut() {
                Some(p) => p.poll_pong(cx),
                None => std::task::Poll::Pending,
            }), if waiting.is_some() => {
                pong?;
                waiting = None;
            }
            () = tokio::time::sleep_until(waiting.unwrap_or(next_ping)), if waiting.is_some() => {
                return Err(Fail::Other("no answer to ping".into()));
            }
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
                got_data = true;
                let _ = body.as_mut().unwrap().flow_control().release_capacity(d.len());
                frames.push(&d);
                while let Some(m) = frames.next_frame() {
                    let m = m.map_err(Fail::Other)?;
                    if let Some(f) = evtc_rpc::parse_message(&m).and_then(evtc_rpc::parse_blob)
                        && ends.out.send(f).is_err()
                    {
                        return Ok(End::Stop);
                    }
                }
            }
            r = ends.peers.changed() => {
                if r.is_err() {
                    return Ok(End::Stop);
                }
                listed = list_peers(&mut send, &listed, &mut ends.peers)?;
            }
            ev = ends.events.recv() => {
                let Some(ev) = ev else {
                    return Ok(End::Stop);
                };
                // Peers first: an enter sent for a peer just added must reach it.
                if ends.peers.has_changed().unwrap_or(false) {
                    listed = list_peers(&mut send, &listed, &mut ends.peers)?;
                }
                send_blob(&mut send, evtc_rpc::combat_event(&ev))?;
            }
            r = ends.want.changed() => {
                if r.is_err() {
                    return Ok(End::Stop);
                }
                let w = ends.want.borrow_and_update().clone();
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
        }
    }
}

/// Send what changed in the peer list since `listed`; returns the new list.
fn list_peers(
    send: &mut h2::SendStream<Bytes>,
    listed: &Peers,
    peers: &mut watch::Receiver<Peers>,
) -> Result<Peers, Fail> {
    let now = peers.borrow_and_update().clone();
    for b in peer_changes(listed, &now) {
        send_blob(send, b)?;
    }
    Ok(now)
}

fn send_blob(send: &mut h2::SendStream<Bytes>, blob: Vec<u8>) -> Result<(), h2::Error> {
    send.send_data(Bytes::from(evtc_rpc::frame(&evtc_rpc::message(&blob))), false)
}

/// The blobs that turn peer list `from` into `to`: removals first (an id may pass to a new
/// account), then additions and new ids (`AddPeer` for a listed account replaces its id).
fn peer_changes(from: &Peers, to: &Peers) -> Vec<Vec<u8>> {
    let gone = from
        .iter()
        .filter(|(acc, _)| !to.contains_key(*acc))
        .map(|(_, &id)| evtc_rpc::remove_peer(id));
    let new = to
        .iter()
        .filter(|(acc, id)| from.get(*acc) != Some(id))
        .filter_map(|(acc, &id)| evtc_rpc::add_peer(id, acc));
    gone.chain(new).collect()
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
        /// Forward this many heal events at once, one small DATA frame each.
        Burst(usize),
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
                                            Script::Burst(n) => {
                                                let mut s = respond
                                                    .send_response(resp.body(()).unwrap(), false)
                                                    .unwrap();
                                                let f = evtc_rpc::frame(&evtc_rpc::message(
                                                    &forwarded_blob(),
                                                ));
                                                for _ in 0..*n {
                                                    s.send_data(Bytes::from(f.clone()), false)
                                                        .unwrap();
                                                }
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
    fn lists_peers_and_sends_events() {
        let s = fake(Script::Forward);
        let c = HealingStats::start(format!("http://127.0.0.1:{}", s.port));
        // Before connecting: peers are kept, events dropped.
        c.set_peers(Peers::from([(":B.2".into(), 2)]));
        c.send(CbtEvent { time: 1, ..Default::default() });
        c.set(me(42));
        let next = || s.got.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(next(), evtc_rpc::register_self(42, ":Me.1234").unwrap());
        assert_eq!(next(), evtc_rpc::add_peer(2, ":B.2").unwrap());
        wait_for(|| (c.sessions() == 1).then_some(()));

        // A new peer and an event: the peer is listed before the event goes.
        c.set_peers(Peers::from([(":B.2".into(), 2), (":C.3".into(), 3)]));
        let ev = CbtEvent { time: 9, value: 300, src_instid: 42, from_axidps: true, ..Default::default() };
        c.send(ev);
        assert_eq!(next(), evtc_rpc::add_peer(3, ":C.3").unwrap());
        assert_eq!(next(), evtc_rpc::combat_event(&ev));

        // One leaves, one moves to another id.
        c.set_peers(Peers::from([(":C.3".into(), 7)]));
        assert_eq!(next(), evtc_rpc::remove_peer(2));
        assert_eq!(next(), evtc_rpc::add_peer(7, ":C.3").unwrap());
        assert!(s.got.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_burst_of_small_frames_keeps_the_connection() {
        // A busy squad fight: thousands of heals, each its own small DATA frame.
        const N: usize = 5000;
        let s = fake(Script::Burst(N));
        let c = HealingStats::start(format!("http://127.0.0.1:{}", s.port));
        c.set(me(42));
        let mut got = 0;
        let until = Instant::now() + Duration::from_secs(10);
        while got < N && Instant::now() < until {
            got += c.try_recv().len();
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got, N);
        assert_eq!(c.sessions(), 1);
        assert_eq!(c.link(), Link::Connected);
    }

    #[test]
    fn peer_changes_remove_before_adding() {
        let from = Peers::from([(":A.1".into(), 5), (":B.2".into(), 6)]);
        let to = Peers::from([(":B.2".into(), 6), (":C.3".into(), 5)]);
        assert_eq!(
            peer_changes(&from, &to),
            vec![evtc_rpc::remove_peer(5), evtc_rpc::add_peer(5, ":C.3").unwrap()]
        );
        assert!(peer_changes(&to, &to).is_empty());
    }

    #[test]
    fn a_clash_waits_before_retrying() {
        let s = fake(Script::Refuse("account name collision"));
        let c = HealingStats::start_with(
            format!("http://127.0.0.1:{}", s.port),
            Timing {
                clash_wait: Duration::from_secs(60),
                ..Timing::default()
            },
        );
        c.set(me(42));
        s.got.recv_timeout(Duration::from_secs(5)).unwrap();
        // An ordinary failure would retry after 1 s; a clash waits much longer.
        assert!(s.got.recv_timeout(Duration::from_millis(1500)).is_err());
        assert_eq!(c.link(), Link::Reconnecting);
    }

    /// A TCP proxy to `port` that can freeze the connections open so far: they stay open but
    /// nothing more passes either way, as when a player's connection stalls. Later connections
    /// pass normally.
    struct Proxy {
        port: u16,
        frozen: Arc<AtomicU64>,
        opened: Arc<AtomicU64>,
    }

    impl Proxy {
        fn freeze(&self) {
            self.frozen
                .store(self.opened.load(Ordering::SeqCst), Ordering::SeqCst);
        }
    }

    fn proxy(to: u16) -> Proxy {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let frozen = Arc::new(AtomicU64::new(0));
        let opened = Arc::new(AtomicU64::new(0));
        let (ptx, prx) = mpsc::channel();
        let (f, o) = (Arc::clone(&frozen), Arc::clone(&opened));
        thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
                ptx.send(l.local_addr().unwrap().port()).unwrap();
                loop {
                    let (a, _) = l.accept().await.unwrap();
                    let b = TcpStream::connect(("127.0.0.1", to)).await.unwrap();
                    let n = o.fetch_add(1, Ordering::SeqCst) + 1;
                    let (ar, aw) = a.into_split();
                    let (br, bw) = b.into_split();
                    for (mut r, mut w) in [
                        (
                            Box::new(ar) as Box<dyn AsyncRead + Unpin + Send>,
                            Box::new(bw) as Box<dyn AsyncWrite + Unpin + Send>,
                        ),
                        (Box::new(br) as _, Box::new(aw) as _),
                    ] {
                        let f = Arc::clone(&f);
                        tokio::spawn(async move {
                            let mut buf = [0u8; 4096];
                            while let Ok(k) = r.read(&mut buf).await {
                                if k == 0 {
                                    return;
                                }
                                // Frozen: hold the bytes forever, keep the socket open.
                                while f.load(Ordering::SeqCst) >= n {
                                    tokio::time::sleep(Duration::from_millis(20)).await;
                                }
                                if w.write_all(&buf[..k]).await.is_err() {
                                    return;
                                }
                            }
                        });
                    }
                }
            });
        });
        Proxy {
            port: prx.recv().unwrap(),
            frozen,
            opened,
        }
    }

    #[test]
    fn a_stalled_connection_is_replaced_quickly() {
        let s = fake(Script::Forward);
        let p = proxy(s.port);
        let c = HealingStats::start_with(
            format!("http://127.0.0.1:{}", p.port),
            Timing {
                busy_ping: Duration::from_millis(100),
                idle_ping: Duration::from_millis(300),
                dead: Duration::from_millis(200),
                clash_wait: CLASH_WAIT,
            },
        );
        c.set(me(42));
        wait_for(|| c.try_recv().pop());
        assert_eq!(c.sessions(), 1);
        // The connection stalls: no data, no pong, but no close either.
        p.freeze();
        let froze = Instant::now();
        // Noticed within a ping and its grace, then reconnected after the 1 s backoff.
        wait_for(|| (c.sessions() == 2).then_some(()));
        assert!(froze.elapsed() < Duration::from_secs(3), "took {:?}", froze.elapsed());
        // The new connection works.
        wait_for(|| c.try_recv().pop());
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
