use veladock::feeds::Card;
use windows::UI::Notifications::{KnownNotificationBindings, Management::*, NotificationKinds};
type Result<T> = std::result::Result<T, String>;
const UNAVAILABLE: &str = "Для уведомлений нужна пакетная версия VelaDock с разрешением Windows.";
const DENIED: &str = "Доступ к уведомлениям выключен";
pub fn request() -> Result<()> {
    let listener = UserNotificationListener::Current().map_err(|_| UNAVAILABLE)?;
    // Permission must be requested on the UI thread, but never wait for its dialog there.
    let op = listener.RequestAccessAsync().map_err(|_| UNAVAILABLE)?;
    std::thread::spawn(move || {
        let _ = op.join();
    });
    Ok(())
}

pub fn whatsapp() -> Result<Card> {
    let listener = UserNotificationListener::Current().map_err(|_| UNAVAILABLE)?;
    if listener.GetAccessStatus().map_err(|_| UNAVAILABLE)?
        != UserNotificationListenerAccessStatus::Allowed
    {
        return Err(DENIED.into());
    }
    let items = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
        .map_err(|_| DENIED)?;
    let mut count = 0;
    let mut latest = None;
    for n in items {
        let Some(app) = n.AppInfo().and_then(|info| info.AppUserModelId()).ok() else {
            continue;
        };
        if !app.to_string().to_ascii_lowercase().contains("whatsapp") {
            continue;
        }
        count += 1;
        let stamp = n.CreationTime().map(|t| t.UniversalTime).unwrap_or(0);
        if latest.as_ref().is_none_or(|(at, _)| *at < stamp) {
            latest = Some((stamp, n))
        }
    }
    let mut card = Card::new("WhatsApp", format!("{count} уведомл."));
    if let Some((_, n)) = latest {
        let heading = || -> windows::core::Result<_> {
            let visual = n.Notification()?.Visual()?;
            let generic = visual.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
            generic.GetTextElements()?.GetAt(0)?.Text()
        };
        if let Ok(s) = heading() {
            card.title = s.to_string().chars().take(60).collect();
        }
    }
    card.rows.push(
        "Число уведомлений в центре Windows может отличаться от числа непрочитанных сообщений."
            .into(),
    );
    Ok(card)
}
