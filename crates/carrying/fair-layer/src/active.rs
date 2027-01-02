//! The deliverables a host works on, where whoever started it named some.

use std::collections::BTreeSet;
use std::fmt;

use fair_base::Word as _;
use fair_lang::{Deliverable, Design, PartKind};
use serde::{Deserialize, Serialize};

/// The deliverables a host works on: at least one word, each a kind of deliverable, the folder whose `via` line declares one, or the path of its named value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
pub struct Active(BTreeSet<String>);

/// A list of no deliverable, which chooses nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoneNamed;

impl fmt::Display for NoneNamed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the list of deliverables is empty; leave it out to work on all")
    }
}

/// A word that names no deliverable of a design, with what the design declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unnamed {
    /// The word.
    pub word: String,
    /// The kinds of its deliverables.
    pub kinds: Vec<String>,
    /// Its deliverables, each as a word names it alone.
    pub deliverables: Vec<String>,
    /// Whether the word names a deliverable whose line has no row in the ids table yet, which the design leaves out.
    pub lacks_row: bool,
}

impl TryFrom<Vec<String>> for Active {
    type Error = NoneNamed;

    fn try_from(words: Vec<String>) -> Result<Active, NoneNamed> {
        if words.is_empty() {
            return Err(NoneNamed);
        }
        Ok(Active(words.into_iter().collect()))
    }
}

impl From<Active> for Vec<String> {
    fn from(active: Active) -> Vec<String> {
        active.0.into_iter().collect()
    }
}

/// Its words, parted by commas.
impl fmt::Display for Active {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, word) in self.0.iter().enumerate() {
            if at > 0 {
                f.write_str(", ")?;
            }
            f.write_str(word)?;
        }
        Ok(())
    }
}

impl Active {
    /// Its words, in order.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    /// What a host with the choice `active` works on, as a person reads it.
    #[must_use]
    pub fn said(active: Option<&Active>) -> String {
        active.map_or_else(|| "every deliverable".to_owned(), Active::to_string)
    }

    /// Whether some word names `deliverable` of `design`, by its kind or by its own name.
    pub(crate) fn holds(&self, design: &Design, deliverable: &Deliverable) -> bool {
        self.0.contains(&deliverable.kind.word().to_string())
            || own_name(design, deliverable).is_some_and(|name| self.0.contains(&name))
    }

    /// The first word that names no deliverable of `design`, by its kind or by its own name; none where a file of the design does not read, which may hold what a word names.
    #[must_use]
    pub fn unnamed(&self, design: &Design) -> Option<Unnamed> {
        if !design.unread().is_empty() {
            return None;
        }
        let named = Named::of(design);
        let word = (self.0.iter()).find(|word| !named.holds(word))?;
        let keyed = design.keyed_whole(None).ok().flatten();
        Some(Unnamed {
            word: word.clone(),
            lacks_row: keyed.is_some_and(|keyed| Named::of(&keyed).holds(word)),
            kinds: named.kinds.into_iter().collect(),
            deliverables: named.deliverables.into_iter().collect(),
        })
    }
}

/// What a word can name in a design: the kinds of its deliverables, and each that a word names alone.
struct Named {
    kinds: BTreeSet<String>,
    deliverables: BTreeSet<String>,
}

impl Named {
    fn of(design: &Design) -> Named {
        let all = design.deliverables();
        Named {
            kinds: (all.iter())
                .map(|deliverable| deliverable.kind.word().to_string())
                .collect(),
            deliverables: (all.iter())
                .filter_map(|deliverable| own_name(design, deliverable))
                .collect(),
        }
    }

    fn holds(&self, word: &String) -> bool {
        self.kinds.contains(word) || self.deliverables.contains(word)
    }
}

/// The word that names `deliverable` alone: the folder whose `via` line declares it, else the path of its named value. The top folder has no word, so its `via` line is named by its kind.
fn own_name(design: &Design, deliverable: &Deliverable) -> Option<String> {
    let node = design.node(deliverable.key)?;
    if node.kind == PartKind::Via {
        let folder = deliverable.folder.word().to_string();
        return (!folder.is_empty()).then_some(folder);
    }
    node.label.path().map(ToString::to_string)
}
