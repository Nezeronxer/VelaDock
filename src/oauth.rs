//! Installed application flow. The browser returns to a random loopback port.
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
pub struct Account {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
}

pub const GMAIL_READ: &str = "Gmail + поиск";
pub fn scope(service: &str) -> Option<&'static str> {
    Some(match service {
        "Gmail" => "https://www.googleapis.com/auth/gmail.labels",
        GMAIL_READ => "https://www.googleapis.com/auth/gmail.readonly",
        "Search Console" => "https://www.googleapis.com/auth/webmasters.readonly",
        "Google Calendar" => "https://www.googleapis.com/auth/calendar.events.readonly",
        "Outlook Calendar" => "offline_access https://graph.microsoft.com/Calendars.Read",
        _ => return None,
    })
}
pub const OUTLOOK: &str = "Outlook Calendar";
pub fn redirect_host(service: &str, port: u16) -> String {
    format!(
        "{}:{port}",
        if service == OUTLOOK {
            "localhost"
        } else {
            "127.0.0.1"
        }
    )
}

#[cfg(windows)]
pub fn nonce() -> windows::core::Result<String> {
    use windows::Security::Cryptography::CryptographicBuffer as Buffer;
    base64_url(&Buffer::GenerateRandom(32)?)
}
#[cfg(windows)]
fn base64_url(b: &windows::Storage::Streams::IBuffer) -> windows::core::Result<String> {
    use windows::Security::Cryptography::CryptographicBuffer as Buffer;
    Ok(Buffer::EncodeToBase64String(b)?
        .to_string()
        .trim_end_matches('=')
        .replace('/', "_")
        .replace('+', "-"))
}
#[cfg(windows)]
pub fn challenge(verifier: &str) -> windows::core::Result<String> {
    use windows::Security::Cryptography::{
        Core::{HashAlgorithmNames, HashAlgorithmProvider},
        CryptographicBuffer,
    };
    let sha = HashAlgorithmProvider::OpenAlgorithm(&HashAlgorithmNames::Sha256()?)?;
    base64_url(&sha.HashData(&CryptographicBuffer::CreateFromByteArray(
        verifier.as_bytes(),
    )?)?)
}

pub fn login_url(
    service: &str,
    client: &str,
    redirect: &str,
    challenge: &str,
    state: &str,
) -> Option<url::Url> {
    let scope = scope(service)?;
    let mut url = url::Url::parse(if service == OUTLOOK {
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize"
    } else {
        "https://accounts.google.com/o/oauth2/v2/auth"
    })
    .ok()?;
    {
        let mut args = url.query_pairs_mut();
        args.append_pair("client_id", client)
            .append_pair("redirect_uri", redirect)
            .append_pair("response_type", "code")
            .append_pair("scope", scope)
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", challenge)
            .append_pair("state", state);
        if service != OUTLOOK {
            args.append_pair("access_type", "offline")
                .append_pair("prompt", "consent");
        }
    }
    Some(url)
}

fn code(request: &str, host: &str, state: &str) -> Option<Result<String, String>> {
    let mut lines = request.lines();
    let path = lines
        .next()?
        .strip_prefix("GET /?")?
        .strip_suffix(" HTTP/1.1")?;
    let mut hosts = lines
        .filter_map(|h| h.split_once(':'))
        .filter(|(k, _)| k.eq_ignore_ascii_case("Host"));
    if !hosts.next()?.1.trim().eq_ignore_ascii_case(host) || hosts.next().is_some() {
        return None;
    }
    let mut received = None;
    let mut answer = None;
    for (k, v) in url::form_urlencoded::parse(path.as_bytes()) {
        match k.as_ref() {
            "state" if received.is_none() => received = Some(v),
            "code" if answer.is_none() && !v.is_empty() && !v.chars().any(char::is_control) => {
                answer = Some(Ok(v.into_owned()))
            }
            "error" if answer.is_none() => answer = Some(Err("Вход отменён или запрещён".into())),
            "code" | "error" | "state" => return None,
            _ => {}
        }
    }
    if received.as_deref()? != state {
        return None;
    }
    answer
}

pub fn receive(
    listener: TcpListener,
    host: &str,
    state: &str,
    cancel: mpsc::Receiver<()>,
) -> Result<String, String> {
    let failed = "Ошибка локального ответа";
    listener.set_nonblocking(true).map_err(|_| failed)?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(180) {
        if !matches!(cancel.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            return Err("Вход отменён".into());
        }
        let (mut stream, addr) = match listener.accept() {
            Ok(value) => value,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(75));
                continue;
            }
            _ => return Err(failed.into()),
        };
        if !addr.ip().is_loopback() {
            continue;
        }
        let timeout = Some(Duration::from_secs(2));
        stream.set_nonblocking(false).map_err(|_| failed)?;
        stream.set_read_timeout(timeout).map_err(|_| failed)?;
        stream.set_write_timeout(timeout).map_err(|_| failed)?;
        let mut header = String::new();
        let mut reader = BufReader::new((&stream).take(16384));
        let first = Instant::now();
        while !header.ends_with("\r\n\r\n") && first.elapsed() < Duration::from_secs(3) {
            match reader.read_line(&mut header) {
                Ok(0) | Err(_) => break,
                _ => {}
            }
        }
        let reply = if header.ends_with("\r\n\r\n") {
            code(&header, host, state)
        } else {
            None
        };
        let (status, text) = if reply.is_some() {
            ("200 OK", "VelaDock. Return to the application.")
        } else {
            ("400 Bad Request", "Invalid callback.")
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{text}",
            text.len()
        );
        if let Some(result) = reply {
            return result;
        }
    }
    Err("Время для входа истекло".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn rfc7636_example() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(nonce().unwrap().len(), 43);
    }
    #[test]
    fn callback() {
        let request = "GET /?state=state&code=word%2B1 HTTP/1.1\r\nHost: 127.0.0.1:12345\r\n\r\n";
        assert_eq!(
            code(request, "127.0.0.1:12345", "state").unwrap().unwrap(),
            "word+1"
        );
        for wrong in ["state=bad", "state=state&code=1", "state=state&state=state"] {
            assert!(
                code(
                    &request.replace("state=state", wrong),
                    "127.0.0.1:12345",
                    "state"
                )
                .is_none()
            );
        }
        assert!(code(request, "not-local", "state").is_none());
        let url = login_url(
            "Gmail",
            "client",
            "http://127.0.0.1:12345/",
            "example",
            "test",
        )
        .unwrap();
        assert!(url.as_str().contains("code_challenge_method=S256"));
        assert!(!url.as_str().contains("secret"));
        assert!(url.as_str().contains("gmail.labels") && !url.as_str().contains("gmail.readonly"));
        let url = login_url(
            GMAIL_READ,
            "client",
            "http://127.0.0.1:12345/",
            "example",
            "test",
        )
        .unwrap();
        assert!(url.as_str().contains("gmail.readonly") && !url.as_str().contains("gmail.labels"));
    }
    #[test]
    fn loopback_exchange() {
        use std::net::TcpStream;
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let t = std::thread::spawn(move || receive(listener, &addr.to_string(), "demo", rx));
        for (state, status) in [("wrong", "400"), ("demo", "200")] {
            let mut client = TcpStream::connect(addr).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            write!(
                client,
                "GET /?code=qa_value&state={state} HTTP/1.1\r\nHost: {addr}\r\n\r\n"
            )
            .unwrap();
            let mut response = String::new();
            client.read_to_string(&mut response).unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(!response.contains("qa_value"));
        }
        assert_eq!(t.join().unwrap().unwrap(), "qa_value");
        drop(tx);
    }
}
