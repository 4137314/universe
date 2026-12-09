//! Rebindable controls.
//!
//! Keys are named as in Bevy's `KeyCode` without the `Key` prefix for
//! letters (`W`, `Space`, `ShiftLeft`, `F5`, `Digit1`). `settings.toml` stores
//! them under `[keys]`; the console rebinds with `:map <action> <key>`.
//! Binding a key that another action uses swaps the two, so nothing is ever
//! left unbound by accident.

use std::collections::BTreeMap;

use bevy::prelude::KeyCode;

/// Everything the keyboard can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sprint,
    Descend,
    Talk,
    Board,
    ThirdPerson,
    Noclip,
    Help,
    Perf,
    Quality,
    Fullscreen,
    Screenshot,
    Settings,
    Save,
    Dodge,
    Melee,
    Reload,
}

impl Action {
    pub const ALL: [Action; 21] = [
        Action::Forward,
        Action::Back,
        Action::Left,
        Action::Right,
        Action::Jump,
        Action::Sprint,
        Action::Descend,
        Action::Talk,
        Action::Board,
        Action::ThirdPerson,
        Action::Noclip,
        Action::Help,
        Action::Perf,
        Action::Quality,
        Action::Fullscreen,
        Action::Screenshot,
        Action::Settings,
        Action::Save,
        Action::Dodge,
        Action::Melee,
        Action::Reload,
    ];

    /// The name used in `settings.toml` and `:map`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Action::Forward => "forward",
            Action::Back => "back",
            Action::Left => "left",
            Action::Right => "right",
            Action::Jump => "jump",
            Action::Sprint => "sprint",
            Action::Descend => "descend",
            Action::Talk => "talk",
            Action::Board => "board",
            Action::ThirdPerson => "third_person",
            Action::Noclip => "noclip",
            Action::Help => "help",
            Action::Perf => "perf",
            Action::Quality => "quality",
            Action::Fullscreen => "fullscreen",
            Action::Screenshot => "screenshot",
            Action::Settings => "settings",
            Action::Save => "save",
            Action::Dodge => "dodge",
            Action::Melee => "melee",
            Action::Reload => "reload",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == name)
    }

    fn default_key(self) -> KeyCode {
        match self {
            Action::Forward => KeyCode::KeyW,
            Action::Back => KeyCode::KeyS,
            Action::Left => KeyCode::KeyA,
            Action::Right => KeyCode::KeyD,
            Action::Jump => KeyCode::Space,
            Action::Sprint => KeyCode::ShiftLeft,
            Action::Descend => KeyCode::ControlLeft,
            Action::Talk => KeyCode::KeyE,
            Action::Board => KeyCode::KeyB,
            Action::ThirdPerson => KeyCode::F5,
            Action::Noclip => KeyCode::F2,
            Action::Help => KeyCode::F1,
            Action::Perf => KeyCode::F3,
            Action::Quality => KeyCode::F4,
            Action::Fullscreen => KeyCode::F11,
            Action::Screenshot => KeyCode::F12,
            Action::Settings => KeyCode::F10,
            Action::Save => KeyCode::F6,
            Action::Dodge => KeyCode::AltLeft,
            Action::Melee => KeyCode::KeyF,
            Action::Reload => KeyCode::KeyR,
        }
    }
}

