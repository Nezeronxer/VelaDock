use serde_json::Value;
use std::{
    collections::HashMap,
    ffi::c_void,
    ptr,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use veladock::i18n::tr;
use veladock::{
    GROUPS, Settings,
    feeds::{self, Card, number},
    revenue,
};
use windows::{
    Win32::{Networking::WinHttp::*, Security::Credentials::*},
    core::{HSTRING, PWSTR},
};
pub mod auth;
static CREDENTIALS: std::sync::Mutex<()> = std::sync::Mutex::new(());
type Result<T> = std::result::Result<T, String>;

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn handle(p: *mut c_void) -> Result<Handle> {
    if p.is_null() {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(Handle(p))
    }
}
fn token_name(id: &str) -> HSTRING {
    HSTRING::from(format!(
        "VelaDock/{}",
        match id {
            "Dodo Chart" => "Dodo Payments",
            "Polar Overview" => "Polar",
            "GitHub Overview" => "GitHub",
            _ => id.trim_end_matches(" Chart"),
        }
    ))
}
const DEEPSEEK_HISTORY: &str = "DeepSeek Observations";
pub fn save_key(id: &str, key: &str) -> windows::core::Result<()> {
    let _guard = CREDENTIALS.lock().unwrap_or_else(|e| e.into_inner());
    write_key(id, key)
}
fn write_key(id: &str, key: &str) -> windows::core::Result<()> {
    if key.len() > 2560 || key.chars().any(char::is_control) {
        return Err(windows::Win32::Foundation::E_INVALIDARG.into());
    }
    if id == "DeepSeek Balance" && (key.is_empty() || stored(id).ok().as_deref() != Some(key)) {
        write_key(DEEPSEEK_HISTORY, "")?;
    }
    let name = token_name(id);
    if key.is_empty() {
        return match unsafe { CredDeleteW(&name, CRED_TYPE_GENERIC, None) } {
            Err(e)
                if e.code()
                    == windows::core::HRESULT::from_win32(
                        windows::Win32::Foundation::ERROR_NOT_FOUND.0,
                    ) =>
            {
                Ok(())
            }
            result => result,
        };
    }
    let mut bytes = key.as_bytes().to_vec();
    let item = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_ptr() as _),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&item, 0) }
}
fn key(id: &str) -> Result<String> {
    auth::access(id, stored(id)?)
}
fn stored(id: &str) -> Result<String> {
    unsafe {
        let mut p = ptr::null_mut();
        CredReadW(&token_name(id), CRED_TYPE_GENERIC, None, &mut p)
            .map_err(|_| tr("Нужен ключ"))?;
        let n = (*p).CredentialBlobSize as usize;
        let value = if n > 0 && !(*p).CredentialBlob.is_null() {
            String::from_utf8_lossy(std::slice::from_raw_parts((*p).CredentialBlob, n)).into_owned()
        } else {
            String::new()
        };
        CredFree(p.cast());
        if value.is_empty() || value.chars().any(|c| c.is_control()) {
            return Err(tr("Проверьте ключ").into());
        }
        Ok(value)
    }
}
fn request(host: &str, path: &str, headers: &str, body: Option<&str>) -> Result<Value> {
    let bytes = download(host, path, headers, body)?;
    serde_json::from_slice(&bytes).map_err(|_| tr("Некорректный ответ").into())
}
fn download(host: &str, path: &str, headers: &str, body: Option<&str>) -> Result<Vec<u8>> {
    let fail = |e: windows::core::Error| match e.code().0 as u32 & 0xffff {
        ERROR_WINHTTP_NAME_NOT_RESOLVED => {
            tr("Не найден сервер. Проверьте подключение к сети").into()
        }
        ERROR_WINHTTP_TIMEOUT => tr("Сервер не ответил вовремя").into(),
        ERROR_WINHTTP_CANNOT_CONNECT | ERROR_WINHTTP_CONNECTION_ERROR => {
            tr("Нет соединения с сервером").into()
        }
        ERROR_WINHTTP_SECURE_FAILURE | ERROR_WINHTTP_SECURE_CERT_DATE_INVALID => {
            tr("Windows не смогла проверить защищённое соединение").into()
        }
        ERROR_WINHTTP_INVALID_SERVER_RESPONSE => tr("Не удалось прочитать ответ сервера").into(),
        _ => e.to_string(),
    };
    unsafe {
        let session = handle(WinHttpOpen(
            &HSTRING::from("VelaDock/0.1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 6000, 8000, 10000).map_err(fail)?;
        let conn = handle(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let req = handle(WinHttpOpenRequest(
            conn.0,
            &HSTRING::from(if body.is_some() { "POST" } else { "GET" }),
            &HSTRING::from(path),
            None,
            None,
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()),
        )
        .map_err(fail)?;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_COOKIES.to_ne_bytes()),
        )
        .map_err(fail)?;
        let headers: Vec<u16> = headers.encode_utf16().collect();
        let n = body.map_or(0, |s| s.len() as u32);
        WinHttpSendRequest(
            req.0,
            // An empty Rust slice still has a non-null dangling address. WinHTTP needs NULL.
            (!headers.is_empty()).then_some(headers.as_slice()),
            body.filter(|s| !s.is_empty()).map(|s| s.as_ptr().cast()),
            n,
            n,
            0,
        )
        .map_err(fail)?;
        WinHttpReceiveResponse(req.0, ptr::null_mut()).map_err(fail)?;
        let mut status = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some(ptr::from_mut(&mut status).cast()),
            &mut 4,
            ptr::null_mut(),
        )
        .map_err(fail)?;
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let limit = if host == "w.wallhaven.cc" {
            24 << 20
        } else {
            4 << 20
        };
        let mut data = Vec::new();
        loop {
            let mut b = [0u8; 16384];
            let mut len = 0;
            WinHttpReadData(req.0, b.as_mut_ptr().cast(), b.len() as _, &mut len).map_err(fail)?;
            if len == 0 {
                break;
            }
            if data.len() + len as usize > limit {
                return Err(tr("Ответ слишком большой").into());
            }
            data.extend_from_slice(&b[..len as usize]);
        }
        Ok(data)
    }
}
fn json(host: &str, path: &str) -> Result<Value> {
    request(host, path, "Accept: application/json\r\n", None)
}
pub type Release = Result<Option<String>>;
pub fn check_release() -> Receiver<Release> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let arch = if cfg!(target_arch = "x86") {
            "x86"
        } else {
            "x64"
        };
        let result = json(
            "api.github.com",
            "/repos/Nezeronxer/VelaDock/releases?per_page=20",
        )
        .and_then(|doc| feeds::newer_release(&doc, arch, env!("CARGO_PKG_VERSION")));
        let _ = tx.send(result);
    });
    rx
}
fn bearer(host: &str, path: &str, id: &str) -> Result<Value> {
    request(
        host,
        path,
        &format!("Authorization: Bearer {}\r\n", key(id)?),
        None,
    )
}
pub struct Inbox {
    pub result: Receiver<Result<veladock::mail::Page>>,
    _cancel: mpsc::Sender<()>,
}
pub fn inbox(folder: veladock::mail::Folder, query: String, cursor: Option<String>) -> Inbox {
    let (cancel, stop) = mpsc::channel();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = key("Gmail").and_then(|key| {
            let auth = format!("Authorization: Bearer {key}\r\n");
            veladock::mail::page(folder, &query, cursor.as_deref(), |path| {
                if stop.try_recv() != Err(mpsc::TryRecvError::Empty) {
                    return Err(tr("Запрос отменён").into());
                }
                request(
                    "gmail.googleapis.com",
                    &format!("/gmail/v1/users/me/{path}"),
                    &auth,
                    None,
                )
                .map_err(|e| {
                    if e == "HTTP 403" {
                        tr("Проверьте доступ к Gmail API и войдите с разрешением на чтение писем")
                            .into()
                    } else {
                        e
                    }
                })
            })
        });
        let _ = tx.send(result);
    });
    Inbox {
        result: rx,
        _cancel: cancel,
    }
}

