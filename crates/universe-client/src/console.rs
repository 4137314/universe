//! Power-user settings console with vim keys.
//!
//! Pure state machine: keys in, [`Action`]s out. The Bevy side only renders
//! [`Console`] and applies actions, so every binding is unit-tested here.
//!
//! Normal mode: `j`/`k` move (with counts, `5j`), `gg`/`G` top/bottom,
//! `h`/`l` decrease/increase, `Enter`/`Space` toggle, `/` search, `n`/`N`
//! next/previous match, `:` command line, `ZZ` save and close, `q`/`Esc` close.
//! Commands: `:w`, `:q`, `:wq`, `:x`, `:e!` (defaults), `:<n>` (go to line),
//! `:set key=value`, `:set key`, `:set nokey`, `:set key!`.

/// A setting's value and how it can change.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Choice {
        index: usize,
        options: &'static [&'static str],
    },
    Number {
        value: f32,
        min: f32,
        max: f32,
        step: f32,
    },
}

impl Value {
    /// Human-readable value, as shown in the console.
    #[must_use]
    pub fn show(&self) -> String {
        match self {
            Value::Bool(b) => if *b { "on" } else { "off" }.to_owned(),
            Value::Choice { index, options } => options[*index].to_owned(),
            Value::Number { value, step, .. } if *step >= 1.0 => format!("{value:.0}"),
            Value::Number { value, .. } => format!("{value:.2}"),
        }
    }
}

/// One line of the console.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: &'static str,
    pub help: &'static str,
    pub value: Value,
}

/// Input mode, as in vim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Command(String),
    Search(String),
}

/// A key press, already decoded from the platform's keyboard event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Esc,
    Backspace,
    Up,
    Down,
    Left,
    Right,
}

/// What the game must do after a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The named setting changed; apply it live.
    Changed(&'static str),
    Save,
    Close,
    /// `:map <action> <key>`: rebind a control (validated by the game).
    Map(String, String),
}

/// The console state.
#[derive(Debug, Clone, PartialEq)]
pub struct Console {
    pub entries: Vec<Entry>,
    defaults: Vec<Entry>,
    pub cursor: usize,
    pub mode: Mode,
    /// Status line text (errors use vim's `E` codes).
    pub message: String,
    count: Option<usize>,
    pending_g: bool,
    pending_z: bool,
    search: String,
}

impl Console {
    #[must_use]
    pub fn new(entries: Vec<Entry>) -> Self {
        Self {
            defaults: entries.clone(),
            entries,
            cursor: 0,
            mode: Mode::Normal,
            message: String::new(),
            count: None,
            pending_g: false,
            pending_z: false,
            search: String::new(),
        }
    }

