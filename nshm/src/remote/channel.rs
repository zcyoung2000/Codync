//! Blocking, bounded official v1 encrypted channel. One owner serializes writes.
//! Reconnect by making a fresh Channel; never replay a mutation after a lost reply.
//! A pinned-host signature failure is terminal and cannot trigger route fallback.

use super::cloud::DeviceIdentity;
use super::{APP_HEADER, endpoint, protocol};
use anyhow::{Result, bail, ensure};
use reqwest::Url;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest as _;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};
use x25519_dalek::StaticSecret;

const MAX_INNER: usize = 16 * 1024 * 1024;
const MAX_OUTBOUND: usize = 8 * 1024 * 1024;
const MAX_WS: usize = 1024 * 1024;

#[derive(Clone)]
pub struct PinnedComputer {
    pub id: String,
    pub sign_key: [u8; 32],
}
impl PinnedComputer {
    /// Input must come from a pairing QR or a trusted account's signed computer list.
    pub fn new(id: &str, sign_key: &str) -> Result<Self> {
        let sign_key = protocol::unb64_n(sign_key)?;
        ensure!(
            protocol::computer_id(&sign_key) == id,
            "computer ID doesn't match its pinned key"
        );
        ed25519_dalek::VerifyingKey::from_bytes(&sign_key)?;
        Ok(Self {
            id: id.into(),
            sign_key,
        })
    }
}

pub struct DeviceHandshake {
    computer: PinnedComputer,
    device_key: [u8; 32],
    ephemeral: StaticSecret,
    nonce: [u8; 32],
    pub hello: Value,
}
impl DeviceHandshake {
    pub fn new(computer: &PinnedComputer, identity: &DeviceIdentity, pair: bool) -> Self {
        Self::with_material(
            computer,
            identity,
            pair,
            protocol::random(),
            protocol::random(),
        )
    }
    fn with_material(
        computer: &PinnedComputer,
        identity: &DeviceIdentity,
        pair: bool,
        ephemeral: [u8; 32],
        nonce: [u8; 32],
    ) -> Self {
        let ephemeral = StaticSecret::from(ephemeral);
        let device_key = identity.public_key();
        let public = protocol::x25519_pub(&ephemeral);
        let signature = identity.sign(&protocol::hs1_input(
            &protocol::computer_id_raw(&computer.sign_key),
            &device_key,
            &public,
            &nonce,
        ));
        let mut hello = json!({"t": "hello", "v": 1, "dk": protocol::b64(&device_key), "ek": protocol::b64(&public), "n": protocol::b64(&nonce), "sig": protocol::b64(&signature)});
        if pair {
            hello["pair"] = true.into();
        }
        Self {
            computer: computer.clone(),
            device_key,
            ephemeral,
            nonce,
            hello,
        }
    }
    pub fn finish(self, welcome: &Value) -> Result<FrameCodec> {
        ensure!(
            welcome["t"] == "welcome" && welcome["v"] == 1,
            "invalid channel welcome"
        );
        let public = protocol::unb64_n(welcome["ek"].as_str().unwrap_or_default())?;
        let sig = protocol::unb64_n(welcome["sig"].as_str().unwrap_or_default())?;
        let transcript = protocol::transcript_hash(
            &protocol::computer_id_raw(&self.computer.sign_key),
            &self.device_key,
            &protocol::x25519_pub(&self.ephemeral),
            &self.nonce,
            &public,
        );
        protocol::verify(&self.computer.sign_key, &transcript, &sig).map_err(|_| {
            anyhow::anyhow!(
                "computer identity verification failed; do not retry with another route or key"
            )
        })?;
        let shared = protocol::x25519(&self.ephemeral, &public)?;
        let keys = protocol::channel_keys(&shared, &transcript);
        Ok(FrameCodec {
            send: protocol::Sealer::new(keys.d2h),
            recv: protocol::Opener::new(keys.h2d, MAX_INNER),
            failed: false,
        })
    }
}

