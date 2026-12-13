//! A horizontal row plus an optional column through one of its computers.
//! Positions refer to identities, not labels or transient connection order.
use crate::config::{Id, Peer, Settings};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stack {
    pub hub: Id,
    pub above: Option<Id>,
    pub below: Option<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Above,
    Below,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell(pub i8, pub i8);

impl Stack {
    fn level(self, id: Id) -> i8 {
        if self.above == Some(id) {
            -1
        } else if self.below == Some(id) {
            1
        } else {
            0
        }
    }
    fn swap(&mut self, a: Id, b: Id) {
        let switch = |id: &mut Id| {
            if *id == a {
                *id = b
            } else if *id == b {
                *id = a
            }
        };
        switch(&mut self.hub);
        if let Some(id) = &mut self.above {
            switch(id)
        }
        if let Some(id) = &mut self.below {
            switch(id)
        }
    }
}
// A drag can preview the same operation as a drop without cloning any
// credentials, mutating preferences or changing the live route.
#[derive(Clone)]
pub struct Arrangement {
    pub row: Vec<Peer>,
    pub stack: Option<Stack>,
}

impl Settings {
    pub fn add_peer(&mut self, p: Peer) {
        let id = p.id;
        self.row.push(p);
        if self.row.len() >= 4 {
            if self.stack.is_none_or(|s| s.above.is_none()) {
                self.position(id, Position::Above);
            } else if self.stack.is_some_and(|s| s.below.is_none()) {
                self.position(id, Position::Below);
            }
        }
    }

    pub fn arrangement(&self) -> Arrangement {
        Arrangement {
            row: self.row.clone(),
            stack: self.stack,
        }
    }
    pub fn cells(&self) -> Vec<Cell> {
        cells(&self.row, self.stack)
    }
    fn change_layout<T>(&mut self, edit: impl FnOnce(&mut Arrangement) -> T) -> T {
        let mut layout = Arrangement {
            row: std::mem::take(&mut self.row),
            stack: self.stack,
        };
        let result = edit(&mut layout);
        self.row = layout.row;
        self.stack = layout.stack;
        result
    }
    pub fn normalize_layout(&mut self) {
        self.change_layout(Arrangement::normalize_layout)
    }
    pub fn position(&mut self, id: Id, pos: Position) -> bool {
        self.change_layout(|a| a.position(id, pos))
    }
    pub fn place(&mut self, from: usize, to: usize) {
        self.change_layout(|a| a.place(from, to))
    }
}

fn cells(row: &[Peer], stack: Option<Stack>) -> Vec<Cell> {
    let mut x = 0;
    let mut hub = 0;
    let mut cells: Vec<_> = row
        .iter()
        .map(|p| {
            let y = stack.map_or(0, |s| s.level(p.id));
            let c = Cell(x, y);
            if stack.is_some_and(|s| s.hub == p.id) {
                hub = x
            }
            if y == 0 {
                x += 1
            }
            c
        })
        .collect();
    for c in &mut cells {
        if c.1 != 0 {
            c.0 = hub
        }
    }
    cells
}

impl Arrangement {
    pub fn cells(&self) -> Vec<Cell> {
        cells(&self.row, self.stack)
    }

    pub fn normalize_layout(&mut self) {
        let Some(mut s) = self.stack else { return };
        let exists = |id| self.row.iter().any(|p| p.id == id);
        s.above = s.above.filter(|&id| id != s.hub && exists(id));
        s.below = s
            .below
            .filter(|&id| id != s.hub && Some(id) != s.above && exists(id));
        if !exists(s.hub) {
            if let Some(p) = self.row.iter().find(|p| s.level(p.id) == 0) {
                s.hub = p.id
            } else if let Some(id) = s.below.take().or_else(|| s.above.take()) {
                s.hub = id
            }
        }
        self.stack = (s.above.is_some() || s.below.is_some()).then_some(s);
    }

    pub fn place(&mut self, from: usize, to: usize) {
        if let Some(stack) = &mut self.stack {
            stack.swap(self.row[from].id, self.row[to].id);
            self.row.swap(from, to);
        } else {
            let p = self.row.remove(from);
            self.row.insert(to, p);
        }
    }
    pub fn position(&mut self, id: Id, pos: Position) -> bool {
        let Some(from) = self.row.iter().position(|p| p.id == id) else {
            return false;
        };
        if self.row.len() < 2 {
            return false;
        }
        let current = self.stack;
        if matches!(pos, Position::Left | Position::Right) {
            let Some(s) = current else { return false };
            if s.level(id) == 0 {
                return false;
            }
            let p = self.row.remove(from);
            self.normalize_layout();
            let at = self.row.iter().position(|p| p.id == s.hub).unwrap();
            self.row.insert(at + usize::from(pos == Position::Right), p);
            return true;
        }
        let above = pos == Position::Above;
        if let Some(other) = current.and_then(|s| if above { s.above } else { s.below }) {
            if other == id {
                return false;
            }
            self.place(from, self.row.iter().position(|p| p.id == other).unwrap());
            return true;
        }
        let horizontal: Vec<_> = self
            .row
            .iter()
            .filter(|p| p.id != id && current.is_none_or(|s| s.level(p.id) == 0))
            .map(|p| p.id)
            .collect();
        let mut s = current.unwrap_or_else(|| Stack {
            hub: if self.row.len() == 3 && self.row[1].id != id {
                self.row[1].id
            } else {
                horizontal[horizontal.len() / 2]
            },
            above: None,
            below: None,
        });
        if s.hub == id {
            if let Some(peer) = horizontal.get(horizontal.len() / 2) {
                s.hub = *peer
            } else if let Some(peer) = s.above.take().or_else(|| s.below.take()) {
                s.hub = peer
            } else {
                return false;
            }
        }
        if s.above == Some(id) {
            s.above = None
        }
        if s.below == Some(id) {
            s.below = None
        }
        if above {
            s.above = Some(id)
        } else {
            s.below = Some(id)
        }
        self.stack = Some(s);
        true
    }
}
