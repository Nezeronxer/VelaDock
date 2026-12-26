// Widget IDs are also keys in saved profiles. Translate only their display names.
pub fn title(id: &str) -> &str {
    match id {
        "Clock" => "Часы",
        "Flip Clock" => "Перекидные",
        "World Clocks" => "Мировые часы",
        "Analog Classic" => "Классика",
        "Analog Classic Dark" => "Тёмные",
        "7 Days" => "Неделя",
        "World Clock" => "Города мира",
        "World Time" => "Мировое время",
        "Today" => "Сегодня",
        "Date" => "Дата",
        "Day Number" => "Число",
        "Analog Minimal" => "Минимализм",
        "Segment Clock" => "Электронные часы",
        "Clock & Weather" => "Время и погода",
        "Day Timeline" => "Расписание дня",
        "Screen Time" => "Экранное время",
        "Pomodoro" => "Помодоро",
        "Timer" => "Таймер",
        "Stopwatch" => "Секундомер",
        "Todos" => "Задачи",
        "Notes" => "Заметки",
        "Calendar" => "Календарь",
        "Currency" => "Курс валют",
        "System Stats" => "Процессор и память",
        "Top CPU" => "Нагрузка на ЦП",
        "Top RAM" => "Занятая память",
        "Tray" => "Трей",
        "Language" => "Язык",
        "Temperature" => "Температура",
        "CPU" => "Процессор",
        "RAM" => "Память",
        "Network" => "Сеть",
        "Battery" => "Батарея",
        "Battery Ring" => "Кольцо",
        "Battery Core" => "Заряд",
        "Battery Dots" => "Точки",
        "Battery Gauge" => "Шкала",
        "Device Batteries" => "Заряд устройств",
        "Quick Toggles" => "Переключатели",
        "Brightness" => "Яркость",
        "Theme Toggle" => "Тема",
        "Do Not Disturb" => "Не беспокоить",
        "Notifications" => "Уведомления",
        "Show Desktop" => "Рабочий стол",
        "Keyboard" => "Клавиатура",
        "Month Progress" => "Прогресс месяца",
        "Day Progress" => "Прогресс дня",
        "Year Progress" => "Прогресс года",
        "Apps" => "Приложения",
        "Recently Opened" => "Недавние приложения",
        "Recycle Bin" => "Корзина",
        "Search" => "Поиск",
        "Smart Search" => "Умный поиск",
        "Talk" => "Голос",
        "Phone" => "Телефон",
        "Commands" => "Команды",
        "Storage" => "Диск",
        "Downloads" => "Загрузки",
        "Screenshot Capture" => "Снимок экрана",
        "Recent Screenshots" => "Недавние снимки",
        "Now Playing" => "Сейчас играет",
        "Audio Output" => "Звук",
        "Microphone" => "Микрофон",
        "Recorder" => "Диктофон",
        "Now Playing (compact)" => "Плеер",
        "Now Playing Mini" => "Мини-плеер",
        "Now Playing Bar" => "Плеер с полосой",
        "Weather" => "Погода",
        "Weather Details" => "Подробная погода",
        "Weather Forecast" => "Прогноз на пять дней",
        "Today & Forecast" => "Погода и прогноз",
        "Weather Status" => "Сейчас на улице",
        "Hourly" => "По часам",
        "Sunrise & Sunset" => "Восход и закат",
        "UV & Air" => "УФ и воздух",
        "Stock" => "Котировка",
        "Stock Chart" => "График акции",
        "Stock Watchlist" => "Список акций",
        "Metric" => "Котировка криптовалюты",
        "Crypto" => "График криптовалюты",
        "Wallpaper Gallery" => "Обои",
        "GitHub Activity" => "Активность GitHub",
        "GitHub Overview" => "Обзор GitHub",
        "LeetCode Stats" => "Статистика LeetCode",
        "AI Limits" => "Лимиты ИИ",
        "ChatGPT Usage" => "Лимиты ChatGPT",
        "Claude Plan Usage" => "План Claude",
        "DeepSeek Balance" => "Баланс DeepSeek",
        "OpenCode Plan Usage" => "План OpenCode",
        "X Profile" => "Профиль X",
        "Total Revenue" => "Общий доход",
        "Polar Overview" => "Обзор Polar",
        _ => id,
    }
}

pub fn display(id: &str) -> &str {
    if crate::i18n::english() {
        id
    } else {
        title(id)
    }
}

