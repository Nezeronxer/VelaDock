use super::*;

impl Dock {
    pub(super) fn layout_settings(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|u| {
            u.strong("Оформление");
            for (i, t) in THEMES.iter().enumerate() {
                if u.selectable_value(&mut self.cfg.theme, i, *t).clicked() {
                    self.cfg.style.clear = 0;
                }
            }
            u.color_edit_button_srgb(&mut self.cfg.style.accent)
                .on_hover_text("Основной цвет");
        });
        ui.horizontal_wrapped(|u| {
            u.label("Фон панели");
            for (i, label) in ["Тема", "Чёрные плитки", "Белые плитки", "Матовое стекло"]
                .into_iter()
                .enumerate()
            {
                u.selectable_value(&mut self.cfg.style.clear, i as u8, label);
            }
        });
        if self.cfg.theme == 0 && self.cfg.style.clear == 0 {
            ui.switch(
                &mut self.cfg.style.recordings,
                "Оставлять панель в записях экрана",
            )
            .on_hover_text(
                "Сохраняет видимость при захвате экрана. Стекло перестаёт повторять фон окон.",
            );
        }
        ui.horizontal_wrapped(|u| {
            u.label("Размер");
            let mut height = self.cfg.height();
            for (i, t) in ["S", "M", "L"].into_iter().enumerate() {
                if u.selectable_label(self.cfg.size == i && self.cfg.style.height == 0, t)
                    .clicked()
                {
                    self.cfg.size = i;
                    self.cfg.style.height = 0;
                }
            }
            if u.add(Slider::new(&mut height, 40..=112).suffix(" пт"))
                .changed()
            {
                self.cfg.style.height = height;
            }
            u.switch(&mut self.cfg.style.clean, "Без фона виджетов");
            u.switch(&mut self.cfg.style.names, "Названия при наведении");
            u.switch(&mut self.cfg.style.switcher, "Кнопка профилей");
        });
        ui.horizontal_wrapped(|u| {
            u.label("Позиция");
            u.selectable_value(&mut self.cfg.top, true, "Сверху");
            u.selectable_value(&mut self.cfg.top, false, "Снизу");
            u.separator();
            for (i, title) in [(-1, "Слева"), (0, "По центру"), (1, "Справа")] {
                u.selectable_value(&mut self.cfg.style.align, i, title);
            }
            u.switch(&mut self.cfg.style.locked, "Закрепить")
                .on_hover_text("Перетаскивать виджеты можно только при открытой галерее");
        });
        ui.horizontal_wrapped(|u| {
            u.switch(&mut self.cfg.autohide, "Автоскрытие");
            if self.cfg.autohide {
                u.switch(&mut self.cfg.style.desktop, "Оставлять на рабочем столе");
            } else {
                u.switch(&mut self.cfg.style.float, "Поверх окон")
                    .on_hover_text("Развёрнутые окна занимают весь экран");
            }
            u.switch(&mut self.cfg.style.full_width, "Во всю ширину");
        });
        ui.collapsing(
            "Форма, интервалы и прозрачность",
            |u| {
                u.add(
                    Slider::new(&mut self.cfg.style.spacing, 0..=24)
                        .text("Расстояние между виджетами"),
                );
                u.add(
                    Slider::new(&mut self.cfg.style.padding, 0..=100).text("Внутренний отступ, %"),
                );
                u.add(Slider::new(&mut self.cfg.style.radius, 0..=50).text("Скругление углов"));
                u.add(Slider::new(&mut self.cfg.lift, 0..=100).text("Отступ от края"));
                u.add(
                    Slider::new(&mut self.cfg.opacity, 35..=100).text("Непрозрачность стекла, %"),
                );
                let mut w = self.width() as u16;
                u.horizontal(|u| {
                    if u.add(
                        Slider::new(&mut w, 130..=(self.screen_width as u16).max(130))
                            .text("Ширина"),
                    )
                    .changed()
                    {
                        self.cfg.style.width = w;
                        self.cfg.style.full_width = false;
                    }
                    if u.button("По содержимому").clicked() {
                        self.cfg.style.width = 0;
                        self.cfg.style.full_width = false;
                    }
                });
            },
        );
        ui.horizontal_wrapped(|u| {
            u.label("Панель Windows");
            for (i, t) in ["Оставить", "Автоскрытие", "Скрыть"].iter().enumerate()
            {
                u.selectable_value(&mut self.cfg.mode, i, *t);
            }
        });
        if self.monitors > 1 {
            ui.horizontal_wrapped(|u| {
                u.label("Экраны");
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
                u.selectable_value(&mut self.cfg.style.display, 1, "Все");
                u.selectable_value(&mut self.cfg.style.display, 2, "За курсором")
                    .on_hover_text("Задержите курсор у края другого экрана");
                if self.cfg.style.display != 1 && self.cfg.mode == 2 {
                    u.switch(
                        &mut self.cfg.style.keep_taskbar,
                        "Оставить панель Windows на других",
                    );
                }
            });
        }
        ui.collapsing("Приложения и кнопка «Пуск»", |u| {
            self.app_settings(u)
        });
        ui.collapsing("Быстрые переключатели", |u| {
            self.switch_settings(u)
        });
        ui.collapsing("Профили панели", |u| {
            self.profile_list(u, true);
            u.horizontal(|u| {
                u.label("Название");
                u.add(
                    TextEdit::singleline(&mut self.cfg.profiles[self.cfg.active].name)
                        .char_limit(40)
                        .hint_text("Профиль"),
                );
                if u.button("+ Копия").clicked() {
                    self.cfg.duplicate();
                    self.confirm_remove = false;
                }
                if self.cfg.profiles.len() > 1 && u.button("Удалить…").clicked() {
                    self.confirm_remove = true;
                }
            });
            if self.confirm_remove {
                u.horizontal(|u| {
                    u.label("Удалить выбранную раскладку?");
                    if u.button("Удалить").clicked() {
                        self.cfg.remove_active();
                        self.confirm_remove = false;
                        self.offset = 0.;
                        self.save();
                    }
                    if u.button("Отмена").clicked() {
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
                .on_hover_text(format!("Профили • {}", self.cfg.profiles[active].name));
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
            format!("Профиль {}", index + 1)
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
        if ui.button("Настроить…").clicked() {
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
                .on_hover_text("Потяните для изменения ширины • дважды нажмите для сброса");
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
