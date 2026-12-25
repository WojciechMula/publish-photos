use crate::application::Message;
use egui::Event;
use egui::InputState;
use egui::Key;
use egui::KeyboardShortcut;
use egui::Modifiers;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct Binding {
    pub modifiers: Modifiers,
    pub message: Message,
    /// Shown in the keyboard shortcuts help.
    pub description: &'static str,
}

#[derive(Default, Clone, Debug)]
pub struct KeyboardMapping {
    map: HashMap<Key, Vec<Binding>>,
    /// Ctrl shortcuts which text widgets handle on their own.
    left_to_text: HashSet<Key>,
}

impl KeyboardMapping {
    pub fn key(mut self, key: Key, msg: Message, description: &'static str) -> Self {
        self.add(key, Modifiers::NONE, msg, description);
        self
    }

    pub fn ctrl(mut self, key: Key, msg: Message, description: &'static str) -> Self {
        self.add(
            key,
            Modifiers::COMMAND.plus(Modifiers::CTRL),
            msg,
            description,
        );
        self
    }

    /// Ctrl shortcut which is inactive while a text widget has focus.
    pub fn ctrl_unless_typing(mut self, key: Key, msg: Message, description: &'static str) -> Self {
        self.left_to_text.insert(key);
        self.ctrl(key, msg, description)
    }

    pub fn shortcut(
        mut self,
        shortcut: KeyboardShortcut,
        msg: Message,
        description: &'static str,
    ) -> Self {
        self.add(shortcut.logical_key, shortcut.modifiers, msg, description);
        self
    }

    pub fn add(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        message: Message,
        description: &'static str,
    ) {
        let binding = Binding {
            modifiers,
            message,
            description,
        };

        match self.map.entry(key) {
            Entry::Occupied(mut entry) => {
                entry.get_mut().push(binding);
            }
            Entry::Vacant(entry) => {
                entry.insert(vec![binding]);
            }
        };
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Key, &Vec<Binding>)> {
        self.map.iter()
    }

    pub fn lookup_only_combined(&self, input: &mut InputState) -> Option<Message> {
        let key = key_pressed(input)?;
        if self.left_to_text.contains(&key) {
            return None;
        }

        let list = self.map.get(&key)?;

        for Binding {
            modifiers, message, ..
        } in list
        {
            if !modifiers.is_none() && consume_key(input, *modifiers, key) {
                discard_text_input(input);
                return Some(message.clone());
            }
        }

        None
    }

    pub fn lookup(&self, input: &mut InputState) -> Option<Message> {
        let key = key_pressed(input)?;
        let list = self.map.get(&key)?;

        for Binding {
            modifiers, message, ..
        } in list
        {
            if consume_key(input, *modifiers, key) {
                discard_text_input(input);
                return Some(message.clone());
            }
        }

        None
    }
}

fn consume_key(input: &mut InputState, modifiers: Modifiers, key: Key) -> bool {
    let mut found = false;

    input.events.retain(|event| match event {
        Event::Key {
            key: ev_key,
            modifiers: ev_mod,
            pressed: true,
            ..
        } => {
            if *ev_key == key && ev_mod.matches_exact(modifiers) {
                found = true;
                false
            } else {
                true
            }
        }
        _ => true,
    });

    found
}

fn discard_text_input(input: &mut InputState) {
    input
        .events
        .retain(|event| !matches!(event, Event::Text(_)));
}

fn key_pressed(input: &mut InputState) -> Option<Key> {
    for ev in &input.events {
        if let Event::Key {
            key, pressed: true, ..
        } = ev
        {
            return Some(*key);
        };
    }

    None
}

pub fn format_shortcut(key: &Key, modifiers: &Modifiers) -> String {
    let mut result = String::new();

    if modifiers.command | modifiers.ctrl {
        result += "Ctrl";
    }

    if modifiers.alt {
        if !result.is_empty() {
            result += "-";
        }
        result += "Alt";
    }

    if modifiers.shift {
        if !result.is_empty() {
            result += "-";
        }
        result += "Shift";
    }

    if !result.is_empty() {
        result += "-";
    }
    result += key.name();

    result
}

pub fn from_str(s: &str) -> crate::Result<KeyboardShortcut> {
    if s.is_empty() {
        return db::err!("expected non-empty string");
    }

    if !s.is_ascii() {
        return db::err!("expected only ASCII chars");
    }

    let binding = s.to_ascii_uppercase();
    let mut s = binding.as_str();
    let mut modifiers = Modifiers::NONE;
    loop {
        if let Some(suffix) = s.strip_prefix("CTRL-") {
            modifiers |= Modifiers::CTRL | Modifiers::COMMAND | Modifiers::MAC_CMD;
            s = suffix;
        } else if let Some(suffix) = s.strip_prefix("ALT-") {
            modifiers |= Modifiers::ALT;
            s = suffix;
        } else if let Some(suffix) = s.strip_prefix("SHIFT-") {
            modifiers |= Modifiers::SHIFT;
            s = suffix;
        } else {
            break;
        }
    }

    let Some(key) = Key::from_name(s) else {
        return db::err!("'{s}' is not a valid keystroke");
    };

    Ok(KeyboardShortcut::new(modifiers, key))
}
