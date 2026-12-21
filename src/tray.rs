use serde::{Deserialize, Serialize};

pub const MAX: usize = 12;
pub const SIDE: usize = 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    pub rgb: Vec<u8>,
}

pub fn label(raw: &str) -> Option<&str> {
    let name = raw.lines().next()?.trim();
    (!name.is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)).then_some(name)
}

pub fn clean(pins: &mut Vec<Pin>) {
    let mut seen = std::collections::HashSet::new();
    pins.retain(|p| {
        label(&p.name) == Some(&p.name)
            && p.rgb.len() == SIDE * SIDE * 3
            && seen.insert(p.name.clone())
    });
    pins.truncate(MAX);
}

pub fn unique<'a>(names: impl Iterator<Item = &'a str>, target: &str) -> Option<usize> {
    let mut hits = names.enumerate().filter(|(_, name)| *name == target);
    let (index, _) = hits.next()?;
    hits.next().is_none().then_some(index)
}

pub fn slot(x: f32, count: usize) -> Option<usize> {
    let index = (x * (count + 1) as f32).floor();
    (index >= 0. && index < count as f32).then_some(index as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_unique_target_and_keep_arrow_at_end() {
        let items = ["A", "B", "A"];
        assert_eq!(unique(items.into_iter(), "A"), None);
        assert_eq!(unique(items.into_iter(), "B"), Some(1));
        assert_eq!(unique(items.into_iter(), "C"), None);
        assert_eq!(slot(0.75, 2), None);
        assert_eq!(slot(0.49, 2), Some(1));
        assert_eq!(slot(0., 0), None);
        assert_eq!(label("App\r\nStatus"), Some("App"));
        assert_eq!(label("\0bad"), None);
        let pin = Pin {
            name: "App".into(),
            rgb: vec![0; 3 * SIDE * SIDE],
        };
        let mut v = vec![
            Pin {
                name: "Broken".into(),
                rgb: vec![],
            },
            pin.clone(),
            pin,
        ];
        clean(&mut v);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].name, "App");
    }
}
