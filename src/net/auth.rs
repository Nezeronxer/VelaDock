use super::{Result, request};
use std::{net::TcpListener, sync::mpsc};
use veladock::i18n::tr;
use veladock::oauth::{self, Account, OUTLOOK};

const PREFIX: &str = "VelaDock.OAuth.1/";
pub struct Login {
    pub service: String,
    _cancel: mpsc::Sender<()>,
    result: mpsc::Receiver<Result<Account>>,
}

fn token(service: &str, account: &Account, grant: &[(&str, &str)]) -> Result<serde_json::Value> {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    form.append_pair("client_id", &account.client_id);
    let (host, path) = if service == OUTLOOK {
        form.append_pair("scope", oauth::scope(service).ok_or(tr("Сервис OAuth"))?);
        ("login.microsoftonline.com", "/common/oauth2/v2.0/token")
    } else {
        if !account.client_secret.is_empty() {
            form.append_pair("client_secret", &account.client_secret);
        }
        ("oauth2.googleapis.com", "/token")
    };
    for (key, value) in grant {
        form.append_pair(key, value);
    }
    request(
        host,
        path,
        "Content-Type: application/x-www-form-urlencoded\r\n",
        Some(&form.finish()),
    )
}
fn serialise(account: &Account) -> Result<String> {
    let text = serde_json::to_string(account).map_err(|_| tr("Формат подключения"))?;
    Ok(format!("{PREFIX}{text}"))
}
impl Login {
    pub fn start(service: &str, client: &str, secret: &str) -> Result<Self> {
        if client.is_empty()
            || client.len() > 256
            || !client
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            || secret.len() > 256
            || secret.chars().any(char::is_control)
        {
            return Err(tr("Укажите Client ID настольного приложения").into());
        }
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|_| tr("Не удалось открыть локальный порт"))?;
        let host = oauth::redirect_host(
            service,
            listener.local_addr().map_err(|_| tr("Нет порта"))?.port(),
        );
        let redirect = format!("http://{host}/");
        let nonce = || oauth::nonce().map_err(|_| tr("Генератор Windows недоступен"));
        let state = nonce()?;
        let verifier = nonce()?;
        let challenge = oauth::challenge(&verifier).map_err(|_| tr("PKCE недоступен"))?;
        let url = oauth::login_url(service, client, &redirect, &challenge, &state)
            .ok_or(tr("Сервис OAuth"))?;
        if !crate::shell::open(url.as_str()) {
            return Err(tr("Нет браузера по умолчанию").into());
        }
        let service = if service == oauth::GMAIL_READ {
            "Gmail"
        } else {
            service
        };
        let (cancel, rx) = mpsc::channel();
        let (tx, result) = mpsc::channel();
        let login = Self {
            service: service.into(),
            _cancel: cancel,
            result,
        };
        let service = service.to_string();
        let mut account = Account {
            client_id: client.into(),
            client_secret: if service == OUTLOOK {
                String::new()
            } else {
                secret.into()
            },
            refresh_token: String::new(),
        };
        std::thread::spawn(move || {
            let answer = oauth::receive(listener, &host, &state, rx).and_then(|code| {
                let doc = token(
                    &service,
                    &account,
                    &[
                        ("grant_type", "authorization_code"),
                        ("code", &code),
                        ("redirect_uri", &redirect),
                        ("code_verifier", &verifier),
                    ],
                )?;
                account.refresh_token = doc["refresh_token"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .ok_or(tr("Повторите вход с разрешением автономного доступа"))?
                    .to_owned();
                Ok(account)
            });
            let _ = tx.send(answer);
        });
        Ok(login)
    }
    pub fn finish(&self) -> Option<Result<()>> {
        match self.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(tr("Вход прерван").into())),
            Ok(result) => Some(result.and_then(|a| {
                super::save_key(&self.service, &serialise(&a)?).map_err(|e| e.to_string())
            })),
        }
    }
}

pub(super) fn access(service: &str, raw: String) -> Result<String> {
    let Some(json) = raw.strip_prefix(PREFIX) else {
        return Ok(raw);
    };
    oauth::scope(service).ok_or(tr("Тип подключения"))?;
    let mut account: Account = serde_json::from_str(json).map_err(|_| tr("Подключите заново"))?;
    let doc = token(
        service,
        &account,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &account.refresh_token),
        ],
    )?;
    let access = doc["access_token"]
        .as_str()
        .filter(|v| !v.is_empty() && !v.chars().any(char::is_control))
        .ok_or(tr("Повторите вход"))?;
    // A user may disconnect while token renewal is in progress.
    let _guard = super::CREDENTIALS
        .lock()
        .map_err(|_| tr("Подключение занято"))?;
    if super::stored(service).ok().as_deref() != Some(&raw) {
        return Err(tr("Подключение изменилось").into());
    }
    if let Some(replacement) = doc["refresh_token"]
        .as_str()
        .filter(|v| !v.is_empty() && *v != account.refresh_token)
    {
        account.refresh_token = replacement.to_owned();
        super::write_key(service, &serialise(&account)?).map_err(|e| e.to_string())?;
    }
    Ok(access.into())
}