    /// Value of a setting by key.
    #[cfg(test)]
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|e| e.key == key).map(|e| &e.value)
    }

    /// Handles one key press.
    pub fn key(&mut self, key: Key) -> Vec<Action> {
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Normal => self.normal(key),
            Mode::Command(line) => self.line(key, line, true),
            Mode::Search(line) => self.line(key, line, false),
        }
    }

    fn take_count(&mut self) -> usize {
        self.count.take().unwrap_or(1)
    }

    fn move_by(&mut self, delta: isize) {
        let last = self.entries.len().saturating_sub(1) as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, last) as usize;
    }

    fn normal(&mut self, key: Key) -> Vec<Action> {
        let (g, z) = (
            std::mem::take(&mut self.pending_g),
            std::mem::take(&mut self.pending_z),
        );
        if let Key::Char(c @ '0'..='9') = key
            && (c != '0' || self.count.is_some())
        {
            let digit = c as usize - '0' as usize;
            self.count = Some(
                self.count
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(digit),
            );
            return Vec::new();
        }
        self.message.clear();
        match key {
            Key::Char('j') | Key::Down => {
                let n = self.take_count() as isize;
                self.move_by(n);
            }
            Key::Char('k') | Key::Up => {
                let n = self.take_count() as isize;
                self.move_by(-n);
            }
            Key::Char('g') if g => {
                self.count = None;
                self.cursor = 0;
            }
            Key::Char('g') => self.pending_g = true,
            Key::Char('G') => {
                let last = self.entries.len().saturating_sub(1);
                self.cursor = self
                    .count
                    .take()
                    .map_or(last, |n| n.saturating_sub(1).min(last));
            }
            Key::Char('l') | Key::Right => {
                let n = self.take_count();
                return self.adjust(n as i32);
            }
            Key::Char('h') | Key::Left => {
                let n = self.take_count();
                return self.adjust(-(n as i32));
            }
            Key::Enter | Key::Char(' ') => {
                self.count = None;
                return self.toggle();
            }
            Key::Char('/') => self.mode = Mode::Search(String::new()),
            Key::Char(':') => self.mode = Mode::Command(String::new()),
            Key::Char('n') => self.find_next(1),
            Key::Char('N') => self.find_next(-1),
            Key::Char('Z') if z => return vec![Action::Save, Action::Close],
            Key::Char('Z') => self.pending_z = true,
            Key::Char('q') | Key::Esc => return vec![Action::Close],
            _ => self.count = None,
        }
        Vec::new()
    }

    /// Steps the current entry: numbers by `steps * step`, choices cyclically.
    fn adjust(&mut self, steps: i32) -> Vec<Action> {
        let Some(e) = self.entries.get_mut(self.cursor) else {
            return Vec::new();
        };
        match &mut e.value {
            Value::Number {
                value,
                min,
                max,
                step,
            } => *value = (*value + *step * steps as f32).clamp(*min, *max),
            Value::Choice { index, options } => {
                *index = (*index as i32 + steps).rem_euclid(options.len() as i32) as usize;
            }
            Value::Bool(b) => *b = steps > 0,
        }
        vec![Action::Changed(e.key)]
    }

    fn toggle(&mut self) -> Vec<Action> {
        match self.entries.get_mut(self.cursor) {
            Some(Entry {
                key,
                value: Value::Bool(b),
                ..
            }) => {
                *b = !*b;
                vec![Action::Changed(key)]
            }
            Some(_) => self.adjust(1),
            None => Vec::new(),
        }
    }

    fn find_next(&mut self, direction: isize) {
        if self.search.is_empty() {
            self.message = "E35: No previous regular expression".into();
            return;
        }
        let n = self.entries.len() as isize;
        let found = (1..=n)
            .map(|i| (self.cursor as isize + direction * i).rem_euclid(n) as usize)
            .find(|&i| self.entries[i].key.contains(self.search.as_str()));
        match found {
            Some(i) => self.cursor = i,
            None => self.message = format!("E486: Pattern not found: {}", self.search),
        }
    }

    /// Command-line or search-line editing.
    fn line(&mut self, key: Key, mut line: String, command: bool) -> Vec<Action> {
        match key {
            Key::Esc => Vec::new(),
            Key::Backspace if line.is_empty() => Vec::new(),
            Key::Backspace => {
                line.pop();
                self.mode = if command {
                    Mode::Command(line)
                } else {
                    Mode::Search(line)
                };
                Vec::new()
            }
            Key::Enter if command => self.run(line.trim()),
            Key::Enter => {
                self.search = line;
                // Search from the line above so a match on the cursor counts.
                self.cursor = (self.cursor + self.entries.len() - 1) % self.entries.len().max(1);
                self.find_next(1);
                Vec::new()
            }
            Key::Char(c) => {
                line.push(c);
                self.mode = if command {
                    Mode::Command(line)
                } else {
                    Mode::Search(line)
                };
                Vec::new()
            }
            _ => {
                self.mode = if command {
                    Mode::Command(line)
                } else {
                    Mode::Search(line)
                };
                Vec::new()
            }
        }
    }

    fn run(&mut self, command: &str) -> Vec<Action> {
        match command {
            "" => Vec::new(),
            "w" => vec![Action::Save],
            "q" | "q!" => vec![Action::Close],
            "wq" | "x" => vec![Action::Save, Action::Close],
            "e!" => {
                let changed = self
                    .entries
                    .iter()
                    .zip(&self.defaults)
                    .filter(|(e, d)| e.value != d.value)
                    .map(|(e, _)| Action::Changed(e.key))
                    .collect();
                self.entries.clone_from(&self.defaults);
                changed
            }
            _ => {
                if let Ok(line) = command.parse::<usize>() {
                    self.cursor = line
                        .saturating_sub(1)
                        .min(self.entries.len().saturating_sub(1));
                    return Vec::new();
                }
                if let Some(arg) = command.strip_prefix("map ") {
                    let mut words = arg.split_whitespace();
                    if let (Some(action), Some(key), None) =
                        (words.next(), words.next(), words.next())
                    {
                        return vec![Action::Map(action.to_owned(), key.to_owned())];
                    }
                    self.message =
                        format!("E474: Invalid argument: map {arg} (usage :map <action> <key>)");
                    return Vec::new();
                }
                if let Some(arg) = command.strip_prefix("set ").or(command.strip_prefix("se ")) {
                    return self.set(arg.trim());
                }
                self.message = format!("E492: Not an editor command: {command}");
                Vec::new()
            }
        }
    }

    fn set(&mut self, arg: &str) -> Vec<Action> {
        let (name, assign) = match arg.split_once('=') {
            Some((n, v)) => (n.trim(), Some(v.trim())),
            None => (arg, None),
        };
        let (name, flag) = if let Some(n) = name.strip_suffix('!') {
            (n, Some(None))
        } else if assign.is_none()
            && let Some(n) = name.strip_prefix("no")
            && self.entries.iter().any(|e| e.key == n)
        {
            (n, Some(Some(false)))
        } else {
            (name, None)
        };
        let Some(i) = self.entries.iter().position(|e| e.key == name) else {
            self.message = format!("E518: Unknown option: {name}");
            return Vec::new();
        };
        let entry = &mut self.entries[i];
        let ok = match (&mut entry.value, assign, flag) {
            (Value::Bool(b), None, Some(None)) => {
                *b = !*b;
                true
            }
            (Value::Bool(b), None, Some(Some(v))) => {
                *b = v;
                true
            }
            (Value::Bool(b), None, None) => {
                *b = true;
                true
            }
            (Value::Bool(b), Some(v), None) => match v {
                "on" | "true" | "1" => {
                    *b = true;
                    true
                }
                "off" | "false" | "0" => {
                    *b = false;
                    true
                }
                _ => {
                    self.message = format!("E474: Invalid argument: {arg}");
                    return Vec::new();
                }
            },
            (
                Value::Number {
                    value, min, max, ..
                },
                Some(v),
                None,
            ) => {
                let Ok(n) = v.parse::<f32>() else {
                    self.message = format!("E521: Number required after =: {arg}");
                    return Vec::new();
                };
                *value = n.clamp(*min, *max);
                true
            }
            (Value::Choice { index, options }, Some(v), None) => {
                if let Some(p) = options.iter().position(|o| o.eq_ignore_ascii_case(v)) {
                    *index = p;
                    true
                } else {
                    self.message = format!("E474: Invalid argument: {arg}");
                    return Vec::new();
                }
            }
            _ => false,
        };
        if ok {
            self.cursor = i;
            vec![Action::Changed(entry.key)]
        } else {
            self.message = format!("E474: Invalid argument: {arg}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUALITY: &[&str] = &["low", "medium", "high", "ultra"];

    fn console() -> Console {
        Console::new(vec![
            Entry {
                key: "quality",
                help: "render preset",
                value: Value::Choice {
                    index: 1,
                    options: QUALITY,
                },
            },
            Entry {
                key: "fov",
                help: "field of view",
                value: Value::Number {
                    value: 70.0,
                    min: 50.0,
                    max: 110.0,
                    step: 5.0,
                },
            },
            Entry {
                key: "vsync",
                help: "vertical sync",
                value: Value::Bool(true),
            },
            Entry {
                key: "perf",
                help: "perf overlay",
                value: Value::Bool(false),
            },
            Entry {
                key: "fullscreen",
                help: "fullscreen",
                value: Value::Bool(false),
            },
        ])
    }

    fn typed(c: &mut Console, s: &str) -> Vec<Action> {
        s.chars().flat_map(|ch| c.key(Key::Char(ch))).collect()
    }

    fn command(c: &mut Console, s: &str) -> Vec<Action> {
        let mut out = typed(c, &format!(":{s}"));
        out.extend(c.key(Key::Enter));
        out
    }

    #[test]
    fn j_k_move_and_clamp() {
        let mut c = console();
        typed(&mut c, "jj");
        assert_eq!(c.cursor, 2);
        typed(&mut c, "kkkk");
        assert_eq!(c.cursor, 0);
        c.key(Key::Down);
        assert_eq!(c.cursor, 1);
    }

    #[test]
    fn counts_multiply_motions() {
        let mut c = console();
        typed(&mut c, "3j");
        assert_eq!(c.cursor, 3);
        typed(&mut c, "10j");
        assert_eq!(c.cursor, 4, "clamped to the last line");
    }

    #[test]
    fn gg_and_g_jump() {
        let mut c = console();
        typed(&mut c, "G");
        assert_eq!(c.cursor, 4);
        typed(&mut c, "gg");
        assert_eq!(c.cursor, 0);
        typed(&mut c, "2G");
        assert_eq!(c.cursor, 1, "count G is a line number");
    }

    #[test]
    fn h_l_step_numbers_and_cycle_choices() {
        let mut c = console();
        assert_eq!(typed(&mut c, "l"), vec![Action::Changed("quality")]);
        assert_eq!(c.get("quality").unwrap().show(), "high");
        typed(&mut c, "jll");
        assert_eq!(c.get("fov").unwrap().show(), "80");
        typed(&mut c, "20l");
        assert_eq!(c.get("fov").unwrap().show(), "110", "clamped");
        typed(&mut c, "h");
        assert_eq!(c.get("fov").unwrap().show(), "105");
    }

    #[test]
    fn enter_toggles_booleans() {
        let mut c = console();
        typed(&mut c, "3j");
        assert_eq!(c.key(Key::Enter), vec![Action::Changed("perf")]);
        assert_eq!(c.get("perf"), Some(&Value::Bool(true)));
        typed(&mut c, " ");
        assert_eq!(c.get("perf"), Some(&Value::Bool(false)));
    }

    #[test]
    fn search_jumps_and_n_repeats() {
        let mut c = console();
        typed(&mut c, "/f");
        assert_eq!(c.mode, Mode::Search("f".into()));
        c.key(Key::Enter);
        assert_eq!((c.cursor, &c.mode), (1, &Mode::Normal), "fov");
        typed(&mut c, "n");
        assert_eq!(c.cursor, 3, "perf contains an f too");
        typed(&mut c, "n");
        assert_eq!(c.cursor, 4, "fullscreen");
        typed(&mut c, "n");
        assert_eq!(c.cursor, 1, "wraps around");
        typed(&mut c, "N");
        assert_eq!(c.cursor, 4, "backwards wraps too");
        typed(&mut c, "/zzz");
        c.key(Key::Enter);
        assert!(c.message.starts_with("E486"), "{}", c.message);
    }

    #[test]
    fn set_commands() {
        let mut c = console();
        assert_eq!(command(&mut c, "set fov=90"), vec![Action::Changed("fov")]);
        assert_eq!(c.get("fov").unwrap().show(), "90");
        command(&mut c, "set quality=ultra");
        assert_eq!(c.get("quality").unwrap().show(), "ultra");
        command(&mut c, "set novsync");
        assert_eq!(c.get("vsync"), Some(&Value::Bool(false)));
        command(&mut c, "set vsync!");
        assert_eq!(c.get("vsync"), Some(&Value::Bool(true)));
        command(&mut c, "set perf");
        assert_eq!(c.get("perf"), Some(&Value::Bool(true)));
        assert_eq!(c.mode, Mode::Normal);
    }

    #[test]
    fn bad_commands_report_vim_errors() {
        let mut c = console();
        assert!(command(&mut c, "frobnicate").is_empty());
        assert!(c.message.starts_with("E492"), "{}", c.message);
        command(&mut c, "set warp=9");
        assert!(c.message.starts_with("E518"), "{}", c.message);
        command(&mut c, "set fov=wide");
        assert!(c.message.starts_with("E521"), "{}", c.message);
        command(&mut c, "set quality=potato");
        assert!(c.message.starts_with("E474"), "{}", c.message);
    }

    #[test]
    fn write_quit_and_zz() {
        let mut c = console();
        assert_eq!(command(&mut c, "w"), vec![Action::Save]);
        assert_eq!(command(&mut c, "q"), vec![Action::Close]);
        assert_eq!(command(&mut c, "wq"), vec![Action::Save, Action::Close]);
        assert_eq!(command(&mut c, "x"), vec![Action::Save, Action::Close]);
        assert_eq!(typed(&mut c, "ZZ"), vec![Action::Save, Action::Close]);
        assert_eq!(c.key(Key::Esc), vec![Action::Close]);
    }

    #[test]
    fn colon_number_and_reset() {
        let mut c = console();
        command(&mut c, "3");
        assert_eq!(c.cursor, 2);
        command(&mut c, "set fov=100");
        let changed = command(&mut c, "e!");
        assert!(changed.contains(&Action::Changed("fov")));
        assert_eq!(c.get("fov").unwrap().show(), "70");
    }

    #[test]
    fn map_requests_a_rebinding() {
        let mut c = console();
        assert_eq!(
            command(&mut c, "map jump E"),
            vec![Action::Map("jump".into(), "E".into())]
        );
        assert!(command(&mut c, "map jump").is_empty());
        assert!(c.message.starts_with("E474"), "{}", c.message);
    }

    #[test]
    fn command_line_editing() {
        let mut c = console();
        typed(&mut c, ":set fox");
        c.key(Key::Backspace);
        typed(&mut c, "v=60");
        c.key(Key::Enter);
        assert_eq!(c.get("fov").unwrap().show(), "60");
        typed(&mut c, ":wq");
        assert!(c.key(Key::Esc).is_empty(), "Esc cancels the command line");
        assert_eq!(c.mode, Mode::Normal);
        typed(&mut c, ":");
        c.key(Key::Backspace);
        assert_eq!(c.mode, Mode::Normal, "backspace on empty line leaves it");
    }
}
