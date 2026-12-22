use super::*;
use std::net::Ipv4Addr;
use veladock::phone::Session;
use windows::{Networking::Connectivity::NetworkInformation, Win32::UI::Shell::FOLDERID_Downloads};

#[derive(Default)]
pub(super) struct Phone {
    ips: Vec<Ipv4Addr>,
    ip: Option<Ipv4Addr>,
    pub session: Option<Session>,
    code: Option<TextureHandle>,
    status: String,
}

impl Phone {
    pub fn scan(&mut self) {
        self.ips.clear();
        if let Ok(hosts) = NetworkInformation::GetHostNames() {
            for h in hosts {
                if let Ok(host) = h.CanonicalName()
                    && let Ok(ip) = host.to_string().parse::<Ipv4Addr>()
                    && ip.is_private()
                    && !self.ips.contains(&ip)
                {
                    self.ips.push(ip);
                }
            }
        }
        self.ip = self.ips.first().copied();
    }
    fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn std::error::Error>> {
        use qrcodegen::{QrCode, QrCodeEcc};
        let session = Session::start(
            self.ip.ok_or(tr("Нет локального адреса"))?,
            &veladock::oauth::nonce()?,
        )?;
        let qr = QrCode::encode_text(&session.url(), QrCodeEcc::Medium)?;
        let n = (qr.size() + 8) as usize;
        let mut image = ColorImage::filled([n, n], Color32::WHITE);
        for y in 0..qr.size() {
            for x in 0..qr.size() {
                if qr.get_module(x, y) {
                    image[(x as usize + 4, y as usize + 4)] = Color32::BLACK;
                }
            }
        }
        self.code = Some(ctx.load_texture("link", image, TextureOptions::NEAREST));
        self.session = Some(session);
        self.status.clear();
        Ok(())
    }
    pub fn stop(&mut self) {
        self.session = None;
        self.code = None;
        self.status.clear();
    }
    pub fn panel(&mut self, ui: &mut Ui, hwnd: HWND) {
        ui.strong(tr("Телефон и компьютер должны быть в одной сети."));
        ui.label(tr("HTTP без шифрования. Используйте доверенную сеть. Каждый, кто получит ссылку, сможет скачать выбранный файл и предложить свой."));
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        if let Some(session) = &mut self.session {
            let mut stop = false;
            ui.horizontal(|u| {
                if let Some(qr) = &self.code {
                    let scale = (205. / qr.size_vec2().x).floor();
                    u.image((qr.id(), qr.size_vec2() * scale));
                }
                u.vertical(|u| {
                    u.label(tr("Откройте камеру телефона и отсканируйте код."));
                    u.strong(veladock::local_format!(
                        "Осталось {}",
                        "{} left",
                        duration(session.left())
                    ));
                    if u.button(tr("Копировать ссылку")).clicked() {
                        u.ctx().copy_text(session.url());
                    }
                    if u.button(tr("Остановить обмен")).clicked() {
                        stop = true;
                    }
                });
            });
            if stop {
                self.stop();
                return;
            }
            ui.separator();
            if let Some((n, len)) = session.incoming() {
                ui.strong(veladock::local_format!(
                    "На компьютер   {n} • {len} байт",
                    "To PC   {n} • {len} bytes"
                ));
                ui.horizontal(|u| {
                    if u.button(tr("Сохранить в Загрузки")).clicked() {
                        self.status = veladock::known_folder(&FOLDERID_Downloads)
                            .map_err(|e| e.to_string())
                            .and_then(|dir| {
                                session
                                    .accept(&dir.join("VelaDock"))
                                    .map_err(|e| e.to_string())
                            })
                            .map(|p| {
                                veladock::local_format!("Сохранено   {}", "Saved   {}", p.display())
                            })
                            .unwrap_or_else(|e| e);
                    }
                    if u.button(tr("Отклонить")).clicked() {
                        session.reject();
                    }
                });
                ui.separator();
            }
            if let Some(name) = session.offered() {
                ui.label(veladock::local_format!(
                    "На телефон   {name}",
                    "To phone   {name}"
                ));
                if ui.button(tr("Прекратить раздачу файла")).clicked() {
                    session.withdraw();
                }
            } else if ui.button(tr("Выбрать файл для телефона…")).clicked()
            {
                match shell::choose(hwnd, false) {
                    Ok(Some(path)) if shell::local_path(&path) => {
                        self.status = session
                            .offer(Path::new(&path))
                            .map(|_| tr("Обновите страницу на телефоне.").into())
                            .unwrap_or_else(|e| e.to_string());
                    }
                    Ok(Some(_)) => self.status = tr("Выберите локальный файл.").into(),
                    Ok(None) => {}
                    Err(e) => self.status = e.to_string(),
                }
            }
            ui.weak(tr("До 64 МБ с телефона. Сеанс закроется через 5 минут, несохранённые файлы будут удалены из памяти."));
        } else {
            if self.ips.is_empty() {
                ui.weak(tr(
                    "Не найден частный IPv4-адрес. Подключитесь к Wi-Fi или Ethernet.",
                ));
            }
            ui.horizontal_wrapped(|u| {
                for ip in &self.ips {
                    u.selectable_value(&mut self.ip, Some(*ip), ip.to_string());
                }
                if u.button(tr("Обновить сети")).clicked() {
                    self.scan();
                }
            });
            if ui
                .add_enabled(
                    self.ip.is_some(),
                    Button::new(tr("Начать обмен на 5 минут")),
                )
                .clicked()
                && let Err(e) = self.start(ui.ctx())
            {
                self.status = e.to_string();
            }
            ui.weak(tr("Если Windows запросит разрешение на входящие подключения, выберите только частную сеть."));
        }
    }
}