pub struct FrameCodec {
    send: protocol::Sealer,
    recv: protocol::Opener,
    failed: bool,
}
impl FrameCodec {
    pub fn seal(&mut self, value: &Value) -> Result<Vec<Value>> {
        ensure!(!self.failed, "channel codec is closed");
        let bytes = serde_json::to_vec(value)?;
        ensure!(bytes.len() <= MAX_OUTBOUND, "outbound message too large");
        self.send.seal(&bytes).ok_or_else(|| {
            self.failed = true;
            anyhow::anyhow!("channel must rekey")
        })
    }
    /// Any bad tag/counter/JSON permanently poisons this codec; discard the connection.
    pub fn open(&mut self, frame: &Value) -> Result<Option<Value>> {
        ensure!(!self.failed, "channel codec is closed");
        let result = (|| {
            ensure!(
                frame["d"].as_str().is_some_and(|s| s.len() <= MAX_WS),
                "encrypted frame too large"
            );
            let Some(bytes) = self
                .recv
                .open(frame)
                .map_err(|_| anyhow::anyhow!("invalid encrypted frame"))?
            else {
                return Ok(None);
            };
            Ok(Some(
                serde_json::from_slice(&bytes)
                    .map_err(|_| anyhow::anyhow!("invalid inner JSON"))?,
            ))
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}

pub struct Channel {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    codec: FrameCodec,
    next_id: u32,
    pending: BTreeMap<u32, bool>, // true = subscription
    events: VecDeque<Value>,
    pair: bool,
    closed: bool,
    created: Instant,
    relay: bool,
    last_ping: Instant,
    last_received: Instant,
}
impl Channel {
    /// HTTP base → ws(s) /channel?v=1. Plain LAN websocket is explicit: the inner
    /// channel always authenticates the pinned Host and encrypts every RPC.
    pub fn direct(
        base: &str,
        computer: &PinnedComputer,
        identity: &DeviceIdentity,
        pair: bool,
    ) -> Result<Self> {
        let mut url = Url::parse(base)?;
        ensure!(
            url.username().is_empty()
                && url.password().is_none()
                && url.host_str().is_some()
                && url.fragment().is_none()
                && url.query().is_none()
                && matches!(url.scheme(), "http" | "https"),
            "invalid direct Host URL"
        );
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme)
            .map_err(|_| anyhow::anyhow!("invalid direct scheme"))?;
        url.set_path("/channel");
        url.set_query(Some("v=1"));
        Self::connect(
            url.as_str().into_client_request()?,
            computer,
            identity,
            pair,
            false,
        )
    }
    pub fn relay(
        cloud: &str,
        computer: &PinnedComputer,
        identity: &DeviceIdentity,
        pairing_code: Option<&str>,
    ) -> Result<Self> {
        let mut url = endpoint(cloud)?.join(&format!("v1/relay/device/{}", computer.id))?;
        url.query_pairs_mut().append_pair("v", "1");
        if let Some(code) = pairing_code {
            url.query_pairs_mut()
                .append_pair("pair", &protocol::offer_id(&protocol::unb64_n(code)?));
        }
        let header = identity.signature_header("GET", &url, b"");
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme)
            .map_err(|_| anyhow::anyhow!("invalid relay scheme"))?;
        let mut request = url.as_str().into_client_request()?;
        request.headers_mut().insert("Codync-Sig", header.parse()?);
        request
            .headers_mut()
            .insert("Codync-App", APP_HEADER.parse()?);
        Self::connect(request, computer, identity, pairing_code.is_some(), true)
    }
    fn connect(
        request: tungstenite::handshake::client::Request,
        computer: &PinnedComputer,
        identity: &DeviceIdentity,
        pair: bool,
        relay: bool,
    ) -> Result<Self> {
        let uri = request.uri();
        let host = uri
            .host()
            .ok_or_else(|| anyhow::anyhow!("missing channel host"))?;
        let port = uri
            .port_u16()
            .unwrap_or(if uri.scheme_str() == Some("wss") {
                443
            } else {
                80
            });
        let mut stream = None;
        for address in (host.trim_matches(['[', ']']), port).to_socket_addrs()? {
            if let Ok(tcp) = TcpStream::connect_timeout(&address, Duration::from_secs(5)) {
                stream = Some(tcp);
                break;
            }
        }
        let stream = stream.ok_or_else(|| anyhow::anyhow!("channel is unreachable"))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_WS))
            .max_frame_size(Some(MAX_WS));
        // client_tls does not follow redirects, so neither signing credentials nor authority can migrate.
        let (mut socket, _) =
            tungstenite::client_tls_with_config(request, stream, Some(config), None)
                .map_err(|_| anyhow::anyhow!("channel WebSocket upgrade failed"))?;
        let deadline = Instant::now() + Duration::from_secs(10);
        if relay {
            loop {
                let wire = read_wire(&mut socket, deadline)?;
                if wire["t"] == "presence" {
                    ensure!(wire["online"] == true, "remote computer is offline");
                    break;
                }
            }
        }
        let handshake = DeviceHandshake::new(computer, identity, pair);
        socket.send(Message::Text(handshake.hello.to_string().into()))?;
        let wire = read_wire(&mut socket, deadline)?;
        let codec = match wire["t"].as_str() {
            Some("welcome") => handshake.finish(&wire)?,
            Some("reject") => bail!("channel handshake refused (unauthenticated rejection)"),
            Some("presence") if wire["online"] != true => bail!("remote computer went offline"),
            _ => bail!("unexpected handshake message"),
        };
        Ok(Self {
            socket,
            codec,
            next_id: 1,
            pending: BTreeMap::new(),
            events: VecDeque::new(),
            pair,
            closed: false,
            created: Instant::now(),
            relay,
            last_ping: Instant::now(),
            last_received: Instant::now(),
        })
    }
    fn write_inner(&mut self, value: &Value) -> Result<()> {
        ensure!(
            !self.closed && self.created.elapsed() < Duration::from_secs(24 * 3600),
            "channel must reconnect"
        );
        let frames = self.codec.seal(value)?;
        for frame in frames {
            if self
                .socket
                .send(Message::Text(frame.to_string().into()))
                .is_err()
            {
                self.closed = true;
                bail!("channel write failed; mutation outcome may be unknown");
            }
        }
        Ok(())
    }
    fn id(&mut self) -> Result<u32> {
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("channel request IDs exhausted"))?;
        Ok(id)
    }
    pub fn request(&mut self, method: &str, body: Value) -> Result<u32> {
        ensure!(
            self.pending.values().filter(|&&sub| !sub).count() < 32,
            "too many pending channel requests"
        );
        ensure!(
            !self.pair || method == "pair",
            "a pairing channel only permits pair"
        );
        let id = self.id()?;
        self.write_inner(&json!({"id": id, "m": method, "b": body}))?;
        self.pending.insert(id, false);
        Ok(id)
    }
    pub fn subscribe_events(&mut self, since: i64) -> Result<u32> {
        ensure!(
            !self.pair && self.pending.values().filter(|&&sub| sub).count() < 4,
            "subscription unavailable"
        );
        let id = self.id()?;
        self.write_inner(
            &json!({"id": id, "sub": "events", "b": {"since": since, "client": "desktop"}}),
        )?;
        self.pending.insert(id, true);
        Ok(id)
    }
    pub fn cancel(&mut self, id: u32) -> Result<()> {
        self.write_inner(&json!({"id": id, "cancel": true}))
    }
    pub fn receive(&mut self, timeout: Duration) -> Result<Value> {
        if let Some(event) = self.events.pop_front() {
            return Ok(event);
        }
        let result = self.read_inner(Instant::now() + timeout);
        if result.is_err() {
            self.close();
        }
        result
    }
    /// Pump subscriptions/relay heartbeat without treating ordinary idle as disconnect.
    /// Authentication, framing and presence errors remain terminal. No RPC is retried.
    pub fn poll(&mut self, timeout: Duration) -> Result<Option<Value>> {
        if let Some(event) = self.events.pop_front() {
            return Ok(Some(event));
        }
        match self.read_inner(Instant::now() + timeout) {
            Ok(inner) => Ok(Some(inner)),
            Err(error) if error.is::<WireTimeout>() => Ok(None),
            Err(error) => Err(error),
        }
    }
    fn read_inner(&mut self, deadline: Instant) -> Result<Value> {
        ensure!(!self.closed, "channel is closed");
        let result = (|| loop {
            ensure!(
                self.created.elapsed() < Duration::from_secs(24 * 3600),
                "channel must rekey"
            );
            if self.relay && self.last_ping.elapsed() >= Duration::from_secs(30) {
                self.socket.send(Message::Text("{\"t\":\"ping\"}".into()))?;
                self.last_ping = Instant::now();
            }
            ensure!(
                !self.relay || self.last_received.elapsed() < Duration::from_secs(75),
                "relay is silent"
            );
            let slice = if self.relay {
                deadline
                    .min(self.last_ping + Duration::from_secs(30))
                    .min(self.last_received + Duration::from_secs(75))
            } else {
                deadline
            };
            let wire = match read_wire(&mut self.socket, slice) {
                Err(error) if error.is::<WireTimeout>() && Instant::now() < deadline => continue,
                result => result?,
            };
            self.last_received = Instant::now();
            match wire["t"].as_str() {
                Some("f") => {
                    if let Some(inner) = self.codec.open(&wire)? {
                        if let Some(id) = inner["id"].as_u64().and_then(|id| u32::try_from(id).ok())
                            && (inner.get("ok").is_some()
                                || inner.get("err").is_some()
                                || inner["end"] == true)
                        {
                            self.pending.remove(&id);
                        }
                        return Ok(inner);
                    }
                }
                Some("pong") => {}
                // Presence invalidates the old keys, even when it says online:true.
                Some("presence") => {
                    bail!("relay presence changed; reconnect with fresh channel keys")
                }
                _ => bail!("unexpected channel wire message"),
            }
        })();
        if result
            .as_ref()
            .is_err_and(|error| !error.is::<WireTimeout>())
        {
            self.closed = true;
            let _ = self.socket.close(None);
        }
        result
    }
    pub fn call(&mut self, method: &str, body: Value, timeout: Duration) -> Result<Value> {
        let id = self.request(method, body)?;
        let deadline = Instant::now() + timeout;
        loop {
            let inner = match self.read_inner(deadline) {
                Ok(inner) => inner,
                Err(error) => {
                    self.close();
                    return Err(error);
                }
            };
            if inner["id"] == id {
                if let Some(value) = inner.get("ok") {
                    return Ok(value.clone());
                }
                if let Some(error) = inner.get("err") {
                    bail!(
                        "Host refused channel request (status {})",
                        error["status"].as_u64().unwrap_or(500)
                    );
                }
            }
            // Bounded queue preserves interleaved subscription events without unbounded memory.
            if self.events.len() >= 1024 {
                self.closed = true;
                bail!("channel event consumer is too slow; resync required");
            }
            self.events.push_back(inner);
        }
    }
    pub fn close(&mut self) {
        self.closed = true;
        let _ = self.socket.close(None);
    }
}
impl Drop for Channel {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Debug)]
struct WireTimeout;
impl std::fmt::Display for WireTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("channel deadline exceeded")
    }
}
impl std::error::Error for WireTimeout {}

