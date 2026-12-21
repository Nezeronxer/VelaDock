pub const WIFI: usize = 0;
pub const BLUETOOTH: usize = 1;
pub const HOTSPOT: usize = 2;
pub const FLIGHT: usize = 3;
pub const ETHERNET: usize = 4;
pub const SAVER: usize = 5;
pub const QUIET: usize = 6;
pub const EJECT: usize = 7;
pub const LABELS: [&str; 8] = [
    "Wi-Fi",
    "Bluetooth",
    "Точка доступа",
    "В самолёте",
    "Ethernet",
    "Экономия энергии",
    "Не беспокоить",
    "Извлечь",
];
pub const DEFAULT: [bool; 8] = [true, true, true, true, true, false, false, true];

pub fn wide(id: usize) -> bool {
    matches!(id, WIFI | BLUETOOTH)
}
pub fn units(id: usize) -> f32 {
    if wide(id) { 1.5 } else { 1. }
}

pub fn visible(enabled: &[bool; 8], wifi: Option<bool>, ethernet: bool, usb: bool) -> Vec<usize> {
    let mut keys = Vec::new();
    for id in [
        WIFI, ETHERNET, BLUETOOTH, HOTSPOT, FLIGHT, SAVER, QUIET, EJECT,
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
