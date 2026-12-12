#[derive(Copy, Clone)]
pub enum ClipboardKind {
    Tags,
    Species,
}

#[derive(Clone, Debug)]
pub enum ClipboardValue {
    Tags(String),
    Species(String),
    Generic(String),
}

#[derive(Default)]
pub struct Clipboard {
    tags: Vec<String>,
    species: Vec<String>,
}

impl Clipboard {
    pub fn copy(&mut self, kind: ClipboardKind, val: String) {
        if let Some(last) = self.get(kind).last() {
            if *last == val {
                return;
            }
        }

        self.get_mut(kind).push(val);
    }

    pub fn available(&self, kind: ClipboardKind) -> bool {
        self.get(kind).last().is_some()
    }

    pub fn get(&self, kind: ClipboardKind) -> &Vec<String> {
        match kind {
            ClipboardKind::Tags => &self.tags,
            ClipboardKind::Species => &self.species,
        }
    }

    pub fn get_mut(&mut self, kind: ClipboardKind) -> &mut Vec<String> {
        match kind {
            ClipboardKind::Tags => &mut self.tags,
            ClipboardKind::Species => &mut self.species,
        }
    }
}

impl ClipboardValue {
    pub fn tags(s: String) -> Self {
        Self::Tags(s)
    }

    pub fn species(s: String) -> Self {
        Self::Species(s)
    }

    pub fn generic(s: String) -> Self {
        Self::Generic(s)
    }
}

impl From<String> for ClipboardValue {
    fn from(s: String) -> Self {
        Self::Generic(s)
    }
}
