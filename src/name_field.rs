//! Editing the short display name in an open Settings panel.
use crate::config::{name_char, NAME_LIMIT};

#[derive(Default, Clone)]
pub struct NameField {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
}

pub enum Edit<'a> {
    All,
    Start,
    End,
    Left,
    Right,
    Backspace,
    Delete,
    Type(&'a str),
}

impl NameField {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            caret: text.len(),
            anchor: 0,
        }
    }
    pub fn position(&mut self, at: usize, extend: bool) {
        self.caret = at;
        if !extend {
            self.anchor = at;
        }
    }
    pub fn edit(&mut self, key: Edit<'_>, shift: bool) {
        use Edit::*;
        let prev = self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(pos, _)| pos);
        let next = self.caret
            + self.text[self.caret..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        let mut lo = self.caret.min(self.anchor);
        let mut hi = self.caret.max(self.anchor);
        let mut added = String::new();
        match key {
            All => {
                self.anchor = 0;
                self.caret = self.text.len();
                return;
            }
            Start => return self.position(0, shift),
            End => return self.position(self.text.len(), shift),
            Left => return self.position(if lo != hi && !shift { lo } else { prev }, shift),
            Right => return self.position(if lo != hi && !shift { hi } else { next }, shift),
            Backspace if lo == hi => lo = prev,
            Delete if lo == hi => hi = next,
            Backspace | Delete => (),
            Type(s) => {
                let used = self.text[..lo].chars().count() + self.text[hi..].chars().count();
                added = s
                    .chars()
                    .filter(|c| name_char(*c))
                    .take(NAME_LIMIT.saturating_sub(used))
                    .collect();
                if added.is_empty() {
                    return;
                }
            }
        }
        self.text.replace_range(lo..hi, &added);
        self.position(lo + added.len(), false);
    }
}

#[test]
fn selection_uses_whole_characters_and_limits_the_final_name() {
    use Edit::*;
    let mut f = NameField::new("PC");
    f.edit(Type("Željko Šarić"), false);
    f.edit(Left, true);
    f.edit(Type("č"), false);
    assert_eq!(f.text, "Željko Šarič");
    f.edit(Backspace, false);
    f.edit(Start, false);
    f.edit(Delete, false);
    assert_eq!(f.text, "eljko Šari");
    f.edit(All, false);
    f.edit(Type("\n\t"), false);
    assert_eq!(f.text, "eljko Šari");
    f.edit(Type(&"Ć".repeat(50)), false);
    f.edit(Right, false);
    assert_eq!(f.text.chars().count(), NAME_LIMIT);
}