pub fn wallpapers(collection: usize, page: u16) -> Result<Vec<veladock::wallpaper::Item>> {
    let path = veladock::wallpaper::query(collection, page).ok_or(tr("Нет такой подборки"))?;
    let auth = stored("Wallhaven")
        .map(|key| format!("X-API-Key: {key}\r\n"))
        .unwrap_or_default();
    let doc = request("wallhaven.cc", &path, &auth, None)?;
    Ok(veladock::wallpaper::pictures(&doc))
}

pub fn wallpaper_file(item: &veladock::wallpaper::Item, preview: bool) -> Result<Vec<u8>> {
    let veladock::wallpaper::Item::Web { id, extension } = item else {
        return Err(tr("Нужна сетевая подборка").into());
    };
    let prefix = id.get(..2).ok_or(tr("Неизвестная фотография"))?;
    let (host, path) = if preview {
        ("th.wallhaven.cc", format!("/lg/{prefix}/{id}.jpg"))
    } else {
        (
            "w.wallhaven.cc",
            format!("/full/{prefix}/wallhaven-{id}.{extension}"),
        )
    };
    download(host, &path, "Accept: image/jpeg, image/png\r\n", None)
}

pub fn answer(question: String) -> Receiver<Result<String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let read = || -> Result<String> {
            let payload = serde_json::json!({
                "model":"openrouter/free","max_tokens":700,
                "messages":[{"role":"user","content":question}]
            })
            .to_string();
            let token = key("Smart Search")?;
            let doc = request(
                "openrouter.ai",
                "/api/v1/chat/completions",
                &format!("Authorization: Bearer {token}\r\nContent-Type: application/json\r\n"),
                Some(&payload),
            )?;
            doc["choices"][0]["message"]["content"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(12000).collect())
                .ok_or(tr("Модель не вернула ответ").into())
        };
        let _ = tx.send(read());
    });
    rx
}
fn enc(v: &str) -> String {
    url::form_urlencoded::byte_serialize(v.as_bytes()).collect()
}
pub fn is_weather(id: &str) -> bool {
    GROUPS[5].1.contains(&id) || matches!(id, "Today" | "Clock & Weather" | "7 Days")
}
pub fn needs_key(id: &str) -> bool {
    matches!(
        id,
        "TikTok"
            | "DeepSeek Balance"
            | "GLM Usage"
            | "GitHub"
            | "GitHub Overview"
            | "GitHub Activity"
            | "Gmail"
            | "YouTube"
            | "Linear"
            | "Instagram"
            | "X Profile"
            | "Resend"
            | "Plausible"
            | "Dub"
            | "Supabase"
            | "Polar"
            | "Polar Chart"
            | "Polar Overview"
            | "Stripe"
            | "Stripe Chart"
            | "Shopify"
            | "Shopify Chart"
            | "Dodo Payments"
            | "Dodo Chart"
            | "Paddle"
            | "Paddle Chart"
            | "Gumroad"
            | "Gumroad Chart"
            | "Lemon Squeezy"
            | "Lemon Squeezy Chart"
            | "DataFast"
            | "DataFast Chart"
            | "Search Console"
    )
}
fn local_file(path: &str, limit: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    if !crate::shell::local_path(path) {
        return Err(tr("Укажите локальный файл").into());
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut data))
        .map_err(|_| tr("Нет файла"))?;
    if data.len() > limit {
        return Err(tr("Файл слишком большой").into());
    }
    Ok(data)
}
pub const ICLOUD: &str = "iCloud";
pub const CALENDARS: [&str; 3] = ["Google Calendar", "Outlook Calendar", ICLOUD];
fn calendar(cfg: &Settings) -> Card {
    use veladock::agenda;
    let mut c = Card::new("Calendar", "");
    let mut import = |label: &str, data: Result<Vec<u8>>| {
        let imported = data.and_then(|bytes| {
            agenda::ics(
                &mut c.events,
                std::str::from_utf8(&bytes).map_err(|_| tr("Нужен ICS в UTF-8"))?,
            )
        });
        let info = match imported {
            Ok(0) => tr("события загружены").into(),
            Ok(n) => veladock::local_format!("пропущено {n}", "skipped {n}"),
            Err(e) => e,
        };
        c.rows.push(format!("{label} • {info}"));
    };
    if !cfg.ics.trim().is_empty() {
        import("iCalendar", local_file(cfg.ics.trim(), 4 << 20));
    }
    if cfg.calendars[2] {
        let data = stored(ICLOUD).and_then(|link| {
            let (host, path) =
                agenda::icloud_link(&link).ok_or(tr("Нужна опубликованная ссылка iCloud"))?;
            download(host, path, "Accept: text/calendar\r\n", None)
        });
        import(ICLOUD, data);
    }
    let start = chrono::Utc::now();
    let end = start + chrono::Duration::days(90);
    let timestamp =
        |v: chrono::DateTime<chrono::Utc>| enc(&v.format("%Y-%m-%dT%H:%M:%SZ").to_string());
    let (from, to) = (timestamp(start), timestamp(end));
    for (i, name) in CALENDARS[..2].iter().enumerate() {
        if !cfg.calendars[i] {
            continue;
        }
        let response = if i == 0 {
            bearer(
                "www.googleapis.com",
                &format!(
                    "/calendar/v3/calendars/primary/events?singleEvents=true&orderBy=startTime&timeMin={from}&timeMax={to}&maxResults=250&fields=nextPageToken,items(summary,status,start)"
                ),
                name,
            )
        } else {
            bearer(
                "graph.microsoft.com",
                &format!(
                    "/v1.0/me/calendar/calendarView?startDateTime={from}&endDateTime={to}&$top=250&$select=subject,start,isAllDay,isCancelled"
                ),
                name,
            )
        };
        let info = response
            .and_then(|doc| {
                let n = agenda::api(&mut c.events, i == 0, &doc)?;
                let partial =
                    doc["nextPageToken"].is_string() || doc["@odata.nextLink"].is_string();
                Ok(if partial {
                    tr("первая страница").into()
                } else if n > 0 {
                    veladock::local_format!("пропущено {n}", "skipped {n}")
                } else {
                    tr("90 дней").into()
                })
            })
            .unwrap_or_else(|e| e);
        c.rows.push(format!("{name} • {info}"));
    }
    c
}
fn get(id: &str, cfg: &Settings) -> Result<Card> {
    if id == "Calendar" {
        return Ok(calendar(cfg));
    }
    let invalid = tr("Нет данных");
    let opt = source(cfg, id);
    if id == "ChatGPT Usage" && opt.is_empty() {
        if let Some(dir) = crate::shell::codex_sessions() {
            return veladock::usage::codex_folder(&dir);
        }
        return Err(if crate::shell::chatgpt_installed() {
            tr("Нет счётчиков ChatGPT")
        } else {
            tr("Нет данных Codex")
        }
        .into());
    }
    let report;
    let opt = if opt.is_empty() && matches!(id, "Claude Usage" | "Claude Plan Usage") {
        report = crate::shell::home().join(veladock::usage::CLAUDE_REPORT);
        report.to_str().ok_or(invalid)?
    } else {
        opt
    };
    let lower = opt.to_lowercase();
    if lower.ends_with(".json") {
        let bytes = local_file(opt, 1 << 20)?;
        if let Ok(card) = Card::parse(&bytes) {
            return Ok(card);
        }
        if is_weather(id) || id == "Currency" {
            let doc = serde_json::from_slice(&bytes).map_err(|_| tr("Ошибка в JSON"))?;
            return if id == "Currency" {
                feeds::rates(&doc)
            } else if id == "UV & Air" {
                feeds::air_quality(&doc, &cfg.city)
            } else {
                feeds::Weather::parse(&doc).map(|w| w.card(&cfg.city, id))
            }
            .ok_or(invalid.into());
        }
        if revenue::store(id).is_some() {
            return revenue::parse(
                id,
                &serde_json::from_slice(&bytes).map_err(|_| tr("Ошибка в JSON"))?,
                chrono::Utc::now().date_naive(),
            )?
            .card(id, "", "");
        }
        if veladock::usage::SOURCES.contains(&id) {
            let doc = serde_json::from_slice(&bytes).map_err(|_| tr("Ошибка в JSON"))?;
            return veladock::usage::parse(id, &doc);
        }
        return Err(tr("Проверьте формат карточки").into());
    }
    if id == "Total Revenue" {
        return revenue::total(cfg, |name| sales(name, source(cfg, name)));
    }
    if let Some(name) = revenue::store(id) {
        return sales(name, opt)?.card(id, "", "");
    }
    if id == "ChatGPT Usage" && crate::shell::local_path(opt) && std::path::Path::new(opt).is_dir()
    {
        return veladock::usage::codex_folder(std::path::Path::new(opt));
    }
    if id == "ChatGPT Usage" && lower.ends_with(".jsonl") {
        if !crate::shell::local_path(opt) {
            return Err(tr("Укажите локальный файл Codex").into());
        }
        return veladock::usage::codex(
            std::fs::File::open(opt).map_err(|_| tr("Нет файла Codex"))?,
        );
    }
    if matches!(id, "OpenCode Usage" | "OpenCode Plan Usage") && lower.ends_with(".db") {
        if !crate::shell::local_path(opt) {
            return Err(tr("Укажите локальный opencode.db").into());
        }
        return veladock::opencode::read(opt, id == "OpenCode Plan Usage");
    }
    if id == "Cursor Usage" && lower.ends_with(".csv") {
        return veladock::usage::cursor_export(&local_file(opt, 16 << 20)?);
    }
    if id == "AI Limits" {
        let mut card = Card::new("AI Limits", "");
        for service in &cfg.ai {
            if !veladock::usage::SOURCES.contains(&service.as_str()) {
                return Err(tr("Выберите два сервиса").into());
            }
            let result = get(service, cfg).unwrap_or_else(|e| Card::new(service, e));
            let name = service.split_whitespace().next().unwrap_or(service);
            veladock::usage::combined(&mut card, name, result);
        }
        return Ok(card);
    }
    if id == "GLM Usage" {
        let doc = bearer("api.z.ai", "/api/monitor/usage/quota/limit", id)?;
        return veladock::usage::parse(id, &doc);
    }
    if veladock::usage::SOURCES.contains(&id) {
        return Err(tr("Выберите файл").into());
    }
    if is_weather(id) {
        let geo = json(
            "geocoding-api.open-meteo.com",
            &format!("/v1/search?name={}&count=1&language=ru", enc(&cfg.city)),
        )?;
        let city = &geo["results"][0];
        let lat = number(&city["latitude"]).ok_or(tr("Город не найден"))?;
        let lon = number(&city["longitude"]).ok_or(invalid)?;
        if id == "UV & Air" {
            let data = json(
                "air-quality-api.open-meteo.com",
                &format!(
                    "/v1/air-quality?latitude={lat}&longitude={lon}&timezone=auto&current=us_aqi,uv_index,pm10,pm2_5"
                ),
            )?;
            return feeds::air_quality(&data, &cfg.city).ok_or(invalid.into());
        }
        let data = json(
            "api.open-meteo.com",
            &format!(
                "/v1/forecast?latitude={lat}&longitude={lon}&timezone=auto&current=temperature_2m,wind_speed_10m,weather_code,precipitation,is_day&hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset&forecast_days=5"
            ),
        )?;
        return feeds::Weather::parse(&data)
            .map(|w| w.card(&cfg.city, id))
            .ok_or(invalid.into());
    }
    let mut card = Card::new(id, "");
    match id {
        "WhatsApp" if cfg.whatsapp_notifications => return crate::notifications::whatsapp(),
        "WhatsApp" => return Err(tr("Подключить").into()),
        "Currency" => {
            return feeds::rates(&json("open.er-api.com", "/v6/latest/USD")?).ok_or(invalid.into());
        }
        "Stock" | "Stock Chart" | "Stock Watchlist" => {
            let names = match id {
                "Stock" => &cfg.stock,
                "Stock Chart" => &cfg.ticker,
                _ => &cfg.tickers,
            };
            for t in veladock::markets::symbols(names) {
                let result = json(
                    "query1.finance.yahoo.com",
                    &format!("/v8/finance/chart/{t}?interval=15m&range=1d"),
                )
                .and_then(|q| feeds::quote(t, &q).ok_or(invalid.into()));
                if id != "Stock Watchlist" {
                    return result;
                }
                match result {
                    Ok(a) => {
                        let change = a.title.split_whitespace().nth(1).unwrap_or("");
                        card.stocks.push((t.into(), a.value.clone(), change.into()));
                        card.rows.push(format!("{}   {}", a.title, a.value));
                    }
                    Err(message) => {
                        card.stocks.push((t.into(), "—".into(), String::new()));
                        card.rows.push(format!("{t}   {message}"));
                    }
                }
            }
            card.value = card.rows.first().ok_or(tr("Выберите акции"))?.clone();
        }
        "Crypto" | "Metric" => {
            let t = if id == "Crypto" {
                &cfg.coin
            } else {
                &cfg.metric
            };
            if !feeds::ticker(t) {
                return Err(tr("Проверьте пару").into());
            }
            let (host, path) = if cfg.binance {
                (
                    "api.binance.com",
                    format!("/api/v3/klines?symbol={t}&interval=1h&limit=24"),
                )
            } else {
                (
                    "api.kraken.com",
                    format!("/0/public/OHLC?pair={t}&interval=60"),
                )
            };
            let mut result =
                feeds::crypto(t, &json(host, &path)?).ok_or(tr("Проверьте торговую пару"))?;
            result.rows.push(veladock::local_format!(
                "{} • 24 часовые свечи",
                "{} • 24 hourly candles",
                if cfg.binance { "Binance" } else { "Kraken" }
            ));
            return Ok(result);
        }
        "DeepSeek Balance" => {
            let token = key(id)?;
            let before = stored(DEEPSEEK_HISTORY).ok();
            let doc = request(
                "api.deepseek.com",
                "/user/balance",
                &format!("Authorization: Bearer {token}\r\n"),
                None,
            )?;
            let _guard = CREDENTIALS.lock().unwrap_or_else(|e| e.into_inner());
            if stored(id).ok().as_deref() != Some(&token) || stored(DEEPSEEK_HISTORY).ok() != before
            {
                return Err(tr("Данные изменились. Обновите ещё раз.").into());
            }
            let mut history: revenue::Spending = before
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let mut data = history.observe(&doc, chrono::Local::now().date_naive())?;
            let raw = serde_json::to_string(&history).map_err(|_| invalid)?;
            if write_key(DEEPSEEK_HISTORY, &raw).is_err() {
                data.rows
                    .push(tr("Не удалось сохранить историю баланса.").into());
            }
            return Ok(data);
        }
        "GitHub" | "GitHub Overview" => {
            let more = feeds::github_pages(
                |page| {
                    bearer(
                        "api.github.com",
                        &format!("/notifications?per_page=50&page={page}"),
                        id,
                    )
                },
                50,
                |r| {
                    card.rows.push(
                        r["subject"]["title"]
                            .as_str()
                            .unwrap_or_default()
                            .chars()
                            .take(160)
                            .collect(),
                    );
                },
            )?;
            card.value = veladock::local_format!("{}{more} новых", "{}{more} new", card.rows.len());
            if id == "GitHub Overview" {
                let prs = bearer(
                    "api.github.com",
                    "/search/issues?q=is:pr+is:open+author:@me&per_page=1",
                    id,
                )?;
                let mut stars = 0u64;
                let more = feeds::github_pages(
                    |page| {
                        bearer(
                            "api.github.com",
                            &format!(
                                "/user/repos?affiliation=owner&per_page=100&sort=full_name&page={page}"
                            ),
                            id,
                        )
                    },
                    100,
                    |r| {
                        stars = stars.saturating_add(r["stargazers_count"].as_u64().unwrap_or(0));
                    },
                )?;
                card.title = format!(
                    "{} PR  •  {stars}{more} ★",
                    prs["total_count"].as_u64().ok_or(invalid)?
                );
            }
        }
        "GitHub Activity" => {
            if opt.is_empty()
                || opt.len() > 39
                || !opt.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err(tr("Имя GitHub").into());
            }
            if let Ok(token) = key(id) {
                let body = serde_json::json!({"query":"query($name: String!) { user(login:$name) { contributionsCollection { contributionCalendar { weeks { contributionDays { date contributionCount } } } } } }","variables":{"name":opt}});
                let data = request(
                    "api.github.com",
                    "/graphql",
                    &format!("Content-Type: application/json\r\nAuthorization: Bearer {token}\r\n"),
                    Some(&body.to_string()),
                )?;
                return veladock::activity::graphql(opt, &data)
                    .ok_or(tr("Нет календаря GitHub").into());
            }
            let raw = download(
                "github.com",
                &format!("/users/{opt}/contributions"),
                "Accept: text/html\r\nAccept-Language: en-US\r\n",
                None,
            )?;
            return veladock::activity::public(
                opt,
                std::str::from_utf8(&raw).map_err(|_| invalid)?,
            )
            .ok_or(
                tr("Календарь недоступен. Проверьте имя пользователя или подключите GraphQL.")
                    .into(),
            );
        }
        "Gmail" => {
            let v = bearer(
                "gmail.googleapis.com",
                "/gmail/v1/users/me/labels/INBOX",
                id,
            )?;
            let unread = v["messagesUnread"].as_u64().ok_or(invalid)?;
            card.value = veladock::local_format!(
                "Входящие   {}",
                "Inbox   {}",
                veladock::mail::count(unread)
            );
            card.rows.push(veladock::local_format!(
                "Непрочитанных во входящих — {unread}",
                "Unread in inbox — {unread}"
            ));
        }
        "YouTube" => {
            let v = json(
                "www.googleapis.com",
                &format!(
                    "/youtube/v3/channels?part=statistics&id={}&key={}",
                    enc(opt),
                    enc(&key(id)?)
                ),
            )?;
            card.value = v["items"][0]["statistics"]["subscriberCount"]
                .as_str()
                .ok_or(invalid)?
                .into();
        }
        "LeetCode Stats" => {
            if opt.is_empty() {
                return Err(tr("Имя LeetCode").into());
            }
            let query = |extra: &str| {
                let body = serde_json::json!({"query":format!("query($name: String!) {{ matchedUser(username:$name) {{ submitStats {{ acSubmissionNum {{ difficulty count }} }} {extra} }} }}"),"variables":{"name":opt}});
                request(
                    "leetcode.com",
                    "/graphql/",
                    "Content-Type: application/json\r\n",
                    Some(&body.to_string()),
                )
            };
            let mut data = query("userCalendar { streak }")?;
            if data["data"]["matchedUser"].is_null()
                && data["errors"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|e| e["path"][1] == "userCalendar"))
            {
                data = query("")?;
                card.rows.push(tr("Календарь пользователя закрыт.").into());
            }
            let u = &data["data"]["matchedUser"];
            card.title = if let Some(n) = u["userCalendar"]["streak"].as_u64() {
                veladock::local_format!("Серия • {n}", "Streak • {n}")
            } else {
                opt.into()
            };
            if let Some(list) = u["submitStats"]["acSubmissionNum"].as_array() {
                for item in list.iter().skip(1) {
                    if let (Some(d), Some(n)) =
                        (item["difficulty"].as_str(), item["count"].as_u64())
                    {
                        card.rows.push(format!("{d}   {n}"));
                    }
                }
            }
            card.value = veladock::local_format!(
                "{} задач",
                "{} problems",
                u["submitStats"]["acSubmissionNum"][0]["count"]
                    .as_u64()
                    .ok_or(invalid)?
            );
        }
        _ => return services(id, opt),
    }
    Ok(card)
}
#[derive(Default)]
pub struct Feeds {
    pub values: HashMap<String, Card>,
    next: HashMap<String, Instant>,
    pending: HashMap<String, Receiver<Result<Card>>>,
}
impl Feeds {
    pub fn syncing(&self) -> bool {
        self.pending.contains_key("Calendar")
    }
    pub fn refresh(&mut self, id: &str) {
        let pair = match id {
            "Metric" | "Crypto" => Some(["Metric", "Crypto"]),
            "DataFast" | "DataFast Chart" => Some(["DataFast", "DataFast Chart"]),
            _ => None,
        };
        if let Some(ids) = pair {
            for name in ids {
                self.next.remove(name);
                self.pending.remove(name);
                self.values.remove(name);
            }
            return;
        }
        if is_weather(id) {
            self.next.retain(|k, _| !is_weather(k));
            self.pending.retain(|k, _| !is_weather(k));
            self.values.retain(|k, _| !is_weather(k));
            return;
        }
        if let Some(store) = revenue::store(id) {
            let keep =
                |name: &String| name != "Total Revenue" && revenue::store(name) != Some(store);
            self.next.retain(|name, _| keep(name));
            self.pending.retain(|name, _| keep(name));
            self.values.retain(|name, _| keep(name));
            return;
        }
        self.next.remove(id);
        self.pending.remove(id);
        self.values.remove(id);
    }
    pub fn tick(&mut self, cfg: &Settings) {
        let now = Instant::now();
        let sync = cfg.sync_calendar();
        let keep = |id: &String| {
            if id == "Calendar" {
                sync
            } else {
                cfg.layout.contains(id)
            }
        };
        self.values.retain(|id, _| keep(id));
        self.next.retain(|id, _| keep(id));
        let shared_weather = |id: &str| {
            id != "UV & Air"
                && is_weather(id)
                && !source(cfg, id).to_ascii_lowercase().ends_with(".json")
        };
        self.pending.retain(|id, rx| {
            if !keep(id) {
                return false;
            }
            let value = match rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(_) => Err(tr("Ошибка загрузки").into()),
            };
            if shared_weather(id) {
                for tile in cfg.layout.iter().filter(|k| shared_weather(k)) {
                    let card = match &value {
                        Ok(c) if c.title != cfg.city => {
                            self.next.remove(tile);
                            continue;
                        }
                        Ok(c) => c
                            .weather
                            .as_ref()
                            .map(|w| w.card(&c.title, tile))
                            .unwrap_or_else(|| c.clone()),
                        Err(e) => Card::new(tile, e),
                    };
                    self.next.insert(
                        tile.clone(),
                        now + Duration::from_secs(if value.is_ok() { 900 } else { 90 }),
                    );
                    self.values.insert(tile.clone(), card);
                }
            } else if GROUPS[6].1.contains(&id.as_str()) && source(cfg, id).is_empty() {
                let card = veladock::markets::update(self.values.get(id), value);
                self.values.insert(id.clone(), card);
            } else {
                self.values
                    .insert(id.clone(), value.unwrap_or_else(|e| Card::new(id, e)));
            }
            false
        });
        for id in cfg
            .layout
            .iter()
            .map(String::as_str)
            .filter(|id| *id != "Calendar")
            .chain(sync.then_some("Calendar"))
        {
            if !(is_weather(id)
                || id == "Calendar"
                || matches!(id, "Currency" | "WhatsApp")
                || GROUPS[6..].iter().any(|g| g.1.contains(&id)))
                || id == "Wallpaper Gallery"
            {
                continue;
            }
            if self.pending.len() >= 4
                || shared_weather(id) && self.pending.keys().any(|k| shared_weather(k))
                || self.pending.contains_key(id)
                || self.next.get(id).is_some_and(|n| now < *n)
            {
                continue;
            }
            let (tx, rx) = mpsc::channel();
            let name = id.to_owned();
            self.next.insert(
                name.clone(),
                now + Duration::from_secs(if id == "WhatsApp" {
                    5
                } else if id == "AI Limits" && !cfg.ai.iter().any(|x| x == "GLM Usage")
                    || (veladock::usage::SOURCES.contains(&id) && id != "GLM Usage")
                    || cfg.source.get(id).is_some_and(|s| s.ends_with(".json"))
                {
                    15
                } else if GROUPS[6].1.contains(&id) {
                    60
                } else if is_weather(id) {
                    900
                } else if id == "Currency" {
                    86400
                } else {
                    300
                }),
            );
            self.pending.insert(name.clone(), rx);
            let input = Settings {
                city: cfg.city.clone(),
                tickers: cfg.tickers.clone(),
                ticker: cfg.ticker.clone(),
                stock: cfg.stock.clone(),
                coin: cfg.coin.clone(),
                metric: cfg.metric.clone(),
                binance: cfg.binance,
                source: cfg.source.clone(),
                calendars: cfg.calendars,
                ai: cfg.ai.clone(),
                stores: cfg.stores.clone(),
                revenue_goal: cfg.revenue_goal.clone(),
                goal_currency: cfg.goal_currency.clone(),
                ics: cfg.ics.clone(),
                whatsapp_notifications: cfg.whatsapp_notifications,
                ..Default::default()
            };
            std::thread::spawn(move || {
                unsafe {
                    use windows::Win32::System::Com::*;
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let _ = tx.send(get(&name, &input));
            });
        }
    }
}

