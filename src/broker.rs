//! What stands between a program and the server that its key is for. The program only has something that looks like the key.
//! Its requests come by here, and the real key takes that place on the way out, but only to the servers that belong to it.
//! If a server says the key back, it is taken out of the answer again. Everything for other servers goes through unread.

use crate::vault::{hex, random, Text};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ring::{digest, signature::{self as sig, KeyPair}};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One secret of a program: what the program has, the real one, and where it may go.
pub struct Swap {
    pub shown: String,
    pub real: Text,
    pub hosts: Vec<String>,
}
/// A program that may use some of them, as long as it runs.
pub struct Run {
    pub swaps: Vec<Swap>,
    pub alive: AtomicBool,
    /// Whether it ever came by here.
    pub came: AtomicBool,
}
type Runs = Arc<Mutex<HashMap<String, Arc<Run>>>>;

pub struct Broker {
    pub port: u16,
    /// Our own certificate, which only the programs that run with the vault trust.
    pub pem: String,
    pub runs: Runs,
}

/// What stands in the place of a key. The beginning is that of the real one, because some programs look at it.
pub fn stand_in(real: &str) -> String {
    let mut n = 0;
    for part in real.split_inclusive(['-', '_']) {
        if part.len() > 5 || !part.ends_with(['-', '_']) || !part.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) || n + part.len() > 12 {
            break;
        }
        n += part.len();
    }
    let begin = if real.len() >= n + 16 { &real[..n] } else { "" };
    format!("{begin}SYNAGYVAULT{}", hex(&random::<12>()))
}

// ── Certificates ──

