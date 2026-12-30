//! A per-launch, loopback-only SOCKS5 CONNECT server for Electron.
//! The child never receives upstream credentials. Only the configured proxy
//! is dialled, including when a handshake fails or the destination is a name.
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use percent_encoding::percent_decode_str;
use std::{
    fmt,
    net::{Ipv4Addr, Ipv6Addr},
    sync::{Arc, Once},
    time::Duration,
};
use tokio::{
    io::{
        copy_bidirectional, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt,
        BufReader,
    },
    net::{TcpListener, TcpStream},
    runtime::{Builder, Runtime},
    sync::Semaphore,
    time::timeout,
};
use tokio_native_tls::{native_tls, TlsConnector};

const AUTH_ERROR: &str = "Проверьте логин и пароль прокси · user:password@host";
const HANDSHAKE: Duration = Duration::from_secs(20);
const LIMIT: usize = 128;

fn decode(part: &str) -> Result<Vec<u8>> {
    let bytes = part.as_bytes();
    for (i, &byte) in bytes.iter().enumerate() {
        if byte == b'%' {
            ensure!(
                bytes
                    .get(i + 1..i + 3)
                    .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit)),
                "В URL прокси замените знак % на %25"
            );
        }
    }
    Ok(percent_decode_str(part).collect())
}

pub(crate) fn credentials(auth: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    let (user, password) = auth.split_once(':').context(AUTH_ERROR)?;
    let (user, password) = (decode(user)?, decode(password)?);
    ensure!(
        (1..=255).contains(&user.len())
            && (1..=255).contains(&password.len())
            && !user.contains(&b':'),
        AUTH_ERROR
    );
    Ok((user, password))
}

enum Protocol {
    Socks(Vec<u8>),
    Http {
        basic: String,
        tls: Option<TlsConnector>,
    },
}

struct Upstream {
    host: String,
    port: u16,
    protocol: Protocol,
}

// RFC 1928, section 6. Keep the upstream reply code for the local client.
#[derive(Debug)]
struct SocksFailure(u8);

impl fmt::Display for SocksFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.0 {
            1 => "общая ошибка прокси",
            2 => "запрещено правилами прокси",
            3 => "сеть недоступна",
            4 => "узел недоступен",
            5 => "соединение отклонено",
            6 => "истёк TTL",
            7 => "команда не поддерживается",
            8 => "тип адреса не поддерживается",
            _ => "неизвестный ответ прокси",
        };
        write!(f, "SOCKS5 CONNECT 0x{:02X} — {reason}", self.0)
    }
}

impl std::error::Error for SocksFailure {}

impl Upstream {
    // The URL has already passed settings::validate_proxy.
    fn parse(url: &str) -> Result<Self> {
        let (scheme, address) = url
            .trim_end_matches('/')
            .split_once("://")
            .context(AUTH_ERROR)?;
        let (auth, server) = address.rsplit_once('@').context(AUTH_ERROR)?;
        let (mut user, password) = credentials(auth)?;
        let (host, port) = match server.rsplit_once(':').filter(|_| !server.ends_with(']')) {
            Some((h, p)) => (h, p.parse()?),
            None => (server, if scheme == "https" { 443 } else { 80 }),
        };
        let protocol = match scheme {
            "socks5" | "socks5h" => {
                let mut packet = vec![1, user.len() as u8];
                packet.extend(user);
                packet.push(password.len() as u8);
                packet.extend(password);
                Protocol::Socks(packet)
            }
            "http" | "https" => {
                user.push(b':');
                user.extend(password);
                let tls = if scheme == "https" {
                    Some(TlsConnector::from(native_tls::TlsConnector::new()?))
                } else {
                    None
                };
                Protocol::Http {
                    basic: STANDARD.encode(user),
                    tls,
                }
            }
            _ => bail!("Unknown proxy scheme"),
        };
        Ok(Self {
            host: host.trim_matches(['[', ']']).into(),
            port,
            protocol,
        })
    }

    // Retry only before reporting CONNECT success to the client. A fresh
    // connection to the same proxy cannot replay any application bytes.
    async fn tunnel(&self, dest: &Destination, debug: bool) -> Result<Box<dyn Tunnel>> {
        const BACKOFF_MS: [u64; 2] = [200, 600];
        for (i, delay) in BACKOFF_MS.into_iter().enumerate() {
            match self.connect_once(dest).await {
                Err(err) if matches!(err.downcast_ref::<SocksFailure>(), Some(SocksFailure(1))) => {
                    if debug {
                        eprintln!(
                            "ppagy: proxy {} — {err}, повтор {}/{} через {delay} мс",
                            dest.authority,
                            i + 1,
                            BACKOFF_MS.len()
                        );
                    }
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                }
                result => return result,
            }
        }
        self.connect_once(dest).await
    }

