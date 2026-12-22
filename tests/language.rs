use veladock::{GROUPS, Settings, catalog, i18n, search};

// Test the process-wide language selection separately from the default locale tests.
#[test]
fn change_language_and_keep_widget_ids_commands_and_data() {
    let cfg = Settings {
        english: true,
        notes: "Заметки".into(),
        ..Default::default()
    };
    let stored = serde_json::to_vec(&cfg).unwrap();
    let loaded: Settings = serde_json::from_slice(&stored).unwrap();
    i18n::set_english(loaded.english);
    assert_eq!(i18n::tr("Настройки"), "Settings");
    assert_eq!(i18n::tr("Заметки"), "Notes");
    assert_eq!(loaded.notes, "Заметки");
    for &(_, group) in GROUPS {
        for &id in group {
            assert_eq!(catalog::display(id), id);
            assert!(catalog::matches(id, &catalog::title(id).to_lowercase()));
        }
    }
    assert!(search::parse("разверни окно").is_some());
    assert_eq!(
        search::parse("restore window"),
        search::parse("восстанови окно")
    );
    assert_eq!(veladock::local_format!("Круг {}", "Lap {}", 2), "Lap 2");
    i18n::set_english(false);
    assert_eq!(catalog::display("Timer"), "Таймер");
    assert_eq!(i18n::tr("Настройки"), "Настройки");
    assert_eq!(serde_json::to_vec(&loaded).unwrap(), stored);
}