fn der(tag: u8, b: &[u8]) -> Vec<u8> {
    let n = b.len();
    let mut out = vec![tag];
    match n {
        0..128 => out.push(n as u8),
        128..256 => out.extend([0x81, n as u8]),
        _ => out.extend([0x82, (n >> 8) as u8, n as u8]),
    }
    out.extend(b);
    out
}
fn list(l: &[&[u8]]) -> Vec<u8> {
    der(0x30, &l.concat())
}
/// A time as certificates have it, in seconds since 1970.
fn when(t: i64) -> Vec<u8> {
    let (days, s) = (t.div_euclid(86400) + 719_468, t.rem_euclid(86400));
    let era = days.div_euclid(146_097);
    let d = days.rem_euclid(146_097);
    let y = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let d = d - (365 * y + y / 4 - y / 100);
    let m = (5 * d + 2) / 153;
    let (day, month) = (d - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let year = y + era * 400 + (month <= 2) as i64;
    der(0x17, format!("{:02}{month:02}{day:02}{:02}{:02}{:02}Z", year % 100, s / 3600, s / 60 % 60, s % 60).as_bytes())
}

const SIGNED: &[u8] = &[0x30, 0x0a, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const CURVE: &[u8] = &[0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];

struct Pair {
    pkcs8: Vec<u8>,
    key: sig::EcdsaKeyPair,
}
impl Pair {
    fn new() -> Self {
        let rng = ring::rand::SystemRandom::new();
        let alg = &sig::ECDSA_P256_SHA256_ASN1_SIGNING;
        let doc = sig::EcdsaKeyPair::generate_pkcs8(alg, &rng).expect("no random numbers");
        Self { pkcs8: doc.as_ref().to_vec(), key: sig::EcdsaKeyPair::from_pkcs8(alg, doc.as_ref(), &rng).expect("it was just made") }
    }
    fn public(&self) -> &[u8] {
        self.key.public_key().as_ref()
    }
    fn id(&self) -> Vec<u8> {
        digest::digest(&digest::SHA256, self.public()).as_ref()[..20].to_vec()
    }
}
/// A certificate for one server, or for ourselves, signed by `by`.
fn certificate(of: &Pair, by: &Pair, host: Option<&str>) -> Vec<u8> {
    let name = |t: &str| list(&[&der(0x31, &list(&[&[0x06, 0x03, 0x55, 0x04, 0x03], &der(0x0c, t.as_bytes())]))]);
    let ours = name("Synagy Code Vault");
    let now = crate::limits::now();
    let mut serial = random::<16>();
    serial[0] = serial[0] & 0x7f | 1;
    let bits = |b: &[u8], unused: u8| der(0x03, &[&[unused][..], b].concat());
    let more = |id: &[u8], must: bool, b: &[u8]| list(&[&der(0x06, id), if must { &[0x01, 0x01, 0xff] } else { &[] }, &der(0x04, b)]);
    let mut ext = vec![more(&[0x55, 0x1d, 0x0e], false, &der(0x04, &of.id())), more(&[0x55, 0x1d, 0x23], false, &list(&[&der(0x80, &by.id())]))];
    match host {
        Some(h) => {
            let h = match h.parse::<std::net::IpAddr>() {
                Ok(std::net::IpAddr::V4(a)) => der(0x87, &a.octets()),
                Ok(std::net::IpAddr::V6(a)) => der(0x87, &a.octets()),
                Err(_) => der(0x82, h.as_bytes()),
            };
            ext.push(more(&[0x55, 0x1d, 0x13], true, &list(&[])));
            ext.push(more(&[0x55, 0x1d, 0x0f], true, &bits(&[0x80], 7)));
            ext.push(more(&[0x55, 0x1d, 0x25], false, &list(&[&der(0x06, &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01])])));
            ext.push(more(&[0x55, 0x1d, 0x11], false, &list(&[&h])));
        }
        None => {
            ext.push(more(&[0x55, 0x1d, 0x13], true, &list(&[&[0x01, 0x01, 0xff]])));
            ext.push(more(&[0x55, 0x1d, 0x0f], true, &bits(&[0x06], 1)));
        }
    }
    let ext: Vec<&[u8]> = ext.iter().map(|e| &e[..]).collect();
    let body = list(&[
        &der(0xa0, &[0x02, 0x01, 0x02]),
        &der(0x02, &serial),
        SIGNED,
        &ours,
        &list(&[&when(now - 86400), &when(now + 365 * 86400)]),
        &host.map_or(ours.clone(), |h| name(&h.chars().take(60).collect::<String>())),
        &list(&[CURVE, &bits(of.public(), 0)]),
        &der(0xa3, &list(&ext)),
    ]);
    let s = by.key.sign(&ring::rand::SystemRandom::new(), &body).expect("no random numbers");
    list(&[&body, SIGNED, &bits(s.as_ref(), 0)])
}
pub fn pem(der: &[u8]) -> String {
    let t = B64.encode(der);
    let lines: Vec<&str> = t.as_bytes().chunks(64).map(|l| std::str::from_utf8(l).unwrap_or_default()).collect();
    format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n", lines.join("\n"))
}

// ── Requests ──

/// Changes the head of a request. Returns it, and what may not come back in the answer.
fn rewrite(head: &[u8], host: &str, swaps: &[&Swap]) -> Result<(Text, Vec<Text>), &'static str> {
    let t = std::str::from_utf8(head).map_err(|_| "The head of the request is not text")?;
    let mut lines = t.split("\r\n");
    let bad = |l: &str| l.contains(|c: char| c.is_control() && c != '\t');
    let first = lines.next().unwrap_or_default();
    let [method, target, version] = first.split(' ').collect::<Vec<_>>()[..] else { return Err("This is no request") };
    // Only a plain path. Some servers would read another server out of anything else.
    if bad(first) || !target.starts_with('/') || !version.starts_with("HTTP/1.") {
        return Err("This is no request that the vault understands");
    }
    // As it can stand in an address. A telegram bot has a colon in its path.
    let web = |t: &str| t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~:".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    // Also what this request has nothing of: a server may have kept it from another one.
    let mut hide: Vec<Text> = swaps.iter().flat_map(|s| [s.real.clone(), Text::new(web(&s.real))]).collect();
    let put = |t: &str, turn: &dyn Fn(&str) -> String| {
        let mut out = Text::new(t.into());
        for s in swaps.iter().filter(|s| t.contains(&s.shown)) {
            out = Text::new(out.replace(&s.shown, &Text::new(turn(&s.real))));
        }
        out
    };
    let mut out = Text::new(format!("{method} {} {version}\r\n", *put(target, &web)));
    let (mut hosts, mut up) = (0, false);
    for l in lines.filter(|l| !l.is_empty()) {
        let (name, v) = l.split_once(':').filter(|(n, _)| !bad(l) && !n.is_empty() && !n.contains([' ', '\t'])).ok_or("A line of the request is broken")?;
        let v = v.trim();
        match name.to_lowercase().as_str() {
            "host" => {
                // Behind one address there can be many servers, and this line says which.
                hosts += 1;
                if v.to_lowercase().strip_suffix(":443").unwrap_or(&v.to_lowercase()) != host {
                    return Err("The request names another server than the one it goes to");
                }
            }
            // Packed, nobody could see whether the key is in the answer.
            "accept-encoding" => continue,
            "connection" if !v.to_lowercase().contains("upgrade") => continue,
            "connection" => up = true,
            n if n.starts_with("proxy-") => continue,
            _ => {}
        }
        let basic = v.split_once(' ').filter(|b| b.0.eq_ignore_ascii_case("basic")).and_then(|b| String::from_utf8(B64.decode(b.1.trim()).ok()?).ok());
        match basic.filter(|b| swaps.iter().any(|s| b.contains(&s.shown))) {
            Some(b) => {
                let b = Text::new(B64.encode(put(&b, &str::to_string).as_bytes()));
                out.push_str(&format!("{name}: Basic {}\r\n", *b));
                hide.push(b);
            }
            None => out.push_str(&format!("{name}: {}\r\n", *put(v, &str::to_string))),
        }
    }
    if hosts != 1 {
        return Err("The request does not say which server it is for");
    }
    // One request for each connection. So nothing that follows can look like the head of another one.
    out.push_str(if up { "Accept-Encoding: identity\r\n\r\n" } else { "Accept-Encoding: identity\r\nConnection: close\r\n\r\n" });
    hide.retain(|h| h.len() > 5);
    hide.sort_by(|a, b| a.as_str().cmp(b));
    hide.dedup();
    Ok((out, hide))
}

