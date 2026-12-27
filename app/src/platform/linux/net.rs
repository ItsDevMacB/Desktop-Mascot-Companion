//! Brings things from the Internet, with certificates of its own: not every system has them.

use crate::Fallible;
use rustls::crypto::CryptoProvider;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;
use ureq::tls::TlsConfig;
use ureq::{http, Agent};

/// For the name to be found, for the connection to be made and for the answer to begin.
const PATIENCE: Duration = Duration::from_secs(20);
/// Without a single byte for this long, the connection is dead. All of it may take as long as it takes.
const STALL: Duration = Duration::from_secs(20);
/// How many times it is sent somewhere else before it gives up. GitHub needs two.
const REDIRECTIONS: u32 = 5;
/// How much it reads each time, in bytes.
const PIECE: usize = 32 * 1024;
const FINE: u16 = 200;
/// The only way without a secure connection: to this same computer, for the tests.
const HERE: &str = "http://127.0.0.1:";

fn is_secure(address: &str) -> bool {
    address.starts_with("https://")
}

/// Where an address starts from: everything before its path.
fn origin(address: &str) -> Option<&str> {
    let start = address.find("://")? + 3;
    let length = address[start..].find(['/', '?', '#']);
    Some(&address[..length.map_or(address.len(), |it| start + it)])
}

/// The origin of an address of this same computer, with its port and nothing else.
fn here(address: &str) -> Option<&str> {
    let origin = origin(address)?;
    let port = origin.strip_prefix(HERE)?;
    let is_number = port.bytes().all(|it| it.is_ascii_digit()) && port.parse::<u16>().is_ok();
    is_number.then_some(origin)
}

/// Secure ones may send anywhere secure. Without it, nowhere else than where it already is: nobody can send
/// to this computer from outside of it, nor out of a secure connection.
fn may_follow(from: &str, to: &str) -> bool {
    is_secure(to) || here(from).is_some_and(|origin| here(to) == Some(origin))
}

/// The whole address of the one that it is sent to.
fn resolve(from: &str, to: &str) -> Option<String> {
    if let Some(rest) = to.strip_prefix("//") {
        let (scheme, _) = from.split_once("//")?;
        Some(format!("{scheme}//{rest}"))
    } else if to.starts_with('/') {
        Some(format!("{}{to}", origin(from)?))
    } else {
        to.contains("://").then(|| to.to_string())
    }
}

// It is on the way out only for lacking keys that resist quantum computers. The one that has them would be
// one more library to build.
#[allow(deprecated)]
fn ciphers() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Proxies are those that the environment says, except to reach this same computer. It follows nothing by
/// itself: where it is sent is looked at first.
fn agent(is_local: bool, stall: Duration) -> Agent {
    let tls = TlsConfig::builder().unversioned_rustls_crypto_provider(ciphers()).build();
    let config = Agent::config_builder()
        .tls_config(tls)
        .https_only(!is_local)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(concat!("DeskBuddy/", env!("CARGO_PKG_VERSION")))
        .timeout_resolve(Some(PATIENCE))
        .timeout_connect(Some(PATIENCE))
        .timeout_send_request(Some(PATIENCE))
        .timeout_recv_response(Some(PATIENCE))
        .timeout_per_read(Some(stall));
    if is_local { config.proxy(None) } else { config }.build().into()
}

/// Where the answer says to go instead, if it says so.
fn redirection(response: &http::Response<ureq::Body>) -> Option<&str> {
    let is_one = matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308);
    is_one.then(|| response.headers().get(http::header::LOCATION)?.to_str().ok())?
}

fn pass_along(mut body: impl Read, take: &mut dyn FnMut(&[u8]) -> Fallible) -> Fallible {
    let mut piece = vec![0; PIECE];
    loop {
        match body.read(&mut piece)? {
            0 => return Ok(()),
            length => take(&piece[..length])?,
        }
    }
}

fn fetch_within(
    address: &str,
    stall: Duration,
    take: &mut dyn FnMut(&[u8]) -> Fallible,
) -> Fallible {
    let is_local = here(address).is_some();
    if !is_local && !is_secure(address) {
        return Err("it only goes to secure addresses".into());
    }
    let agent = agent(is_local, stall);
    let mut address = address.to_string();
    for _ in 0..=REDIRECTIONS {
        let response = agent.get(&address).call()?;
        if let Some(next) = redirection(&response) {
            let next = resolve(&address, next).filter(|next| may_follow(&address, next));
            address = next.ok_or("it sends somewhere that is not safe to go")?;
            continue;
        }
        let answer = response.status().as_u16();
        if answer != FINE {
            return Err(format!("it answers {answer}").into());
        }
        return pass_along(response.into_body().into_reader(), take);
    }
    Err("it keeps sending somewhere else".into())
}

