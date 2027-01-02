//! Tor for private tabs: Arti, the Tor Project's client written in Rust, behind a SOCKS proxy that
//! only this phone can reach. The engine is told to send private tabs there; Arti does the rest.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use arti_client::config::TorClientConfigBuilder;
use arti_client::{IsolationToken, StreamPrefs, TorClient};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tor_rtcompat::PreferredRuntime;

const STARTING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(STARTING);
static PORT: OnceLock<u16> = OnceLock::new();

type Client = Option<Arc<TorClient<PreferredRuntime>>>;

/// Starts Tor once and returns the local SOCKS port, or 0 if even that could not be opened.
/// Connections made before Tor is ready wait for it; none ever goes out any other way.
pub fn start(dir: &Path) -> u16 {
    *PORT.get_or_init(|| {
        let Ok(socket) = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else { return 0 };
        let (Ok(address), Ok(())) = (socket.local_addr(), socket.set_nonblocking(true)) else { return 0 };
        let dir = dir.join("tor");
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
            match runtime {
                Ok(runtime) => runtime.block_on(serve(socket, dir)),
                Err(_) => STATE.store(FAILED, Ordering::SeqCst),
            }
        });
        address.port()
    })
}

/// 0 while connecting, 1 once Tor is usable, 2 if it could not connect.
pub fn state() -> u8 {
    STATE.load(Ordering::SeqCst)
}

async fn connect(dir: PathBuf) -> Result<Arc<TorClient<PreferredRuntime>>, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut config = TorClientConfigBuilder::from_directories(dir.join("state"), dir.join("cache"));
    // The folder is private to the app; the usual Unix owner checks do not fit a phone.
    config.storage().permissions().dangerously_trust_everyone();
    config.address_filter().allow_onion_addrs(true);
    let config = config.build().map_err(|e| e.to_string())?;
    TorClient::create_bootstrapped(config).await.map_err(|e| e.to_string())
}

async fn serve(socket: std::net::TcpListener, dir: PathBuf) {
    let Ok(listener) = TcpListener::from_std(socket) else {
        STATE.store(FAILED, Ordering::SeqCst);
        return;
    };
    let (ready, client) = watch::channel::<Client>(None);
    tokio::spawn(async move {
        // A phone may be offline for a while, so keep trying.
        loop {
            match connect(dir.clone()).await {
                Ok(client) => {
                    STATE.store(READY, Ordering::SeqCst);
                    let _ = ready.send(Some(client));
                    // Kept alive for as long as the app runs.
                    std::future::pending::<()>().await;
                }
                Err(why) => {
                    eprintln!("Tor: {why}");
                    STATE.store(FAILED, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                }
            }
        }
    });
    let mut sites = std::collections::HashMap::<String, IsolationToken>::new();
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            continue;
        };
        let mut stream = stream;
        let Ok(Some((host, port))) = asked(&mut stream).await else { continue };
        // Each address gets circuits of its own, so one exit does not see them all together.
        let token = *sites.entry(host.clone()).or_insert_with(IsolationToken::new);
        let client = client.clone();
        tokio::spawn(relay(stream, host, port, token, client));
    }
}

/// Reads a SOCKS5 greeting and CONNECT request. None for anything else.
async fn asked(stream: &mut TcpStream) -> std::io::Result<Option<(String, u16)>> {
    let mut head = [0; 2];
    stream.read_exact(&mut head).await?;
    if head[0] != 5 {
        return Ok(None);
    }
    let mut methods = vec![0; head[1] as usize];
    stream.read_exact(&mut methods).await?;
    stream.write_all(&[5, 0]).await?;
    let mut request = [0; 4];
    stream.read_exact(&mut request).await?;
    if request[..2] != [5, 1] {
        return Ok(None);
    }
    let host = match request[3] {
        1 => {
            let mut ip = [0; 4];
            stream.read_exact(&mut ip).await?;
            Ipv4Addr::from(ip).to_string()
        }
        3 => {
            let mut name = vec![0; stream.read_u8().await? as usize];
            stream.read_exact(&mut name).await?;
            let Ok(name) = String::from_utf8(name) else { return Ok(None) };
            name
        }
        4 => {
            let mut ip = [0; 16];
            stream.read_exact(&mut ip).await?;
            Ipv6Addr::from(ip).to_string()
        }
        _ => return Ok(None),
    };
    let port = stream.read_u16().await?;
    Ok(Some((host, port)))
}

async fn relay(mut near: TcpStream, host: String, port: u16, token: IsolationToken, mut client: watch::Receiver<Client>) {
    let client = match client.wait_for(Option::is_some).await {
        Ok(found) => found.clone(),
        Err(_) => return,
    };
    let Some(client) = client else { return };
    let mut prefs = StreamPrefs::new();
    prefs.set_isolation(token);
    match client.connect_with_prefs((host.as_str(), port), &prefs).await {
        Ok(mut far) => {
            if near.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.is_ok() {
                let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
            }
        }
        // "Host unreachable". The engine shows its error page; it does not go around Tor.
        Err(_) => {
            let _ = near.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    /// Talks to the real Tor network, so it only runs when asked: cargo test -- --ignored
    #[test]
    #[ignore]
    fn a_request_leaves_through_tor() {
        let dir = std::env::temp_dir().join(format!("volo-tor-{}", std::process::id()));
        let port = super::start(&dir);
        assert!(port != 0);
        let mut socks = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        socks.set_read_timeout(Some(std::time::Duration::from_secs(240))).unwrap();
        socks.write_all(&[5, 1, 0]).unwrap();
        let mut hello = [0; 2];
        socks.read_exact(&mut hello).unwrap();
        let host = b"check.torproject.org";
        let mut request = vec![5, 1, 0, 3, host.len() as u8];
        request.extend_from_slice(host);
        request.extend_from_slice(&80u16.to_be_bytes());
        socks.write_all(&request).unwrap();
        let mut reply = [0; 10];
        socks.read_exact(&mut reply).unwrap();
        assert_eq!(reply[1], 0, "Tor could not connect");
        socks.write_all(b"GET /api/ip HTTP/1.1\r\nHost: check.torproject.org\r\nConnection: close\r\n\r\n").unwrap();
        let mut answer = String::new();
        socks.read_to_string(&mut answer).unwrap();
        println!("{answer}");
        assert_eq!(super::state(), 1);
    }
}
