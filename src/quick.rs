pub const WIFI: usize = 0;
pub const BLUETOOTH: usize = 1;
pub const HOTSPOT: usize = 2;
pub const FLIGHT: usize = 3;
pub const ETHERNET: usize = 4;
pub const SAVER: usize = 5;
pub const QUIET: usize = 6;
pub const EJECT: usize = 7;
pub const MIC: usize = 8;
pub const CAMERA: usize = 9;
pub const AWAKE: usize = 10;
pub const DESKTOP: usize = 11;
pub const DISPLAY: usize = 12;
pub const LABELS: [&str; 13] = [
    "Wi-Fi",
    "Bluetooth",
    "Точка доступа",
    "В самолёте",
    "Ethernet",
    "Экономия энергии",
    "Не беспокоить",
    "Извлечь",
    "Микрофон",
    "Камера",
    "Не засыпать",
    "Значки рабочего стола",
    "Режим экрана",
];
pub type Buttons = [bool; LABELS.len()];
pub const DEFAULT: Buttons = [
    true, true, true, true, true, false, false, true, false, false, false, false, false,
];

pub fn decode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Buttons, D::Error> {
    use serde::Deserialize;
    let mut enabled = DEFAULT;
    for (dst, v) in enabled.iter_mut().zip(Vec::<bool>::deserialize(d)?) {
        *dst = v;
    }
    Ok(enabled)
}

pub fn wide(id: usize) -> bool {
    matches!(id, WIFI | BLUETOOTH)
}
pub fn units(id: usize) -> f32 {
    if wide(id) { 1.5 } else { 1. }
}

pub fn visible(enabled: &Buttons, wifi: Option<bool>, ethernet: bool, usb: bool) -> Vec<usize> {
    let mut keys = Vec::new();
    for id in [
        WIFI, ETHERNET, BLUETOOTH, HOTSPOT, FLIGHT, SAVER, QUIET, EJECT, MIC, CAMERA, AWAKE,
        DESKTOP, DISPLAY,
    ] {
        if enabled[id]
            && match id {
                WIFI => wifi != Some(false),
                ETHERNET => ethernet,
                EJECT => usb,
                _ => true,
            }
        {
            keys.push(id);
        }
    }
    keys
}

pub fn width(keys: &[usize]) -> f32 {
    keys.iter().copied().map(units).sum::<f32>().max(1.)
}

pub fn hit(keys: &[usize], fraction: f32) -> Option<(usize, bool)> {
    let mut x = fraction * width(keys);
    for &k in keys {
        let w = units(k);
        if x < w {
            return Some((k, wide(k) && x >= 0.55 * w));
        }
        x -= w;
    }
    None
}

#[test]
fn old_toolbar_keeps_customization_and_new_buttons_are_opt_in() {
    let cfg: crate::Settings =
        serde_json::from_str(r#"{"switches":[false,true,false,false,false,true,false,false]}"#)
            .unwrap();
    assert_eq!(
        visible(&cfg.switches, Some(true), true, true),
        [BLUETOOTH, SAVER]
    );
    let mut enabled = cfg.switches;
    enabled[MIC..].fill(true);
    let keys = visible(&enabled, None, false, false);
    assert_eq!(
        keys,
        [BLUETOOTH, SAVER, MIC, CAMERA, AWAKE, DESKTOP, DISPLAY]
    );
    assert_eq!(hit(&keys, 0.61), Some((AWAKE, false)));
    assert_eq!(hit(&keys, 0.98), Some((DISPLAY, false)));
}
#[test]
fn split_buttons_and_hotplug() {
    let a = visible(&DEFAULT, Some(true), false, false);
    assert_eq!(a, [WIFI, BLUETOOTH, HOTSPOT, FLIGHT]);
    assert_eq!(hit(&a, 0.05), Some((WIFI, false)));
    assert_eq!(hit(&a, 0.23), Some((WIFI, true)));
    assert_eq!(hit(&a, 0.45), Some((BLUETOOTH, false)));
    assert_eq!(hit(&a, 0.55), Some((BLUETOOTH, true)));
    assert_eq!(hit(&a, 0.66), Some((HOTSPOT, false)));
    let b = visible(&DEFAULT, Some(false), true, true);
    assert_eq!(b, [ETHERNET, BLUETOOTH, HOTSPOT, FLIGHT, EJECT]);
    assert_eq!(hit(&b, 0.96), Some((EJECT, false)));
    assert_eq!(hit(&[], 0.5), None);
    assert!(visible(&DEFAULT, None, false, false).contains(&WIFI));
}