/// Asks for an address and passes on what comes, piece by piece. If it is sent somewhere else it goes there,
/// but never from a secure address to one that is not.
pub fn fetch(address: &str, take: &mut dyn FnMut(&[u8]) -> Fallible) -> Fallible {
    fetch_within(address, STALL, take)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Instant;

    /// What a visit gets for what it asks.
    type Answer = fn(&str, &mut TcpStream) -> std::io::Result<()>;

    /// A server of this same computer, and where it is.
    fn serve(answer: Answer) -> String {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let home = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut visit in door.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut lines = BufReader::new(visit.try_clone().unwrap()).lines();
                    let first = lines.next().unwrap().unwrap();
                    while lines.next().is_some_and(|line| line.is_ok_and(|line| !line.is_empty())) {
                    }
                    let asked = first.split(' ').nth(1).unwrap().to_string();
                    let _ = answer(&asked, &mut visit);
                });
            }
        });
        home
    }

    fn reply(visit: &mut TcpStream, head: &str, body: &[u8]) -> std::io::Result<()> {
        let length = body.len();
        write!(visit, "HTTP/1.1 {head}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")?;
        visit.write_all(body)
    }

    fn go(visit: &mut TcpStream, to: &str) -> std::io::Result<()> {
        reply(visit, &format!("302 Found\r\nLocation: {to}"), b"")
    }

    fn get(address: &str) -> Fallible<Vec<u8>> {
        let mut all = Vec::new();
        fetch(address, &mut |piece| {
            all.extend_from_slice(piece);
            Ok(())
        })?;
        Ok(all)
    }

    fn big() -> Vec<u8> {
        (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect()
    }

    fn files(asked: &str, visit: &mut TcpStream) -> std::io::Result<()> {
        let own = format!("http://{}", visit.local_addr()?);
        match asked {
            "/big" => reply(visit, "200 OK", &big()),
            "/there" => go(visit, "/big"),
            "/there/whole" => go(visit, &format!("{own}/big")),
            "/there/again" => go(visit, "/there/whole"),
            "/loop" => go(visit, "/loop"),
            "/out" => go(visit, "http://example.invalid/big"),
            "/out/door" => go(visit, "http://127.0.0.1:1/big"),
            "/out/name" => go(visit, &own.replace("127.0.0.1", "localhost")),
            "/nowhere" => reply(visit, "302 Found", b""),
            "/almost" => reply(visit, "206 Partial Content", b"half"),
            "/short" => {
                write!(visit, "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhalf")
            }
            _ => reply(visit, "404 Not Found", b"nothing here"),
        }
    }

    #[test]
    fn brings_a_file_piece_by_piece_also_from_where_it_is_sent() {
        let home = serve(files);
        let mut pieces = 0;
        fetch(&format!("{home}/big"), &mut |piece| {
            assert!(piece.len() <= PIECE);
            pieces += 1;
            Ok(())
        })
        .unwrap();
        assert!(pieces > 1);
        for path in ["/big", "/there", "/there/whole", "/there/again"] {
            assert_eq!(get(&format!("{home}{path}")).unwrap(), big(), "{path}");
        }
    }

    #[test]
    fn anything_but_the_whole_file_is_an_error() {
        let home = serve(files);
        let failure = |path: &str| get(&format!("{home}{path}")).unwrap_err().to_string();
        assert_eq!(failure("/missing"), "it answers 404");
        assert_eq!(failure("/almost"), "it answers 206");
        assert_eq!(failure("/nowhere"), "it answers 302");
        assert_eq!(failure("/loop"), "it keeps sending somewhere else");
        failure("/short");
        for path in ["/out", "/out/door", "/out/name"] {
            assert_eq!(failure(path), "it sends somewhere that is not safe to go", "{path}");
        }
        let stop = fetch(&format!("{home}/big"), &mut |_| Err("enough".into()));
        assert_eq!(stop.unwrap_err().to_string(), "enough");
    }

    #[test]
    fn goes_only_where_it_is_safe() {
        for odd in [
            "http://example.com/x",
            "http://localhost:80/x",
            "http://127.0.0.1/x",
            "http://127.0.0.1:80@example.com/x",
            "http://127.0.0.1:+80/x",
            "http://127.0.0.10:80/x",
            "HTTPS://example.com/x",
            "ftp://example.com/x",
            "file:///etc/hostname",
            "example.com",
            "",
        ] {
            let told = get(odd).unwrap_err().to_string();
            assert_eq!(told, "it only goes to secure addresses", "{odd}");
        }
        assert!(may_follow("https://a.example/x", "https://b.example/y"));
        assert!(may_follow("http://127.0.0.1:8/x", "https://b.example/y"));
        assert!(!may_follow("https://a.example/x", "http://a.example/x"));
        assert!(!may_follow("https://a.example/x", "http://127.0.0.1:8/x"));
        assert!(may_follow("http://127.0.0.1:8/x", "http://127.0.0.1:8/y"));
    }

    #[test]
    fn follows_the_three_ways_of_saying_where() {
        let from = "https://a.example/one/two?three";
        let to = |it| resolve(from, it);
        assert_eq!(to("/four?x=//"), Some("https://a.example/four?x=//".into()));
        assert_eq!(to("//b.example/four"), Some("https://b.example/four".into()));
        assert_eq!(to("http://b.example"), Some("http://b.example".into()));
        assert_eq!(to("four"), None);
    }

    fn slow(asked: &str, visit: &mut TcpStream) -> std::io::Result<()> {
        write!(visit, "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\n")?;
        let pause = if asked == "/trickle" { 150 } else { 5000 };
        for byte in b"abcdef" {
            std::thread::sleep(Duration::from_millis(pause));
            visit.write_all(&[*byte])?;
        }
        Ok(())
    }

    #[test]
    fn waits_between_pieces_and_not_for_the_whole() {
        let home = serve(slow);
        let stall = Duration::from_millis(600);
        let mut all = Vec::new();
        fetch_within(&format!("{home}/trickle"), stall, &mut |piece| {
            all.extend_from_slice(piece);
            Ok(())
        })
        .expect("it takes longer than that in all, and never without a byte");
        assert_eq!(all, b"abcdef");
        let start = Instant::now();
        assert!(fetch_within(&format!("{home}/stuck"), stall, &mut |_| Ok(())).is_err());
        assert!(start.elapsed() < Duration::from_secs(4));
    }
}
