//! Streams decrypted media to the page, a small piece at a time.
//!
//! Windows, macOS and Android use a private `media:` address. WebKitGTK's player
//! can't read those, so Linux uses a server that only this computer can reach.
//! Every address holds a random token that stops working when the container locks.

use cryptainer_core::vault::Media;
use cryptainer_core::{Error, Vault};
use tauri::http::{header, Response, StatusCode};

/// Most a single reply holds. Players ask again for the rest.
const PIECE: u64 = 1024 * 1024;

const HEADERS: [(&str, &str); 5] = [
    ("Accept-Ranges", "bytes"),
    ("Cache-Control", "no-store"),
    ("X-Content-Type-Options", "nosniff"),
    (
        "Content-Security-Policy",
        "sandbox; default-src 'none'; style-src 'unsafe-inline'",
    ),
    ("Cross-Origin-Resource-Policy", "cross-origin"),
];

/// `bytes=a-b`, `bytes=a-` or `bytes=-n` as an inclusive range.
fn parse_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (a, b) = value.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => (size.saturating_sub(n.parse().ok().filter(|n| *n > 0)?), last),
        (a, "") => (a.parse().ok()?, last),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(last)),
    };
    (start <= end).then_some((start, end))
}

fn find(vault: &Vault, token: &str) -> Result<(Media, &'static str), StatusCode> {
    let media = vault.media(token).map_err(|_| StatusCode::NOT_FOUND)?;
    let mime = crate::mime::media(&media.name).ok_or(StatusCode::UNSUPPORTED_MEDIA_TYPE)?;
    Ok((media, mime))
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = status;
    r
}

/// One complete reply for the `media:` address. Blocking.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn respond(vault: &Vault, path: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let (media, mime) = match find(vault, path.trim_start_matches('/')) {
        Ok(found) => found,
        Err(status) => return empty(status),
    };
    let mut reply = Response::builder().header(header::CONTENT_TYPE, mime);
    for (name, value) in HEADERS {
        reply = reply.header(name, value);
    }
    let (status, start, end) = match range {
        None => (StatusCode::OK, 0, media.size.saturating_sub(1)),
        Some(r) => match parse_range(r, media.size) {
            Some((a, b)) => (StatusCode::PARTIAL_CONTENT, a, b.min(a + PIECE - 1)),
            None => {
                let mut r = empty(StatusCode::RANGE_NOT_SATISFIABLE);
                if let Ok(v) = format!("bytes */{}", media.size).parse() {
                    r.headers_mut().insert(header::CONTENT_RANGE, v);
                }
                return r;
            }
        },
    };
    if status == StatusCode::PARTIAL_CONTENT {
        reply = reply.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{}", media.size));
    } else if media.size > MAX_WHOLE {
        // Players always ask for ranges; anything else must not load a video whole.
        return empty(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let len = usize::try_from(if media.size == 0 { 0 } else { end - start + 1 }).unwrap_or(0);
    match media.read(start, len) {
        Ok(data) => reply
            .status(status)
            .body(data.to_vec())
            .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR)),
        Err(e) => empty(status_of(&e)),
    }
}

/// Largest file sent in one reply without a range: enough for any photo.
#[cfg_attr(target_os = "linux", allow(dead_code))]
const MAX_WHOLE: u64 = 256 * 1024 * 1024;