/// Takes secrets out of what a server says. Only the length of them stays.
struct Hide {
    what: Vec<Text>,
    held: Vec<u8>,
}
impl Hide {
    fn pass(&mut self, b: &[u8], end: bool) -> Vec<u8> {
        self.held.extend(b);
        let h = &mut self.held;
        for s in &self.what {
            let s = s.as_bytes();
            let mut at = 0;
            while let Some(i) = h[at..].windows(s.len()).position(|w| w[0] == s[0] && w == s) {
                h[at + i..at + i + s.len()].fill(b'*');
                at += i + s.len();
            }
        }
        // One may be cut in two, so its beginning waits for the rest.
        let begins = |s: &Text| (1..s.len().min(h.len() + 1)).rev().find(|n| h.ends_with(&s.as_bytes()[..*n])).unwrap_or(0);
        let wait = if end { 0 } else { self.what.iter().map(begins).max().unwrap_or(0) };
        let rest = h.split_off(h.len() - wait);
        std::mem::replace(h, rest)
    }
}

// ── Connections ──

struct Shared {
    runs: Runs,
    ca: Pair,
    pair: Pair,
    ca_der: Vec<u8>,
    made: Mutex<HashMap<String, Arc<ServerConfig>>>,
    out: Arc<ClientConfig>,
}

/// The small one. It has nothing against computers that do not exist yet, but it also needs no other compiler.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Every certificate that this computer trusts.
pub fn trusted() -> Vec<CertificateDer<'static>> {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut all = rustls_native_certs::load_native_certs().certs;
    // Windows only fetches most of them once a program of its own asks. Whoever names a file gets that one.
    #[cfg(windows)]
    if std::env::var_os("SSL_CERT_FILE").is_none() {
        let more: Vec<_> = webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().filter(|c| !all.contains(c)).cloned().collect();
        all.extend(more);
    }
    all
}

