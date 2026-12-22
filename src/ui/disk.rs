use super::*;
use veladock::{motion::OUT, storage::Scan};
const ORANGE: Color32 = rgb(255, 146, 45);
const COLORS: [Color32; 7] = [
    ORANGE,
    BLUE,
    GREEN,
    rgb(174, 87, 235),
    rgb(237, 69, 111),
    rgb(41, 180, 213),
    rgb(211, 175, 41),
];

pub(super) fn size(bytes: u64) -> String {
    for (shift, unit) in [
        (40, tr("ТБ")),
        (30, tr("ГБ")),
        (20, tr("МБ")),
        (10, tr("КБ")),
    ] {
        if bytes >= 1u64 << shift {
            return format!("{:.1} {unit}", bytes as f64 / (1u64 << shift) as f64);
        }
    }
    veladock::local_format!("{bytes} Б", "{bytes} B")
}
fn badge(u: &Ui, rect: Rect, icon: char, color: Color32) {
    u.painter()
        .rect_filled(rect, 10, color.gamma_multiply(0.13));
    if icon == '\u{e8b7}' {
        let c = rect.center();
        u.painter().add(Shape::closed_line(
            [
                (-8., -6.),
                (-2., -6.),
                (0., -4.),
                (8., -4.),
                (8., 6.),
                (-8., 6.),
            ]
            .map(|(x, y)| c + vec2(x, y))
            .to_vec(),
            Stroke::new(1.4_f32, color),
        ));
    } else {
        tiles::glyph(u, rect.center(), icon, "•", rect.height() * 0.47, color);
    }
}
fn progress(u: &Ui, bar: Rect, fraction: f32, color: Color32) {
    let fill = Rect::from_min_max(
        bar.min,
        pos2(
            bar.left() + bar.width() * fraction.clamp(0., 1.),
            bar.bottom(),
        ),
    );
    if fill.width() > 0. {
        u.painter().rect_filled(fill, bar.height() * 0.5, color);
    }
}

