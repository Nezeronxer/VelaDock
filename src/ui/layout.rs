use super::*;

impl Dock {
    pub(super) fn layout_settings(&mut self, ui: &mut Ui) {
        let group = Frame::new()
            .inner_margin(10)
            .corner_radius(13)
            .fill(ui.visuals().text_color().gamma_multiply(0.055));
        group.show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|u| {
                u.add_sized([108., 26.], Label::new(tr("Оформление")).halign(Align::Min));
                for (i, t) in THEMES.iter().enumerate() {
                    if u.selectable_value(&mut self.cfg.theme, i, *t).clicked() {
                        self.cfg.style.clear = 0;
                    }
                }
                u.color_edit_button_srgb(&mut self.cfg.style.accent)
                    .on_hover_text(tr("Основной цвет"));
            });
            ui.horizontal_wrapped(|u| {
                u.add_sized([108., 26.], Label::new(tr("Фон панели")).halign(Align::Min));
                for (i, label) in [
                    tr("Тема"),
                    tr("Чёрные плитки"),
                    tr("Белые плитки"),
                    tr("Матовое стекло"),
                ]
                .into_iter()
                .enumerate()
                {
                    u.selectable_value(&mut self.cfg.style.clear, i as u8, label);
                }
            });
            if self.cfg.theme == 0 && self.cfg.style.clear == 0 {
                ui.switch(
                    &mut self.cfg.style.recordings,
                    tr("Оставлять панель в записях экрана"),
                )
                .on_hover_text(tr(
                    "Сохраняет видимость при захвате экрана. Стекло перестаёт повторять фон окон.",
                ));
            }
            ui.horizontal_wrapped(|u| {
                u.add_sized([108., 26.], Label::new(tr("Размер")).halign(Align::Min));
                let mut height = self.cfg.height();
                for (i, t) in ["S", "M", "L"].into_iter().enumerate() {
                    if u.selectable_label(self.cfg.size == i && self.cfg.style.height == 0, t)
                        .clicked()
                    {
                        self.cfg.size = i;
                        self.cfg.style.height = 0;
                    }
                }
                if u.add(Slider::new(&mut height, 40..=112).suffix(tr(" пт")))
                    .changed()
                {
                    self.cfg.style.height = height;
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|u| {
                u.switch(&mut self.cfg.style.clean, tr("Без фона виджетов"));
                u.switch(&mut self.cfg.style.names, tr("Названия при наведении"));
                u.switch(&mut self.cfg.style.switcher, tr("Кнопка профилей"));
            });
        });
        group.show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|u| {
                u.add_sized([108., 26.], Label::new(tr("Позиция")).halign(Align::Min));
                u.selectable_value(&mut self.cfg.top, true, tr("Сверху"));
                u.selectable_value(&mut self.cfg.top, false, tr("Снизу"));
                u.separator();
                for (i, title) in [(-1, tr("Слева")), (0, tr("По центру")), (1, tr("Справа"))]
                {
                    u.selectable_value(&mut self.cfg.style.align, i, title);
                }
            });
            ui.horizontal_wrapped(|u| {
                u.switch(&mut self.cfg.style.locked, tr("Закрепить панель"))
                    .on_hover_text(tr(
                        "Перетаскивать виджеты можно только при открытой галерее",
                    ));
                u.switch(&mut self.cfg.autohide, tr("Автоскрытие"));
                if self.cfg.autohide {
                    u.switch(
                        &mut self.cfg.style.desktop,
                        tr("Оставлять на рабочем столе"),
                    );
                } else {
                    u.switch(&mut self.cfg.style.float, tr("Поверх окон"))
                        .on_hover_text(tr("Развёрнутые окна занимают весь экран"));
                }
                u.switch(&mut self.cfg.style.full_width, tr("Во всю ширину"));
            });
            ui.collapsing(
                tr("Форма, интервалы и прозрачность"),
                |u| {
                    u.add(
                        Slider::new(&mut self.cfg.style.spacing, 0..=24)
                            .text(tr("Расстояние между виджетами")),
                    );
                    u.add(
                        Slider::new(&mut self.cfg.style.padding, 0..=100)
                            .text(tr("Внутренний отступ, %")),
                    );
                    u.add(
                        Slider::new(&mut self.cfg.style.radius, 0..=50)
                            .text(tr("Скругление углов")),
                    );
                    u.add(Slider::new(&mut self.cfg.lift, 0..=100).text(tr("Отступ от края")));
                    u.add(
                        Slider::new(&mut self.cfg.opacity, 35..=100)
                            .text(tr("Непрозрачность стекла, %")),
                    );
                    let mut w = self.width() as u16;
                    u.horizontal(|u| {
                        if u.add(
                            Slider::new(&mut w, 130..=(self.screen_width as u16).max(130))
                                .text(tr("Ширина")),
                        )
                        .changed()
                        {
                            self.cfg.style.width = w;
                            self.cfg.style.full_width = false;
                        }
                        if u.button(tr("По содержимому")).clicked() {
                            self.cfg.style.width = 0;
                            self.cfg.style.full_width = false;
                        }
                    });
                },
            );
            ui.horizontal_wrapped(|u| {
                u.add_sized(
                    [108., 26.],
                    Label::new(tr("Панель Windows")).halign(Align::Min),
                );
                for (i, t) in [tr("Оставить"), tr("Автоскрытие"), tr("Скрыть")]
                    .iter()
                    .enumerate()
                {
                    u.selectable_value(&mut self.cfg.mode, i, *t);
                }
            });
            if self.cfg.mode == 1 && self.taskbar.conflict {
                ui.weak(tr(
                    "Обнаружена другая панель или мод. Панель скрыта до выхода из VelaDock.",
                ));
            }
            if self.monitors > 1 {
                ui.horizontal_wrapped(|u| {
                    u.label(tr("Экраны"));
                    for n in 0..self.monitors {
                        if u.selectable_label(
                            self.cfg.style.display == 0 && self.cfg.monitor == n,
                            format!("{}", n + 1),
                        )
                        .clicked()
                        {
                            self.cfg.monitor = n;
                            self.cfg.style.display = 0;
                        }
                    }
                    u.selectable_value(&mut self.cfg.style.display, 1, tr("Все"));
                    u.selectable_value(&mut self.cfg.style.display, 2, tr("За курсором"))
                        .on_hover_text(tr("Задержите курсор у края другого экрана"));
                    if self.cfg.style.display != 1 && self.taskbar_mode() == 2 {
                        u.switch(
                            &mut self.cfg.style.keep_taskbar,
                            tr("Оставить панель Windows на других"),
                        );
                    }
                });
            }
        });
        ui.collapsing(tr("Приложения и кнопка «Пуск»"), |u| self.app_settings(u));
        ui.collapsing(tr("Быстрые переключатели"), |u| {
            self.switch_settings(u)
        });
        ui.collapsing(tr("Профили панели"), |u| {
            self.profile_list(u, true);
            u.horizontal(|u| {
                u.label(tr("Название"));
                u.add(
                    TextEdit::singleline(&mut self.cfg.profiles[self.cfg.active].name)
                        .char_limit(40)
                        .hint_text(tr("Профиль")),
                );
                if u.button(tr("+ Копия")).clicked() {
                    self.cfg.duplicate();
                    self.confirm_remove = false;
                }
                if self.cfg.profiles.len() > 1 && u.button(tr("Удалить…")).clicked() {
                    self.confirm_remove = true;
                }
            });
            if self.confirm_remove {
                u.horizontal(|u| {
                    u.label(tr("Удалить выбранную раскладку?"));
                    if u.button(tr("Удалить")).clicked() {
                        self.cfg.remove_active();
                        self.confirm_remove = false;
                        self.offset = 0.;
                        self.save();
                    }
                    if u.button(tr("Отмена")).clicked() {
                        self.confirm_remove = false;
                    }
                });
            }
        });
    }
    pub(super) fn profile_width(&self) -> f32 {
        if self.cfg.style.switcher && self.cfg.profiles.len() > 1 {
            32.
        } else {
            0.
        }
    }
    pub(super) fn profile_button(&mut self, u: &mut Ui, more: Rect) -> f32 {
        let left = more.left() - self.profile_width();
        if self.profile_width() > 0. {
            let rect = more.translate(vec2(-self.profile_width(), 0.));
            let active = self.cfg.active;
            let response = u
                .interact(rect, Id::new("profiles"), Sense::click())
                .on_hover_text(veladock::local_format!(
                    "Профили • {}",
                    "Profiles • {}",
                    self.cfg.profiles[active].name
                ));
            u.painter().circle_filled(rect.center(), 12., self.accent());
            text(
                u,
                rect.center(),
                &(active + 1).to_string(),
                13.,
                Color32::WHITE,
            );
            if response.clicked() {
                self.go("profiles");
            }
        }
        left
    }
    pub(super) fn profile_list(&mut self, ui: &mut Ui, keep_open: bool) {
        ui.horizontal_wrapped(|u| {
            for i in 0..self.cfg.profiles.len() {
                if u.selectable_label(i == self.cfg.active, self.profile_name(i))
                    .clicked()
                {
                    self.cfg.switch(i);
                    self.offset = 0.;
                    self.confirm_remove = false;
                    if !keep_open {
                        self.dismiss();
                    }
                }
            }
        });
    }
    fn profile_name(&self, index: usize) -> String {
        let name = self.cfg.profiles[index].name.trim();
        if name.is_empty() {
            veladock::local_format!("Профиль {}", "Profile {}", index + 1)
        } else {
            short(name, 25)
        }
    }
    pub(super) fn choose_profile(&mut self, ui: &mut Ui) {
        let count = self.cfg.profiles.len();
        let mut chosen = None;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowRight)
                || i.consume_key(Modifiers::NONE, Key::ArrowDown)
            {
                self.profile_selection = (self.profile_selection + 1) % count;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft)
                || i.consume_key(Modifiers::NONE, Key::ArrowUp)
            {
                self.profile_selection = (self.profile_selection + count - 1) % count;
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                chosen = Some(self.profile_selection);
            }
        });
        for i in 0..count {
            let selected = i == self.profile_selection;
            let response = ui.add_sized(
                [ui.available_width(), 23.],
                Button::selectable(selected, format!("{}   {}", i + 1, self.profile_name(i))),
            );
            if selected {
                response.scroll_to_me(None);
            }
            if response.clicked() {
                chosen = Some(i);
            }
        }
        if let Some(i) = chosen {
            self.cfg.switch(i);
            self.offset = 0.;
            self.dismiss();
        }
        if ui.button(tr("Настроить…")).clicked() {
            self.go("options");
        }
    }
    pub(super) fn resize_bar(&mut self, ui: &mut Ui, r: Rect) {
        if self.cfg.style.locked {
            return;
        }
        let align = self.cfg.style.align;
        for dir in [-1_i8, 1] {
            if dir == align {
                continue;
            }
            let x = if dir < 0 { r.left() } else { r.right() - 6. };
            let edge = Rect::from_min_size(pos2(x, r.top()), vec2(6., r.height()));
            let response = ui
                .interact(edge, Id::new(("width", dir)), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::ResizeHorizontal)
                .on_hover_text(tr(
                    "Потяните для изменения ширины • дважды нажмите для сброса",
                ));
            if response.double_clicked() {
                self.cfg.style.width = 0;
                self.cfg.style.full_width = false;
            }
            if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
                self.resizing = Some((shell::cursor().x, r.width()));
            }
            if response.dragged()
                && let Some((start, original)) = self.resizing
            {
                let delta = (shell::cursor().x - start) as f32 / ui.ctx().pixels_per_point();
                let multiplier = if align == 0 { 2. } else { 1. };
                self.cfg.style.width = (original + f32::from(dir) * delta * multiplier)
                    .clamp(130., self.screen_width.max(130.))
                    as u16;
                self.cfg.style.full_width = false;
            }
            if response.drag_stopped() || response.clicked() {
                self.resizing = None;
                self.save();
            }
        }
    }
}
