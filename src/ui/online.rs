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
        let input = self.cfg.source.entry(id.into()).or_default();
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
                let _ = net::save_key(id, "");
                self.token.clear();
                self.feeds.refresh(id)
            }
        }
        if u.button("Применить и обновить").clicked() {
            if !self.token.is_empty()
                && let Err(e) = net::save_key(id, self.token.trim())
            {
                self.err = e.to_string();
                return;
            }
            self.token.clear();
            self.err.clear();
            self.save();
            self.feeds.refresh(id);
            self.feeds.tick(&self.cfg);
        }
    }
}
