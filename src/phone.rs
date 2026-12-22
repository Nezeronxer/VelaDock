//! One short-lived local HTTP session. A phone only needs a browser.
use crate::i18n::tr;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
const LIMIT: usize = 64 * 1024 * 1024;
const HEADER: usize = 8192;
const TTL: Duration = Duration::from_secs(300);

pub struct Incoming {
    pub name: String,
    data: Vec<u8>,
}
impl Incoming {
    pub fn size(&self) -> usize {
        self.data.len()
    }
    pub fn save(&self, dir: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(dir)?;
        let name = safe_name(&self.name).ok_or(io::ErrorKind::InvalidInput)?;
        let path = dir.join(format!(
            "VelaDock-{}-{name}",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
        ));
        let mut file = File::create_new(&path)?;
        let result = (|| -> io::Result<()> {
            #[cfg(windows)]
            {
                let mut zone = path.as_os_str().to_owned();
                zone.push(":Zone.Identifier");
                fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
            }
            file.write_all(&self.data)?;
            file.sync_all()
        })();
        if let Err(e) = result {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        Ok(path)
    }
}

struct Offer {
    id: u64,
    name: String,
    len: u64,
    file: File,
}
#[derive(Default)]
struct Exchange {
    offer: Option<Offer>,
    incoming: Option<Incoming>,
    active: Option<TcpStream>,
}
struct State {
    stopped: AtomicBool,
    until: Instant,
    addr: SocketAddr,
    route: String,
    files: Mutex<Exchange>,
}
impl State {
    fn running(&self) -> bool {
        Instant::now() < self.until && !self.stopped.load(Ordering::Relaxed)
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Exchange> {
        self.files.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Session(Arc<State>, u64);
impl Session {
    pub fn start(ip: Ipv4Addr, token: &str) -> io::Result<Self> {
        if !(ip.is_private() || cfg!(test) && ip.is_loopback())
            || token.len() != 43
            || !token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let state = Arc::new(State {
            stopped: AtomicBool::new(false),
            until: Instant::now() + TTL,
            addr: listener.local_addr()?,
            route: format!("/{token}/"),
            files: Mutex::new(Exchange::default()),
        });
        let s = state.clone();
        std::thread::Builder::new()
            .name("phone".into())
            .spawn(move || {
                while s.running() {
                    match listener.accept() {
                        Ok((mut socket, _)) => {
                            s.lock().active = socket.try_clone().ok();
                            if s.running() {
                                let _ = serve(&mut socket, &s);
                            }
                            s.lock().active = None;
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(80))
                        }
                        Err(_) => break,
                    }
                }
                s.stopped.store(true, Ordering::Relaxed);
            })?;
        Ok(Self(state, 0))
    }
    pub fn url(&self) -> String {
        format!("http://{}{}", self.0.addr, self.0.route)
    }
    pub fn left(&self) -> u64 {
        if self.0.running() {
            self.0
                .until
                .saturating_duration_since(Instant::now())
                .as_secs()
                + 1
        } else {
            0
        }
    }
    pub fn incoming(&self) -> Option<(String, usize)> {
        self.0
            .lock()
            .incoming
            .as_ref()
            .map(|f| (f.name.clone(), f.size()))
    }
    pub fn accept(&self, dir: &Path) -> io::Result<PathBuf> {
        let data = self
            .0
            .lock()
            .incoming
            .take()
            .ok_or(io::ErrorKind::NotFound)?;
        let result = data.save(dir);
        if result.is_err() {
            let mut files = self.0.lock();
            if files.incoming.is_none() {
                files.incoming = Some(data);
            }
        }
        result
    }
    pub fn reject(&self) {
        self.0.lock().incoming = None;
    }
    pub fn offer(&mut self, path: &Path) -> io::Result<()> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(safe_name)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let file = File::open(path)?;
        let info = file.metadata()?;
        if !info.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.1 += 1;
        self.0.lock().offer = Some(Offer {
            id: self.1,
            name: name.into(),
            len: info.len(),
            file,
        });
        Ok(())
    }
    pub fn offered(&self) -> Option<String> {
        self.0.lock().offer.as_ref().map(|f| f.name.clone())
    }
    pub fn withdraw(&self) {
        self.0.lock().offer = None;
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.0.stopped.store(true, Ordering::Relaxed);
        if let Some(socket) = self.0.lock().active.take() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }
}

fn safe_name(s: &str) -> Option<&str> {
    let s = s.trim();
    (!s.is_empty()
        && s.encode_utf16().count() <= 180
        && !s.starts_with('.')
        && !s.ends_with('.')
        && !s.chars().any(|c| {
            c.is_control()
                || r#"\/<>:*?"|"#.contains(c)
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        }))
    .then_some(s)
}

fn multipart(content_type: &str, mut body: Vec<u8>) -> Option<Incoming> {
    let boundary = content_type
        .strip_prefix("multipart/form-data;")?
        .trim()
        .strip_prefix("boundary=")?
        .trim_matches('"');
    if !(1..=70).contains(&boundary.len())
        || !boundary
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return None;
    }
    let start = format!("--{boundary}\r\n");
    let end = format!("\r\n--{boundary}--");
    if !body.starts_with(start.as_bytes()) {
        return None;
    }
    let mut headers = [httparse::EMPTY_HEADER; 8];
    let httparse::Status::Complete((offset, headers)) =
        httparse::parse_headers(&body[start.len()..], &mut headers).ok()?
    else {
        return None;
    };
    if offset > HEADER {
        return None;
    }
    let field = headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-disposition"))?;
    let name = std::str::from_utf8(field.value)
        .ok()?
        .strip_prefix("form-data; name=\"file\"; filename=\"")?
        .strip_suffix('"')?;
    let name = safe_name(name)?.to_owned();
    let end_offset = body
        .strip_suffix(b"\r\n")
        .unwrap_or(&body)
        .strip_suffix(end.as_bytes())?
        .len();
    let begin = start.len() + offset;
    let data = body.get(begin..end_offset)?;
    if data.len() > LIMIT
        || data
            .windows(start.len() + 2)
            .any(|p| p.starts_with(b"\r\n") && p[2..] == *start.as_bytes())
    {
        return None;
    }
    body.truncate(end_offset);
    body.drain(..begin);
    Some(Incoming { name, data: body })
}

fn page(stream: &mut TcpStream, code: &str, body: &str) -> io::Result<()> {
    let lang = if crate::i18n::english() { "en" } else { "ru" };
    let html = format!(
        r#"<!doctype html><html lang="{lang}"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>VelaDock</title><style>
    body{{max-width:30em;margin:12vh auto;padding:18px;background:#f2f4f8;color:#192331;font:17px system-ui}}
    form,section{{padding:18px;border-radius:18px;background:white;margin:16px 0;overflow-wrap:anywhere}}
    a,button{{display:block;background:#006de0;color:white;border:0;border-radius:11px;text-align:center;padding:12px;width:100%;box-sizing:border-box;font:inherit;text-decoration:none;margin-top:16px}}
    input{{max-width:100%}}</style><body><h1>VelaDock</h1>{body}</body></html>"#
    );
    write!(
        stream,
        "HTTP/1.1 {code}\r\nConnection: close\r\nContent-Type: text/html; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; form-action 'self'\r\nContent-Length: {}\r\n\r\n{html}",
        html.len()
    )
}

fn serve(stream: &mut TcpStream, s: &State) -> io::Result<()> {
    let waiting = Duration::from_secs(6);
    stream.set_read_timeout(Some(waiting))?;
    stream.set_write_timeout(Some(waiting))?;
    let mut raw = [0u8; HEADER];
    let mut len = 0;
    let start = Instant::now();
    let mut fields = [httparse::EMPTY_HEADER; 48];
    let mut req = httparse::Request::new(&mut fields);
    let offset = loop {
        if len == HEADER || !s.running() || start.elapsed() > waiting {
            return Ok(());
        }
        let n = stream.read(&mut raw[len..])?;
        if n == 0 {
            return Ok(());
        }
        len += n;
        if raw[..len].windows(4).any(|w| w == b"\r\n\r\n") {
            match req.parse(&raw[..len]) {
                Ok(httparse::Status::Complete(offset)) => break offset,
                _ => return page(stream, "400 Bad Request", tr("Неверный запрос")),
            }
        }
    };
    let header = |name: &str| {
        let mut matches = req
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name));
        let result = std::str::from_utf8(matches.next()?.value).ok()?;
        matches.next().is_none().then_some(result)
    };
    let miss = |f: &mut TcpStream| page(f, "404 Not Found", tr("Сессия недоступна"));
    let Some(path) = req.path.and_then(|p| p.strip_prefix(&s.route)) else {
        return miss(stream);
    };
    if header("Host") != Some(s.addr.to_string().as_str())
        || req
            .headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("transfer-encoding"))
    {
        return miss(stream);
    }
    match (req.method, path) {
        (Some("GET"), "") => {
            let offer=s.lock().offer.as_ref().map(|f|{
                let name=f.name.replace('&',"&amp;").replace('\'',"&#39;");
                crate::local_format!("<section>С компьютера · {} байт<a href=\"get-{}\">Скачать {name}</a></section>", "<section>From PC · {} bytes<a href=\"get-{}\">Download {name}</a></section>",f.len,f.id)
            }).unwrap_or_default();
            page(
                stream,
                "200 OK",
                &format!(
                    r#"{offer}<form method="post" enctype="multipart/form-data"><p>{}</p><input type="file" name="file" required><button>{}</button></form><p>{}</p><a href="./">{}</a>"#,
                    tr("На компьютер · до 64 МБ"),
                    tr("Отправить"),
                    tr("Только в доверенной сети. Сеанс HTTP без шифрования."),
                    tr("Обновить")
                ),
            )
        }
        (Some("GET"), download) => {
            let Some((mut file, n, name, id)) = s
                .lock()
                .offer
                .as_ref()
                .filter(|f| download == format!("get-{}", f.id))
                .and_then(|f| Some((f.file.try_clone().ok()?, f.len, f.name.clone(), f.id)))
            else {
                return miss(stream);
            };
            file.rewind()?;
            let name: String = url::form_urlencoded::byte_serialize(name.as_bytes())
                .collect::<String>()
                .replace('+', "%20");
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Disposition: attachment; filename*=UTF-8''{name}\r\nContent-Length: {n}\r\n\r\n"
            )?;
            let mut buf = [0_u8; 32768];
            let mut remaining = n;
            while remaining > 0 && s.running() {
                if s.lock().offer.as_ref().is_none_or(|f| f.id != id) {
                    break;
                }
                let want = remaining.min(buf.len() as u64) as usize;
                file.read_exact(&mut buf[..want])?;
                stream.write_all(&buf[..want])?;
                remaining -= want as u64;
            }
            Ok(())
        }
        (Some("POST"), "") => {
            if header("Origin") != Some(format!("http://{}", s.addr).as_str()) {
                return miss(stream);
            }
            if s.lock().incoming.is_some() {
                return page(
                    stream,
                    "409 Conflict",
                    tr("Подтвердите предыдущий файл на компьютере.<a href=\"./\">Назад</a>"),
                );
            }
            let Some(n) = header("Content-Length")
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| *n <= LIMIT + HEADER)
            else {
                return page(
                    stream,
                    "413 Content Too Large",
                    tr("Файл слишком большой или размер неизвестен"),
                );
            };
            let mut body = raw[offset..len].to_vec();
            if body.len() > n {
                return miss(stream);
            }
            if header("Expect") == Some("100-continue") {
                stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
            }
            let mut buf = [0u8; 32768];
            while body.len() < n {
                if !s.running() || start.elapsed().as_secs() > 120 {
                    return Ok(());
                }
                let want = (n - body.len()).min(buf.len());
                let count = stream.read(&mut buf[..want])?;
                if count == 0 {
                    return Ok(());
                }
                body.extend_from_slice(&buf[..count]);
            }
            let Some(file) = multipart(header("Content-Type").unwrap_or_default(), body) else {
                return page(
                    stream,
                    "400 Bad Request",
                    tr("Выберите один файл с обычным именем"),
                );
            };
            s.lock().incoming = Some(file);
            page(
                stream,
                "202 Accepted",
                tr("Подтвердите сохранение в VelaDock на компьютере.<a href=\"./\">Назад</a>"),
            )
        }
        _ => miss(stream),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TOKEN: &str = "abcdefghijklmnopqrstuvwxyz0123456789abcdefg";
    fn roundtrip(addr: SocketAddr, msg: &str) -> String {
        let mut c = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        c.write_all(msg.as_bytes()).unwrap();
        let mut reply = String::new();
        c.read_to_string(&mut reply).unwrap();
        reply
    }
    fn upload(name: &str) -> String {
        format!(
            "--abc\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: text/plain\r\n\r\nfile\r\nbody\r\n--abc--\r\n"
        )
    }
    #[test]
    fn two_way() {
        assert!(Session::start(Ipv4Addr::UNSPECIFIED, TOKEN).is_err());
        assert!(Session::start(Ipv4Addr::LOCALHOST, "weak").is_err());
        let mut s = Session::start(Ipv4Addr::LOCALHOST, TOKEN).unwrap();
        let addr = s.0.addr;
        let get = |path: &str| {
            roundtrip(
                addr,
                &format!("GET /{path} HTTP/1.1\r\nHost: {addr}\r\n\r\n"),
            )
        };
        let dir = std::env::temp_dir().join(format!("vd-qa-phone-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("sent.txt");
        fs::write(&path, b"from computer").unwrap();
        s.offer(&path).unwrap();
        assert!(get("wrong/").contains("404 Not Found"));
        assert!(get(&format!("{TOKEN}/../test")).contains("404 Not Found"));
        assert!(get(&format!("{TOKEN}/")).contains("sent.txt"));
        let link = format!("{TOKEN}/get-1");
        assert!(get(&link).ends_with("from computer"));
        s.withdraw();
        assert!(get(&link).contains("404 Not Found"));
        let post = |origin: &str| {
            let data = upload("тест.txt");
            roundtrip(
                addr,
                &format!(
                    "POST /{TOKEN}/ HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{origin}\r\nContent-Type: multipart/form-data; boundary=abc\r\nContent-Length: {}\r\n\r\n{data}",
                    data.len()
                ),
            )
        };
        assert!(post("invalid.test").contains("404 Not Found"));
        assert!(s.incoming().is_none());
        assert!(post(&addr.to_string()).contains("202 Accepted"));
        assert_eq!(s.incoming(), Some(("тест.txt".into(), 10)));
        assert_eq!(dir.read_dir().unwrap().count(), 1);
        assert!(post(&addr.to_string()).contains("409 Conflict"));
        let saved = s.accept(&dir).unwrap();
        assert_eq!(saved.parent(), Some(dir.as_path()));
        assert_eq!(fs::read(&saved).unwrap(), b"file\r\nbody");
        #[cfg(windows)]
        {
            let mut zone = saved.as_os_str().to_owned();
            zone.push(":Zone.Identifier");
            assert!(fs::read_to_string(zone).unwrap().contains("ZoneId=3"));
        }
        drop(s);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn reject_unsafe_names_and_incomplete_uploads() {
        let ct = "multipart/form-data; boundary=abc";
        for name in [
            "",
            "../file",
            "..\\name",
            "x.bin:secret",
            "x\u{202e}pdf.exe",
            "a\nb",
            "тест.",
        ] {
            assert!(multipart(ct, upload(name).into_bytes()).is_none());
        }
        let body = upload("memo.txt");
        assert!(multipart(ct, body.as_bytes()[..body.len() - 5].to_vec()).is_none());
        assert!(
            multipart(
                ct,
                body.replace("file\r\nbody", "file\r\n--abc\r\nsecond")
                    .into_bytes()
            )
            .is_none()
        );
    }
}
