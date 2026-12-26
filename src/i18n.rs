//! Only display text is translated. Widget IDs, command grammar and user input
//! are independent of the language selected for this process.
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(enabled: bool) {
    ENGLISH.store(enabled, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn tr(text: &str) -> &str {
    if english() { in_english(text) } else { text }
}

// Keep format specifiers checked by Rust in both languages.
#[macro_export]
macro_rules! local_format {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() {
            format!($en $(, $arg)*)
        } else {
            format!($ru $(, $arg)*)
        }
    };
}

fn in_english(text: &str) -> &str {
    match text {
        "  ·  частично" => "  ·  partial",
        " мин" => " min",
        " пт" => " pt",
        " с" => " s",
        " ч" => " h",
        "(без темы)" => "(no subject)",
        "* Показана часть задач, до 500 последних." => {
            "Showing up to 500 latest issues."
        }
        "* Показана часть писем, до 1000 последних." => {
            "Showing up to 1,000 latest messages."
        }
        "+ Копия" => "+ Copy",
        "+ Новая задача" => "+ New task",
        "0 — без сигнала" => "0 — no alert",
        "12 ч" => "12 h",
        "12 часов" => "12 hours",
        "12-часовой формат" => "12-hour clock",
        "14:30 Встреча • по одному событию в строке" => {
            "14:30 Meeting • one event per line"
        }
        "24 ч" => "24 h",
        "24 часа" => "24 hours",
        "3 новых" => "3 new",
        "3 сообщения" => "3 messages",
        "30 дн." => "30 d",
        "30 дн.    1249.00 USD" => "30 days    1249.00 USD",
        "457 кликов" => "457 clicks",
        "5 входящих" => "5 in inbox",
        "5 часов" => "5 hours",
        "7 дн." => "7 d",
        "7 дн.    264.00 USD" => "7 days    264.00 USD",
        "7 дней" => "7 days",
        "7 дней    ≈$2.18" => "7 days    ≈$2.18",
        "90 дней" => "90 days",
        ">_   Запуск" => ">_   Run",
        "Alt+Space • голосовые команды" => "Alt+Space • voice commands",
        "Alt+T • задачи" => "Alt+T • tasks",
        "CAMS • качество воздуха и индекс UV" => {
            "CAMS • air quality and UV index"
        }
        "Dodo • платежи до возвратов и комиссий." => {
            "Dodo • payments before fees and refunds."
        }
        "Gmail + поиск" => "Gmail + search",
        "Google разрешит чтение всей почты. VelaDock запрашивает только счётчик, ярлыки и заголовки. Поиск выполняет Gmail." => {
            "Google grants read access to all mail. VelaDock requests only counts, labels and headers. Gmail handles searches."
        }
        "HTTP без шифрования. Используйте доверенную сеть. Каждый, кто получит ссылку, сможет скачать выбранный файл и предложить свой." => {
            "Unencrypted HTTP. Use a trusted network. Anyone with the link can download the shared file and offer one for upload."
        }
        "ID канала" => "Channel ID",
        "Пауза" => "Pause",
        "Воспроизвести" => "Play",
        "Следующий трек" => "Next track",
        "Предыдущий трек" => "Previous track",
        "II   Пауза" => "II   Pause",
        "Для Claude Code укажите VelaDock.exe --claude-status в statusLine и оставьте поле пустым. Для ручной загрузки выберите JSON с rate_limits." => {
            "Set statusLine to VelaDock.exe --claude-status in Claude Code and leave the field blank. Or select a JSON file with rate_limits."
        }
        "Как подключить Claude Code" => "Connect Claude Code",
        "PKCE недоступен" => "PKCE unavailable",
        "PNG, ICO, BMP или JPEG с локального диска" => {
            "PNG, ICO, BMP or JPEG on a local drive"
        }
        "Wi-Fi, Ethernet и извлечение показаны при наличии устройства. Значок переключает, стрелка открывает список." => {
            "Wi-Fi, Ethernet and Eject appear when available. Click the icon to toggle or the arrow for the list."
        }
        "Win+T и Win+цифра управляют панелью VelaDock, пока она запущена. Для передачи команды временно требуется свободная F24." => {
            "Win+T and Win+number control VelaDock while it is running. F24 must be free briefly to send the command."
        }
        "Windows запретила переключение" => "Windows blocked the switch",
        "Windows не предоставила доступный адаптер." => {
            "Windows did not provide an available adapter."
        }
        "Windows не смогла проверить защищённое соединение" => {
            "Windows could not verify the secure connection"
        }
        "Windows отклонила команду" => "Windows rejected the command",
        "Z.ai • ключ API или локальный отчёт JSON." => {
            "Z.ai • API key or local JSON report."
        }
        "«Ранее» — последняя цена до потери связи." => {
            "“Earlier” shows the last price before the connection was lost."
        }
        "·  Примеры" => "·  Examples",
        "Август" => "August",
        "Авто" => "Cars",
        "Автозапуск" => "Start at login",
        "Автоскрытие" => "Auto-hide",
        "Аналитика" => "Analytics",
        "Апрель" => "April",
        "Баланс    $12.50" => "Balance    $12.50",
        "Батарея не обнаружена" => "No battery found",
        "Без звука" => "Mute",
        "Без звука ночью" => "Mute at night",
        "Без фона виджетов" => "Transparent widget backgrounds",
        "Белые плитки" => "White tiles",
        "Браузер" => "Browser",
        "Буфер обмена" => "Clipboard",
        "Буфер обмена изменился. Нажмите «Копировать», чтобы заменить текст." => {
            "Clipboard changed. Choose Copy to replace its contents."
        }
        "Быстро" => "Fast",
        "Быстрые переключатели" => "Quick toggles",
        "В Windows нет системной SQLite" => "Windows SQLite unavailable",
        "В выбранной подборке, пока виджет на панели" => {
            "From this collection, while the widget is on the dock"
        }
        "В интернете" => "Web",
        "В календаре больше 8192 событий" => {
            "Calendar contains more than 8192 events"
        }
        "В корзину" => "Move to Recycle Bin",
        "В настройках языка Windows добавьте распознавание текста" => {
            "Add text recognition in Windows language settings"
        }
        "В самолёте" => "Airplane mode",
        "Валюты учитываются раздельно. День по UTC. Состав выручки зависит от сервиса." => {
            "Currencies stay separate. Dates use UTC. Revenue definitions vary by service."
        }
        "Введите команду выше и выберите приложение для привязки." => {
            "Type a command above and choose an app to assign to it."
        }
        "Вернуть исходный значок" => "Restore original icon",
        "Вернуть начальный набор" => "Restore default widgets",
        "Вернуть обычный режим сна" => "Restore normal sleep",
        "Весь день" => "All day",
        "Вечер" => "Evening",
        "Виджеты" => "Widgets",
        "Виджеты…" => "Widgets…",
        "Включить" => "Enable",
        "Включить микрофон" => "Unmute microphone",
        "Внутренний отступ, %" => "Inner padding, %",
        "Во всю ширину" => "Full width",
        "Войти через Google" => "Sign in with Google",
        "Войти через Microsoft" => "Sign in with Microsoft",
        "Воскресенье" => "Sunday",
        "Восход не определён" => "Sunrise unavailable",
        "Время для входа истекло" => "Sign-in timed out",
        "Время отдохнуть" => "Time for a break",
        "Время размяться" => "Time to stretch",
        "Время события" => "Event time",
        "Вручную" => "Manual",
        "Вс" => "Su",
        "Все" => "All",
        "Все валюты и источник курса" => "All currencies and rate source",
        "Все виджеты" => "All widgets",
        "Все доступные сети…" => "All available networks…",
        "Все настройки" => "All settings",
        "Все темы" => "All topics",
        "Все файлы доступны в Проводнике" => {
            "All files are available in Explorer"
        }
        "Всё готово" => "All done",
        "Вт" => "Tu",
        "Вторник" => "Tuesday",
        "Вход отменён" => "Sign-in canceled",
        "Вход отменён или запрещён" => "Sign-in canceled or denied",
        "Вход прерван" => "Sign-in interrupted",
        "Входящие" => "Inbox",
        "Выберите акции" => "Choose stocks",
        "Выберите горизонтальные обои" => "Choose a landscape wallpaper",
        "Выберите два сервиса" => "Choose two services",
        "Выберите два сервиса. Их источники можно настроить здесь или в отдельных карточках." => {
            "Choose two services. Configure sources here or in each card."
        }
        "Выберите доступный адаптер в переключателях" => {
            "Choose an available adapter in Quick Toggles"
        }
        "Выберите доступный локальный диск или папку." => {
            "Choose an available local drive or folder."
        }
        "Выберите локальное изображение" => "Choose a local image",
        "Выберите локальную папку" => "Choose a local folder",
        "Выберите локальный WAV или оставьте поле пустым для системного звука." => {
            "Choose a local WAV file or leave blank for the system sound."
        }
        "Выберите локальный файл или папку" => {
            "Choose a local file or folder"
        }
        "Выберите локальный файл." => "Choose a local file.",
        "Выберите магазин" => "Choose a store",
        "Выберите магазины" => "Select stores",
        "Выберите один файл с обычным именем" => {
            "Choose one file with a standard name"
        }
        "Выберите одну акцию" => "Choose one stock",
        "Выберите окно     •     Esc для отмены" => {
            "Choose a window     •     Esc to cancel"
        }
        "Выберите папку на этом компьютере" => {
            "Choose a folder on this PC"
        }
        "Выберите подключённые магазины. Для каждого сервиса сохраните ключ или файл операций в его карточке." => {
            "Choose connected stores. Save a key or a transaction file in each service’s card."
        }
        "Выберите путь на локальном диске" => {
            "Choose a path on a local drive"
        }
        "Выберите файл" => "Choose a file",
        "Выберите файл календаря .ics" => "Choose an .ics calendar file",
        "Выбрать" => "Choose",
        "Выбрать временные файлы в окне очистки диска Windows" => {
            "Choose temporary files in Windows Disk Cleanup"
        }
        "Выбрать значки для панели…" => "Choose tray icons…",
        "Выбрать режим экрана…" => "Choose display mode…",
        "Выбрать файл для телефона…" => "Choose file for phone…",
        "Выделите область     •     Esc для отмены" => {
            "Select a region     •     Esc to cancel"
        }
        "Выйти из VelaDock" => "Quit VelaDock",
        "Выйти из Windows сейчас? Сохраните открытые документы." => {
            "Sign out now? Save your open documents first."
        }
        "Выкл." => "Off",
        "Выключить компьютер сейчас? Сохраните открытые документы." => {
            "Shut down now? Save your open documents first."
        }
        "Выпейте воды" => "Drink some water",
        "Выполнить" => "Run",
        "Выход" => "Output",
        "ГБ" => "GB",
        "Генератор Windows недоступен" => "Windows random source unavailable",
        "Голос" => "Voice",
        "Горизонтальные изображения не найдены" => {
            "No landscape images found"
        }
        "Город" => "City",
        "Город не найден" => "City not found",
        "Горячие клавиши Win отключены. F24 занята." => {
            "Win shortcuts disabled. F24 is busy."
        }
        "Градиенты" => "Gradients",
        "График акции" => "Stock chart",
        "Гроза" => "Thunderstorm",
        "Громкость" => "Volume",
        "Громкость приложений" => "App volume",
        "Группа приложений" => "App group",
        "Группировать окна" => "Group windows",
        "Далее" => "Next",
        "Данные из файла" => "From file",
        "Данные изменились. Обновите ещё раз." => {
            "Data changed. Refresh again."
        }
        "Дата и время Windows" => "Windows date & time",
        "Датчики недоступны. Поддерживаются ACPI и запущенные LibreHardwareMonitor или OpenHardwareMonitor." => {
            "No sensors available. Supports ACPI, LibreHardwareMonitor or OpenHardwareMonitor when running."
        }
        "Декабрь" => "December",
        "День" => "Day",
        "Динамики" => "Speakers",
        "Диспетчер задач" => "Task Manager",
        "Для живых данных GLM сохраните ключ в карточке GLM Usage." => {
            "For live GLM data, save your key in the GLM Usage card."
        }
        "Для открытого календаря достаточно имени. Ключ GitHub включает GraphQL." => {
            "For a public calendar, enter just the username. A GitHub token enables GraphQL."
        }
        "Для уведомлений нужна пакетная версия VelaDock с разрешением Windows." => {
            "Notifications require a packaged version of VelaDock with Windows permission."
        }
        "Дневной" => "Day",
        "До 64 МБ с телефона. Сеанс закроется через 5 минут, несохранённые файлы будут удалены из памяти." => {
            "Up to 64 MB from a phone. The session closes after 5 minutes and unsaved files are discarded from memory."
        }
        "Дождитесь ответа Windows" => "Wait for Windows to respond",
        "Дождь" => "Rain",
        "Документы" => "Documents",
        "Доступ в интернет по Wi-Fi не подтверждён" => {
            "Wi-Fi internet access unconfirmed"
        }
        "Доступ к камере запрещён" => "Camera access disabled",
        "Доступ к камере разрешён" => "Camera access enabled",
        "Доступ к микрофону" => "Microphone access",
        "Доступ к уведомлениям выключен" => "Notification access is off",
        "Доступ к ярлыкам Gmail для счётчика входящих. Список писем недоступен." => {
            "Gmail label access for the inbox counter. Message lists are unavailable."
        }
        "Другие папки" => "Other folders",
        "Другое" => "Other",
        "Если Windows запросит разрешение на входящие подключения, выберите только частную сеть." => {
            "If Windows asks to allow inbound connections, select private networks only."
        }
        "Если кнопка недоступна, откроется страница Windows." => {
            "If unavailable, the Windows settings page will open."
        }
        "Есть доступ в интернет" => "Internet access",
        "Есть интернет" => "Internet access",
        "ЗАГРУЗКИ" => "DOWNLOADS",
        "За курсором" => "Follow pointer",
        "За этот день данных нет." => "No data for this day.",
        "Заблокировать компьютер?" => "Lock this PC?",
        "Завершить зависшую задачу…" => "End unresponsive task…",
        "Завершить работу" => "Quit",
        "Загрузка заголовков…" => "Loading headers…",
        "Загрузки" => "Downloads",
        "Загрузок нет" => "No downloads",
        "Задержите курсор у края другого экрана" => {
            "Pause at the edge of another display"
        }
        "Закрепить" => "Pin",
        "Закрепить панель" => "Lock dock",
        "Закрепить папку…" => "Pin folder…",
        "Закрепить файл…" => "Pin file…",
        "Закреплённые в Windows" => "Windows pins",
        "Закреплённые значки показываются в ряд. Правая кнопка открывает меню программы. Кнопка обновления заново получает значки из Windows." => {
            "Pinned tray icons appear in a row. Right-click for the app menu. Refresh reads the current icons from Windows."
        }
        "Закрыть" => "Close",
        "Закрыть окно" => "Close window",
        "Заметки" => "Notes",
        "Занято" => "Busy",
        "Запись" => "Recording",
        "Запись сохранена" => "Recording saved",
        "Запись уже завершена" => "Recording has already stopped",
        "Запомнить" => "Remember",
        "Запретить приложениям доступ к камере" => {
            "Block camera access for apps"
        }
        "Запрос отменён" => "Request canceled",
        "Запрос прерван" => "Request canceled",
        "Запросить доступ Windows" => "Request Windows access",
        "Запросы" => "Requests",
        "Запускать при входе в Windows" => "Start when I sign in to Windows",
        "Звуки и напоминания" => "Sounds and reminders",
        "Звуковые сигналы" => "Sounds",
        "Здесь появятся открытые сегодня приложения." => {
            "Apps you open today will appear here."
        }
        "Здесь появятся три последних снимка." => {
            "The last three screenshots will appear here."
        }
        "Значки" => "Icons",
        "Значки рабочего стола" => "Desktop icons",
        "Значки трея" => "Tray icons",
        "Значок «Пуск»…" => "Start icon…",
        "Значок изменился или исчез" => "Tray icon changed or disappeared",
        "Зона" => "Area",
        "ИИ" => "AI",
        "Идентификатор сайта" => "Site ID",
        "Извлечь" => "Eject",
        "Извлечь из группы" => "Remove from group",
        "Изменить события за день" => "Edit events for the day",
        "Изображения" => "Pictures",
        "Или путь к карточке .json" => "Or path to a .json card",
        "Имя GitHub" => "GitHub username",
        "Имя LeetCode" => "LeetCode username",
        "Имя пользователя" => "Username",
        "Индикатор" => "Indicator",
        "Источник данных" => "Data source",
        "Июль" => "July",
        "Июнь" => "June",
        "КБ" => "KB",
        "Каждый день" => "Daily",
        "Календарь недоступен. Проверьте имя пользователя или подключите GraphQL." => {
            "Calendar unavailable. Check the username or connect GraphQL."
        }
        "Календарь по опубликованной ссылке iCloud доступен всем, кто её знает. Для закрытого календаря используйте локальный файл." => {
            "Anyone with a published iCloud link can read the calendar. Use a local file for private calendars."
        }
        "Календарь пользователя закрыт." => "This calendar is private.",
        "Камера" => "Camera",
        "Ключ API или токен только для чтения" => {
            "API key or read-only token"
        }
        "Ключ OpenRouter" => "OpenRouter key",
        "Ключ сохраняется в диспетчере учётных данных Windows." => {
            "The key is stored in Windows Credential Manager."
        }
        "Ключ…" => "Key…",
        "Кнопка «Пуск»" => "Start button",
        "Кнопка отправит текст запроса в OpenRouter и выбранной им модели openrouter/free." => {
            "This sends your query to OpenRouter and a model selected by openrouter/free."
        }
        "Кнопка профилей" => "Profile button",
        "Кнопки на панели" => "Dock buttons",
        "Команда" => "Command",
        "Команда не распознана. Повторите ещё раз." => {
            "Command not recognized. Please try again."
        }
        "Команды" => "Commands",
        "Команды на языке речи Windows. Например, «таймер на 5», «яркость 40», «включи автоскрытие», «добавь виджет Таймер» или «открой» и название приложения." => {
            "Use your Windows speech language. Try “timer for 5”, “brightness 40”, “enable auto hide”, “add widget Timer” or “open” followed by an app name."
        }
        "Компания или тикер" => "Company or ticker",
        "Конвертировать в" => "Convert to",
        "Конвертировать из" => "Convert from",
        "Копировать" => "Copy",
        "Копировать ссылку" => "Copy link",
        "Корзина" => "Recycle Bin",
        "Корзина Windows уже пуста." => "The Windows Recycle Bin is already empty.",
        "Котировка" => "Quote",
        "Круг" => "Lap",
        "Крупная точка" => "Large dot",
        "Курсы" => "Exchange rates",
        "Лимит" => "Limit",
        "Линия" => "Line",
        "Локальная выгрузка JSON с оставшимся и общим количеством запросов или токенов." => {
            "Local JSON export with remaining and total requests or tokens."
        }
        "Локальная сеть" => "Local network",
        "Локальная статистика квот в JSON с полем buckets." => {
            "Local quota JSON with a buckets field."
        }
        "Локальный .ics" => "Local .ics",
        "Локальный файл данных" => "Local data file",
        "МБ" => "MB",
        "Магазин (поддомен myshopify.com)" => "Store (myshopify.com subdomain)",
        "Май" => "May",
        "Малооблачно" => "Partly cloudy",
        "Март" => "March",
        "Матовое стекло" => "Frosted glass",
        "Медиа" => "Media",
        "Медленно" => "Slow",
        "Меню" => "Menu",
        "Месяц" => "Month",
        "Метки сверху — встречи, восход и закат при включённой погоде. Снизу — завершённые раунды." => {
            "Top markers show events, sunrise and sunset when weather is on. Bottom markers show completed focus sessions."
        }
        "Микрофон" => "Microphone",
        "Микрофон выключен в Windows." => "Windows microphone access is off.",
        "Микрофон недоступен" => "Microphone unavailable",
        "Миниатюры окон" => "Window previews",
        "Мобильная точка доступа" => "Mobile hotspot",
        "Модель не вернула ответ" => "The model did not return an answer",
        "Морось" => "Drizzle",
        "Москва" => "Moscow",
        "Моя папка" => "My folder",
        "Моя папка…" => "My folder…",
        "Музыка" => "Music",
        "Музыка и звук" => "Media & audio",
        "На компьютер · до 64 МБ" => "To PC · up to 64 MB",
        "На панели видны первые три акции" => {
            "The dock shows the first three stocks"
        }
        "На экране уже используется цветовой фильтр" => {
            "A color filter is already active"
        }
        "Назад" => "Back",
        "Название" => "Name",
        "Названия при наведении" => "Names on hover",
        "Найти" => "Find",
        "Напоминания" => "Reminders",
        "Напомнить" => "Remind me",
        "Настроить…" => "Configure…",
        "Настройки" => "Settings",
        "Настройки Windows" => "Windows settings",
        "Настройки часов" => "Clock settings",
        "Настройки экрана" => "Display settings",
        "Настройки…" => "Settings…",
        "Начало фокуса" => "Focus session started",
        "Начать запись" => "Record",
        "Начать обмен на 5 минут" => "Share for 5 minutes",
        "Не беспокоить" => "Do not disturb",
        "Не засыпать" => "Keep awake",
        "Не календарь iCalendar" => "Invalid iCalendar data",
        "Не найден сервер. Проверьте подключение к сети" => {
            "Server not found. Check your connection"
        }
        "Не найден частный IPv4-адрес. Подключитесь к Wi-Fi или Ethernet." => {
            "No private IPv4 address. Connect to Wi-Fi or Ethernet."
        }
        "Не удалось загрузить словарь команд Windows." => {
            "Could not load the Windows speech grammar."
        }
        "Не удалось закрыть запись" => "Could not finish recording",
        "Не удалось захватить экран" => "Could not capture screen",
        "Не удалось изменить состояние радиомодуля" => {
            "Could not change radio state"
        }
        "Не удалось обновить список" => "Could not refresh list",
        "Не удалось открыть" => "Could not open",
        "Не удалось открыть выбранный объект." => {
            "Could not open the selected item."
        }
        "Не удалось открыть загрузки" => "Could not open Downloads",
        "Не удалось открыть локальный порт" => {
            "Could not open local port"
        }
        "Не удалось открыть очистку диска" => {
            "Could not open Disk Cleanup"
        }
        "Не удалось открыть поиск" => "Could not open search",
        "Не удалось открыть приложение" => "Could not open app",
        "Не удалось открыть. Проверьте команду или путь." => {
            "Could not open. Check the command or path."
        }
        "Не удалось подключиться к Windows" => "Could not connect to Windows",
        "Не удалось прочитать ответ сервера" => {
            "Could not read server response"
        }
        "Не удалось прочитать содержимое корзины." => {
            "Could not read the Recycle Bin."
        }
        "Не удалось сохранить историю баланса." => {
            "Could not save balance history."
        }
        "Неверный запрос" => "Bad request",
        "Неверный формат карточки" => "Invalid card format",
        "Недавние" => "Recent",
        "Недавние документы" => "Recent documents",
        "Недавние приложения" => "Recent apps",
        "Недельный" => "Weekly",
        "Неделя" => "Week",
        "Неизвестная фотография" => "Unknown photo",
        "Неизвестный часовой пояс. Используется ручное смещение." => {
            "Unknown time zone. Using the manual offset."
        }
        "Некорректный CSV" => "Invalid CSV",
        "Некорректный ID письма" => "Invalid message ID",
        "Некорректный JSON" => "Invalid JSON",
        "Некорректный баланс DeepSeek" => "Invalid DeepSeek balance",
        "Некорректный ответ" => "Invalid response",
        "Необязательный ключ Wallhaven" => "Optional Wallhaven key",
        "Неполные данные" => "Incomplete data",
        "Непрозрачность стекла, %" => "Glass opacity, %",
        "Непрочитанные" => "Unread",
        "Несохранённые изменения будут потеряны." => {
            "Unsaved changes will be lost."
        }
        "Нет активного плеера" => "No active player",
        "Нет активного приложения" => "No active app",
        "Нет браузера по умолчанию" => "No default browser",
        "Нет данных" => "No data",
        "Нет данных о восходе" => "Sunrise unavailable",
        "Нет данных об использовании" => "Usage data unavailable",
        "Нет данных от микрофона" => "No microphone input",
        "Нет доступа" => "Access denied",
        "Нет доступных значков. Откройте приложение со значком в трее." => {
            "No icons available. Open an app with a tray icon."
        }
        "Нет доступных файлов." => "No files available.",
        "Нет идентификатора GitHub" => "Missing GitHub ID",
        "Нет календаря GitHub" => "GitHub calendar unavailable",
        "Нет курса" => "Rate unavailable",
        "Нет локального адреса" => "No local address",
        "Нет обоев для смены" => "No wallpapers to rotate",
        "Нет обработчика" => "No handler",
        "Нет ответа Gmail" => "Gmail is not responding",
        "Нет ответа от Windows" => "Windows did not respond",
        "Нет ответа от службы речи Windows." => {
            "Windows speech service did not respond."
        }
        "Нет открытых окон" => "No open windows",
        "Нет подключённых устройств Bluetooth LE с доступным зарядом." => {
            "No connected Bluetooth LE device reports its charge."
        }
        "Нет порта" => "No port",
        "Нет превью" => "No preview",
        "Нет проводного соединения" => "No wired connection",
        "Нет продаж" => "No sales",
        "Нет разрешения" => "Access denied",
        "Нет событий" => "No events",
        "Нет соединения с сервером" => "Could not reach server",
        "Нет списка GitHub" => "GitHub list unavailable",
        "Нет списка задач Linear" => "Linear issue list unavailable",
        "Нет списка писем" => "Message list unavailable",
        "Нет списка писем Resend" => "Resend message list unavailable",
        "Нет списка событий" => "Event list unavailable",
        "Нет столбца Total Tokens" => "Missing Total Tokens column",
        "Нет счётчиков OpenCode или база недоступна" => {
            "OpenCode usage missing or database unavailable"
        }
        "Нет такой подборки" => "Collection not found",
        "Нет трека" => "Nothing playing",
        "Нет файла" => "File not found",
        "Авто · сеансы Codex" => "Auto · Codex sessions",
        "Нет счётчиков ChatGPT" => "No ChatGPT counters",
        "Нет данных Codex" => "No Codex data",
        "Нет файла Codex" => "Codex file not found",
        "Нет файлов" => "No files",
        "Новая задача" => "New task",
        "Новая заметка" => "New note",
        "Новое событие" => "New event",
        "Новые" => "Latest",
        "Ночной" => "Night",
        "Ночной свет Windows" => "Windows night light",
        "Ночь" => "Night",
        "Ноябрь" => "November",
        "Нужен ICS в UTF-8" => "Expected UTF-8 ICS",
        "Нужен ключ" => "Key required",
        "Нужен локальный файл WAV." => "Choose a local WAV file.",
        "Нужна локальная папка" => "Choose a local folder",
        "Нужна опубликованная ссылка iCloud" => {
            "A published iCloud link is required"
        }
        "Нужна сетевая подборка" => "Choose an online collection",
        "Область" => "Region",
        "Облачно" => "Cloudy",
        "Обмен включён" => "Sharing on",
        "Обмен по Wi-Fi" => "Wi-Fi sharing",
        "Обновите страницу на телефоне." => {
            "Refresh the page on your phone."
        }
        "Обновить" => "Refresh",
        "Обновить сети" => "Refresh networks",
        "Обновить список из Windows" => "Refresh list from Windows",
        "Обновления" => "Updates",
        "Проверять версию на GitHub при запуске" => {
            "Check GitHub for updates on startup"
        }
        "Проверить сейчас" => "Check now",
        "Проверка версии…" => "Checking for updates…",
        "Новых сборок для этой архитектуры нет" => {
            "No newer builds for this architecture"
        }
        "Нет ответа от GitHub" => "No response from GitHub",
        "Обои" => "Wallpaper",
        "Обои недоступны" => "Wallpaper unavailable",
        "Обычно" => "Normal",
        "Обычный режим" => "Normal mode",
        "Обычный режим сна" => "Normal sleep",
        "Ожидается разрешение Windows…" => "Waiting for Windows permission…",
        "Ожидался PNG или JPEG" => "Expected a PNG or JPEG",
        "Окно" => "Window",
        "Окно уже закрыто" => "Window already closed",
        "Октябрь" => "October",
        "Онлайн • Wallhaven" => "Online • Wallhaven",
        "Основной" => "Main",
        "Основной цвет" => "Accent color",
        "Оставить" => "Keep",
        "Оставить компьютер и экран включёнными" => {
            "Keep this PC and display awake"
        }
        "Оставить панель Windows на других" => {
            "Keep the taskbar on other displays"
        }
        "Оставлять на рабочем столе" => "Keep visible on desktop",
        "Оставлять панель в записях экрана" => {
            "Keep dock visible in screen recordings"
        }
        "Остановить" => "Stop",
        "Остановить и сохранить" => "Stop and save",
        "Остановить обмен" => "Stop sharing",
        "Ответ не совпал с выбранным письмом" => {
            "Response did not match the selected message"
        }
        "Ответ слишком большой" => "Response too large",
        "Отдых" => "Break",
        "Отдых, мин" => "Break, min",
        "Отклонить" => "Decline",
        "Отключить" => "Disconnect",
        "Отключить в VelaDock" => "Disconnect in VelaDock",
        "Отключить микрофон" => "Mute microphone",
        "Отключиться" => "Disconnect",
        "Отключённые виджеты показаны с демонстрационными данными." => {
            "Disconnected widgets show sample data."
        }
        "Открепить" => "Unpin",
        "Открепить в VelaDock" => "Unpin from VelaDock",
        "Откройте камеру телефона и отсканируйте код." => {
            "Scan the code with your phone’s camera."
        }
        "Откройте меню трея вручную" => "Open the tray menu manually",
        "Открывать музыку в начале фокуса" => {
            "Open music when focus starts"
        }
        "Открытые окна" => "Open windows",
        "Открыть" => "Open",
        "Открыть браузер" => "Open browser",
        "Открыть в Проводнике" => "Show in Explorer",
        "Открыть ещё одно окно" => "Open another window",
        "Открыть корзину" => "Open Recycle Bin",
        "Открыть настройки Windows" => "Open Windows Settings",
        "Открыть папку" => "Open folder",
        "Открыть папку записей" => "Open recordings folder",
        "Открыть папку снимков" => "Open screenshots folder",
        "Отмена" => "Cancel",
        "Отменить" => "Cancel",
        "Отменить вход" => "Cancel sign-in",
        "Отменить подключение" => "Cancel connection",
        "Отправить" => "Send",
        "Отправить запрос" => "Send request",
        "Отступ от края" => "Edge gap",
        "Оформление" => "Appearance",
        "Очистить" => "Clear",
        "Очистить корзину?" => "Empty the Recycle Bin?",
        "Очистить корзину…" => "Empty Recycle Bin…",
        "Очистка…" => "Disk cleanup…",
        "Ошибка в JSON" => "JSON error",
        "Ошибка в числе токенов" => "Invalid token count",
        "Ошибка загрузки" => "Loading failed",
        "Ошибка локального ответа" => "Local response failed",
        "ПК" => "PC",
        "Панель" => "Dock",
        "Обнаружена другая панель или мод. Панель скрыта до выхода из VelaDock." => {
            "Another bar or taskbar mod detected. Hidden until VelaDock exits."
        }
        "Компактные островки" => "Compact islands",
        "Панель Windows" => "Windows taskbar",
        "Панель закреплена" => "Dock locked",
        "Папка" => "Folder",
        "Папка данных" => "Data folder",
        "Папка пуста" => "Empty folder",
        "Папка…" => "Folder…",
        "Папки" => "Folders",
        "Параметры Windows" => "Windows Settings",
        "Параметры речи" => "Speech settings",
        "Пейзажи" => "Landscapes",
        "Перевести компьютер в спящий режим?" => {
            "Put this PC to sleep?"
        }
        "Перезагрузить компьютер сейчас? Сохраните открытые документы." => {
            "Restart now? Save your open documents first."
        }
        "Переместить выбранные объекты в корзину Windows?" => {
            "Move the selected items to the Windows Recycle Bin?"
        }
        "Перемещено в корзину" => "Moved to Recycle Bin",
        "Перенести вверх" => "Move to top",
        "Перенести вниз" => "Move to bottom",
        "Перерыв" => "Break",
        "Перетаскивать виджеты можно только при открытой галерее" => {
            "Only allow dragging widgets while the gallery is open"
        }
        "Перетащите ярлык или файл на панель для закрепления." => {
            "Drag a shortcut or file onto the dock to pin it."
        }
        "Писем нет" => "No messages",
        "Пн" => "Mo",
        "По содержимому" => "Fit to content",
        "По центру" => "Center",
        "По этому запросу ничего не найдено" => "No matches found",
        "Поверх окон" => "Always on top",
        "Повторите вход" => "Sign in again",
        "Повторите вход с разрешением автономного доступа" => {
            "Sign in again with offline access"
        }
        "Повторить" => "Try again",
        "Повторить сканирование" => "Scan again",
        "Повторы из .ics • за последний месяц и на год вперёд." => {
            ".ics repeats • past month and next year"
        }
        "Погода" => "Weather",
        "Погода от Open-Meteo" => "Weather by Open-Meteo",
        "Поддерживаются PNG, JPEG, BMP и ICO" => {
            "Supported formats include PNG, JPEG, BMP and ICO"
        }
        "Подключение занято" => "Connection busy",
        "Подключение изменилось" => "Connection changed",
        "Подключение сохраняется в диспетчере учётных данных Windows. Кнопка «Отключить» удаляет локальные данные входа." => {
            "Windows Credential Manager stores the connection. Disconnect deletes local sign-in data."
        }
        "Подключено" => "Connected",
        "Подключите заново" => "Reconnect",
        "Подключить" => "Connect",
        "Подключиться" => "Connect",
        "Подложка" => "Background",
        "Подсчёт" => "Counting",
        "Подсчёт файлов и папок может занять несколько минут." => {
            "Counting files and folders may take a few minutes."
        }
        "Подтвердите предыдущий файл на компьютере.<a href=\"./\">Назад</a>" => {
            "Confirm the previous file on your PC.<a href=\"./\">Back</a>"
        }
        "Подтвердите сохранение в VelaDock на компьютере.<a href=\"./\">Назад</a>" => {
            "Confirm the save in VelaDock on your PC.<a href=\"./\">Back</a>"
        }
        "Подтвердить завершение" => "Confirm end task",
        "Позже" => "Later",
        "Позиция" => "Position",
        "Поиск" => "Search",
        "Поиск в Gmail" => "Search Gmail",
        "Поиск виджетов" => "Find widgets",
        "Поиск или папка" => "Search or folder",
        "Поиск по названию • «найди файл отчёт» или «включи на ютубе джаз»." => {
            "Try “find file report” or “play jazz on youtube”."
        }
        "Показать значки рабочего стола" => "Show desktop icons",
        "Показать скрытые ярлыки Windows" => "Show hidden Windows shortcuts",
        "Полный путь к opencode.db. Только счётчики за последнюю сессию и семь дней." => {
            "Full path to opencode.db. Only totals for the latest session and seven days."
        }
        "Получены не все страницы." => "Some pages are missing.",
        "Помеченные" => "Starred",
        "Помодоро" => "Pomodoro",
        "Понедельник" => "Monday",
        "После 4 раундов, мин" => "After 4 rounds, min",
        "После очистки восстановить файлы из корзины будет нельзя." => {
            "These files cannot be restored from the Recycle Bin after you empty it."
        }
        "Потяните для изменения ширины • дважды нажмите для сброса" => {
            "Drag to resize • double-click to reset"
        }
        "Превышен размер записи WAV" => "WAV recording size exceeded",
        "Предыдущий месяц" => "Previous month",
        "Прекратить раздачу файла" => "Stop sharing file",
        "Приложения" => "Apps",
        "Приложения и кнопка «Пуск»" => "Apps and Start button",
        "Приложения и файлы" => "Apps & files",
        "Применить и обновить" => "Apply and refresh",
        "Применяю…" => "Applying…",
        "Принять файл" => "Receive a file",
        "Природа" => "Nature",
        "Проверено" => "Scanned",
        "Проверить" => "Check",
        "Проверьте доступ в параметрах Windows" => {
            "Check access in Windows Settings"
        }
        "Проверьте доступ к Gmail API и войдите с разрешением на чтение писем" => {
            "Check Gmail API access and sign in with mail read permission"
        }
        "Проверьте ключ" => "Check your key",
        "Проверьте название или тикер" => "Check the name or ticker",
        "Проверьте осанку" => "Check your posture",
        "Проверьте пару" => "Check the pair",
        "Проверьте разрешение в параметрах Windows." => {
            "Check permissions in Windows Settings."
        }
        "Проверьте сумму цели и код валюты." => {
            "Check the goal amount and currency code."
        }
        "Проверьте торговую пару" => "Check trading pair",
        "Проверьте формат карточки" => "Check card format",
        "Проводник не переключил значки рабочего стола" => {
            "Explorer did not toggle desktop icons"
        }
        "Продуктивность" => "Productivity",
        "Пропустить" => "Skip",
        "Прослушать" => "Play",
        "Прослушивание остановлено." => "Listening stopped.",
        "Профили" => "Profiles",
        "Профили панели" => "Dock profiles",
        "Профиль" => "Profile",
        "Пт" => "Fr",
        "Путь к CSV из раздела Usage в Cursor." => {
            "Path to a CSV from the Usage section in Cursor."
        }
        "Путь к opencode.db" => "Path to opencode.db",
        "Пятница" => "Friday",
        "Работа" => "Work",
        "Рабочий стол" => "Desktop",
        "Раз в неделю" => "Weekly",
        "Развернуть" => "Expand",
        "Развернуть панель" => "Expand dock",
        "Развёрнутые окна занимают весь экран" => {
            "Let maximized windows fill the screen"
        }
        "Разгруппировать" => "Ungroup",
        "Размер" => "Size",
        "Разработка" => "Development",
        "Разрешение Windows охватывает уведомления всех приложений. VelaDock показывает только число уведомлений WhatsApp и заголовок последнего. Эти данные не сохраняются." => {
            "Windows grants access to notifications from all apps. VelaDock shows only the WhatsApp count and the latest title. Neither is stored."
        }
        "Разрешение для приложений этой учётной записи. Камера остаётся подключённой. Windows Hello и некоторые программы могут работать независимо." => {
            "Permission for apps on this account. The camera stays connected. Windows Hello and some apps may work independently."
        }
        "Разрешения уведомлений Windows" => "Windows notification permissions",
        "Разрешить приложениям доступ к камере" => {
            "Allow camera access for apps"
        }
        "Распознавание выполняет Windows. Язык зависит от установленных пакетов." => {
            "Windows recognizes the text. Language depends on the installed packs."
        }
        "Распознавание на компьютере…" => "Recognizing text locally…",
        "Распознавание недоступно" => "Text recognition unavailable",
        "Расположение файла" => "Open file location",
        "Расстояние между виджетами" => "Widget spacing",
        "Регулировка яркости через DDC/CI или WMI недоступна." => {
            "Brightness control via DDC/CI or WMI is unavailable."
        }
        "Режим полёта" => "Airplane mode",
        "Режим работает, пока кнопка есть на панели и VelaDock запущен. Ручное выключение и блокировка остаются доступны." => {
            "Works while VelaDock is running with this toggle on the dock. You can still shut down or lock the PC."
        }
        "Режим сна не изменён" => "Sleep settings unchanged",
        "Режим сна приостановлен" => "Sleep paused",
        "Режим экрана" => "Display mode",
        "Режим экрана…" => "Display mode…",
        "Результат сохранится в памяти на 5 минут." => {
            "Results stay in memory for 5 minutes."
        }
        "Рынки" => "Markets",
        "Сайты" => "Sites",
        "Сайты в Edge и Firefox" => "Sites in Edge and Firefox",
        "Сб" => "Sa",
        "Сбросить" => "Reset",
        "Свернуть" => "Collapse",
        "Свернуть настройки" => "Minimize settings",
        "Сверху" => "Top",
        "Светлая тема Windows и приложений." => {
            "Light theme for Windows and apps."
        }
        "Свой тикер" => "Custom ticker",
        "Связь" => "Communication",
        "Сеанс" => "Session",
        "Сегодня" => "Today",
        "Сегодня    52.00 USD" => "Today    52.00 USD",
        "Сегодня    ≈$0.16" => "Today    ≈$0.16",
        "Сейчас" => "Now",
        "Сейчас нет звуковых сеансов" => "No active audio sessions",
        "Секунды" => "Seconds",
        "Сентябрь" => "September",
        "Сервер не ответил вовремя" => "Server timed out",
        "Сервис OAuth" => "OAuth service",
        "Сервис не вернул данные" => "The service returned no data",
        "Сессия недоступна" => "Session unavailable",
        "Сеть и Интернет" => "Network & Internet",
        "Сеть и почта" => "Online & mail",
        "Сеть или папка" => "Web or folder",
        "Синхронизация" => "Sync",
        "Синхронизация и настройки" => "Sync and settings",
        "Синхронизировать" => "Sync now",
        "Система" => "System",
        "Системные звуки" => "System sounds",
        "Сказать команду" => "Speak a command",
        "Сканировать" => "Scan",
        "Скопировать текст" => "Copy text",
        "Скопировать текст со снимка" => "Copy text from screenshot",
        "Скругление углов" => "Corner radius",
        "Скрыть" => "Hide",
        "Скрыть значки рабочего стола" => "Hide desktop icons",
        "Слева" => "Left",
        "Следующий месяц" => "Next month",
        "Слишком много сессий. Укажите папку за месяц." => {
            "Too many sessions. Choose a folder for a single month."
        }
        "Слушать при удержании Alt+Space" => "Listen while holding Alt+Space",
        "Слушаю" => "Listening",
        "Слушаю…" => "Listening…",
        "Смена обоев" => "Wallpaper rotation",
        "Сменить значок…" => "Change icon…",
        "Смещение вручную" => "Manual offset",
        "Сначала завершите запись диктофона." => {
            "Stop recording first."
        }
        "Снег" => "Snow",
        "Снизу" => "Bottom",
        "Снимки экрана" => "Screenshots",
        "Снимок недоступен" => "Screenshot unavailable",
        "Снимок сохранён" => "Screenshot saved",
        "Событий нет" => "No events",
        "События календаря за" => "Before calendar events",
        "Сон недоступен. Проверьте powercfg /a" => {
            "Sleep unavailable. Check powercfg /a"
        }
        "Сопряжено" => "Paired",
        "Сохранить" => "Save",
        "Сохранить в Загрузки" => "Save to Downloads",
        "Сохраняет видимость при захвате экрана. Стекло перестаёт повторять фон окон." => {
            "Keeps the dock visible during capture. Glass no longer mirrors windows behind it."
        }
        "Сохранённые сети поблизости" => "Saved networks nearby",
        "Соцсети" => "Social",
        "Сочетания для T и цифр 1–0" => "Shortcuts for T and numbers 1–0",
        "Список акций" => "Watchlist",
        "Список и поиск писем" => "List and search messages",
        "Список и поиск требуют доступа на чтение. Письмо откроется в Gmail в браузере." => {
            "Listing and searching messages require read access. Messages open in Gmail in your browser."
        }
        "Справа" => "Right",
        "Спросить ИИ" => "Ask AI",
        "Ср" => "We",
        "Среда" => "Wednesday",
        "Ссылка YouTube или Spotify" => "YouTube or Spotify URL",
        "Ссылка webcal://… или https://…" => "webcal://… or https://… link",
        "Ссылка хранится в диспетчере учётных данных Windows." => {
            "The link is stored in Windows Credential Manager."
        }
        "Стекло • Direct2D" => "Glass • Direct2D",
        "Стереть сайты" => "Clear sites",
        "Стрелки • приложения    Tab • окна    Enter • открыть" => {
            "Arrows • apps    Tab • windows    Enter • open"
        }
        "Суббота" => "Saturday",
        "Сумма" => "Amount",
        "Сумма за пределами диапазона" => "Amount out of range",
        "Считать экранное время на этом компьютере" => {
            "Track screen time on this PC"
        }
        "Счётчик API недоступен. Проверьте право analytics_usage_read." => {
            "API counter unavailable. Check analytics_usage_read permission."
        }
        "Счётчики приложений" => "App badges",
        "Съёмных дисков нет" => "No removable drives",
        "ТБ" => "TB",
        "Таймер" => "Timer",
        "Таймер завершён" => "Time’s up",
        "Текст на снимке не найден" => "No text found in screenshot",
        "Текст скопирован" => "Text copied",
        "Телефон" => "Phone",
        "Телефон и компьютер должны быть в одной сети." => {
            "Connect your phone and PC to the same network."
        }
        "Тема" => "Theme",
        "Тип подключения" => "Connection type",
        "Токен OAuth для чтения событий" => "Read-only calendar OAuth token",
        "Токены" => "Tokens",
        "Только в доверенной сети. Сеанс HTTP без шифрования." => {
            "Trusted networks only. Unencrypted HTTP session."
        }
        "Только локальные файлы" => "Local files only",
        "Только что" => "Just now",
        "Торговая пара, например BTCUSDT" => "Trading pair, e.g. BTCUSDT",
        "Точка" => "Dot",
        "Точка доступа" => "Hotspot",
        "Туман" => "Fog",
        "Тёмная тема Windows и приложений." => {
            "Dark theme for Windows and apps."
        }
        "Тёмная тема и тёплый фильтр до выхода из VelaDock." => {
            "Dark theme and a warm filter until VelaDock closes."
        }
        "Тёмные" => "Dark",
        "Тёмный" => "Dark",
        "Тёплый фильтр недоступен на этом экране" => {
            "Warm filter unavailable on this display"
        }
        "Убрать выполненные" => "Clear completed",
        "Убрать из списка" => "Remove from list",
        "Убрать с панели" => "Remove from dock",
        "Убрать файл из календаря" => "Remove file from calendar",
        "Увеличение" => "Magnification",
        "Удалить" => "Delete",
        "Удалить выбранную раскладку?" => "Delete this layout?",
        "Удалить ключ" => "Delete key",
        "Удалить событие" => "Delete event",
        "Удалить статистику сайтов за все дни и отключить сбор?" => {
            "Delete site statistics for all days and stop collecting them?"
        }
        "Удалить…" => "Delete…",
        "Удерживайте Alt+Space во время команды." => {
            "Hold Alt+Space while speaking."
        }
        "Уже пусто" => "Already empty",
        "Укажите Client ID настольного приложения" => {
            "Enter the desktop app client ID"
        }
        "Укажите HTTPS-ссылку на YouTube или Spotify." => {
            "Enter an HTTPS link to YouTube or Spotify."
        }
        "Укажите ID настольного приложения с адресом возврата http://localhost/ и разрешением Calendars.Read." => {
            "Enter a desktop app ID with redirect URI http://localhost/ and Calendars.Read permission."
        }
        "Укажите данные настольного приложения в Google Cloud." => {
            "Enter your desktop app credentials from Google Cloud."
        }
        "Укажите источник" => "Specify a source",
        "Укажите локальный opencode.db" => "Choose a local opencode.db",
        "Укажите локальный файл" => "Choose a local file",
        "Укажите локальный файл Codex" => "Choose a local Codex file",
        "Укажите магазин" => "Enter a store",
        "Укажите ссылку на календарь с сервера iCloud" => {
            "Enter an iCloud calendar link"
        }
        "Умный поиск" => "Smart Search",
        "Управление известными сетями…" => "Manage known networks…",
        "Устройства вывода" => "Output devices",
        "Учитывать активное время" => "Track active time",
        "Учитывать время по сайтам?\n\nVelaDock получает адрес открытой страницы активного окна Edge или Firefox. В локальном файле до 365 дней активности хранятся только домены и время. Приватные окна могут распознаваться не во всех версиях браузера." => {
            "Track time by website?\n\nVelaDock reads the address of the open page in the active Edge or Firefox window. Only domains and time are saved locally for up to 365 active days. Some browser versions may not identify private windows."
        }
        "Уют" => "Cozy",
        "Оставьте поле пустым для автоматического поиска лимитов Codex. Для ручной настройки выберите папку sessions, .jsonl или JSON с лимитами. Данные остаются на компьютере." => {
            "Leave blank to detect Codex limits automatically. To override, select a sessions folder, .jsonl or limits JSON. Data stays on this PC."
        }
        "Файл недоступен" => "File unavailable",
        "Файл слишком большой" => "File too large",
        "Файл слишком большой или размер неизвестен" => {
            "File too large or unknown size"
        }
        "Файлы" => "Files",
        "Файл…" => "File…",
        "Февраль" => "February",
        "Фильтр приложений" => "Filter apps",
        "Финансы" => "Finance",
        "Фокус" => "Focus",
        "Фокус, мин" => "Focus, min",
        "Фон панели" => "Dock background",
        "Форма, интервалы и прозрачность" => {
            "Shape, spacing and opacity"
        }
        "Формат подключения" => "Connection format",
        "Хранилище" => "Storage",
        "Хранилище Windows" => "Windows storage",
        "Цель на 30 дней" => "30-day goal",
        "Часов на панели" => "Clocks on dock",
        "Часы" => "Clock",
        "Через 15 минут" => "In 15 minutes",
        "Через 5 минут" => "In 5 minutes",
        "Через сутки" => "In a day",
        "Через час" => "In an hour",
        "Четверг" => "Thursday",
        "Число уведомлений в центре Windows может отличаться от числа непрочитанных сообщений." => {
            "The Windows notification count may differ from the unread message count."
        }
        "Чт" => "Th",
        "Что занимает место на диске?" => "What is using disk space?",
        "Что найти, посчитать или сделать?" => {
            "Search, calculate or run a command"
        }
        "Чтобы добавить акцию, снимите одну галочку." => {
            "Deselect one stock before adding another."
        }
        "Чтобы создать группу, задержите один значок над другим. Сразу отпустите, чтобы переставить. Перетащите за панель, чтобы открепить." => {
            "Hold one icon over another to group them. Release right away to reorder. Drag off the dock to unpin."
        }
        "Чёрные плитки" => "Black tiles",
        "Ширина" => "Width",
        "Экономия активна" => "Battery saver on",
        "Экономия энергии" => "Battery saver",
        "Экран" => "Screen",
        "Экранное время" => "Screen time",
        "Экраны" => "Displays",
        "Электропитание" => "Power settings",
        "Этот ПК" => "This PC",
        "Язык интерфейса" => "Language",
        "Языки Windows" => "Windows languages",
        "Январь" => "January",
        "Яркость" => "Brightness",
        "Ясно" => "Clear",
        "августа" => "August",
        "апреля" => "April",
        "вкл" => "on",
        "вкл." => "on",
        "выкл" => "off",
        "выкл." => "off",
        "декабря" => "December",
        "до" => "to",
        "истёк" => "expired",
        "июля" => "July",
        "июня" => "June",
        "каждые" => "every",
        "марта" => "March",
        "мая" => "May",
        "нет" => "none",
        "ноября" => "November",
        "октября" => "October",
        "от батареи" => "On battery",
        "от сети" => "Plugged in",
        "папки" => "folders",
        "первая страница" => "first page",
        "ранее" => "earlier",
        "с" => "from",
        "с нуля" => "from zero",
        "свободно" => "free",
        "сентября" => "September",
        "события загружены" => "events loaded",
        "февраля" => "February",
        "часть данных" => "partial data",
        "января" => "January",
        "‹  К календарю" => "‹  Calendar",
        "‹ Назад" => "‹ Back",
        "⇅  Поменять" => "⇅  Swap",
        "≈ Снижение баланса между замерами в пределах дня. Пополнения, перерывы и сгорание бонусов влияют на оценку." => {
            "≈ Balance drops between samples within each day. Top-ups, gaps and expired credits affect estimates."
        }
        "⌕  Найти…" => "⌕  Find…",
        "▶   Старт" => "▶   Start",
        "Введите название для поиска" => "Enter a search term",
        "Укажите только имя файла или папки" => {
            "Enter only a file or folder name"
        }
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_language_does_not_change_profile_keys_or_search() {
        assert!(!crate::Settings::default().english);
        for &(section, _) in crate::GROUPS {
            assert!(in_english(section).is_ascii(), "{section}");
        }
        assert_eq!(in_english("24 ч"), "24 h");
        assert_eq!(in_english("Убрать с панели"), "Remove from dock");
        assert_eq!(in_english("Unknown"), "Unknown");
        assert!(crate::catalog::matches("Timer", "тайм"));
        assert!(crate::catalog::matches("Timer", "timer"));
    }
}