fn status_of(e: &Error) -> StatusCode {
    match e {
        Error::Locked | Error::NotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[cfg(target_os = "linux")]
pub mod server {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::Arc;
    use std::time::Duration;

    const MAX_CONNECTIONS: usize = 32;

    /// Listen on a free port that only this computer can reach.
    pub fn start(vault: Arc<Vault>) -> std::io::Result<u16> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let open = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new().name("media".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                if open.fetch_add(1, SeqCst) >= MAX_CONNECTIONS {
                    open.fetch_sub(1, SeqCst);
                    continue;
                }
                let (vault, held) = (vault.clone(), open.clone());
                let started = std::thread::Builder::new().spawn(move || {
                    // An error here is the player hanging up, which is how it seeks.
                    let _ = serve(&vault, stream);
                    held.fetch_sub(1, SeqCst);
                });
                if started.is_err() {
                    open.fetch_sub(1, SeqCst);
                }
            }
        })?;
        Ok(port)
    }

    fn serve(vault: &Vault, mut stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        let mut reader = BufReader::new(stream.try_clone()?.take(0));
        loop {
            reader.get_mut().set_limit(16 * 1024); // longest request accepted
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                return Ok(());
            }
            let mut words = line.split_whitespace();
            let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or("").to_owned());
            let head = method == "HEAD";
            let known = head || method == "GET";
            let mut range = None;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line)? == 0 {
                    return Ok(());
                }
                if line.trim().is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("range") {
                        range = Some(value.trim().to_owned());
                    }
                }
            }
            let found = if known {
                find(vault, path.trim_start_matches('/'))
            } else {
                Err(StatusCode::METHOD_NOT_ALLOWED)
            };
            let (media, mime) = match found {
                Ok(found) => found,
                Err(status) => {
                    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n")?;
                    continue;
                }
            };
            let size = media.size;
            let wanted = range.as_deref().map(|r| parse_range(r, size));
            let (status, start, end) = match wanted {
                Some(None) => {
                    write!(stream, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\n\r\n")?;
                    continue;
                }
                Some(Some((a, b))) => ("206 Partial Content", a, b + 1),
                None => ("200 OK", 0, size),
            };
            let mut out = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n",
                end - start
            );
            if wanted.is_some() {
                out += &format!("Content-Range: bytes {start}-{}/{size}\r\n", end - 1);
            }
            for (name, value) in HEADERS {
                out += &format!("{name}: {value}\r\n");
            }
            stream.write_all((out + "\r\n").as_bytes())?;
            let mut at = start;
            while !head && at < end {
                let data = media
                    .read(at, (end - at).min(PIECE) as usize)
                    .map_err(std::io::Error::other)?;
                stream.write_all(&data)?;
                at += data.len() as u64;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cryptainer_core::{vault::Password, *};
    use std::io::Read;
    use std::sync::Arc;

    #[test]
    fn ranges() {
        for (value, want) in [
            ("bytes=0-", Some((0, 99))),
            ("bytes=0-0", Some((0, 0))),
            ("bytes=10-19", Some((10, 19))),
            ("bytes=90-500", Some((90, 99))),
            ("bytes=-5", Some((95, 99))),
            ("bytes=-500", Some((0, 99))),
            ("bytes=100-", None),
            ("bytes=5-4", None),
            ("bytes=-0", None),
            ("bytes=a-b", None),
            ("bytes=99999999999999999999-", None),
            ("items=0-1", None),
        ] {
            assert_eq!(parse_range(value, 100), want, "{value}");
        }
        assert_eq!(parse_range("bytes=0-", 0), None);
    }

    async fn vault(name: &str, data: &[u8]) -> (Arc<Vault>, String, String, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path()).await.unwrap();
        let source = |name: &str, d: &[u8]| Source {
            name: name.into(),
            mime: "text/html".into(),
            size: Some(d.len() as u64),
            data: Box::new(std::io::Cursor::new(d.to_vec())),
        };
        let kdf = KdfParams {
            kdf: "argon2id".into(),
            memory_kb: Some(8192),
            iterations: 1,
            parallelism: Some(1),
        };
        let password: Password = "long enough".to_owned().into();
        let files = vec![source(name, data)];
        let r = CreateRequest {
            name: "c".into(),
            password: password.clone(),
            kdf,
            hint: None,
            tags: None,
            files,
        };
        let id = v.create(r, Arc::default()).await.unwrap().id;
        let token = v.unlock(&id, password, Arc::default()).await.unwrap().files[0]
            .token
            .clone();
        (Arc::new(v), id, token, dir)
    }

    #[tokio::test]
    async fn private_address_serves_small_pieces_until_locked() {
        let data: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
        let (v, id, token, _dir) = vault("a.mp4", &data).await;
        let r = respond(&v, &format!("/{token}"), Some("bytes=3000000-"));
        assert_eq!(r.status(), 206);
        assert_eq!(r.body().len() as u64, PIECE);
        assert!(r.body()[..] == data[3_000_000..3_000_000 + PIECE as usize]);
        assert_eq!(r.headers()["content-range"], "bytes 3000000-4048575/5000000");
        assert_eq!(
            r.headers()["content-type"],
            "video/mp4",
            "the stored type must not be used"
        );
        assert_eq!(respond(&v, "/nope", None).status(), 404);
        v.lock(&id).await;
        assert_eq!(respond(&v, &format!("/{token}"), None).status(), 404);
    }

    #[tokio::test]
    async fn pages_are_never_served() {
        let (v, _, token, _dir) = vault("evil.html", b"<script>1</script>").await;
        assert_eq!(respond(&v, &format!("/{token}"), None).status(), 415);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn local_server_streams_and_refuses() {
        use std::io::Write;
        let data: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
        let (v, id, token, _dir) = vault("a.mp4", &data).await;
        let port = server::start(v.clone()).unwrap();
        let ask = |request: String| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(request.as_bytes()).unwrap();
            s.shutdown(std::net::Shutdown::Write).unwrap();
            let mut out = Vec::new();
            let _ = s.read_to_end(&mut out);
            let split = out
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map_or(out.len(), |i| i + 4);
            let body = out.split_off(split.min(out.len()));
            (String::from_utf8(out).unwrap(), body)
        };
        let (head, body) = ask(format!("GET /{token} HTTP/1.1\r\nrange: bytes=1000-\r\n\r\n"));
        assert!(
            head.starts_with("HTTP/1.1 206") && head.contains("Content-Range: bytes 1000-4999999/5000000"),
            "{head}"
        );
        assert!(body == data[1000..]);
        assert!(ask(format!("GET /{token} HTTP/1.1\r\n\r\n")).1 == data);
        assert!(ask(format!("HEAD /{token} HTTP/1.1\r\n\r\n")).1.is_empty());
        assert!(ask(format!("POST /{token} HTTP/1.1\r\n\r\n"))
            .0
            .starts_with("HTTP/1.1 405"));
        assert!(ask("GET / HTTP/1.1\r\n\r\n".into()).0.starts_with("HTTP/1.1 404"));
        assert_eq!(ask(format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(100_000))).1.len(), 0);
        v.lock(&id).await;
        assert!(ask(format!("GET /{token} HTTP/1.1\r\n\r\n"))
            .0
            .starts_with("HTTP/1.1 404"));
    }
}