fn source<'a>(cfg: &'a Settings, id: &str) -> &'a str {
    let name = revenue::store(id).unwrap_or(id);
    cfg.source
        .get(name)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cfg.source.get(id))
        .map(|s| s.trim())
        .unwrap_or("")
}
fn sales(id: &str, opt: &str) -> Result<revenue::Sales> {
    let today = chrono::Utc::now().date_naive();
    if opt.to_ascii_lowercase().ends_with(".json") {
        let bytes = local_file(opt, 1 << 20)?;
        return revenue::parse(
            id,
            &serde_json::from_slice(&bytes).map_err(|_| tr("Ошибка в JSON"))?,
            today,
        );
    }
    let start = today - chrono::Duration::days(29);
    let from = enc(&format!("{start}T00:00:00Z"));
    revenue::pages(id, today, |page, cursor| {
        let after = |name: &str| {
            if cursor.is_empty() {
                String::new()
            } else {
                format!("&{name}={}", enc(cursor))
            }
        };
        match id {
            "Stripe" => bearer(
                "api.stripe.com",
                &format!(
                    "/v1/balance_transactions?limit=100&created%5Bgte%5D={}{}",
                    start.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp(),
                    after("starting_after")
                ),
                id,
            ),
            "Polar" => bearer(
                "api.polar.sh",
                &format!("/v1/orders/?limit=100&page={page}&sorting=-created_at"),
                id,
            ),
            "Dodo Payments" => bearer(
                "live.dodopayments.com",
                &format!(
                    "/payments?page_size=100&page_number={}&created_at_gte={from}",
                    page - 1
                ),
                id,
            ),
            "Paddle" => bearer(
                "api.paddle.com",
                &format!(
                    "/transactions?status=completed&per_page=30&created_at%5BGTE%5D={from}{}",
                    after("after")
                ),
                id,
            ),
            "Lemon Squeezy" => bearer(
                "api.lemonsqueezy.com",
                &format!("/v1/orders?page%5Bsize%5D=100&page%5Bnumber%5D={page}"),
                id,
            ),
            "Shopify" => {
                if opt.is_empty()
                    || opt.len() > 63
                    || !opt.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(tr("Укажите магазин").into());
                }
                request(
                    &format!("{opt}.myshopify.com"),
                    &format!(
                        "/admin/api/2026-10/orders.json?status=any&limit=100&created_at_min={from}&fields=id,financial_status,created_at,currency,current_subtotal_price"
                    ),
                    &format!("X-Shopify-Access-Token: {}\r\n", key(id)?),
                    None,
                )
            }
            "Gumroad" => bearer(
                "api.gumroad.com",
                &format!(
                    "/v2/sales?after={}{}",
                    start - chrono::Duration::days(1),
                    after("page_key")
                ),
                id,
            ),
            _ => Err(tr("Выберите магазин").into()),
        }
    })
}

