//! The bot itself: a TLS connection feeding the IRC session, saving after each command.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use babyface::game::Game;
use babyface::irc::{Session, Settings};
use babyface::store::Store;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

/// A server silent for this long is considered gone.
const SILENCE: Duration = Duration::from_secs(300);
const MAX_RETRY_SECS: u64 = 300;

type Error = Box<dyn std::error::Error>;

fn var(name: &str) -> Result<String, Error> {
    std::env::var(name).map_err(|_| format!("please set {name}").into())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The usual public authorities, plus the one in BABYFACE_CA for a private server.
fn tls_config() -> Result<Arc<ClientConfig>, Error> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Ok(path) = std::env::var("BABYFACE_CA") {
        roots.add(CertificateDer::from_pem_file(path)?)?;
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

fn connect(server: &str, settings: &Settings, game: &mut Game, store: &mut Store) -> Result<(), Error> {
    let host = server.rsplit_once(':').ok_or("BABYFACE_SERVER must be host:port")?.0;
    let name = ServerName::try_from(host.trim_matches(['[', ']']).to_string())?;
    let socket = TcpStream::connect(server)?;
    socket.set_read_timeout(Some(SILENCE))?;
    socket.set_write_timeout(Some(SILENCE))?;
    let tls = StreamOwned::new(ClientConnection::new(tls_config()?, name)?, socket);
    let mut reader = BufReader::new(tls);
    let mut session = Session::new(settings.clone());
    send(reader.get_mut(), &session.hello())?;

    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Err("the server closed the connection".into());
        }
        let step = session.receive(game, &String::from_utf8_lossy(&line), now())?;
        // Save first: nothing announced in a channel should be lost.
        if step.save {
            if let Err(why) = store.save(game) {
                eprintln!("babyface: could not save, will retry: {why}");
            }
        }
        send(reader.get_mut(), &step.send)?;
    }
}

fn send(out: &mut impl Write, lines: &[String]) -> std::io::Result<()> {
    for line in lines {
        out.write_all(format!("{line}\r\n").as_bytes())?;
    }
    out.flush()
}

fn main() -> Result<(), Error> {
    let server = var("BABYFACE_SERVER")?;
    let nick = std::env::var("BABYFACE_NICK").unwrap_or_else(|_| "Babyface".to_string());
    let settings = Settings {
        account: std::env::var("BABYFACE_ACCOUNT").unwrap_or_else(|_| nick.clone()),
        password: var("BABYFACE_PASSWORD")?,
        channels: var("BABYFACE_CHANNELS")?
            .split(',')
            .map(|c| c.trim().to_string())
            .collect(),
        nick,
    };
    let path = PathBuf::from(std::env::var("BABYFACE_DB").unwrap_or_else(|_| "babyface.db".to_string()));
    let mut store = Store::open(&path)?;
    let mut game = store.load(now())?;
    let admins = std::env::var("BABYFACE_ADMINS").unwrap_or_default();
    game.admins = admins
        .split(',')
        .map(|a| a.trim().to_ascii_lowercase())
        .filter(|a| !a.is_empty())
        .collect();

    let mut wait = 5;
    loop {
        let started = now();
        if let Err(why) = connect(&server, &settings, &mut game, &mut store) {
            eprintln!("babyface: {why}");
        }
        // A connection that lasted starts the back-off over.
        if now() - started > MAX_RETRY_SECS {
            wait = 5;
        }
        std::thread::sleep(Duration::from_secs(wait));
        wait = (wait * 2).min(MAX_RETRY_SECS);
    }
}