    async fn connect_once(&self, dest: &Destination) -> Result<Box<dyn Tunnel>> {
        let mut tcp = TcpStream::connect((self.host.as_str(), self.port)).await?;
        tcp.set_nodelay(true)?;
        match &self.protocol {
            Protocol::Socks(packet) => {
                // Offer username/password only (RFC 1929).
                tcp.write_all(&[5, 1, 2]).await?;
                let mut reply = [0; 2];
                tcp.read_exact(&mut reply).await?;
                ensure!(reply == [5, 2], "SOCKS5 method refused");
                tcp.write_all(packet).await?;
                tcp.read_exact(&mut reply).await?;
                ensure!(reply == [1, 0], "SOCKS5 authentication refused");
                tcp.write_all(&[5, 1, 0]).await?;
                tcp.write_all(&dest.wire).await?;
                let mut status = [0; 3];
                tcp.read_exact(&mut status).await?;
                ensure!(
                    status[0] == 5 && status[2] == 0,
                    "Invalid SOCKS5 CONNECT reply"
                );
                if status[1] != 0 {
                    return Err(SocksFailure(status[1]).into());
                }
                read_address(&mut tcp).await?; // BND.ADDR + BND.PORT
                Ok(Box::new(tcp))
            }
            Protocol::Http { basic, tls } => {
                let mut stream: Box<dyn Tunnel> = match tls {
                    Some(connector) => Box::new(connector.connect(&self.host, tcp).await?),
                    None => Box::new(tcp),
                };
                let host = &dest.authority;
                let request = format!("CONNECT {host} HTTP/1.1\r\nHost: {host}\r\nProxy-Authorization: Basic {basic}\r\n\r\n");
                stream.write_all(request.as_bytes()).await?;
                stream.flush().await?;
                let mut reader = BufReader::new(stream);
                let mut headers = Vec::new();
                // Keep bytes buffered beyond the headers for server-first protocols.
                while !headers.ends_with(b"\r\n\r\n") {
                    let left = 16384 - headers.len();
                    ensure!(
                        (&mut reader)
                            .take(left as u64)
                            .read_until(b'\n', &mut headers)
                            .await?
                            > 0,
                        "Invalid HTTP proxy response"
                    );
                }
                ensure!(
                    headers.starts_with(b"HTTP/1.1 200 ")
                        || headers.starts_with(b"HTTP/1.0 200 ")
                        || headers.starts_with(b"HTTP/1.1 200\r\n")
                        || headers.starts_with(b"HTTP/1.0 200\r\n"),
                    "HTTP tunnel refused"
                );
                Ok(Box::new(reader))
            }
        }
    }
}

trait Tunnel: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Tunnel for T {}

struct Destination {
    wire: Vec<u8>,
    authority: String,
}

async fn read_address(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let kind = stream.read_u8().await?;
    let mut addr = vec![kind];
    let len = match kind {
        1 => 4,
        4 => 16,
        3 => {
            let len = stream.read_u8().await?;
            addr.push(len);
            len as usize
        }
        _ => bail!("Unknown SOCKS address type"),
    };
    let start = addr.len();
    addr.resize(start + len + 2, 0);
    stream.read_exact(&mut addr[start..]).await?;
    Ok(addr)
}

async fn client_request(client: &mut TcpStream) -> Result<Destination> {
    ensure!(client.read_u8().await? == 5, "Expected SOCKS5");
    let mut methods = vec![0; client.read_u8().await? as usize];
    client.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        client.write_all(&[5, 255]).await?;
        bail!("Unsupported SOCKS method");
    }
    client.write_all(&[5, 0]).await?;
    let mut header = [0; 3];
    client.read_exact(&mut header).await?;
    ensure!(header == [5, 1, 0], "Only CONNECT is supported");
    let wire = read_address(client).await?;
    let (addr, port) = wire.split_at(wire.len() - 2);
    let port = u16::from_be_bytes(port.try_into()?);
    ensure!(port != 0, "Invalid port");
    let host = match addr[0] {
        1 => Ipv4Addr::from(<[u8; 4]>::try_from(&addr[1..])?).to_string(),
        4 => format!("[{}]", Ipv6Addr::from(<[u8; 16]>::try_from(&addr[1..])?)),
        _ => {
            let name = &addr[2..];
            ensure!(
                !name.is_empty()
                    && name
                        .iter()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')),
                "Invalid host"
            );
            std::str::from_utf8(name)?.to_owned()
        }
    };
    Ok(Destination {
        wire,
        authority: format!("{host}:{port}"),
    })
}