/// Keys that can be bound, with their canonical names.
const KEYS: &[(KeyCode, &str)] = &[
    (KeyCode::KeyA, "A"),
    (KeyCode::KeyB, "B"),
    (KeyCode::KeyC, "C"),
    (KeyCode::KeyD, "D"),
    (KeyCode::KeyE, "E"),
    (KeyCode::KeyF, "F"),
    (KeyCode::KeyG, "G"),
    (KeyCode::KeyH, "H"),
    (KeyCode::KeyI, "I"),
    (KeyCode::KeyJ, "J"),
    (KeyCode::KeyK, "K"),
    (KeyCode::KeyL, "L"),
    (KeyCode::KeyM, "M"),
    (KeyCode::KeyN, "N"),
    (KeyCode::KeyO, "O"),
    (KeyCode::KeyP, "P"),
    (KeyCode::KeyQ, "Q"),
    (KeyCode::KeyR, "R"),
    (KeyCode::KeyS, "S"),
    (KeyCode::KeyT, "T"),
    (KeyCode::KeyU, "U"),
    (KeyCode::KeyV, "V"),
    (KeyCode::KeyW, "W"),
    (KeyCode::KeyX, "X"),
    (KeyCode::KeyY, "Y"),
    (KeyCode::KeyZ, "Z"),
    (KeyCode::Digit0, "0"),
    (KeyCode::Digit1, "1"),
    (KeyCode::Digit2, "2"),
    (KeyCode::Digit3, "3"),
    (KeyCode::Digit4, "4"),
    (KeyCode::Digit5, "5"),
    (KeyCode::Digit6, "6"),
    (KeyCode::Digit7, "7"),
    (KeyCode::Digit8, "8"),
    (KeyCode::Digit9, "9"),
    (KeyCode::F1, "F1"),
    (KeyCode::F2, "F2"),
    (KeyCode::F3, "F3"),
    (KeyCode::F4, "F4"),
    (KeyCode::F5, "F5"),
    (KeyCode::F6, "F6"),
    (KeyCode::F7, "F7"),
    (KeyCode::F8, "F8"),
    (KeyCode::F9, "F9"),
    (KeyCode::F10, "F10"),
    (KeyCode::F11, "F11"),
    (KeyCode::F12, "F12"),
    (KeyCode::Space, "Space"),
    (KeyCode::Tab, "Tab"),
    (KeyCode::Enter, "Enter"),
    (KeyCode::Backspace, "Backspace"),
    (KeyCode::CapsLock, "CapsLock"),
    (KeyCode::ShiftLeft, "ShiftLeft"),
    (KeyCode::ShiftRight, "ShiftRight"),
    (KeyCode::ControlLeft, "ControlLeft"),
    (KeyCode::ControlRight, "ControlRight"),
    (KeyCode::AltLeft, "AltLeft"),
    (KeyCode::AltRight, "AltRight"),
    (KeyCode::ArrowUp, "ArrowUp"),
    (KeyCode::ArrowDown, "ArrowDown"),
    (KeyCode::ArrowLeft, "ArrowLeft"),
    (KeyCode::ArrowRight, "ArrowRight"),
    (KeyCode::Backquote, "Backquote"),
    (KeyCode::Minus, "Minus"),
    (KeyCode::Equal, "Equal"),
    (KeyCode::BracketLeft, "BracketLeft"),
    (KeyCode::BracketRight, "BracketRight"),
    (KeyCode::Semicolon, "Semicolon"),
    (KeyCode::Quote, "Quote"),
    (KeyCode::Comma, "Comma"),
    (KeyCode::Period, "Period"),
    (KeyCode::Slash, "Slash"),
    (KeyCode::Backslash, "Backslash"),
];

/// Parses a key name (case-insensitive): `W`, `KeyW`, `Space`, `F5`, `Digit1`, `ShiftLeft`.
#[must_use]
pub fn parse_key(name: &str) -> Option<KeyCode> {
    let lower = name.to_ascii_lowercase();
    let bare = lower
        .strip_prefix("key")
        .filter(|r| r.len() == 1)
        .or_else(|| lower.strip_prefix("digit"))
        .unwrap_or(&lower);
    KEYS.iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(bare))
        .map(|&(k, _)| k)
}

/// The canonical name of a key, as written to `settings.toml`.
#[must_use]
pub fn key_name(key: KeyCode) -> String {
    KEYS.iter()
        .find(|(k, _)| *k == key)
        .map_or_else(|| format!("{key:?}"), |(_, n)| (*n).to_owned())
}

/// The current binding of every action.
#[derive(bevy::prelude::Resource, Debug, Clone, PartialEq)]
pub struct Keymap {
    keys: BTreeMap<Action, KeyCode>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            keys: Action::ALL
                .into_iter()
                .map(|a| (a, a.default_key()))
                .collect(),
        }
    }
}

impl Keymap {
    #[must_use]
    pub fn key(&self, action: Action) -> KeyCode {
        self.keys[&action]
    }