impl Broker {
    pub fn new(roots: &[CertificateDer<'static>]) -> std::io::Result<Self> {
        let other = std::io::Error::other;
        let l = TcpListener::bind("127.0.0.1:0")?;
        let port = l.local_addr()?.port();
        let mut store = RootCertStore::empty();
        store.add_parsable_certificates(roots.iter().cloned());
        let provider = provider();
        let mut out = ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().map_err(other)?.with_root_certificates(store).with_no_client_auth();
        out.alpn_protocols = vec![b"http/1.1".to_vec()];
        let ca = Pair::new();
        let ca_der = certificate(&ca, &ca, None);
        let pem = pem(&ca_der);
        let runs = Runs::default();
        let s = Arc::new(Shared { runs: runs.clone(), ca, pair: Pair::new(), ca_der, made: Mutex::default(), out: Arc::new(out) });
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let s = s.clone();
                std::thread::spawn(move || s.serve(c));
            }
        });
        Ok(Self { port, pem, runs })
    }
}

/// Reads up to the empty line that ends a head. Returns the head, and what came behind it.
fn head(r: &mut impl Read) -> Option<(Vec<u8>, Vec<u8>)> {
    let (mut b, mut part) = (vec![], [0; 4096]);
    loop {
        let n = r.read(&mut part).ok().filter(|n| *n > 0)?;
        let from = b.len().saturating_sub(3);
        b.extend(&part[..n]);
        if let Some(i) = b[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = b.split_off(from + i + 4);
            return Some((b, rest));
        }
        if b.len() > 64 * 1024 {
            return None;
        }
    }
}
fn says(status: &str, why: &str) -> String {
    let t = format!("Synagy Code Vault: {why}.\n");
    format!("HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\nProxy-Authenticate: Basic realm=\"vault\"\r\n\r\n{t}", t.len())
}
fn reach(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let mut last = std::io::Error::from(ErrorKind::NotFound);
    for a in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, Duration::from_secs(10)) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(last)
}

