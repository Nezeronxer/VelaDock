use super::*;
use veladock::mail::{Folder, Page};

#[derive(Default)]
pub(super) struct Mailbox {
    read: bool,
    query: String,
    folder: Folder,
    cursors: Vec<String>,
    page: Option<Page>,
    error: String,
    pending: Option<net::Inbox>,
}

impl Mailbox {
    fn load(&mut self) {
        self.error.clear();
        self.page = None;
        self.pending = Some(net::inbox(
            self.folder,
            self.query.clone(),
            self.cursors.last().cloned(),
        ));
    }

    fn show(&mut self, u: &mut Ui) {
        if let Some(job) = &self.pending {
            use std::sync::mpsc::TryRecvError;
            match job.result.try_recv() {
                Ok(Ok(page)) => self.page = Some(page),
                Ok(Err(e)) => self.error = e,
                Err(TryRecvError::Disconnected) => self.error = tr("Нет ответа Gmail").into(),
                Err(TryRecvError::Empty) => {
                    u.horizontal(|u| {
                        u.spinner();
                        u.label(tr("Загрузка заголовков…"));
                        if u.button(tr("Отмена")).clicked() {
                            self.pending = None;
                        }
                    });
                    u.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
            }
            self.pending = None;
        }
        u.horizontal_wrapped(|u| {
            for (f, title) in [
                (Folder::Inbox, tr("Входящие")),
                (Folder::Unread, tr("Непрочитанные")),
                (Folder::Starred, tr("Помеченные")),
            ] {
                if u.selectable_label(f == self.folder, title).clicked() {
                    self.folder = f;
                    self.cursors.clear();
                    self.load();
                }
            }
        });
        u.horizontal(|u| {
            let input = u.add(
                TextEdit::singleline(&mut self.query)
                    .char_limit(320)
                    .desired_width((u.available_width() - 85.).max(100.))
                    .hint_text(tr("Поиск в Gmail")),
            );
            if input.changed() {
                self.cursors.clear();
                self.page = None;
                self.error.clear();
            }
            if u.button(tr("Найти")).clicked()
                || input.lost_focus() && u.input(|i| i.key_pressed(Key::Enter))
            {
                self.cursors.clear();
                self.load();
            }
        });
        if !self.error.is_empty() {
            u.label(&self.error);
        }
        if let Some(page) = &self.page {
            let mut go = false;
            if page.items.is_empty() {
                u.weak(tr("Писем нет"));
            }
            for row in &page.items {
                u.separator();
                u.horizontal(|u| {
                    u.weak(&row.when);
                    let sender = short(&row.sender, 38);
                    if row.unread {
                        u.strong(sender);
                    } else {
                        u.label(sender);
                    }
                });
                let star = if row.starred { "★ " } else { "" };
                let title = if row.title.is_empty() {
                    tr("(без темы)")
                } else {
                    &row.title
                };
                if u.link(format!("{star}{}", short(title, 68)))
                    .on_hover_text(title)
                    .clicked()
                {
                    shell::open(&format!("https://mail.google.com/mail/#all/{}", row.id));
                }
            }
            u.horizontal(|u| {
                if !self.cursors.is_empty() && u.button(tr("Назад")).clicked() {
                    self.cursors.pop();
                    go = true;
                }
                if let Some(next) = &page.next
                    && u.button(tr("Далее")).clicked()
                {
                    self.cursors.push(next.clone());
                    go = true;
                }
            });
            if go {
                self.load();
            }
        }
        u.weak(tr(
            "Список и поиск требуют доступа на чтение. Письмо откроется в Gmail в браузере.",
        ));
        u.separator();
    }
}
pub(super) fn chatgpt_mark(ui: &Ui, r: Rect, fg: Color32) {
    let key = Id::new("openai-mark");
    let texture = ui
        .data(|d| d.get_temp::<TextureHandle>(key))
        .unwrap_or_else(|| {
            let img = image::load_from_memory(include_bytes!("../../packaging/openai.png"))
                .expect("embedded OpenAI mark")
                .into_rgba8();
            let pixels =
                ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img);
            let tex = ui
                .ctx()
                .load_texture("OpenAI", pixels, TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(key, tex.clone()));
            tex
        });
    ui.painter().image(
        texture.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        fg,
    );
}