impl Dock {
    pub(super) fn disk_panel(&mut self, u: &mut Ui) {
        let fg = u.visuals().text_color();
        let sub = fg.gamma_multiply(0.62);
        let mut again = false;
        u.horizontal(|u| {
            let caption = match self.storage {
                Some((_, total)) => format!("{}   ·   {}", self.cfg.drive, size(total)),
                None => self.cfg.drive.clone(),
            };
            files::badge_title(u, '\u{eda2}', ORANGE, tr("Хранилище"), &caption);
            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                if tiles::close(u) {
                    self.dismiss();
                }
                if u.button(tr("Очистка…"))
                    .on_hover_text(tr("Выбрать временные файлы в окне очистки диска Windows"))
                    .clicked()
                {
                    if shell::cleanup(&self.cfg.drive) {
                        self.dismiss();
                    } else if !shell::open("ms-settings:storagesense") {
                        self.err = tr("Не удалось открыть очистку диска").into();
                    }
                }
                if self.scan.as_ref().is_some_and(Scan::done)
                    && u.button("↻")
                        .on_hover_text(tr("Повторить сканирование"))
                        .clicked()
                {
                    again = true;
                }
            });
        });
        if self.page.is_empty() {
            return;
        }
        if let Some(scan) = &mut self.scan {
            scan.update();
            if !scan.done() {
                u.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(80));
            }
        }
        if let Some((free, total)) = self.storage {
            let used = total.saturating_sub(free);
            let fraction = used as f32 / total as f32;
            let (summary, _) =
                u.allocate_exact_size(vec2(u.available_width(), 31.), Sense::hover());
            let label = u.painter().text(
                summary.left_center(),
                Align2::LEFT_CENTER,
                size(free),
                strong(24.),
                fg,
            );
            let other = u.painter().text(
                summary.right_center(),
                Align2::RIGHT_CENTER,
                veladock::local_format!(
                    "{} занято   ·   {:.0}%",
                    "{} used   ·   {:.0}%",
                    size(used),
                    fraction * 100.
                ),
                FontId::proportional(11.),
                sub,
            );
            tiles::line(
                u.painter(),
                label.right_center() + vec2(7., 3.),
                other.left() - label.right() - 14.,
                tr("свободно"),
                FontId::proportional(11.),
                sub,
            );
            let (bar, _) = u.allocate_exact_size(vec2(u.available_width(), 9.), Sense::hover());
            u.painter().rect_filled(bar, 5, fg.gamma_multiply(0.09));
            if let Some(scan) = &self.scan {
                progress(u, bar, fraction, fg.gamma_multiply(0.25));
                let mut at = bar.left();
                let base = scan.measured.max(used).max(1) as f32;
                for (i, item) in scan.largest.iter().take(4).enumerate() {
                    let amount = item.bytes as f32 / base * fraction;
                    let next = (at + amount * bar.width()).min(bar.left() + bar.width() * fraction);
                    if next > at {
                        u.painter().rect_filled(
                            Rect::from_x_y_ranges(at..=next, bar.y_range()),
                            2,
                            COLORS[i],
                        );
                    }
                    at = next + 1.;
                }
            } else {
                progress(u, bar, fraction, ORANGE);
            }
            if let Some(scan) = &self.scan {
                let body = (u.available_height() - 70.).max(64.);
                ScrollArea::vertical()
                    .id_salt("disk-usage")
                    .max_height(body)
                    .auto_shrink([false, false])
                    .show(u, |u| {
                        u.spacing_mut().item_spacing.y = 3.;
                        for (i, item) in scan.largest.iter().enumerate() {
                            let (row, b) = u.allocate_exact_size(
                                vec2(u.available_width(), 42.),
                                Sense::click(),
                            );
                            if !u.is_rect_visible(row) {
                                continue;
                            }
                            let color = COLORS[i % COLORS.len()];
                            if b.hovered() || b.has_focus() {
                                u.painter().rect_filled(row, 9, fg.gamma_multiply(0.044));
                            }
                            badge(
                                u,
                                Rect::from_center_size(
                                    row.left_center() + vec2(20., 0.),
                                    Vec2::splat(32.),
                                ),
                                if item.folder { '\u{e8b7}' } else { '\u{e8a5}' },
                                color,
                            );
                            let name = item.path.file_name().unwrap_or_default().to_string_lossy();
                            let left = row.left_center() + vec2(45., -8.);
                            let right = row.right_center() + vec2(-5., -8.);
                            let bytes = format!(
                                "{}{}",
                                if item.incomplete { "≥ " } else { "" },
                                size(item.bytes)
                            );
                            let label = u.painter().text(
                                right,
                                Align2::RIGHT_CENTER,
                                &bytes,
                                strong(12.),
                                fg,
                            );
                            tiles::line(
                                u.painter(),
                                left,
                                label.left() - left.x - 10.,
                                &name,
                                strong(13.),
                                fg,
                            );
                            let share = item.bytes as f32 / scan.measured.max(used).max(1) as f32;
                            let pct = if share > 0. && share < 0.01 {
                                "<1%".into()
                            } else {
                                format!("{:.0}%", share * 100.)
                            };
                            u.painter().text(
                                right + vec2(0., 16.),
                                Align2::RIGHT_CENTER,
                                pct,
                                FontId::proportional(10.),
                                sub,
                            );
                            let strip =
                                Rect::from_min_max(left + vec2(0., 14.), right + vec2(-37., 18.));
                            let amount = effects::tween(
                                u,
                                Id::new(("folder-size", &item.path)),
                                share,
                                0.24,
                                OUT,
                            );
                            tiles::level(u, strip, amount, fg.gamma_multiply(0.095), color);
                            b.widget_info(|| {
                                WidgetInfo::labeled(
                                    WidgetType::Button,
                                    true,
                                    format!("{name}   {bytes}"),
                                )
                            });
                            let path = item.path.to_string_lossy();
                            if b.on_hover_text(path.as_ref())
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                if item.folder {
                                    shell::open(&path);
                                } else if let Err(e) = shell::apps::reveal(&path) {
                                    self.err = e.to_string();
                                }
                            }
                        }
                        if scan.done() && scan.largest.is_empty() {
                            u.weak(tr("Нет доступных файлов."));
                        }
                    });
                let stop=u.horizontal(|u|{
                    let done=scan.done();
                    let status=if done{tr("Проверено")}else{tr("Подсчёт")};
                    let skipped=if scan.skipped>0||scan.largest.iter().any(|s|s.incomplete){tr("  ·  частично")}else{""};
                    let tip=veladock::local_format!("Пропущено в корне — {}. Знак ≥ означает неполный размер. Доли приблизительные. Жёсткие ссылки NTFS учитываются один раз.", "Skipped at root — {}. The ≥ sign indicates an incomplete size. Percentages are estimates. NTFS hard links count once.",scan.skipped);
                    u.weak(veladock::local_format!("{status} {}   ·   {:.1} с{skipped}", "{status} {}   ·   {:.1} s{skipped}",scan.count,scan.elapsed())).on_hover_text(tip);
                    !done && u.button(tr("Остановить")).clicked()
                }).inner;
                if stop {
                    self.scan = None;
                }
            } else {
                u.separator();
                let height = (u.available_height() - 54.).max(164.);
                u.allocate_ui_with_layout(
                    vec2(u.available_width(), height),
                    Layout::top_down(Align::Center),
                    |u| {
                        u.add_space(((height - 168.) / 2.).max(0.));
                        let (r, _) = u.allocate_exact_size(Vec2::splat(48.), Sense::hover());
                        badge(u, r, '\u{eda2}', ORANGE);
                        u.strong(tr("Что занимает место на диске?"));
                        u.weak(tr("Подсчёт файлов и папок может занять несколько минут."));
                        u.weak(tr("Результат сохранится в памяти на 5 минут."));
                        u.add_space(3.);
                        let width = 224.;
                        u.allocate_ui_with_layout(
                            vec2(width, 36.),
                            Layout::left_to_right(Align::Center),
                            |u| {
                                if u.add_sized(
                                    [118., 34.],
                                    Button::new(
                                        RichText::new(tr("Сканировать"))
                                            .strong()
                                            .color(rgb(55, 29, 0)),
                                    )
                                    .corner_radius(18)
                                    .fill(ORANGE),
                                )
                                .clicked()
                                {
                                    again = true;
                                }
                                if u.add_sized(
                                    [95., 34.],
                                    Button::new(tr("Позже")).corner_radius(18),
                                )
                                .clicked()
                                {
                                    self.dismiss();
                                }
                            },
                        );
                    },
                );
            }
        } else {
            u.label(tr("Выберите доступный локальный диск или папку."));
        }

        if again && self.storage.is_some() && shell::local_path(&self.cfg.drive) {
            self.scan = Some(Scan::start(self.cfg.drive.clone().into()));
        }
        if !self.err.is_empty() {
            u.colored_label(RED, short(&self.err, 56));
        }
        u.add_space((u.available_height() - 46.).max(0.));
        u.separator();
        let before = self.cfg.drive.clone();
        u.horizontal(|u| {
            ComboBox::from_id_salt("storage-roots")
                .selected_text(short(&self.cfg.drive, 10))
                .width(85.)
                .show_ui(u, |u| {
                    for root in shell::storage_roots() {
                        u.selectable_value(&mut self.cfg.drive, root.clone(), &root);
                    }
                });
            files::browse(u, self.hwnd, &mut self.cfg.drive, &mut self.err, true);
            if u.button(tr("Открыть")).clicked()
                && shell::local_path(&self.cfg.drive)
                && Path::new(&self.cfg.drive).is_dir()
            {
                shell::open(&self.cfg.drive);
            }
            if u.button(tr("Этот ПК")).clicked() {
                shell::open("shell:MyComputerFolder");
            }
            if u.button("⚙")
                .on_hover_text(tr("Хранилище Windows"))
                .clicked()
            {
                shell::open("ms-settings:storagesense");
            }
        });
        if self.cfg.drive != before {
            self.storage = shell::storage(&self.cfg.drive);
            self.scan = None;
            self.save();
        }
    }
}
