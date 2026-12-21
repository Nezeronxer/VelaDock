use super::*;
impl Dock {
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
            u.label("Город • Open-Meteo");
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
            "Crypto" => {
                u.label("Торговая пара Binance");
                u.text_edit_singleline(&mut self.cfg.coin);
            }
            "Currency" => {
                u.add(DragValue::new(&mut self.cfg.amount).range(0.0..=1e12));
                u.text_edit_singleline(&mut self.cfg.pair);
                let (a, b) = self.cfg.pair.split_once('/').unwrap_or(("USD", "EUR"));
                let (mut a, mut b) = (a.to_string(), b.to_string());
                for section in [&mut a, &mut b] {
                    u.horizontal_wrapped(|u| {
                        for v in [
                            "USD", "EUR", "GBP", "RUB", "CHF", "JPY", "CNY", "TRY", "KZT", "AED",
                        ] {
                            u.selectable_value(section, v.into(), v);
                        }
                    });
                }
                if u.button("⇄  Поменять").clicked() {
                    self.cfg.pair = format!("{b}/{a}");
                } else if !u.ctx().wants_keyboard_input() {
                    self.cfg.pair = format!("{a}/{b}");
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