pub(super) fn usage_rect(ui: &Ui, mut r: Rect, id: &str, fg: Color32) -> Rect {
    if id == "ChatGPT Usage" {
        let side = r.height() * 0.54;
        chatgpt_mark(
            ui,
            Rect::from_center_size(r.left_center() + vec2(side, 0.), Vec2::splat(side)),
            fg,
        );
        r.min.x += side * 1.48;
    }
    r
}

pub(super) fn meters(ui: &Ui, r: Rect, id: &str, fg: Color32, bars: &[veladock::usage::Meter]) {
    let p = ui.painter();
    let s = r.height() / 52.;
    let r = usage_rect(ui, r, id, fg);
    let two = bars.len() > 1;
    let combined = id == "AI Limits";
    let name = id.split_whitespace().next().unwrap_or(id);
    let sub = fg.gamma_multiply(0.65);
    for (i, m) in bars.iter().take(2).enumerate() {
        let y = r.center().y
            + if !two {
                0.
            } else if i == 0 {
                -11. * s
            } else {
                11. * s
            };
        let left = r.left() + 8. * s;
        let right = r.right() - 8. * s;
        let title = if combined { m.label.as_str() } else { name };
        let label = if id == "ChatGPT Usage" && two {
            if i == 0 {
                "ChatGPT".to_owned()
            } else {
                m.label.clone()
            }
        } else if combined || !two {
            title.to_string()
        } else if i == 0 {
            format!("{}  {}", short(title, 7), short(&m.label, 8))
        } else {
            short(&m.label, 14)
        };
        let size = (11. * s).max(10.);
        let bar_start = r.left()
            + r.width()
                * if id == "ChatGPT Usage" {
                    0.51
                } else if combined || !two {
                    0.35
                } else {
                    0.458
                };
        tiles::line(
            p,
            pos2(left, y),
            bar_start - left - 3.,
            &label,
            strong(size),
            fg,
        );
        if let Some(percent) = m.percent {
            let line = Rect::from_min_size(
                pos2(bar_start, y - s * 2.),
                vec2(
                    r.width() * if combined || !two { 0.22 } else { 0.13 },
                    4. * s,
                ),
            );
            p.rect_filled(line, 2, fg.gamma_multiply(0.12));
            if percent > 0. {
                let fill = Rect::from_min_size(
                    line.min,
                    vec2(line.width() * percent / 100., line.height()),
                );
                p.rect_filled(
                    fill,
                    2,
                    if percent >= 90. {
                        RED
                    } else if percent >= 75. {
                        rgb(241, 153, 11)
                    } else {
                        GREEN
                    },
                );
            }
            let start = line.right() + 3.;
            tiles::line(
                p,
                pos2(start, y),
                right - start - 33. * s,
                &m.remaining(Utc::now()),
                FontId::proportional(9. * s),
                sub,
            );
        } else {
            tiles::line(
                p,
                pos2(bar_start, y),
                right - bar_start,
                &m.value,
                strong(size),
                sub,
            );
            continue;
        }
        p.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            short(&m.value, 16),
            strong(size),
            fg,
        );
    }
}
const FX_CODES: [&str; 12] = [
    "USD", "EUR", "GBP", "CHF", "JPY", "CNY", "TRY", "RUB", "AED", "PLN", "KZT", "UZS",
];
pub(super) fn quote_tile(u: &Ui, r: Rect, id: &str, quote: &veladock::feeds::Card, fg: Color32) {
    let p = u.painter();
    let s = r.height() / 52.;
    let y = r.center().y;
    let mut parts = quote.title.split_whitespace();
    let ticker = parts.next().unwrap_or("");
    let change = parts.next().unwrap_or("");
    let tone = if quote.stale {
        fg.gamma_multiply(0.62)
    } else if change.starts_with('-') {
        RED
    } else {
        GREEN
    };
    let soft = fg.gamma_multiply(0.63);
    let x = r.left() + 11. * s;
    if id == "Metric" {
        let icon = pos2(r.left() + 26. * s, y);
        p.rect_filled(
            Rect::from_center_size(icon, Vec2::splat(35. * s)),
            9. * s,
            rgb(20, 21, 24),
        );
        let symbol = if ticker.starts_with("BTC") || ticker.starts_with("XBT") {
            "₿".to_owned()
        } else {
            ticker.chars().take(3).collect()
        };
        text(
            u,
            icon,
            &symbol,
            if symbol == "₿" { 22. * s } else { 12. * s },
            Color32::WHITE,
        );
        let x = x + 40. * s;
        let end = r.right() - 7. * s;
        let tag = p.text(
            pos2(end, y - 11. * s),
            Align2::RIGHT_CENTER,
            tr(change),
            strong(10. * s),
            tone,
        );
        tiles::line(
            p,
            pos2(x, y - 11. * s),
            tag.left() - x - 3. * s,
            ticker,
            strong(10. * s),
            soft,
        );
        tiles::line(
            p,
            pos2(x, y + 8. * s),
            end - x,
            &quote.value,
            strong(17. * s),
            fg,
        );
    } else {
        let title = p.text(
            pos2(x, y - 15. * s),
            Align2::LEFT_CENTER,
            short(ticker, 10),
            strong(11. * s),
            fg,
        );
        if let Some(name) = quote.rows.first() {
            tiles::line(
                p,
                pos2(title.right() + 6. * s, y - 15. * s),
                r.right() - title.right() - 13. * s,
                name,
                FontId::proportional(10. * s),
                soft,
            );
        }
        tiles::line(
            p,
            pos2(x, y),
            r.width() - 16. * s,
            &quote.value,
            strong(19. * s),
            fg,
        );
        p.text(
            pos2(x, y + 16. * s),
            Align2::LEFT_CENTER,
            tr(change),
            strong(10.5 * s),
            tone,
        );
    }
}