fn read_wire(
    socket: &mut WebSocket<MaybeTlsStream<TcpStream>>,
    deadline: Instant,
) -> Result<Value> {
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(WireTimeout.into());
        }
        match socket.get_mut() {
            MaybeTlsStream::Plain(stream) => stream.set_read_timeout(Some(remaining))?,
            MaybeTlsStream::Rustls(stream) => stream.sock.set_read_timeout(Some(remaining))?,
            _ => bail!("unsupported channel TLS backend"),
        }
        let message = match socket.read() {
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(WireTimeout.into());
            }
            result => result.map_err(|_| anyhow::anyhow!("channel closed"))?,
        };
        match message {
            Message::Text(text) => {
                return serde_json::from_str(text.as_str())
                    .map_err(|_| anyhow::anyhow!("invalid channel JSON"));
            }
            Message::Ping(_) => {
                socket.flush()?;
            }
            Message::Pong(_) => {}
            Message::Close(_) => bail!("channel closed by peer"),
            _ => bail!("channel requires text messages"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_heartbeat_uses_exact_wire_and_new_presence_discards_old_keys() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let cloud = format!("http://{}", listener.local_addr().unwrap());
        let host = ed25519_dalek::SigningKey::from_bytes(&[1; 32]);
        let sign_key = host.verifying_key().to_bytes();
        let computer =
            PinnedComputer::new(&protocol::computer_id(&sign_key), &protocol::b64(&sign_key))
                .unwrap();
        let identity = DeviceIdentity::from_seed([3; 32]);
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            socket
                .send(Message::Text("{\"t\":\"presence\",\"online\":true}".into()))
                .unwrap();
            let hello: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            let dk = protocol::unb64_n(hello["dk"].as_str().unwrap()).unwrap();
            let ek = protocol::unb64_n(hello["ek"].as_str().unwrap()).unwrap();
            let nonce = protocol::unb64_n(hello["n"].as_str().unwrap()).unwrap();
            let ephemeral = StaticSecret::from([5; 32]);
            let public = protocol::x25519_pub(&ephemeral);
            let th = protocol::transcript_hash(
                &protocol::computer_id_raw(&sign_key),
                &dk,
                &ek,
                &nonce,
                &public,
            );
            let keys = protocol::channel_keys(&protocol::x25519(&ephemeral, &ek).unwrap(), &th);
            socket.send(Message::Text(json!({"t":"welcome","v":1,"ek":protocol::b64(&public),"sig":protocol::b64(&protocol::sign(&host,&th))}).to_string().into())).unwrap();
            let request: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            let mut opener = protocol::Opener::new(keys.d2h, MAX_OUTBOUND);
            let request: Value =
                serde_json::from_slice(&opener.open(&request).unwrap().unwrap()).unwrap();
            assert_eq!(request["m"], "hello");
            assert_eq!(
                socket.read().unwrap().to_text().unwrap(),
                "{\"t\":\"ping\"}"
            );
            socket
                .send(Message::Text("{\"t\":\"pong\"}".into()))
                .unwrap();
            let response = json!({"id":request["id"],"ok":{"name":"isolated heartbeat host"}});
            let mut sealer = protocol::Sealer::new(keys.h2d);
            for frame in sealer
                .seal(&serde_json::to_vec(&response).unwrap())
                .unwrap()
            {
                socket
                    .send(Message::Text(frame.to_string().into()))
                    .unwrap();
            }
            socket
                .send(Message::Text("{\"t\":\"presence\",\"online\":true}".into()))
                .unwrap();
        });
        let mut channel = Channel::relay(&cloud, &computer, &identity, None).unwrap();
        channel.last_ping = Instant::now() - Duration::from_secs(31);
        assert_eq!(
            channel
                .call("hello", json!({}), Duration::from_secs(3))
                .unwrap()["name"],
            "isolated heartbeat host"
        );
        assert!(channel.receive(Duration::from_secs(3)).is_err());
        assert!(
            channel
                .call("hello", json!({}), Duration::from_secs(3))
                .is_err()
        );
        server.join().unwrap();
    }

    #[test]
    fn device_handshake_matches_official_vector_and_rejects_a_changed_identity() {
        let vectors: Value = serde_json::from_str(include_str!(
            "../../../official-electron/docs/reference/fixtures/remote-relay-vectors.json"
        ))
        .unwrap();
        let host = PinnedComputer::new(
            vectors["keys"]["computerId"].as_str().unwrap(),
            vectors["keys"]["hostSignPub"].as_str().unwrap(),
        )
        .unwrap();
        let identity = DeviceIdentity::from_seed([3; 32]);
        let handshake = DeviceHandshake::with_material(&host, &identity, false, [4; 32], [6; 32]);
        assert_eq!(handshake.hello["sig"], vectors["handshake"]["hs1Sig"]);
        let welcome = json!({"t": "welcome", "v": 1, "ek": vectors["handshake"]["hostEphPub"], "sig": vectors["handshake"]["hs2Sig"]});
        let mut codec = handshake.finish(&welcome).unwrap();
        let incoming = json!({"t": "f", "c": 0, "d": vectors["frames"][1]["d"]});
        assert_eq!(
            codec.open(&incoming).unwrap().unwrap(),
            json!({"id": 1, "ok": {"name": "Mac"}})
        );
        assert!(codec.open(&incoming).is_err());
        assert!(
            codec.seal(&json!({})).is_err(),
            "a replay poisons the codec"
        );
        let mut bad = welcome;
        bad["sig"] = protocol::b64(&[0; 64]).into();
        assert!(
            DeviceHandshake::with_material(&host, &identity, false, [4; 32], [6; 32])
                .finish(&bad)
                .is_err()
        );
    }
}
