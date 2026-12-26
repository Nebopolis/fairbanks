//! How a node names another, and how an effect's line names its
//! parameters and the functions it calls. A local or bare name in scope hides
//! a declaration of its name, so a parameter takes no name that the path of a
//! call from its folder starts with, and a call is named from its written
//! effect and checked against the effect's parameters and bare names.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{FolderPath, Name, NodePath};
use fair_code::ItemKey;

use crate::layout::Home;
use crate::writer::{EffectSlot, WORDS, WrittenEffect, word};

/// The receiver's name, which a call of an op on it starts with.
static OWN: Name = fair_base::fixed!(Name, "own");

/// The name of a parameter whose own is no word.
static ARG: Name = fair_base::fixed!(Name, "arg");

/// How a node of `from` names the node `name` of `folder`: bare in its own
/// folder, else by its folder's path in the design folder.
pub(crate) fn qualified(from: &FolderPath, folder: &FolderPath, name: &Name) -> NodePath {
    NodePath::under(above(from, folder).iter().cloned(), name.clone())
}

/// The folders a node of `from` names before the node of `folder`.
fn above<'f>(from: &FolderPath, folder: &'f FolderPath) -> &'f [Name] {
    if from == folder { &[] } else { folder.names() }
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
    /// Its line writes it, starting from `own`.
    Own,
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
        let mut heads: BTreeMap<FolderPath, BTreeSet<Name>> = BTreeMap::new();
        for (from, _) in functions.values() {
            if heads.contains_key(from) {
                continue;
            }
            let mut from_here = BTreeSet::new();
            for (folder, name) in functions.values() {
                let head = above(from, folder).first().unwrap_or(name);
                if !from_here.contains(head) {
                    from_here.insert(head.clone());
                }
            }
            heads.insert(from.clone(), from_here);
        }
        Heads { functions, heads }
    }

    /// The names an effect at `home` gives its parameters: its receiver where
    /// `receiver` says its line writes `self` (starting from `own`), then
    /// each other one's `own` name, or `p` and its place among them where it
    /// has none, or `arg` where it is no word, each with a `_` added while
    /// a call from `home`'s folder starts with it, it is a word of the
    /// language, or another bare name of the effect already holds it. `bare`
    /// holds any fixed bare names in scope (such as a provider's field names).
    pub(crate) fn params(
        &self,
        home: &Home,
        receiver: SelfParam,
        own: impl Iterator<Item = Option<String>>,
        bare: impl IntoIterator<Item = Name>,
    ) -> Params {
        let heads = self.heads.get(&home.folder);
        let bare: BTreeSet<Name> = bare.into_iter().collect();
        let mut taken: BTreeSet<Name> = bare.iter().chain(&WORDS).cloned().collect();
        let collides = |text: &str, taken: &BTreeSet<Name>| {
            word(text).is_some_and(|name| {
                taken.contains(&name) || heads.is_some_and(|heads| heads.contains(&name))
            })
        };
        let receiver = match receiver {
            SelfParam::Absent => ReceiverParam::Absent,
            SelfParam::Unwritten => ReceiverParam::Unwritten,
            SelfParam::Own => {
                let mut slot = OWN.as_str().to_owned();
                while collides(&slot, &taken) {
                    slot.push('_');
                }
                let name = word(&slot).unwrap_or_else(|| OWN.clone());
                taken.insert(name.clone());
                ReceiverParam::Written(name)
            }
        };
        taken.insert(OWN.clone());
        let others = own
            .enumerate()
            .map(|(at, own)| {
                let mut slot = own.unwrap_or_else(|| format!("p{at}"));
                if word(&slot).is_none() {
                    ARG.as_str().clone_into(&mut slot);
                }
                while collides(&slot, &taken) {
                    slot.push('_');
                }
                let name = word(&slot).unwrap_or_else(|| ARG.clone());
                taken.insert(name.clone());
                Param { slot, name }
            })
            .collect();
        Params {
            home: home.clone(),
            receiver,
            others,
            bare,
        }
    }

    /// The calls from the written effect `from` to the functions `to`, bound
    /// to `from`, each path qualified from `from`'s home and dropped where a
    /// bare name of `from` would hide its head. None where no call stands.
    pub(crate) fn calls<'a>(
        &self,
        from: &WrittenEffect,
        to: impl Iterator<Item = &'a ItemKey>,
    ) -> Option<Called> {
        let params = from.params();
        let paths: Vec<NodePath> = to
            .filter_map(|to| {
                let (folder, name) = self.functions.get(to)?;
                let path = qualified(&params.home.folder, folder, name);
                let hidden = path.steps().first().is_some_and(|head| params.hides(head));
                (!hidden).then_some(path)
            })
            .collect();
        (!paths.is_empty()).then(|| Called {
            effect: from.slot(),
            paths,
        })
    }
}

impl SelfParam {
    /// A function's `self` its line does not write yet, where `takes` says
    /// it takes one.
    pub(crate) fn of(takes: bool) -> SelfParam {
        if takes {
            SelfParam::Unwritten
        } else {
            SelfParam::Absent
        }
    }

