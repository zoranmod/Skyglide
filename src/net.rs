//! LAN discovery is a hint. A connection is only usable after Noise XX proves
//! the pinned device key, or a person confirms a fresh comparison on BOTH ends.
use crate::{
    config::{self, Id, Peer, Settings},
    engine::Msg,
};
use sha2::{Digest, Sha256};
use snow::TransportState;
use std::{
    collections::HashSet,
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const PORT: u16 = 47919;
const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 47, 19);
const MAGIC: &[u8; 5] = b"SGLD1";
const DOMAIN: &[u8] = b"SkyGlide input 1";
const LIMIT: usize = 1024;
const WAIT: Duration = Duration::from_secs(90);
static SERIAL: AtomicU64 = AtomicU64::new(1);
type Tag = [u8; 16];
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn tag(id: &Id) -> Tag {
    Sha256::digest(id)[..16].try_into().unwrap()
}

pub struct Review {
    pub peer: Peer,
    pub code: u32,
    pub serial: u64,
    pub reply: SyncSender<bool>,
}
pub struct Link {
    pub peer: Peer,
    pub serial: u64,
    pub tx: SyncSender<Msg>,
    socket: TcpStream,
}
impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
#[cfg(test)]
pub(crate) fn loopback_link(peer: Peer, serial: u64) -> (Link, TcpStream, Receiver<Msg>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (tx, rx) = mpsc::sync_channel(16);
    (
        Link {
            peer,
            serial,
            tx,
            socket,
        },
        listener.accept().unwrap().0,
        rx,
    )
}
pub enum Event {
    Review(Review),
    Online(Link),
    Message(Id, u64, Msg, Instant),
    Down(Id, u64),
    Failed,
}

#[derive(Default)]
struct Policy {
    local_name: String,
    known: Vec<Id>,
    paused: Vec<Id>,
    pairing: Option<Instant>,
    busy: HashSet<Tag>,
    reviewing: Option<u64>,
}
impl Policy {
    fn pairing(&self) -> bool {
        self.pairing.is_some_and(|until| until > Instant::now())
    }
    fn permits(&self, id: &Id) -> bool {
        !self.paused.contains(id) && (self.known.contains(id) || self.pairing())
    }
    fn interesting(&self, t: Tag, offered: bool) -> bool {
        !self.paused.iter().any(|id| tag(id) == t)
            && !self.busy.contains(&t)
            && ((offered && self.pairing() && self.reviewing.is_none())
                || self.known.iter().any(|id| tag(id) == t))
    }
}
#[derive(Clone)]
pub struct Access(Arc<Mutex<Policy>>);
impl Access {
    pub fn update(&self, c: &Settings, until: Option<Instant>) {
        let mut a = self.0.lock().unwrap();
        a.local_name = c.local().label().to_owned();
        a.known = c
            .row
            .iter()
            .filter(|x| x.id != c.me && !c.paused.contains(&x.id))
            .map(|x| x.id)
            .collect();
        a.paused.clone_from(&c.paused);
        a.pairing = until;
    }
}

struct Host {
    me: Peer,
    secret: Id,
    policy: Access,
    events: SyncSender<Event>,
}
impl Host {
    fn emit(&self, event: Event) -> Result<()> {
        self.events.send(event).map_err(|_| "closed")?;
        crate::platform::wake();
        Ok(())
    }
    fn policy(&self) -> std::sync::MutexGuard<'_, Policy> {
        self.policy.0.lock().unwrap()
    }
}
pub fn start(c: &Settings) -> (Access, Receiver<Event>) {
    let (tx, rx) = mpsc::sync_channel(1024);
    let policy = Access(Arc::default());
    policy.update(c, None);
    let h = Arc::new(Host {
        me: c.local().clone(),
        secret: c.private,
        policy: policy.clone(),
        events: tx,
    });
    thread::spawn(move || {
        if discover(h.clone()).is_err() {
            let _ = h.emit(Event::Failed);
        }
    });
    (policy, rx)
}