fn services(id: &str, opt: &str) -> Result<Card> {
    let now = chrono::Utc::now().date_naive();
    let ago = |days| now - chrono::Duration::days(days);
    let invalid = tr("Сервис не вернул данные");
    let post = |host: &str, path: &str, body: Value| {
        request(
            host,
            path,
            &format!(
                "Authorization: Bearer {}\r\nContent-Type: application/json\r\n",
                key(id)?
            ),
            Some(&body.to_string()),
        )
    };
    let mut c = Card::new(id, "");
    let uid = enc(opt.trim_start_matches('@'));
    match id {
        "X Profile" => {
            let v = bearer(
                "api.x.com",
                &format!("/2/users/by/username/{uid}?user.fields=public_metrics"),
                id,
            )?;
            c.value = v["data"]["public_metrics"]["followers_count"]
                .as_u64()
                .ok_or(invalid)?
                .to_string();
        }
        "Instagram" => {
            let v = bearer(
                "graph.instagram.com",
                &format!("/v23.0/{uid}?fields=username,followers_count"),
                id,
            )?;
            c.value = v["followers_count"].as_u64().ok_or(invalid)?.to_string();
        }
        "TikTok" => {
            let v = bearer(
                "open.tiktokapis.com",
                "/v2/user/info/?fields=display_name,follower_count",
                id,
            )?;
            c.value = v["data"]["user"]["follower_count"]
                .as_u64()
                .ok_or(invalid)?
                .to_string();
        }
        "Resend" => {
            return feeds::resend(now, |after| {
                let mut path = "/emails?limit=100".to_owned();
                if !after.is_empty() {
                    std::thread::sleep(Duration::from_millis(500));
                    path.push_str("&after=");
                    path.push_str(&enc(after));
                }
                bearer("api.resend.com", &path, id)
            });
        }
        "Linear" => {
            let headers = format!(
                "Authorization: {}\r\nContent-Type: application/json\r\n",
                key(id)?
            );
            return feeds::linear(|after| {
                let body = serde_json::json!({
                    "query":"query($after: String) {viewer {assignedIssues(first: 50, after: $after) {nodes {id title state {type}} pageInfo {hasNextPage endCursor}}}}",
                    "variables":{"after": after}
                });
                request(
                    "api.linear.app",
                    "/graphql",
                    &headers,
                    Some(&body.to_string()),
                )
            });
        }
        "Supabase" => {
            let v = bearer(
                "api.supabase.com",
                &format!("/v1/projects/{uid}/health?services=auth&services=db&services=rest"),
                id,
            )?;
            let services = v.as_array().filter(|a| !a.is_empty()).ok_or(invalid)?;
            for s in services {
                c.rows.push(format!(
                    "{}   {}",
                    s["name"].as_str().ok_or(invalid)?,
                    s["status"].as_str().ok_or(invalid)?
                ));
            }
            c.value = if services.iter().all(|s| s["healthy"] == true) {
                "OK"
            } else {
                tr("Проверить")
            }
            .into();
            let response = bearer(
                "api.supabase.com",
                &format!("/v1/projects/{uid}/analytics/endpoints/usage.api-requests-count"),
                id,
            );
            if let Some(requests) = response.as_ref().ok().and_then(feeds::supabase_count) {
                c.title = format!("Supabase   {}", c.value);
                c.value = format!("{requests} API");
                c.rows.insert(
                    0,
                    veladock::local_format!(
                        "Запросы API   {requests}",
                        "API requests   {requests}"
                    ),
                );
            } else {
                c.rows.push(
                    tr("Счётчик API недоступен. Проверьте право analytics_usage_read.").into(),
                );
            }
        }
        "Plausible" => {
            let query = |start, end, dimensions: &[&str]| {
                post(
                    "plausible.io",
                    "/api/v2/query",
                    serde_json::json!({"site_id":opt,"metrics":["visitors"],"date_range":[start,end], "dimensions":dimensions}),
                )
            };
            return feeds::visitors(
                id,
                now,
                &query(ago(13), ago(7), &[])?,
                &query(ago(6), now, &[])?,
                Some(&query(ago(13), now, &["time:day"])?),
            )
            .ok_or(invalid.into());
        }
        "Dub" => {
            let v = bearer("api.dub.co", "/analytics?event=clicks&interval=7d", id)?;
            c.value = veladock::local_format!(
                "{} кликов",
                "{} clicks",
                v["clicks"].as_u64().ok_or(invalid)?
            );
        }
        "Search Console" => {
            let end = chrono::Utc::now()
                .with_timezone(&chrono_tz::America::Los_Angeles)
                .date_naive()
                - chrono::Duration::days(1);
            let v = post(
                "www.googleapis.com",
                &format!("/webmasters/v3/sites/{}/searchAnalytics/query", enc(opt)),
                serde_json::json!({"startDate":end-chrono::Duration::days(55),"endDate":end,"dimensions":["date"],"dataState":"all"}),
            )?;
            return feeds::search_clicks(&v, end).ok_or(invalid.into());
        }
        "DataFast" | "DataFast Chart" => {
            let week = |start, end| {
                bearer(
                    "datafa.st",
                    &format!(
                        "/api/v1/analytics/timeseries?fields=visitors&interval=day&startAt={start}&endAt={end}"
                    ),
                    id,
                )
            };
            return feeds::visitors(id, now, &week(ago(13), ago(7))?, &week(ago(6), now)?, None)
                .ok_or(invalid.into());
        }
        _ => return Err(tr("Укажите источник").into()),
    }
    Ok(c)
}
