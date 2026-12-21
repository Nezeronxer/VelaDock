use super::*;
const FX_CODES: [&str; 12] = [
    "USD", "EUR", "GBP", "CHF", "JPY", "CNY", "TRY", "RUB", "AED", "PLN", "KZT", "UZS",
];
impl Dock {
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
        } else if ui.link("Все валюты и источник курса").clicked() {
            self.go("Currency");
        }
    }
    pub(super) fn online(&mut self, u: &mut Ui, id: &str) {
        if let Some(c) = self.feeds.values.get(id) {
            u.strong(format!("{}    {}", c.title, c.value));
            if !c.points.is_empty() {
                let (r, _) = u.allocate_exact_size(vec2(u.available_width(), 62.), Sense::hover());
                chart(u, r, &c.points, GREEN);
            }
            for row in &c.rows {
                u.label(row);
            }
            u.separator();
        }
        if net::is_weather(id) {
            if u.link("Погода от Open-Meteo").clicked() {
                shell::open("https://open-meteo.com/");
            }
            u.label("Город");
            u.text_edit_singleline(&mut self.cfg.city);
        }
        match id {
            "Total Revenue" => {
                u.label("Выберите подключённые магазины. Для каждого сервиса сохраните ключ или файл операций в его карточке.");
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
                    u.label("Цель на 30 дней");
                    u.add(
                        TextEdit::singleline(&mut self.cfg.revenue_goal)
                            .desired_width(100.)
                            .hint_text("Сумма")
                            .char_limit(20),
                    );
                    u.add(
                        TextEdit::singleline(&mut self.cfg.goal_currency)
                            .desired_width(60.)
                            .hint_text("USD")
                            .char_limit(3),
                    );
                });
                u.weak(
                    "Валюты учитываются раздельно. День по UTC. Состав выручки зависит от сервиса.",
                );
            }
            "AI Limits" => {
                u.label("Выберите два сервиса. Их источники можно настроить здесь или в отдельных карточках.");
                for (i, service) in self.cfg.ai.iter_mut().enumerate() {
                    ComboBox::from_id_salt(("limit", i))
                        .selected_text(service.as_str())
                        .show_ui(u, |u| {
                            for name in veladock::usage::SOURCES {
                                u.selectable_value(service, name.into(), name);
                            }
                        });
                    let source = self.cfg.source.entry(service.clone()).or_default();
                    u.add(
                        TextEdit::singleline(source)
                            .hint_text("Локальный файл данных")
                            .desired_width(f32::INFINITY),
                    );
                }
                u.weak("Для живых данных GLM сохраните ключ в карточке GLM Usage.");
            }
            "ChatGPT Usage" => {
                u.label("Локальный файл сессии Codex .jsonl или JSON с лимитами. Показываются последние известные значения.");
            }
            "Claude Usage" | "Claude Plan Usage" => {
                u.label("JSON со счётчиками rate_limits из строки состояния Claude Code.");
            }
            "Gemini Usage" => {
                u.label("Локальная статистика квот в JSON с полем buckets.");
            }
            "Grok Usage" => {
                u.label("Локальная выгрузка JSON с оставшимся и общим количеством запросов или токенов.");
            }
            "OpenCode Usage" | "OpenCode Plan Usage" => {
                u.label(
                    "Полный путь к opencode.db. Только счётчики за последнюю сессию и семь дней.",
                );
            }
            "Cursor Usage" => {
                u.label("Путь к CSV из раздела Usage в Cursor.");
            }
            "GLM Usage" => {
                u.label("Z.ai • ключ API или локальный отчёт JSON.");
            }
            "WhatsApp" => {
                u.label("Разрешение Windows охватывает уведомления всех приложений. VelaDock показывает только число уведомлений WhatsApp и заголовок последнего. Эти данные не сохраняются.");
                if self.cfg.whatsapp_notifications && u.button("Отключить в VelaDock").clicked()
                {
                    self.cfg.whatsapp_notifications = false;
                    self.feeds.refresh(id);
                    self.save();
                }
                if u.button("Запросить доступ Windows").clicked() {
                    match crate::notifications::request() {
                        Ok(()) => {
                            self.cfg.whatsapp_notifications = true;
                            self.err.clear();
                            self.feeds.refresh(id);
                            self.save();
                        }
                        Err(e) => self.err = e,
                    }
                }
                if u.button("Разрешения уведомлений Windows").clicked() {
                    shell::open("ms-settings:privacy-notifications");
                }
            }
            "Stock Chart" | "Stock Watchlist" => {
                let single = id == "Stock Chart";
                let field = if single {
                    &mut self.cfg.ticker
                } else {
                    &mut self.cfg.tickers
                };
                u.label(if single {
                    "Тикер"
                } else {
                    "До пяти тикеров через запятую"
                });
                u.text_edit_singleline(field);
                u.horizontal_wrapped(|u| {
                    for t in [
                        "AAPL", "MSFT", "NVDA", "GOOGL", "TSLA", "AMZN", "META", "AMD", "NFLX",
                        "SBUX", "NKE", "COIN", "KO", "JPM",
                    ] {
                        let mut list: Vec<_> = field
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect();
                        let on = list.contains(&t);
                        if u.selectable_label(on, t).clicked() {
                            if single {
                                *field = t.into()
                            } else {
                                if on {
                                    list.retain(|s| s != &t)
                                } else if list.len() < 5 {
                                    list.push(t)
                                }
                                *field = list.join(",");
                            }
                        }
                    }
                });
            }
            "GitHub Activity" => {
                u.weak("Для открытого календаря достаточно имени. Ключ GitHub включает GraphQL.");
            }
            "Crypto" => {
                u.horizontal(|ui| {
                    ui.selectable_value(&mut self.cfg.binance, false, "Kraken");
                    ui.selectable_value(&mut self.cfg.binance, true, "Binance");
                });
                u.label("Торговая пара, например BTCUSDT");
                u.text_edit_singleline(&mut self.cfg.coin);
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
                    if u.button("⇅  Поменять").clicked() {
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
                        u.weak("Нет курса");
                    }
                });
                self.cfg.pair = format!("{a}/{b}");
                if u.link("Rates by ExchangeRate-API").clicked() {
                    shell::open("https://www.exchangerate-api.com/");
                }
            }
            _ => {}
        }
        let name = veladock::revenue::store(id).unwrap_or(id);
        let input = self.cfg.source.entry(name.into()).or_default();
        u.label(match id {
            "YouTube" => "ID канала",
            "GitHub Activity" | "LeetCode Stats" | "X Profile" => "Имя пользователя",
            "Shopify" | "Shopify Chart" => "Магазин (поддомен myshopify.com)",
            "Plausible" | "Search Console" => "Идентификатор сайта",
            "Supabase" => "Project ref",
            "Instagram" => "Instagram user ID",
            _ => "Источник данных",
        });
        u.add(
            TextEdit::singleline(input)
                .desired_width(f32::INFINITY)
                .hint_text("Или путь к локальной карточке .json"),
        );
        if net::needs_key(id) {
            u.add(
                TextEdit::singleline(&mut self.token)
                    .password(true)
                    .hint_text("Ключ API или токен только для чтения"),
            );
            u.small("Ключ сохраняется в диспетчере учётных данных Windows.");
            if u.button("Отключить").clicked() {
                if let Err(e) = net::save_key(id, "") {
                    self.err = e.to_string();
                    return;
                }
                self.token.clear();
                self.feeds.refresh(id)
            }
        }
        if u.button("Применить и обновить").clicked() {
            if net::needs_key(id)
                && !self.token.is_empty()
                && let Err(e) = net::save_key(id, self.token.trim())
            {
                self.err = e.to_string();
                return;
            }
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