async fn serve(
    mut client: TcpStream,
    upstream: &Upstream,
    warning: &Once,
    debug: bool,
) -> Result<()> {
    client.set_nodelay(true)?;
    let Ok(Ok(dest)) = timeout(HANDSHAKE, client_request(&mut client)).await else {
        client.write_all(&[5, 1, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
        return Ok(());
    };
    let mut remote = match timeout(HANDSHAKE, upstream.tunnel(&dest, debug)).await {
        Ok(Ok(stream)) => stream,
        failure => {
            let err = match failure {
                Ok(Err(err)) => err,
                _ => anyhow::anyhow!("timeout"),
            };
            if debug {
                eprintln!("ppagy: proxy {} — {err}", dest.authority);
            } else {
                warning.call_once(|| {
                    eprintln!("ppagy: proxy connection failed ({err}). Для диагностики запустите с PPAGY_PROXY_DEBUG=1");
                });
            }
            let code = match err.downcast_ref::<SocksFailure>() {
                Some(&SocksFailure(code @ 1..=8)) => code,
                _ => 1,
            };
            client.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
            return Ok(());
        }
    };
    if debug {
        eprintln!("ppagy: proxy {} — CONNECT OK", dest.authority);
    }
    client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
    copy_bidirectional(&mut client, &mut remote).await?;
    Ok(())
}

pub(crate) struct Relay {
    pub url: String,
    // Dropping this runtime closes the listener and all outstanding tunnels.
    runtime: Runtime,
}

impl Relay {
    pub fn start(url: &str) -> Result<Self> {
        let upstream = Arc::new(Upstream::parse(url)?);
        let debug = std::env::var("PPAGY_PROXY_DEBUG").as_deref() == Ok("1");
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let listener = runtime.block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
        let url = format!("socks5://{}", listener.local_addr()?);
        runtime.spawn(async move {
            let permits = Arc::new(Semaphore::new(LIMIT));
            let warning = Arc::new(Once::new());
            loop {
                let Ok(permit) = permits.clone().acquire_owned().await else {
                    break;
                };
                let Ok((client, _)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let upstream = upstream.clone();
                let warning = warning.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ = serve(client, &upstream, &warning, debug).await;
                });
            }
        });
        Ok(Self { url, runtime })
    }

    pub fn stop(self) {
        self.runtime.shutdown_timeout(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{TcpListener as Listener, TcpStream as Stream},
        time::Instant,
    };

    const DOMAIN: &[u8] = b"\x03\x0ctest.invalid\x01\xbb";
    const WAIT: Duration = Duration::from_secs(5);

    fn read(socket: &mut Stream, expected: &[u8]) {
        let mut bytes = vec![0; expected.len()];
        socket.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, expected);
    }

    fn wait_stream(listener: &Listener) -> Stream {
        listener.set_nonblocking(true).unwrap();
        let start = Instant::now();
        loop {
            if let Ok((stream, _)) = listener.accept() {
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(WAIT)).unwrap();
                return stream;
            }
            assert!(start.elapsed() < WAIT, "missing upstream connection");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn request(relay: &Relay, addr: &[u8]) -> Stream {
        let mut stream = Stream::connect(relay.url.strip_prefix("socks5://").unwrap()).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        stream.write_all(&[5, 1, 0]).unwrap();
        read(&mut stream, &[5, 0]);
        stream.write_all(&[5, 1, 0]).unwrap();
        stream.write_all(addr).unwrap();
        stream
    }

    #[test]
    fn socks_login_tunnel_and_cleanup() {
        let proxy = Listener::bind("127.0.0.1:0").unwrap();
        let relay = Relay::start(&format!(
            "socks5h://u%40x:p%3Ass%25@{}",
            proxy.local_addr().unwrap()
        ))
        .unwrap();
        assert!(relay.url.starts_with("socks5://127.0.0.1:"));
        let mut app = request(&relay, DOMAIN);
        let mut remote = wait_stream(&proxy);
        read(&mut remote, &[5, 1, 2]);
        remote.write_all(&[5, 2]).unwrap();
        read(&mut remote, b"\x01\x03u@x\x05p:ss%");
        remote.write_all(&[1, 0]).unwrap();
        read(&mut remote, &[5, 1, 0]);
        read(&mut remote, DOMAIN);
        remote.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        read(&mut app, &[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        app.write_all(b"ping").unwrap();
        read(&mut remote, b"ping");
        remote.write_all(b"pong").unwrap();
        read(&mut app, b"pong");
        let local = app.peer_addr().unwrap();
        relay.stop();
        assert!(Stream::connect_timeout(&local, Duration::from_millis(300)).is_err());
        assert!(!matches!(app.read(&mut [0]), Ok(1)));
    }

    #[test]
    fn http_basic_ipv6_and_early_data() {
        let proxy = Listener::bind("127.0.0.1:0").unwrap();
        let relay =
            Relay::start(&format!("http://user:pass@{}", proxy.local_addr().unwrap())).unwrap();
        let mut addr = vec![4];
        addr.extend(Ipv6Addr::LOCALHOST.octets());
        addr.extend([1, 187]);
        let mut app = request(&relay, &addr);
        let mut remote = wait_stream(&proxy);
        read(&mut remote,b"CONNECT [::1]:443 HTTP/1.1\r\nHost: [::1]:443\r\nProxy-Authorization: Basic dXNlcjpwYXNz\r\n\r\n");
        remote
            .write_all(b"HTTP/1.1 200 OK\r\nX-Test: ok\r\n\r\nhello")
            .unwrap();
        read(&mut app, &[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        read(&mut app, b"hello");
        app.write_all(b"ok").unwrap();
        read(&mut remote, b"ok");
    }

    #[test]
    fn rejection_never_opens_a_tunnel() {
        let proxy = Listener::bind("127.0.0.1:0").unwrap();
        let relay = Relay::start(&format!("socks5://u:p@{}", proxy.local_addr().unwrap())).unwrap();
        let mut app = request(&relay, DOMAIN);
        let mut remote = wait_stream(&proxy);
        read(&mut remote, &[5, 1, 2]);
        remote.write_all(&[5, 2]).unwrap();
        read(&mut remote, b"\x01\x01u\x01p");
        remote.write_all(&[1, 1]).unwrap();
        read(&mut app, &[5, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(remote.read(&mut [0]).unwrap(), 0);
    }

    fn accept_socks_connect(proxy: &Listener) -> Stream {
        let mut remote = wait_stream(proxy);
        read(&mut remote, &[5, 1, 2]);
        remote.write_all(&[5, 2]).unwrap();
        read(&mut remote, b"\x01\x01u\x01p");
        remote.write_all(&[1, 0]).unwrap();
        read(&mut remote, &[5, 1, 0]);
        read(&mut remote, DOMAIN);
        remote
    }

    #[test]
    fn transient_socks_failures_keep_one_client_and_forward_data_once() {
        let proxy = Listener::bind("127.0.0.1:0").unwrap();
        let relay = Relay::start(&format!("socks5://u:p@{}", proxy.local_addr().unwrap())).unwrap();
        let mut app = request(&relay, DOMAIN);
        app.write_all(b"early data").unwrap();
        for _ in 0..2 {
            let mut failed = accept_socks_connect(&proxy);
            failed.write_all(&[5, 1, 0]).unwrap();
            assert_eq!(failed.read(&mut [0]).unwrap(), 0);
        }
        let mut remote = accept_socks_connect(&proxy);
        let ok = [5, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        remote.write_all(&ok).unwrap();
        read(&mut app, &ok);
        app.write_all(b" later").unwrap();
        read(&mut remote, b"early data later");
        remote.write_all(b"pong").unwrap();
        read(&mut app, b"pong");
    }

    #[test]
    fn persistent_socks_failure_returns_after_three_attempts() {
        let proxy = Listener::bind("127.0.0.1:0").unwrap();
        let relay =
            Relay::start(&format!("socks5h://u:p@{}", proxy.local_addr().unwrap())).unwrap();
        let mut app = request(&relay, DOMAIN);
        let failure = [5, 1, 0, 1, 0, 0, 0, 0, 0, 0];
        for _ in 0..3 {
            accept_socks_connect(&proxy).write_all(&failure).unwrap();
        }
        read(&mut app, &failure);
        assert_eq!(app.read(&mut [0]).unwrap(), 0);
    }

    #[test]
    fn socks_connect_preserves_valid_errors_after_login() {
        let proxy = Listener::bind("127.0.0.1:0").unwrap();
        let relay = Relay::start(&format!("socks5://u:p@{}", proxy.local_addr().unwrap())).unwrap();
        for (ver, rep, rsv, expected) in [
            (5, 2, 0, 2),
            (5, 4, 0, 4),
            (5, 8, 0, 8),
            (5, 0xff, 0, 1),
            (4, 0, 0, 1),
            (5, 0, 1, 1),
        ] {
            let mut app = request(&relay, DOMAIN);
            let mut remote = accept_socks_connect(&proxy);
            remote
                .write_all(&[ver, rep, rsv, 1, 0, 0, 0, 0, 0, 0])
                .unwrap();
            read(&mut app, &[5, expected, 0, 1, 0, 0, 0, 0, 0, 0]);
        }
    }

    #[test]
    fn reject_invalid_host_before_http_connect() {
        let proxy = Listener::bind("127.0.0.1:0").unwrap();
        let relay = Relay::start(&format!("http://u:p@{}", proxy.local_addr().unwrap())).unwrap();
        let mut app = request(&relay, b"\x03\x04a\r\nb\x01\xbb");
        read(&mut app, &[5, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
        proxy.set_nonblocking(true).unwrap();
        assert!(proxy.accept().is_err());
    }
}