impl Shared {
    fn serve(&self, mut c: TcpStream) -> Option<()> {
        let _ = c.set_nodelay(true);
        c.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
        let (h, rest) = head(&mut c)?;
        let h = String::from_utf8(h).ok()?;
        let mut lines = h.split("\r\n");
        let first: Vec<&str> = lines.next()?.split(' ').collect();
        // Only programs that were let in, each with a word of its own.
        let word = lines.find_map(|l| l.split_once(':').filter(|l| l.0.eq_ignore_ascii_case("proxy-authorization")).map(|l| l.1.trim()));
        let word = word.and_then(|w| String::from_utf8(B64.decode(w.split_once(' ')?.1).ok()?).ok());
        let run = word.and_then(|w| self.runs.lock().unwrap().get(w.trim_start_matches("vault:")).cloned());
        let Some(run) = run else {
            let _ = c.write_all(says("407 Proxy Authentication Required", "this program was not let in, or the vault was locked").as_bytes());
            return None;
        };
        run.came.store(true, Relaxed);
        let to = first.get(1).copied().filter(|_| first[0] == "CONNECT" && rest.is_empty()).and_then(|t| t.rsplit_once(':'));
        let Some((host, port)) = to.and_then(|(h, p)| Some((h.trim_matches(['[', ']']).to_lowercase(), p.parse::<u16>().ok()?))) else {
            let _ = c.write_all(says("405 Method Not Allowed", "only connections to https servers go through here").as_bytes());
            return None;
        };
        let named = if port == 443 { host.clone() } else { format!("{host}:{port}") };
        let swaps: Vec<&Swap> = run.swaps.iter().filter(|s| s.hosts.contains(&named)).collect();
        if swaps.is_empty() {
            return through(c, &host, port);
        }
        c.write_all(b"HTTP/1.1 200 OK\r\n\r\n").ok()?;
        let mut a = ServerConnection::new(self.certified(&host)?).ok()?;
        let (h, rest) = {
            let mut s = rustls::Stream::new(&mut a, &mut c);
            let (h, rest) = head(&mut s)?;
            let mut no = |status: &str, why: &str| {
                let _ = s.write_all(says(status, why).as_bytes());
                s.conn.send_close_notify();
                let _ = s.flush();
            };
            match rewrite(&h, &named, &swaps) {
                Err(why) => {
                    no("400 Bad Request", why);
                    return None;
                }
                Ok(h) => match reach(&host, port).and_then(|t| self.meet(&host, t)) {
                    Err(e) => {
                        no("502 Bad Gateway", &format!("{named} cannot be reached: {e}"));
                        return None;
                    }
                    Ok(b) => ((h, b), rest),
                },
            }
        };
        let ((h, hide), (mut b, d)) = h;
        b.set_buffer_limit(None);
        a.set_buffer_limit(None);
        b.writer().write_all(h.as_bytes()).ok()?;
        b.writer().write_all(&rest).ok()?;
        relay((a, c), (b, d), Hide { what: hide, held: vec![] }, &run.alive)
    }
    /// A connection to the real server. Its certificate has to be a good one.
    fn meet(&self, host: &str, mut t: TcpStream) -> std::io::Result<(ClientConnection, TcpStream)> {
        t.set_nodelay(true)?;
        t.set_read_timeout(Some(Duration::from_secs(30)))?;
        let mut b = ClientConnection::new(self.out.clone(), ServerName::try_from(host.to_string()).map_err(std::io::Error::other)?).map_err(std::io::Error::other)?;
        while b.is_handshaking() {
            b.complete_io(&mut t)?;
        }
        Ok((b, t))
    }
    fn certified(&self, host: &str) -> Option<Arc<ServerConfig>> {
        let mut made = self.made.lock().unwrap();
        if let Some(c) = made.get(host) {
            return Some(c.clone());
        }
        let chain = vec![CertificateDer::from(certificate(&self.pair, &self.ca, Some(host))), CertificateDer::from(self.ca_der.clone())];
        let provider = provider();
        let mut c = ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().ok()?.with_no_client_auth().with_single_cert(chain, PrivateKeyDer::Pkcs8(self.pair.pkcs8.clone().into())).ok()?;
        c.alpn_protocols = vec![b"http/1.1".to_vec()];
        let c = Arc::new(c);
        made.insert(host.into(), c.clone());
        Some(c)
    }
}

/// Another server: what is said there is no concern of ours.
fn through(mut c: TcpStream, host: &str, port: u16) -> Option<()> {
    let d = match reach(host, port) {
        Ok(d) => d,
        Err(e) => {
            let _ = c.write_all(says("502 Bad Gateway", &format!("{host} cannot be reached: {e}")).as_bytes());
            return None;
        }
    };
    let _ = d.set_nodelay(true);
    c.set_read_timeout(None).ok()?;
    c.write_all(b"HTTP/1.1 200 OK\r\n\r\n").ok()?;
    let (c, d) = (&c, &d);
    std::thread::scope(|s| {
        s.spawn(|| {
            let _ = std::io::copy(&mut &*c, &mut &*d);
            let _ = d.shutdown(Shutdown::Write);
        });
        let _ = std::io::copy(&mut &*d, &mut &*c);
        let _ = c.shutdown(Shutdown::Both);
    });
    Some(())
}

#[cfg(unix)]
use libc::{poll, pollfd, POLLIN, POLLOUT};
#[cfg(windows)]
use windows_sys::Win32::Networking::WinSock::{WSAPoll as poll, POLLIN, POLLOUT, WSAPOLLFD as pollfd};

/// What can wait and what cannot, for one side of a connection.
fn wants(s: &TcpStream, read: bool, write: bool) -> pollfd {
    #[cfg(unix)]
    let (it, none) = (std::os::fd::AsRawFd::as_raw_fd(s), -1);
    #[cfg(windows)]
    let (it, none) = (std::os::windows::io::AsRawSocket::as_raw_socket(s) as usize, usize::MAX);
    pollfd { fd: if read || write { it } else { none }, events: if read { POLLIN } else { 0 } | if write { POLLOUT } else { 0 }, revents: 0 }
}