pub fn matches(id: &str, filter: &str) -> bool {
    if filter.is_empty()
        || id.to_ascii_lowercase().contains(filter)
        || title(id).to_lowercase().contains(filter)
    {
        return true;
    }
    let tags = match id {
        "Screenshot Capture" | "Recent Screenshots" => "скриншоты снимки экрана",
        "RAM" | "Top RAM" | "System Stats" => "оперативная память озу",
        "CPU" | "Top CPU" => "процессор цп",
        "Brightness" => "экран монитор подсветка",
        "Audio Output" => "громкость динамики микшер наушники",
        "Quick Toggles" => "wi-fi wifi bluetooth блютуз ночной свет",
        "Stock" | "Stock Chart" | "Stock Watchlist" => "акции биржа тикер",
        "Currency" => "валюта конвертер",
        "Storage" => "накопитель место папки",
        "Recorder" => "запись голоса микрофон",
        "Talk" => "голосовые команды",
        "Todos" => "список дел напоминания",
        "Phone" => "передача файлов qr",
        s if s.starts_with("Battery") => "батарея аккумулятор заряд",
        s if s.starts_with("Now Playing") => "музыка плеер",
        s if s.ends_with(" Chart") => "график дохода выручка",
        s if s.ends_with(" Usage") => "использование лимиты",
        _ => "",
    };
    tags.contains(filter)
}

// Side bar order follows the demonstration. GROUPS indices used by other panels stay stable.
pub const SECTIONS: [usize; 13] = [1, 2, 3, 4, 5, 10, 11, 12, 7, 13, 6, 8, 9];
pub struct Tile {
    pub id: &'static str,
    pub section: usize,
    pub row: usize,
    pub x: f32,
    pub width: f32,
}

pub fn arrange(section: usize, filter: &str, width: f32, size: impl Fn(&str) -> f32) -> Vec<Tile> {
    let mut tiles = Vec::new();
    let mut row = 0;
    for group in SECTIONS {
        if section != 0 && section != group {
            continue;
        }
        let (category, names) = crate::GROUPS[group - 1];
        let entire = filter.is_empty() || category.to_lowercase().contains(filter);
        let mut x = 0.;
        for &id in names {
            if !entire && !matches(id, filter) {
                continue;
            }
            let w = size(id).max(60.).min(width);
            if x + w > width {
                x = 0.;
            }
            if x == 0. {
                row += 1;
            }
            tiles.push(Tile {
                id,
                section: group,
                row,
                x,
                width: w,
            });
            x += w + 14.;
        }
    }
    tiles
}

pub fn vertical(tiles: &[Tile], index: usize, step: isize) -> usize {
    let Some(active) = tiles.get(index) else {
        return 0;
    };
    let row = active.row.saturating_add_signed(step);
    let center = |t: &Tile| t.x + t.width / 2.;
    tiles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.row == row)
        .min_by_key(|(_, t)| (center(t) - center(active)).abs() as u32)
        .map_or(index, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows_wrap_at_the_edge_and_arrows_follow_the_closest_column() {
        let all = arrange(0, "", 224., |id| if id == "Clock" { 150. } else { 60. });
        assert_eq!(
            all.len(),
            crate::GROUPS.iter().map(|g| g.1.len()).sum::<usize>()
        );
        assert!(all.iter().all(|t| t.x + t.width <= 224.));
        assert_eq!((all[0].row, all[1].row, all[2].row), (1, 1, 2));
        assert_eq!(vertical(&all, 1, 1), 4);
        assert_eq!(vertical(&all, 4, -1), 1);
        assert_eq!(vertical(&all, 0, -1), 0);
        assert!(arrange(5, "скрин", 160., |_| 120.).is_empty());
        assert_eq!(arrange(0, "скрин", 160., |_| 120.).len(), 2);
    }
    #[test]
    fn search_accepts_ids_local_names_and_synonyms() {
        for &id in crate::GROUPS.iter().flat_map(|g| g.1) {
            assert!(matches(id, &id.to_lowercase()));
            assert!(matches(id, &title(id).to_lowercase()));
        }
        assert!(matches("Screenshot Capture", "скрин"));
        assert!(matches("System Stats", "память"));
        assert!(matches("Stock Watchlist", "акции"));
        assert!(!matches("Network", "акции"));
    }
}
