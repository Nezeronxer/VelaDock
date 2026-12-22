use veladock::feeds::Card;
use veladock::i18n::tr;
use windows::UI::Notifications::{KnownNotificationBindings, Management::*, NotificationKinds};
type Result<T> = std::result::Result<T, String>;
const UNAVAILABLE: &str = "Для уведомлений нужна пакетная версия VelaDock с разрешением Windows.";
const DENIED: &str = "Доступ к уведомлениям выключен";
pub type Permission = windows_future::IAsyncOperation<UserNotificationListenerAccessStatus>;
pub fn request() -> Result<Permission> {
    UserNotificationListener::Current()
        .and_then(|listener| listener.RequestAccessAsync())
        .map_err(|_| tr(UNAVAILABLE).into())
}

pub fn finish(op: &Permission) -> Option<Result<()>> {
    match op.Status() {
        Ok(windows_future::AsyncStatus::Started) => None,
        Ok(windows_future::AsyncStatus::Completed) => Some(match op.GetResults() {
            Ok(UserNotificationListenerAccessStatus::Allowed) => Ok(()),
            Ok(_) => Err(tr(DENIED).into()),
            Err(_) => Err(tr(UNAVAILABLE).into()),
        }),
        _ => Some(Err(tr(UNAVAILABLE).into())),
    }
}

pub fn whatsapp() -> Result<Card> {
    let listener = UserNotificationListener::Current().map_err(|_| tr(UNAVAILABLE))?;
    if listener.GetAccessStatus().map_err(|_| tr(UNAVAILABLE))?
        != UserNotificationListenerAccessStatus::Allowed
    {
        return Err(tr(DENIED).into());
    }
    let items = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
        .map_err(|_| tr(DENIED))?;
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
    let mut card = Card::new(
        "WhatsApp",
        veladock::local_format!("{count} уведомл.", "{count} alerts"),
    );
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
        tr("Число уведомлений в центре Windows может отличаться от числа непрочитанных сообщений.")
            .into(),
    );
    Ok(card)
}
