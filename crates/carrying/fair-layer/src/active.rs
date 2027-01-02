//! The deliverables a host works on, where whoever started it named some.

use std::collections::BTreeSet;
use std::fmt;

use fair_base::Word as _;
use fair_lang::{Deliverable, Design, Kinds, PartKind};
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

/// A word that names no kind and no deliverable, with those there are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unnamed {
    /// The word.
    pub word: String,
    /// The kinds there are.
    pub kinds: Vec<String>,
    /// The deliverables the design declares, each as a word names it.
    pub deliverables: Vec<String>,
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

    /// Whether every word is a kind of `kinds`, which no design has to be read for.
    #[must_use]
    pub fn kinds_alone(&self, kinds: &Kinds) -> bool {
        (self.0.iter()).all(|word| {
            kinds
                .iter()
                .any(|kind| kind.name().word().to_string() == *word)
        })
    }

    /// The first word that names no kind of `kinds` and no deliverable of `design`; none where a file of the design does not read, which may hold what a word names.
    #[must_use]
    pub fn unnamed(&self, kinds: &Kinds, design: &Design) -> Option<Unnamed> {
        if !design.unread().is_empty() {
            return None;
        }
        let kinds: Vec<String> = (kinds.iter())
            .map(|kind| kind.name().word().to_string())
            .collect();
        let deliverables: BTreeSet<String> = (design.deliverables().iter())
            .filter_map(|deliverable| own_name(design, deliverable))
            .collect();
        let word =
            (self.0.iter()).find(|word| !kinds.contains(word) && !deliverables.contains(*word))?;
        Some(Unnamed {
            word: word.clone(),
            kinds,
            deliverables: deliverables.into_iter().collect(),
        })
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
