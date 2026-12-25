//! How a node names another, and how an effect's line names its
//! parameters and the functions it calls. A local or bare name in scope hides
//! a declaration of its name, so a parameter takes no name that the path of a
//! call from its folder starts with, and a call is named from its written
//! effect and checked against the effect's parameters and bare names.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{FolderPath, Name, NodePath};
use fair_code::ItemKey;

use crate::layout::Home;
use crate::writer::{EffectSlot, WrittenEffect, word};

/// The receiver's name, which a call of an op on it starts with.
static THIS: Name = fair_base::fixed!(Name, "this");

/// How a node of `from` names the node `name` of `folder`: bare in its own
/// folder, else by its folder's path in the design folder.
pub(crate) fn qualified(from: &FolderPath, folder: &FolderPath, name: &Name) -> NodePath {
    todo!()
}

/// The folders a node of `from` names before the node of `folder`.
fn above<'f>(from: &FolderPath, folder: &'f FolderPath) -> &'f [Name] {
    todo!()
}

/// The functions a lift writes a node of, and the names a call from an
/// effect of each of their folders starts with: the first name of each
/// function's path from there.
pub(crate) struct Heads {
    functions: BTreeMap<ItemKey, (FolderPath, Name)>,
    heads: BTreeMap<FolderPath, BTreeSet<Name>>,
}

/// How a function's line writes its `self`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelfParam {
    /// It takes none.
    Absent,
    /// It takes one, which its line does not write.
    Unwritten,
    /// Its line writes it, starting from `this`.
    This,
}

/// How a resolved `Params` holds its `self` parameter.
enum ReceiverParam {
    /// It takes none.
    Absent,
    /// It takes one, which its line does not write.
    Unwritten,
    /// Its line writes it under this name.
    Written(Name),
}

/// The names an effect's line gives its parameters, bound to the effect's home.
pub(crate) struct Params {
    /// The effect's home, whose folder's calls' heads no parameter here takes.
    home: Home,
    receiver: ReceiverParam,
    /// The others, in order.
    others: Box<[Param]>,
    /// Fixed bare names in scope (such as a provider's field names), which
    /// hide any call starting with them.
    bare: BTreeSet<Name>,
}

/// A parameter of an effect's line.
pub(crate) struct Param {
    /// The text the names of the types written for it start with.
    pub(crate) slot: String,
    pub(crate) name: Name,
}

/// The calls from one written effect, each path qualified from its home and
/// checked against its parameters and bare names.
pub(crate) struct Called {
    effect: EffectSlot,
    paths: Vec<NodePath>,
}

impl Heads {
    /// The heads of the calls between `functions`, each by its folder and
    /// node's name.
    pub(crate) fn of(functions: BTreeMap<ItemKey, (FolderPath, Name)>) -> Heads {
        todo!()
    }

    /// The names an effect at `home` gives its parameters: its receiver where
    /// `receiver` says its line writes `self` (starting from `this`), then
    /// each other one's `own` name, or `p` and its place among them where it
    /// has none, or `input` where it is no word, each with a `_` added while
    /// a call from `home`'s folder starts with it or another bare name of the
    /// effect already holds it. `bare` holds any fixed bare names in scope
    /// (such as a provider's field names).
    pub(crate) fn params(
        &self,
        home: &Home,
        receiver: SelfParam,
        own: impl Iterator<Item = Option<String>>,
        bare: impl IntoIterator<Item = Name>,
    ) -> Params {
        todo!()
    }

    /// The calls from the written effect `from` to the functions `to`, bound
    /// to `from`, each path qualified from `from`'s home and dropped where a
    /// bare name of `from` would hide its head. None where no call stands.
    pub(crate) fn calls<'a>(
        &self,
        from: &WrittenEffect,
        to: impl Iterator<Item = &'a ItemKey>,
    ) -> Option<Called> {
        todo!()
    }
}

impl SelfParam {
    /// A function's `self` its line does not write yet, where `takes` says
    /// it takes one.
    pub(crate) fn of(takes: bool) -> SelfParam {
        todo!()
    }

    /// It as its line writes it, where it is a `self` the line does not write
    /// yet.
    pub(crate) fn written(self) -> Option<SelfParam> {
        todo!()
    }
}

impl Params {
    /// The effect's home.
    pub(crate) fn home(&self) -> &Home {
        todo!()
    }

    /// The name of the parameter at `at`, `self` first for a method, as
    /// the compiler counts them; none for a `self` the line does not write.
    pub(crate) fn at(&self, at: usize) -> Option<&Name> {
        todo!()
    }

    /// The parameters but `self`, in order.
    pub(crate) fn others(&self) -> &[Param] {
        todo!()
    }

    /// The name of each parameter its line writes, in order.
    pub(crate) fn written(&self) -> impl Iterator<Item = &Name> {
        todo!()
    }

    /// Whether a parameter or fixed bare name in scope hides `head`.
    fn hides(&self, head: &Name) -> bool {
        todo!()
    }
}

impl Called {
    /// Its written effect handle and its call paths.
    pub(crate) fn into_parts(self) -> (EffectSlot, Vec<NodePath>) {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fair_base::{DesignPath, FolderPath, MemoryFiles, Name, RepoPath};
    use fair_code::{ItemKey, Symbol};
    use fair_lang::{Declarations, Design, Kinds, MadeLine, Std};

    use super::{Heads, SelfParam};
    use crate::LiftReach;
    use crate::layout::Home;
    use crate::writer::{WriteAt, Writer};

    fn key(path: &str, sym: &str) -> ItemKey {
        todo!()
    }

    fn home(folder: &[&str], name: &str) -> Home {
        todo!()
    }

    #[test]
    fn params_avoids_this_input_fallback_and_provider_bare_names() {
        todo!()
    }
}