    /// Binds `action` to `key`; an action that had `key` takes the old key.
    /// Returns the action that was swapped, if any.
    pub fn bind(&mut self, action: Action, key: KeyCode) -> Option<Action> {
        let old = self.keys.insert(action, key)?;
        let other = self
            .keys
            .iter()
            .find(|&(&a, &k)| a != action && k == key)
            .map(|(&a, _)| a)?;
        self.keys.insert(other, old);
        Some(other)
    }

    /// Bindings as `action name -> key name`, for `settings.toml`.
    #[must_use]
    pub fn to_names(&self) -> BTreeMap<String, String> {
        self.keys
            .iter()
            .map(|(a, &k)| (a.name().to_owned(), key_name(k)))
            .collect()
    }

    /// Applies saved bindings over the defaults; reports unknown entries.
    pub fn from_names(names: &BTreeMap<String, String>) -> (Self, Vec<String>) {
        let mut map = Self::default();
        let mut errors = Vec::new();
        for (action, key) in names {
            match (Action::from_name(action), parse_key(key)) {
                (Some(a), Some(k)) => {
                    map.bind(a, k);
                }
                (None, _) => errors.push(format!("unknown action `{action}`")),
                (_, None) => errors.push(format!("unknown key `{key}` for `{action}`")),
            }
        }
        (map, errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_parse_loosely_and_print_canonically() {
        assert_eq!(parse_key("w"), Some(KeyCode::KeyW));
        assert_eq!(parse_key("KeyW"), Some(KeyCode::KeyW));
        assert_eq!(parse_key("space"), Some(KeyCode::Space));
        assert_eq!(parse_key("F12"), Some(KeyCode::F12));
        assert_eq!(parse_key("digit1"), Some(KeyCode::Digit1));
        assert_eq!(parse_key("1"), Some(KeyCode::Digit1));
        assert_eq!(parse_key("shiftleft"), Some(KeyCode::ShiftLeft));
        assert_eq!(parse_key("tab"), Some(KeyCode::Tab));
        assert_eq!(parse_key("banana"), None);
        assert_eq!(key_name(KeyCode::KeyW), "W");
        assert_eq!(key_name(KeyCode::F5), "F5");
        assert_eq!(key_name(KeyCode::Digit3), "3");
        for a in Action::ALL {
            let k = Keymap::default().key(a);
            assert_eq!(parse_key(&key_name(k)), Some(k), "{a:?} round trip");
        }
    }

    #[test]
    fn moves_have_their_keys() {
        let map = Keymap::default();
        assert_eq!(Action::from_name("dodge"), Some(Action::Dodge));
        assert_eq!(map.key(Action::Dodge), KeyCode::AltLeft);
        assert_eq!(map.key(Action::Melee), KeyCode::KeyF);
        assert_eq!(map.key(Action::Reload), KeyCode::KeyR);
    }

    #[test]
    fn defaults_have_no_conflicts() {
        let map = Keymap::default();
        let keys: std::collections::HashSet<_> = Action::ALL.iter().map(|&a| map.key(a)).collect();
        assert_eq!(keys.len(), Action::ALL.len());
    }

    #[test]
    fn binding_a_used_key_swaps() {
        let mut map = Keymap::default();
        assert_eq!(map.bind(Action::Jump, KeyCode::KeyE), Some(Action::Talk));
        assert_eq!(map.key(Action::Jump), KeyCode::KeyE);
        assert_eq!(map.key(Action::Talk), KeyCode::Space);
        assert_eq!(map.bind(Action::Forward, KeyCode::KeyZ), None);
        assert_eq!(map.key(Action::Forward), KeyCode::KeyZ);
    }

    #[test]
    fn names_round_trip_and_report_junk() {
        let mut map = Keymap::default();
        map.bind(Action::Forward, KeyCode::KeyZ);
        let names = map.to_names();
        assert_eq!(names["forward"], "Z");
        assert_eq!(Keymap::from_names(&names), (map, Vec::new()));
        let mut bad = BTreeMap::new();
        bad.insert("fly".to_owned(), "Q".to_owned());
        bad.insert("jump".to_owned(), "banana".to_owned());
        let (loaded, errors) = Keymap::from_names(&bad);
        assert_eq!(loaded, Keymap::default());
        assert_eq!(errors.len(), 2, "{errors:?}");
    }
}