    /// It as its line writes it, where it is a `self` the line does not write
    /// yet.
    pub(crate) fn written(self) -> Option<SelfParam> {
        (self == SelfParam::Unwritten).then_some(SelfParam::Own)
    }
}

impl Params {
    /// The effect's home.
    pub(crate) fn home(&self) -> &Home {
        &self.home
    }

    /// The name of the parameter at `at`, `self` first for a method, as
    /// the compiler counts them; none for a `self` the line does not write.
    pub(crate) fn at(&self, at: usize) -> Option<&Name> {
        let other = match (&self.receiver, at) {
            (ReceiverParam::Absent, at) => at,
            (ReceiverParam::Unwritten, 0) => return None,
            (ReceiverParam::Written(name), 0) => return Some(name),
            (ReceiverParam::Unwritten | ReceiverParam::Written(_), at) => at - 1,
        };
        self.others.get(other).map(|param| &param.name)
    }

    /// The parameters but `self`, in order.
    pub(crate) fn others(&self) -> &[Param] {
        &self.others
    }

    /// The name of each parameter its line writes, in order.
    pub(crate) fn written(&self) -> impl Iterator<Item = &Name> {
        let receiver = match &self.receiver {
            ReceiverParam::Written(name) => Some(name),
            ReceiverParam::Absent | ReceiverParam::Unwritten => None,
        };
        receiver
            .into_iter()
            .chain(self.others.iter().map(|param| &param.name))
    }

    /// Whether a parameter or fixed bare name in scope hides `head`.
    fn hides(&self, head: &Name) -> bool {
        self.bare.contains(head) || self.written().any(|name| name == head)
    }
}

impl Called {
    /// Its written effect handle and its call paths.
    pub(crate) fn into_parts(self) -> (EffectSlot, Vec<NodePath>) {
        (self.effect, self.paths)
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
        ItemKey::new(
            path.parse::<RepoPath>().unwrap(),
            sym.parse::<Symbol>().unwrap(),
        )
    }

    fn home(folder: &[&str], name: &str) -> Home {
        let folder = FolderPath::of(folder.iter().map(|s| s.parse::<Name>().unwrap()));
        let stem = folder.name();
        Home {
            node: WriteAt {
                file: DesignPath::of(&folder, &stem),
                reach: LiftReach::Surface,
            },
            folder,
            name: name.parse().unwrap(),
            value: None,
        }
    }

    #[test]
    fn params_avoid_call_heads_words_and_provider_bare_names() {
        let app_home = home(&["app"], "run");
        let own_callee = key("own/src/lib.rs", "go");
        let arg_callee = key("arg/src/lib.rs", "check");
        let store_callee = key("store/src/lib.rs", "save");
        let caller = key("app/src/lib.rs", "run");
        let heads = Heads::of(BTreeMap::from([
            (
                caller.clone(),
                (app_home.folder.clone(), app_home.name.clone()),
            ),
            (
                own_callee.clone(),
                (
                    FolderPath::of([fair_base::fixed!(Name, "own")]),
                    fair_base::fixed!(Name, "go"),
                ),
            ),
            (
                arg_callee.clone(),
                (
                    FolderPath::of([fair_base::fixed!(Name, "arg")]),
                    fair_base::fixed!(Name, "check"),
                ),
            ),
            (
                store_callee.clone(),
                (
                    FolderPath::of([fair_base::fixed!(Name, "store")]),
                    fair_base::fixed!(Name, "save"),
                ),
            ),
        ]));
        // The receiver `own`, a word of the language, a name that is no word (which maps to `arg`), and a provider bare field `store`.
        let params = heads.params(
            &app_home,
            SelfParam::Own,
            [Some("input".to_owned()), Some("123".to_owned())].into_iter(),
            [fair_base::fixed!(Name, "store")],
        );
        let written: Vec<&str> = params.written().map(Name::as_str).collect();
        assert_eq!(written, ["own_", "input_", "arg_"]);

        let kinds = Kinds::new(Vec::new()).unwrap();
        let std = Std::load(&Declarations::new(kinds, Vec::new()).unwrap()).unwrap();
        let design = Design::read(&std, &MemoryFiles::default()).unwrap();
        let mut writer = Writer::new(&design);
        let made = MadeLine::effect(
            app_home.name.clone(),
            Vec::new(),
            Vec::new(),
            None,
            Vec::new(),
        );
        let effect = writer.effect(caller, made, params);
        // Calls whose heads are `own` and `arg` stand because params renamed past them;
        // `store` is a fixed bare field name, so `store.save` is hidden and omitted.
        let resolved = heads
            .calls(
                &effect,
                [&own_callee, &arg_callee, &store_callee].into_iter(),
            )
            .unwrap();
        let paths: Vec<String> = resolved.paths.iter().map(ToString::to_string).collect();
        assert_eq!(paths, ["own.go", "arg.check"]);
    }
}