/// Carries what both sides say, until one of them has said all.
fn relay((mut a, mut c): (ServerConnection, TcpStream), (mut b, mut d): (ClientConnection, TcpStream), mut hide: Hide, alive: &AtomicBool) -> Option<()> {
    c.set_nonblocking(true).ok()?;
    d.set_nonblocking(true).ok()?;
    let mut buf = vec![0; 16 * 1024];
    let (mut a_done, mut b_done) = (false, false);
    let later = |e: &std::io::Error| e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::Interrupted;
    loop {
        // Something may have come along with the last thing that was read.
        loop {
            match a.reader().read(&mut buf) {
                Ok(0) => a_done = true,
                Ok(n) => {
                    b.writer().write_all(&buf[..n]).ok()?;
                    continue;
                }
                Err(e) if e.kind() == ErrorKind::UnexpectedEof => a_done = true,
                Err(_) => {}
            }
            break;
        }
        while !b_done {
            match b.reader().read(&mut buf) {
                Ok(n) if n > 0 => a.writer().write_all(&hide.pass(&buf[..n], false)).ok()?,
                Err(e) if later(&e) => break,
                // The end, also one without a word.
                _ => {
                    a.writer().write_all(&hide.pass(&[], true)).ok()?;
                    a.send_close_notify();
                    b_done = true;
                }
            }
        }
        while a.wants_write() {
            match a.write_tls(&mut c) {
                Ok(_) => {}
                Err(e) if later(&e) => break,
                Err(_) => return None,
            }
        }
        while b.wants_write() && !b_done {
            match b.write_tls(&mut d) {
                Ok(_) => {}
                Err(e) if later(&e) => break,
                Err(_) => b_done = true,
            }
        }
        if b_done && !a.wants_write() {
            let _ = c.shutdown(Shutdown::Write);
            return Some(());
        }
        let mut p = [wants(&c, !a_done && !b.wants_write(), a.wants_write()), wants(&d, !b_done && !a.wants_write(), !b_done && b.wants_write())];
        // Every now and then it looks whether the program may still use it.
        unsafe { poll(p.as_mut_ptr(), 2, 1000) };
        if !alive.load(Relaxed) {
            return None;
        }
        if p[0].revents & !POLLOUT != 0 {
            match a.read_tls(&mut c) {
                Ok(0) => a_done = true,
                Err(e) if !later(&e) => return None,
                _ => {}
            }
            a.process_new_packets().ok()?;
        }
        if p[1].revents & !POLLOUT != 0 {
            if b.read_tls(&mut d).is_err_and(|e| !later(&e)) {
                b_done = true;
            }
            b.process_new_packets().ok()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swap(shown: &str, real: &str) -> Swap {
        Swap { shown: shown.into(), real: Text::new(real.into()), hosts: vec!["localhost".into()] }
    }

    #[test]
    fn the_real_key_takes_the_place_in_the_head() {
        let s = swap("sk-FAKE1", "sk-real+1");
        let go = |t: &str| rewrite(t.as_bytes(), "api.example.com", &[&s]).map(|(h, l)| (h.to_string(), l.iter().map(|t| t.to_string()).collect::<Vec<_>>()));
        let (h, hide) = go("POST /v1?key=sk-FAKE1&a=1 HTTP/1.1\r\nHost: API.example.com:443\r\nAuthorization: Bearer sk-FAKE1\r\nAccept-Encoding: gzip\r\nConnection: keep-alive\r\nProxy-Authorization: x\r\n\r\n").unwrap();
        assert_eq!(h, "POST /v1?key=sk-real%2B1&a=1 HTTP/1.1\r\nHost: API.example.com:443\r\nAuthorization: Bearer sk-real+1\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n");
        assert_eq!(hide, ["sk-real%2B1", "sk-real+1"]);
        // As curl does it with a name and a password.
        let (h, hide) = go(&format!("GET / HTTP/1.1\r\nHost: api.example.com\r\nauthorization: Basic {}\r\n\r\n", B64.encode("sk-FAKE1:"))).unwrap();
        assert!(h.contains(&format!("authorization: Basic {}\r\n", B64.encode("sk-real+1:"))) && hide.contains(&B64.encode("sk-real+1:")));
        // A connection that becomes something else stays open.
        assert!(go("GET / HTTP/1.1\r\nHost: api.example.com\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n").unwrap().0.contains("Connection: Upgrade\r\n"));
        for bad in [
            "GET / HTTP/1.1\r\nHost: evil.example\r\nAuthorization: sk-FAKE1\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: api.example.com\r\nHost: evil.example\r\n\r\n",
            "GET / HTTP/1.1\r\nAuthorization: sk-FAKE1\r\n\r\n",
            "GET https://evil.example/ HTTP/1.1\r\nHost: api.example.com\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: api.example.com\r\n X: y\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: api.example.com\r\nA: b\nHost: evil.example\r\n\r\n",
            "GET / HTTP/1.1\r\nHost : api.example.com\r\n\r\n",
            "PRI * HTTP/2.0\r\n\r\n",
        ] {
            assert!(go(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn no_answer_brings_the_key_back() {
        let all = b"a sk-real+1 b sk-real+2 sk-real+1sk-real+1 sk-re";
        for cut in 0..all.len() {
            let mut h = Hide { what: vec![Text::new("sk-real+1".into())], held: vec![] };
            let mut out = h.pass(&all[..cut], false);
            out.extend(h.pass(&all[cut..], false));
            assert!(out.ends_with(b" "), "the beginning waits");
            out.extend(h.pass(&[], true));
            assert_eq!(String::from_utf8(out).unwrap(), "a ********* b sk-real+2 ****************** sk-re");
        }
        // Nothing waits that cannot be the beginning of one, so words come at once.
        assert_eq!(Hide { what: vec![Text::new("sk-real+1".into())], held: vec![] }.pass(b"data: hello\n\n", false), b"data: hello\n\n");
    }

    #[test]
    fn what_a_program_gets_begins_like_the_real_one() {
        let begin = |t: &str| stand_in(t).split("SYNAGYVAULT").next().unwrap().to_string();
        assert_eq!(begin("sk-or-v1-0123456789abcdef0123456789"), "sk-or-v1-");
        assert_eq!(begin(concat!("ghp", "_0123456789abcdef0123456789")), "ghp_");
        assert_eq!(begin("sk_live_0123456789abcdef0123"), "sk_live_");
        assert_eq!(begin("AIzaSy0123456789abcdef0123456789"), "");
        assert_eq!(begin("a-b-c-d"), "");
        assert_ne!(stand_in("x"), stand_in("x"));
    }

    #[test]
    fn times_are_those_of_the_calendar() {
        for (t, want) in [(0, "700101000000Z"), (951_782_400, "000229000000Z"), (1_798_587_279, "261229233439Z"), (2_524_607_999, "491231235959Z")] {
            assert_eq!(&when(t)[2..], want.as_bytes());
        }
    }

    /// A server that says back what it was told, and programs that go there through the broker.
    #[test]
    fn programs_reach_their_server_and_never_see_the_key() {
        let ca = Pair::new();
        let pair = Pair::new();
        let ca_der = certificate(&ca, &ca, None);
        let provider = provider();
        let chain = vec![CertificateDer::from(certificate(&pair, &ca, Some("localhost")))];
        let conf = Arc::new(ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(chain, PrivateKeyDer::Pkcs8(pair.pkcs8.clone().into())).unwrap());
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let heard = Arc::new(Mutex::new(vec![]));
        let to = heard.clone();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let (conf, to) = (conf.clone(), to.clone());
                std::thread::spawn(move || {
                    let mut t = ServerConnection::new(conf).unwrap();
                    let mut s = rustls::Stream::new(&mut t, &mut c);
                    let (h, mut body) = head(&mut s)?;
                    let h = String::from_utf8(h).unwrap();
                    let n: usize = h.to_lowercase().split("content-length: ").nth(1).map_or(0, |t| t.split("\r\n").next().unwrap().parse().unwrap());
                    let mut part = [0; 4096];
                    while body.len() < n {
                        let k = s.read(&mut part).unwrap();
                        body.extend(&part[..k]);
                    }
                    to.lock().unwrap().push(h.clone());
                    let text = format!("{h}|{}", body.len());
                    write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len()).unwrap();
                    s.conn.send_close_notify();
                    s.flush().ok()
                });
            }
        });

        let b = Broker::new(&[CertificateDer::from(ca_der.clone())]).unwrap();
        let named = format!("localhost:{port}");
        let run = Arc::new(Run { swaps: vec![Swap { hosts: vec![named.clone()], ..swap("sk-FAKE1", "sk-the-real-one") }], alive: AtomicBool::new(true), came: AtomicBool::new(false) });
        b.runs.lock().unwrap().insert("word".into(), run.clone());
        b.runs.lock().unwrap().insert("none".into(), Arc::new(Run { swaps: vec![], alive: AtomicBool::new(true), came: AtomicBool::new(false) }));
        let dir = std::env::temp_dir().join(format!("scode-broker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ours"), &b.pem).unwrap();
        std::fs::write(dir.join("theirs"), pem(&ca_der)).unwrap();
        std::fs::write(dir.join("large"), vec![b'x'; 3_000_000]).unwrap();
        // The curl of Windows also wants to ask whether the certificates still hold.
        const BEST: &[&str] = if cfg!(windows) { &["--ssl-revoke-best-effort"] } else { &[] };
        let curl = |word: &str, trust: &str, more: &[&str]| {
            let o = std::process::Command::new("curl").args(["-sS", "-m", "20", "-x", &format!("http://vault:{word}@127.0.0.1:{}", b.port), "--cacert"]).arg(dir.join(trust)).args(["-H", "Authorization: Bearer sk-FAKE1"]).args(BEST).args(more).arg(format!("https://{named}/v1")).current_dir(&dir).env_remove("NO_PROXY").env_remove("no_proxy").output().unwrap();
            (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr))
        };
        let (ok, t) = curl("word", "ours", &[]);
        assert!(ok && t.contains("Bearer ***************\r\n"), "{t}");
        assert!(heard.lock().unwrap()[0].contains("Authorization: Bearer sk-the-real-one\r\n"));
        // Much at once, in both directions.
        let (ok, t) = curl("word", "ours", &["--data-binary", "@large"]);
        assert!(ok && t.ends_with("|3000000"), "{}", &t[t.len().saturating_sub(300)..]);
        // Not a server of this key: the program talks to the real one, and all it has is the stand-in.
        let (ok, t) = curl("none", "theirs", &[]);
        assert!(ok && t.contains("Bearer sk-FAKE1"), "{t}");
        // Nobody gets in without a word, and none works any longer than its program.
        assert!(!curl("other", "ours", &[]).0);
        assert!(run.came.load(Relaxed));
        run.alive.store(false, Relaxed);
        b.runs.lock().unwrap().remove("word");
        assert!(!curl("word", "ours", &[]).0);
        assert_eq!(heard.lock().unwrap().iter().filter(|h| h.contains("sk-the-real-one")).count(), 2);

        // A server with a certificate that nobody knows never hears the key.
        let b = Broker::new(&[]).unwrap();
        b.runs.lock().unwrap().insert("word".into(), Arc::new(Run { swaps: vec![Swap { hosts: vec![named.clone()], ..swap("sk-FAKE1", "sk-the-real-one") }], alive: AtomicBool::new(true), came: AtomicBool::new(false) }));
        std::fs::write(dir.join("ours"), &b.pem).unwrap();
        let o = std::process::Command::new("curl").args(["-sS", "-m", "20", "-x", &format!("http://vault:word@127.0.0.1:{}", b.port), "--cacert", "ours", "-H", "Authorization: Bearer sk-FAKE1", &format!("https://{named}/")]).args(BEST).current_dir(&dir).output().unwrap();
        assert!(String::from_utf8_lossy(&o.stdout).contains("cannot be reached"), "{o:?}");
        assert_eq!(heard.lock().unwrap().iter().filter(|h| h.contains("sk-the-real-one")).count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