impl Dock {
    pub(super) fn stocks(&mut self, u: &mut Ui, id: &str) {
        use veladock::markets;
        let single = id != "Stock Watchlist";
        let (field, title) = match id {
            "Stock" => (&mut self.cfg.stock, tr("Котировка")),
            "Stock Chart" => (&mut self.cfg.ticker, tr("График акции")),
            _ => (&mut self.cfg.tickers, tr("Список акций")),
        };
        let picked = markets::symbols(field);
        let mut selection = None;
        let mut clear = false;
        let mut close = false;
        let fg = u.visuals().text_color();
        let dim = fg.gamma_multiply(0.63);
        let src = self.cfg.source.entry(id.to_owned()).or_default();
        u.horizontal(|u| {
            u.label(RichText::new(title).font(strong(16.)));
            if !single {
                u.weak(format!("{}/5", picked.len()));
            }
            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                close = tiles::close(u);
                if !picked.is_empty() || !src.is_empty() {
                    clear = u.add(Button::new(tr("Отключить")).frame(false)).clicked();
                }
            });
        });
        if close {
            self.dismiss();
            return;
        }
        let query = tiles::query(u, &mut self.edit, tr("Компания или тикер"));
        let options = markets::choices(&self.edit, &picked);
        if query.lost_focus() && u.input(|i| i.key_pressed(Key::Enter)) {
            if let Some((s, _)) = options.first() {
                selection = Some(s.to_string());
            }
            query.request_focus();
        }
        let quote = self.feeds.values.get(id);
        let available = (u.available_height() - 41.).max(36.);
        ScrollArea::vertical()
            .id_salt((id, &self.edit))
            .max_height(available)
            .auto_shrink([false, false])
            .show(u, |u| {
                u.spacing_mut().item_spacing.y = 2.;
                if options.is_empty() {
                    u.weak(tr("Проверьте название или тикер"));
                }
                for (symbol, company) in options {
                    let on = picked.iter().any(|s| symbol.eq_ignore_ascii_case(s));
                    let enabled = single || on || picked.len() < 5;
                    let name = symbol.to_ascii_uppercase();
                    let (r, resp) = u.allocate_exact_size(
                        vec2(u.available_width() - 4., 32.),
                        if enabled {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    );
                    if !u.is_rect_visible(r) {
                        continue;
                    }
                    let resp = if enabled {
                        resp.on_hover_cursor(CursorIcon::PointingHand)
                    } else {
                        resp
                    };
                    resp.widget_info(|| {
                        WidgetInfo::selected(
                            WidgetType::SelectableLabel,
                            enabled,
                            on,
                            format!("{name} {company}"),
                        )
                    });
                    if resp.clicked() {
                        selection = Some(name.clone());
                    }
                    let p = u.painter();
                    if enabled && (on || resp.hovered() || resp.has_focus()) {
                        p.rect_filled(r, 8, BLUE.gamma_multiply(if on { 0.15 } else { 0.09 }));
                    }
                    let left = r.left_center();
                    if on {
                        tiles::glyph(u, left + vec2(13., 0.), '\u{e73e}', "✓", 12., BLUE);
                    }
                    let label = p.text(
                        left + vec2(26., 0.),
                        Align2::LEFT_CENTER,
                        &name,
                        strong(13.),
                        if enabled { fg } else { dim },
                    );
                    let mut end = r.right() - 9.;
                    if on && let Some(card) = quote {
                        let value = if single {
                            Some((
                                card.value.as_str(),
                                card.title.split_whitespace().nth(1).unwrap_or(""),
                            ))
                        } else {
                            card.stocks
                                .iter()
                                .find(|(t, _, _)| t.eq_ignore_ascii_case(&name))
                                .map(|(_, v, p)| (v.as_str(), p.as_str()))
                        };
                        if let Some((price, change)) = value {
                            let tone = if change == "ранее" {
                                dim
                            } else if change.starts_with('-') {
                                RED
                            } else {
                                GREEN
                            };
                            let tag = p.text(
                                pos2(end, left.y),
                                Align2::RIGHT_CENTER,
                                tr(change),
                                strong(11.),
                                tone,
                            );
                            end = p
                                .text(
                                    pos2(tag.left() - 6., left.y),
                                    Align2::RIGHT_CENTER,
                                    short(price, 13),
                                    strong(12.),
                                    fg,
                                )
                                .left()
                                - 10.;
                        }
                    }
                    if !company.is_empty() && end > label.right() + 12. {
                        tiles::line(
                            p,
                            pos2(label.right() + 5., left.y),
                            end - label.right() - 5.,
                            company,
                            FontId::proportional(12.),
                            dim,
                        );
                    }
                }
            });
        let before = src.clone();
        u.horizontal(|u| {
            files::browse(u, self.hwnd, src, &mut self.err, false);
            if quote.is_some_and(|c| c.stale) {
                u.weak(tr("«Ранее» — последняя цена до потери связи."));
            } else if !self.err.is_empty() {
                u.colored_label(RED, short(&self.err, 30))
                    .on_hover_text(&self.err);
            } else if !src.is_empty() {
                u.weak(tr("Данные из файла")).on_hover_text(src.as_str());
            } else if !single && picked.len() == 5 {
                u.weak(tr("Чтобы добавить акцию, снимите одну галочку."));
            } else {
                u.weak(if single {
                    tr("Выберите одну акцию")
                } else {
                    tr("На панели видны первые три акции")
                });
            }
        });
        let next = if clear {
            Some(String::new())
        } else {
            selection.and_then(|s| markets::toggle(field, &s, single))
        };
        if let Some(value) = &next {
            field.clone_from(value);
            src.clear();
            self.edit.clear();
            self.err.clear();
        }
        if next.is_some() || *src != before {
            self.feeds.refresh(id);
            self.save();
        }
    }

    pub(super) fn poll_login(&mut self) {
        let (name, result) = if let Some(done) = self
            .permission
            .as_ref()
            .and_then(crate::notifications::finish)
        {
            self.permission = None;
            if done.is_ok() {
                self.cfg.whatsapp_notifications = true;
            }
            ("WhatsApp".into(), done)
        } else {
            let Some(login) = &self.login else { return };
            let Some(result) = login.finish() else { return };
            let name = login.service.clone();
            self.login = None;
            (name, result)
        };
        match result {
            Ok(()) => {
                let id = if let Some(i) = net::CALENDARS.iter().position(|s| s == &name) {
                    self.cfg.calendars[i] = true;
                    "Calendar"
                } else {
                    &name
                };
                if id == "Gmail" {
                    self.mail = Mailbox::default();
                }
                self.feeds.refresh(id);
                self.err.clear();
                self.save();
                self.alarm = veladock::local_format!("{} подключён", "{} connected", name);
            }
            Err(e) => {
                self.err = e.clone();
                self.alarm = short(&e, 23);
            }
        }
        self.alarm_until = self.now + 6;
    }
    pub(super) fn sign_in(&mut self, u: &mut Ui, service: &str) {
        if let Some(login) = &self.login {
            u.label(veladock::local_format!(
                "Ожидается вход в {} через браузер.",
                "Waiting for {} sign-in in your browser.",
                login.service
            ));
            if u.button(tr("Отменить вход")).clicked() {
                self.login = None;
            }
            return;
        }
        let microsoft = service == veladock::oauth::OUTLOOK;
        u.push_id(("auth", service), |u| {
            u.collapsing(if microsoft { tr("Войти через Microsoft") } else { tr("Войти через Google") }, |u| {
                u.label(if microsoft {
                    tr("Укажите ID настольного приложения с адресом возврата http://localhost/ и разрешением Calendars.Read.")
                } else {
                    tr("Укажите данные настольного приложения в Google Cloud.")
                });
                if service == "Gmail" {
                    u.switch(&mut self.mail.read, tr("Список и поиск писем"));
                    u.label(if self.mail.read {
                        tr("Google разрешит чтение всей почты. VelaDock запрашивает только счётчик, ярлыки и заголовки. Поиск выполняет Gmail.")
                    } else {
                        tr("Доступ к ярлыкам Gmail для счётчика входящих. Список писем недоступен.")
                    });
                }
                u.add(TextEdit::singleline(&mut self.client).hint_text("Client ID"));
                if !microsoft {
                    u.add(TextEdit::singleline(&mut self.client_secret).password(true).hint_text("Client secret"));
                }
                u.weak(tr("Подключение сохраняется в диспетчере учётных данных Windows. Кнопка «Отключить» удаляет локальные данные входа."));
                if u.add_enabled(!self.client.trim().is_empty(), Button::new(tr("Открыть браузер"))).clicked() {
                    let scope = if service == "Gmail" && self.mail.read { veladock::oauth::GMAIL_READ } else { service };
                    match net::auth::Login::start(scope, self.client.trim(), self.client_secret.trim()) {
                        Ok(login) => {
                            self.login = Some(login);
                            self.client_secret.clear();
                            self.err.clear();
                        }
                        Err(e) => self.err = e,
                    }
                }
            })
        });
    }
    pub(super) fn fx_inline(&mut self, ui: &mut Ui, r: Rect) {
        let Some(c) = self.feeds.values.get("Currency") else {
            return;
        };
        let Some((a, b)) = self.cfg.pair.split_once('/') else {
            return;
        };
        let Some(sum) = c.convert(self.cfg.amount, a, b) else {
            return;
        };
        let s = r.height() / 52.;
        let x = r.right() - 23. * s;
        let fg = ui.visuals().text_color();
        text(ui, pos2(x, r.center().y), "⇅", 13. * s, fg);
        for (i, name, n) in [(0, a, self.cfg.amount), (1, b, sum)] {
            let k = if i == 0 { -1. } else { 1. };
            ui.painter().text(
                pos2(x, r.center().y + 15. * s * k),
                Align2::CENTER_CENTER,
                name,
                strong(10. * s),
                fg,
            );
            let rect = Rect::from_center_size(
                pos2(r.left() + r.width() * 0.37, r.center().y + 11. * s * k),
                vec2(r.width() * 0.68, s * 22.),
            );
            let id = Id::new(("amount", i));
            if !ui.memory(|m| m.has_focus(id)) {
                self.fx[i] = if n.fract() == 0. {
                    format!("{n:.0}")
                } else {
                    format!("{n:.2}").replace('.', ",")
                };
            }
            let edit = TextEdit::singleline(&mut self.fx[i])
                .char_limit(18)
                .frame(false)
                .margin(Margin::ZERO)
                .font(strong(if i == 0 { 13. } else { 17. } * s))
                .vertical_align(Align::Center)
                .id(id);
            let response = ui.put(rect, edit);
            if response.gained_focus()
                && let Some(mut state) = TextEdit::load_state(ui.ctx(), id)
            {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(self.fx[i].chars().count()),
                    )));
                state.store(ui.ctx(), id);
            }
            if response.changed()
                && let Ok(v) = self.fx[i].trim().replace(',', ".").parse::<f64>()
                && let Some(v) = if i == 0 { Some(v) } else { c.convert(v, b, a) }
                && (0.0..=1e15).contains(&v)
            {
                self.cfg.amount = v;
            }
        }
    }
    pub(super) fn fx_picker(&mut self, ui: &mut Ui, to: bool) {
        let Some((a, b)) = self.cfg.pair.split_once('/') else {
            return;
        };
        let selected = if to { b } else { a };
        let data = self.feeds.values.get("Currency");
        let mut choice = None;
        let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
        for pair in FX_CODES.chunks(2) {
            ui.horizontal(|ui| {
                for name in pair {
                    let active = *name == selected;
                    let ok = data.is_some_and(|c| c.rates.contains_key(*name));
                    let fill = if active {
                        BLUE
                    } else {
                        ui.visuals().text_color().gamma_multiply(0.06)
                    };
                    let fg = if active {
                        Color32::WHITE
                    } else {
                        ui.visuals().text_color()
                    };
                    let btn = Button::new(RichText::new(*name).font(strong(16.)).color(fg))
                        .min_size(vec2(width, 48.))
                        .corner_radius(10)
                        .fill(fill);
                    if ui.add_enabled(ok, btn).clicked() {
                        choice = Some(*name);
                    }
                }
            });
        }
        if let Some(name) = choice {
            self.cfg.pair = if to {
                format!("{a}/{name}")
            } else {
                format!("{name}/{b}")
            };
            self.dismiss();
        } else if ui.link(tr("Все валюты и источник курса")).clicked() {
            self.go("Currency");
        }
    }
    pub(super) fn online(&mut self, u: &mut Ui, id: &str) {
        if let Some(c) = self.feeds.values.get(id) {
            if id == "ChatGPT Usage" && !c.meters.is_empty() {
                let accent = self.accent();
                u.columns(c.meters.len(), |columns| {
                    for (i, (col, m)) in columns.iter_mut().zip(&c.meters).enumerate() {
                        Frame::new()
                            .inner_margin(12)
                            .corner_radius(13)
                            .fill(col.visuals().text_color().gamma_multiply(0.07))
                            .show(col, |u| {
                                u.horizontal(|u| {
                                    media::symbol(
                                        u,
                                        if i == 0 { '\u{e823}' } else { '\u{e787}' },
                                        "◷",
                                    );
                                    u.strong(&m.label);
                                    u.with_layout(Layout::right_to_left(Align::Center), |u| {
                                        u.label(RichText::new(&m.value).font(strong(20.)));
                                    });
                                });
                                let used = m.percent.unwrap_or_default();
                                u.add(ProgressBar::new(used / 100.).desired_height(6.).fill(
                                    if used >= 90. {
                                        RED
                                    } else if used >= 75. {
                                        rgb(242, 176, 77)
                                    } else {
                                        accent
                                    },
                                ));
                                if let Some(t) = m.at {
                                    u.weak(veladock::local_format!(
                                        "Сброс · {}",
                                        "Reset · {}",
                                        t.with_timezone(&Local).format("%d.%m %H:%M")
                                    ));
                                }
                            });
                    }
                });
            } else {
                u.strong(format!("{}    {}", c.title, c.value));
                if !c.points.is_empty() && !matches!(id, "Stock" | "Metric") {
                    let (r, _) =
                        u.allocate_exact_size(vec2(u.available_width(), 62.), Sense::hover());
                    chart(u, r, &c.points, GREEN);
                }
                for row in &c.rows {
                    u.label(row);
                }
            }
            u.separator();
        }
        if net::is_weather(id) {
            if u.link(tr("Погода от Open-Meteo")).clicked() {
                shell::open("https://open-meteo.com/");
            }
            if id == "UV & Air" && u.link(tr("CAMS • качество воздуха и индекс UV")).clicked()
            {
                shell::open("https://open-meteo.com/en/docs/air-quality-api");
            }
            u.label(tr("Город"));
            u.text_edit_singleline(&mut self.cfg.city);
        }
        match id {
            "Gmail" => self.mail.show(u),
            "Total Revenue" => {
                u.label(tr("Выберите подключённые магазины. Для каждого сервиса сохраните ключ или файл операций в его карточке."));
                u.horizontal_wrapped(|u| {
                    for name in veladock::revenue::STORES {
                        let on = self.cfg.stores.iter().any(|s| s == name);
                        if u.selectable_label(on, name).clicked() {
                            if on {
                                self.cfg.stores.retain(|s| s != name);
                            } else {
                                self.cfg.stores.push(name.into());
                            }
                        }
                    }
                });
                u.horizontal(|u| {
                    u.label(tr("Цель на 30 дней"));
                    u.add(
                        TextEdit::singleline(&mut self.cfg.revenue_goal)
                            .desired_width(100.)
                            .hint_text(tr("Сумма"))
                            .char_limit(20),
                    );
                    u.add(
                        TextEdit::singleline(&mut self.cfg.goal_currency)
                            .desired_width(60.)
                            .hint_text("USD")
                            .char_limit(3),
                    );
                });
                u.weak(tr(
                    "Валюты учитываются раздельно. День по UTC. Состав выручки зависит от сервиса.",
                ));
            }
            "AI Limits" => {
                u.label(tr("Выберите два сервиса. Их источники можно настроить здесь или в отдельных карточках."));
                for (i, service) in self.cfg.ai.iter_mut().enumerate() {
                    ComboBox::from_id_salt(("limit", i))
                        .selected_text(service.as_str())
                        .show_ui(u, |u| {
                            for name in veladock::usage::SOURCES {
                                u.selectable_value(service, name.into(), name);
                            }
                        });
                    let source = self.cfg.source.entry(service.clone()).or_default();
                    u.horizontal(|u| {
                        u.add(TextEdit::singleline(&mut *source).hint_text(
                            if service == "ChatGPT Usage" {
                                tr("Авто · сеансы Codex")
                            } else {
                                tr("Локальный файл данных")
                            },
                        ));
                        files::browse(u, self.hwnd, source, &mut self.err, false);
                        if service == "ChatGPT Usage" {
                            files::browse(u, self.hwnd, source, &mut self.err, true);
                        }
                    });
                }
                u.weak(tr(
                    "Для живых данных GLM сохраните ключ в карточке GLM Usage.",
                ));
            }
            "ChatGPT Usage" => {
                u.label(tr("Оставьте поле пустым для автоматического поиска лимитов Codex. Для ручной настройки выберите папку sessions, .jsonl или JSON с лимитами. Данные остаются на компьютере."));
            }
            "Claude Usage" | "Claude Plan Usage" => {
                u.label(tr("Для Claude Code укажите VelaDock.exe --claude-status в statusLine и оставьте поле пустым. Для ручной загрузки выберите JSON с rate_limits."));
                if u.link(tr("Как подключить Claude Code")).clicked() {
                    shell::open("https://github.com/Nezeronxer/VelaDock/blob/main/docs/claude.md");
                }
            }
            "Gemini Usage" => {
                u.label(tr("Локальная статистика квот в JSON с полем buckets."));
            }
            "Grok Usage" => {
                u.label(tr("Локальная выгрузка JSON с оставшимся и общим количеством запросов или токенов."));
            }
            "OpenCode Usage" | "OpenCode Plan Usage" => {
                u.label(tr(
                    "Полный путь к opencode.db. Только счётчики за последнюю сессию и семь дней.",
                ));
            }
            "Cursor Usage" => {
                u.label(tr("Путь к CSV из раздела Usage в Cursor."));
            }
            "GLM Usage" => {
                u.label(tr("Z.ai • ключ API или локальный отчёт JSON."));
            }
            "WhatsApp" => {
                u.label(tr("Разрешение Windows охватывает уведомления всех приложений. VelaDock показывает только число уведомлений WhatsApp и заголовок последнего. Эти данные не сохраняются."));
                if self.permission.is_some() {
                    u.weak(tr("Ожидается разрешение Windows…"));
                    if u.button(tr("Отменить подключение")).clicked() {
                        self.permission = None;
                    }
                } else if self.cfg.whatsapp_notifications
                    && u.button(tr("Отключить в VelaDock")).clicked()
                {
                    self.cfg.whatsapp_notifications = false;
                    self.feeds.refresh(id);
                    self.save();
                }
                if self.permission.is_none() && u.button(tr("Запросить доступ Windows")).clicked()
                {
                    match crate::notifications::request() {
                        Ok(op) => {
                            self.err.clear();
                            self.permission = Some(op);
                        }
                        Err(e) => self.err = e,
                    }
                }
                if u.button(tr("Разрешения уведомлений Windows")).clicked() {
                    shell::open("ms-settings:privacy-notifications");
                }
            }
            "GitHub Activity" => {
                u.weak(tr(
                    "Для открытого календаря достаточно имени. Ключ GitHub включает GraphQL.",
                ));
            }
            "Crypto" | "Metric" => {
                u.horizontal(|ui| {
                    ui.selectable_value(&mut self.cfg.binance, false, "Kraken");
                    ui.selectable_value(&mut self.cfg.binance, true, "Binance");
                });
                u.label(tr("Торговая пара, например BTCUSDT"));
                let symbol = if id == "Crypto" {
                    &mut self.cfg.coin
                } else {
                    &mut self.cfg.metric
                };
                if u.text_edit_singleline(symbol).changed() {
                    symbol.make_ascii_uppercase();
                }
                u.horizontal_wrapped(|u| {
                    for code in if self.cfg.binance {
                        ["BTCUSDT", "ETHUSDT", "SOLUSDT"]
                    } else {
                        ["BTCUSD", "ETHUSD", "SOLUSD"]
                    } {
                        if u.selectable_label(symbol == code, code).clicked() {
                            *symbol = code.into();
                        }
                    }
                });
            }
            "Currency" => {
                let (a, b) = self.cfg.pair.split_once('/').unwrap_or(("USD", "EUR"));
                let (mut a, mut b) = (a.to_string(), b.to_string());
                let data = self.feeds.values.get(id).filter(|c| !c.rates.is_empty());
                let mut currencies: Vec<_> = FX_CODES.into();
                if let Some(c) = data {
                    currencies.retain(|x| c.rates.contains_key(*x));
                    for name in c.rates.keys() {
                        if !currencies.contains(&name.as_str()) {
                            currencies.push(name);
                        }
                    }
                }
                let select = |ui: &mut Ui, which: &str, code: &mut String| {
                    ComboBox::from_id_salt(which)
                        .selected_text(code.as_str())
                        .show_ui(ui, |ui| {
                            for v in &currencies {
                                ui.selectable_value(code, (*v).to_string(), *v);
                            }
                        });
                };
                u.horizontal(|u| {
                    select(u, "from", &mut a);
                    u.add(
                        DragValue::new(&mut self.cfg.amount)
                            .speed(0.1)
                            .range(0.0..=1e15)
                            .fixed_decimals(2),
                    );
                    if u.button(tr("⇅  Поменять")).clicked() {
                        if let Some(n) = data.and_then(|d| d.convert(self.cfg.amount, &a, &b)) {
                            self.cfg.amount = n;
                        }
                        std::mem::swap(&mut a, &mut b);
                    }
                });
                u.horizontal(|u| {
                    select(u, "to", &mut b);
                    if let Some(c) = data
                        && let Some(mut amount) = c.convert(self.cfg.amount, &a, &b)
                    {
                        if u.add(
                            DragValue::new(&mut amount)
                                .speed(0.1)
                                .range(0.0..=1e15)
                                .fixed_decimals(2),
                        )
                        .changed()
                            && let Some(base) = c.convert(amount, &b, &a)
                        {
                            self.cfg.amount = base;
                        }
                    } else {
                        u.weak(tr("Нет курса"));
                    }
                });
                self.cfg.pair = format!("{a}/{b}");
                if u.link("Rates by ExchangeRate-API").clicked() {
                    shell::open("https://www.exchangerate-api.com/");
                }
            }
            _ => {}
        }
        if veladock::oauth::scope(id).is_some() {
            self.sign_in(u, id);
        }
        let name = veladock::revenue::store(id).unwrap_or(id);
        let input = self.cfg.source.entry(name.into()).or_default();
        u.label(match id {
            "YouTube" => tr("ID канала"),
            "GitHub Activity" | "LeetCode Stats" | "X Profile" => tr("Имя пользователя"),
            "Shopify" | "Shopify Chart" => tr("Магазин (поддомен myshopify.com)"),
            "Plausible" | "Search Console" => tr("Идентификатор сайта"),
            "Supabase" => "Project ref",
            "Instagram" => "Instagram user ID",
            _ => tr("Источник данных"),
        });
        u.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut *input).hint_text(if id == "ChatGPT Usage" {
                    tr("Авто · сеансы Codex")
                } else {
                    tr("Или путь к карточке .json")
                }),
            );
            files::browse(ui, self.hwnd, input, &mut self.err, false);
            if id == "ChatGPT Usage" {
                files::browse(ui, self.hwnd, input, &mut self.err, true);
            }
        });
        if net::needs_key(id) {
            u.add(
                TextEdit::singleline(&mut self.token)
                    .password(true)
                    .hint_text(tr("Ключ API или токен только для чтения")),
            );
            u.small(tr("Ключ сохраняется в диспетчере учётных данных Windows."));
            if u.button(tr("Отключить")).clicked() {
                if self.login.as_ref().is_some_and(|l| l.service == id) {
                    self.login = None;
                }
                if let Err(e) = net::save_key(id, "") {
                    self.err = e.to_string();
                    return;
                }
                self.mail = Default::default();
                self.token.clear();
                self.feeds.refresh(id)
            }
        }
        if u.button(tr("Применить и обновить")).clicked() {
            if net::needs_key(id)
                && !self.token.is_empty()
                && let Err(e) = net::save_key(id, self.token.trim())
            {
                self.err = e.to_string();
                return;
            }
            if !self.token.is_empty() && self.login.as_ref().is_some_and(|l| l.service == id) {
                self.login = None;
            }
            self.mail = Default::default();
            self.token.clear();
            self.err.clear();
            self.save();
            self.feeds.refresh(id);
            if veladock::usage::SOURCES.contains(&id) {
                self.feeds.refresh("AI Limits");
            }
            self.feeds.tick(&self.cfg);
        }
    }
}