fn local(ip: IpAddr) -> bool {
    matches!(ip,IpAddr::V4(a) if a.is_private()||a.is_link_local()||a.is_loopback())
}
fn discover(h: Arc<Host>) -> io::Result<()> {
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
    udp.set_broadcast(true)?;
    let _ = udp.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED);
    udp.set_read_timeout(Some(Duration::from_millis(400)))?;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
    let me = tag(&h.me.id);
    let host = h.clone();
    thread::spawn(move || {
        use std::sync::atomic::AtomicUsize;
        static CONNECTING: AtomicUsize = AtomicUsize::new(0);
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            if !stream.peer_addr().is_ok_and(|addr| local(addr.ip()))
                || CONNECTING.load(Ordering::Relaxed) >= 12
            {
                continue;
            }
            {
                let p = host.policy();
                if !p.pairing() && p.known.is_empty() {
                    continue;
                }
            }
            let host = host.clone();
            CONNECTING.fetch_add(1, Ordering::Relaxed);
            thread::spawn(move || {
                let mut preface = [0u8; 22];
                if stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .is_ok()
                    && stream.read_exact(&mut preface).is_ok()
                    && &preface[..5] == MAGIC
                {
                    let t = Tag::try_from(&preface[6..]).unwrap();
                    if t < me && reserve(&host, t, preface[5] == 1) {
                        serve(host, stream, false, t)
                    }
                }
                CONNECTING.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
    let mut next = Instant::now();
    let mut last_pair = false;
    let mut hello = [0u8; 22];
    hello[..5].copy_from_slice(MAGIC);
    hello[6..].copy_from_slice(&me);
    loop {
        let (offer, announce) = {
            let p = h.policy();
            (p.pairing(), !p.known.is_empty() || p.pairing())
        };
        hello[5] = offer as u8;
        if announce && (Instant::now() >= next || last_pair != offer) {
            for dst in [Ipv4Addr::BROADCAST, GROUP] {
                let _ = udp.send_to(&hello, (dst, PORT));
            }
            next = Instant::now() + Duration::from_millis(if offer { 950 } else { 2500 });
        }
        last_pair = offer;
        let mut b = [0u8; 32];
        let (n, src) = match udp.recv_from(&mut b) {
            Ok(r) => r,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::ConnectionReset
                ) =>
            {
                continue
            }
            Err(e) => return Err(e),
        };
        if !announce || n != 22 || &b[..5] != MAGIC || src.port() != PORT || !local(src.ip()) {
            continue;
        }
        let t = Tag::try_from(&b[6..22]).unwrap();
        if me == t || !h.policy().interesting(t, b[5] == 1) {
            continue;
        }
        if me > t {
            let _ = udp.send_to(&hello, src);
            continue;
        }
        if !reserve(&h, t, b[5] == 1) {
            continue;
        }
        let host = h.clone();
        thread::spawn(move || match dial(src, &hello) {
            Ok(socket) => serve(host, socket, true, t),
            Err(_) => {
                host.policy().busy.remove(&t);
            }
        });
    }
}
fn reserve(h: &Host, t: Tag, offer: bool) -> bool {
    let mut p = h.policy();
    p.busy.len() < 12 && p.interesting(t, offer) && p.busy.insert(t)
}
fn dial(src: SocketAddr, hello: &[u8]) -> io::Result<TcpStream> {
    let mut s = TcpStream::connect_timeout(&src, Duration::from_millis(950))?;
    s.set_write_timeout(Some(Duration::from_secs(1)))?;
    s.write_all(hello)?;
    Ok(s)
}
fn serve(h: Arc<Host>, mut s: TcpStream, initiator: bool, expected: Tag) {
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let mut peer = None;
    let _ = connect(&h, &mut s, initiator, expected, serial, &mut peer);
    let _ = s.shutdown(Shutdown::Both);
    let mut p = h.policy();
    if p.reviewing == Some(serial) {
        p.reviewing = None
    }
    p.busy.remove(&expected);
    drop(p);
    if let Some(id) = peer {
        let _ = h.emit(Event::Down(id, serial));
    }
}

fn put(s: &mut impl Write, buf: &[u8]) -> Result<()> {
    if buf.len() > LIMIT {
        return Err("oversized packet".into());
    }
    let mut frame = [0u8; LIMIT + 2];
    frame[..2].copy_from_slice(&(buf.len() as u16).to_be_bytes());
    frame[2..2 + buf.len()].copy_from_slice(buf);
    s.write_all(&frame[..2 + buf.len()])?;
    Ok(())
}
fn get(s: &mut impl Read, buf: &mut [u8; LIMIT]) -> Result<usize> {
    let mut len = [0; 2];
    s.read_exact(&mut len)?;
    let n = u16::from_be_bytes(len) as usize;
    if n == 0 || n > LIMIT {
        return Err("bad packet length".into());
    }
    s.read_exact(&mut buf[..n])?;
    Ok(n)
}
type Cipher = Arc<Mutex<TransportState>>;
fn send(s: &mut impl Write, key: &Cipher, plain: &[u8]) -> Result<()> {
    let mut out = [0u8; LIMIT];
    let n = key.lock().unwrap().write_message(plain, &mut out)?;
    put(s, &out[..n])
}
fn receive(s: &mut impl Read, key: &Cipher, plain: &mut [u8; LIMIT]) -> Result<usize> {
    let mut packet = [0; LIMIT];
    let n = get(s, &mut packet)?;
    Ok(key.lock().unwrap().read_message(&packet[..n], plain)?)
}
fn handshake(s: &mut TcpStream, secret: &Id, initiator: bool) -> Result<(Id, Cipher, [u8; 32])> {
    let b = snow::Builder::new(config::SUITE.parse()?)
        .prologue(DOMAIN)?
        .local_private_key(secret)?;
    let mut hs = if initiator {
        b.build_initiator()?
    } else {
        b.build_responder()?
    };
    let mut buf = [0u8; LIMIT];
    let mut tmp = [0; LIMIT];
    while !hs.is_handshake_finished() {
        if hs.is_my_turn() {
            let n = hs.write_message(&[], &mut buf)?;
            put(s, &buf[..n])?;
        } else {
            let n = get(s, &mut buf)?;
            if hs.read_message(&buf[..n], &mut tmp)? != 0 {
                return Err("unexpected payload".into());
            }
        }
    }
    let id = hs
        .get_remote_static()
        .ok_or("missing device identity")?
        .try_into()?;
    let transcript = hs.get_handshake_hash().try_into()?;
    Ok((
        id,
        Arc::new(Mutex::new(hs.into_transport_mode()?)),
        transcript,
    ))
}

// Commit before revealing either random value. Both users compare the code on
// their own screens, not a number supplied by the computer joining the session.
fn compare(s: &mut TcpStream, key: &Cipher, transcript: &Id) -> Result<u32> {
    let mut mine = [0u8; 32];
    getrandom::getrandom(&mut mine).map_err(|_| "no secure random source")?;
    let mut buf = [0; LIMIT];
    send(s, key, &Sha256::digest(mine))?;
    if receive(s, key, &mut buf)? != 32 {
        return Err("bad commitment".into());
    }
    let commit: Id = buf[..32].try_into()?;
    send(s, key, &mine)?;
    if receive(s, key, &mut buf)? != 32 || Sha256::digest(&buf[..32])[..] != commit {
        return Err("comparison failed".into());
    }
    for (i, b) in mine.iter_mut().enumerate() {
        *b ^= buf[i]
    }
    let hash = Sha256::new()
        .chain_update(DOMAIN)
        .chain_update(transcript)
        .chain_update(mine)
        .finalize();
    Ok(u32::from_be_bytes(hash[..4].try_into()?) % 1_000_000)
}

// Keep Noise frames intact. If scheduling or a slow write has built up a
// backlog, send a bounded burst in one write without waiting for new input.
fn write_ready(
    socket: &mut impl Write,
    key: &Cipher,
    first: Msg,
    rx: &Receiver<Msg>,
    batch: &mut Vec<u8>,
    plain: &mut Vec<u8>,
) -> Result<()> {
    batch.clear();
    for message in std::iter::once(first).chain(rx.try_iter()).take(16) {
        plain.clear();
        serde_json::to_writer(&mut *plain, &message)?;
        send(batch, key, plain)?;
    }
    socket.write_all(batch)?;
    Ok(())
}

fn connect(
    h: &Host,
    s: &mut TcpStream,
    init: bool,
    t: Tag,
    serial: u64,
    peer_id: &mut Option<Id>,
) -> Result<()> {
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_millis(800)))?;
    let (id, key, transcript) = handshake(s, &h.secret, init)?;
    if id == h.me.id || tag(&id) != t || !h.policy().permits(&id) {
        return Err("unknown peer".into());
    }
    *peer_id = Some(id);
    let (known, my_name) = {
        let policy = h.policy();
        (policy.known.contains(&id), policy.local_name.clone())
    };
    let mut buf = [0; LIMIT];
    send(s, &key, &serde_json::to_vec(&(my_name, h.me.mac, known))?)?;
    let n = receive(s, &key, &mut buf)?;
    let (name, mac, trusted): (String, bool, bool) = serde_json::from_slice(&buf[..n])?;
    let peer = Peer {
        id,
        name: config::clean(&name),
        mac,
        alias: None,
    };
    if !known || !trusted {
        {
            let mut p = h.policy();
            if !p.permits(&id) || !p.pairing() || p.reviewing.is_some() {
                return Err("pairing is closed".into());
            }
            p.reviewing = Some(serial);
        }
        let code = compare(s, &key, &transcript)?;
        let (reply, decision) = mpsc::sync_channel(1);
        let review = Review {
            peer: peer.clone(),
            code,
            serial,
            reply,
        };
        h.emit(Event::Review(review))?;
        if decision.recv_timeout(WAIT) != Ok(true) {
            return Err("declined".into());
        }
        send(s, &key, b"Confirm SkyGlide")?;
        s.set_read_timeout(Some(WAIT))?;
        let n = receive(s, &key, &mut buf)?;
        if &buf[..n] != b"Confirm SkyGlide" || !h.policy().pairing() {
            return Err("expired".into());
        }
    }
    let (tx, rx) = mpsc::sync_channel(256);
    s.set_read_timeout(Some(Duration::from_millis(1000)))?;
    let mut write = s.try_clone()?;
    let cipher = key.clone();
    h.emit(Event::Online(Link {
        peer,
        serial,
        tx,
        socket: s.try_clone()?,
    }))?;
    thread::spawn(move || {
        let mut batch = Vec::with_capacity(1536);
        let mut plain = Vec::with_capacity(128);
        // The UI thread sends heartbeats. A stalled input loop must not look
        // alive just because this writer is still scheduled.
        while let Ok(message) = rx.recv_timeout(Duration::from_millis(950)) {
            if write_ready(&mut write, &cipher, message, &rx, &mut batch, &mut plain).is_err() {
                break;
            }
        }
        let _ = write.shutdown(Shutdown::Both);
    });
    // A single read often contains both the length and the encrypted body.
    let mut reader = io::BufReader::new(s);
    loop {
        let n = receive(&mut reader, &key, &mut buf)?;
        let m: Msg = serde_json::from_slice(&buf[..n])?;
        h.emit(Event::Message(id, serial, m, Instant::now()))?;
    }
}

#[cfg(test)]
#[path = "net_sessions.rs"]
mod sessions;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_loopback_noise_and_confirmation() {
        let a = Settings::new("A").unwrap();
        let b = Settings::new("B").unwrap();
        let addr = TcpListener::bind("127.0.0.1:0").unwrap();
        let dial = addr.local_addr().unwrap();
        let client = thread::spawn(move || {
            let mut s = TcpStream::connect(dial).unwrap();
            let (id, key, h) = handshake(&mut s, &a.private, true).unwrap();
            assert_eq!(id, b.me);
            let c = compare(&mut s, &key, &h).unwrap();
            send(&mut s, &key, b"test").unwrap();
            c
        });
        let (mut s, _) = addr.accept().unwrap();
        let (id, key, h) = handshake(&mut s, &b.private, false).unwrap();
        assert_eq!(id, a.me);
        let c = compare(&mut s, &key, &h).unwrap();
        let mut buf = [0; LIMIT];
        assert_eq!(receive(&mut s, &key, &mut buf).unwrap(), 4);
        assert_eq!(&buf[..4], b"test");
        assert_eq!(c, client.join().unwrap());
    }
    #[test]
    fn pause_blocks_discovery_and_handshakes_even_during_pairing() {
        let id = [7; 32];
        let mut policy = Policy {
            known: vec![id],
            paused: vec![id],
            pairing: Some(Instant::now() + Duration::from_secs(30)),
            ..Default::default()
        };
        assert!(!policy.interesting(tag(&id), true));
        assert!(!policy.interesting(tag(&id), false));
        assert!(!policy.permits(&id));
        assert!(policy.permits(&[8; 32]));
        policy.paused.clear();
        assert!(policy.interesting(tag(&id), false));
        assert!(policy.permits(&id));
    }
    #[test]
    fn discovery_cannot_grant_trust() {
        let mut p = Policy::default();
        assert!(!p.permits(&[1; 32]));
        assert!(!p.interesting([1; 16], true));
        p.known.push([1; 32]);
        assert!(!p.permits(&[2; 32]));
        assert!(!p.interesting(tag(&[2; 32]), true));
        assert!(p.interesting(tag(&[1; 32]), false));
        assert!(!local([8, 8, 8, 8].into()));
    }
}
