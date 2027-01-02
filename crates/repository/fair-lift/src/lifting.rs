//! The lift of one scope: its plan placed, each planned item written in the
//! form its shape takes, and each effect's calls of the others where a SCIP
//! index or the rustc driver's index joins the code's.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{DesignPath, FolderPath, Name, NodePath, PartKey};
use fair_code::{
    CodeBodies, CodeConst, CodeFiles, CodeIdent, CodeItem, CodeLanguage, CodeSignature,
    CodeSurface, FieldShape, ItemKey, ItemShape, Outside, SourceOrder,
};
use fair_lang::{Design, MadeLine, MadeSlot, MadeType, MadeValue, MadeVia, PartKind};
use fair_ties::TiesAt;

use crate::calls::{CallForm, Calls};
use crate::heads::{Heads, Params, SelfParam, qualified};
use crate::layout::{Home, Layout, candidates};
use crate::plan::{Plan, calls_through, package_dir};
use crate::traits::op_names;
use crate::types::{Gives, OutsideUses, Scalar, TypeAt, core_name};
use crate::writer::{BELOW_MODULE, Writer, WrittenEffect, unused, word};
use crate::{LeftOut, LiftError, LiftKinds, LiftReach, LiftScope, Lifted};

/// The lift of one scope: what it reads, where its nodes go, and the one
/// writer of what it adds.
pub(crate) struct Lifting<'a> {
    pub(crate) code: &'a CodeFiles,
    pub(crate) design: &'a Design,
    held: Held<'a>,
    pub(crate) surface: &'a CodeSurface,
    plan: Plan<'a>,
    pub(crate) layout: Layout<'a>,
    pub(crate) writer: Writer,
    /// What the code root writes of the types outside it.
    pub(crate) outside: OutsideUses,
    /// What read the bodies of the code.
    bodies: &'a CodeBodies,
    /// Each item it writes as an effect, bound to its written slot and parameters.
    effects: BTreeMap<ItemKey, WrittenEffect>,
    /// The effects whose result is the design's `result`.
    results: BTreeSet<ItemKey>,
    /// The functions it writes a node of, and how an effect names its
    /// parameters and those it calls.
    heads: Heads,
}

/// The fields a record is written with, and the name serde writes each as, in the fields' order.
struct WrittenFields {
    made: Vec<(Name, MadeType)>,
    more: bool,
    spelt: Vec<Option<String>>,
}

/// The variants an enum is written with, and the name serde writes each as, in the variants'
/// order.
struct WrittenVariants {
    made: Vec<(Name, Vec<MadeSlot>)>,
    spelt: Vec<Option<String>>,
}

/// A holder's own `via` mark, and each of its members with the mark it has.
type Marked<T> = (Option<MadeVia>, Vec<(Name, T, Option<MadeVia>)>);

/// The `std.wire` cases, in the order `wire_marks` considers them.
const WIRE_CASES: [&str; 8] = [
    "snake",
    "kebab",
    "camel",
    "pascal",
    "screaming",
    "screaming_kebab",
    "lower",
    "upper",
];

/// Spells a design member name in one of `std.wire`'s cases.
fn spell_wire_case(case: &str, written: &str) -> String {
    let words: Vec<String> = written
        .split('_')
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let title = |word: &str| {
        let mut chars = word.chars();
        match chars.next() {
            Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
            None => String::new(),
        }
    };
    match case {
        "snake" => words.join("_"),
        "kebab" => words.join("-"),
        "camel" => words
            .iter()
            .enumerate()
            .map(|(i, w)| if i == 0 { w.clone() } else { title(w) })
            .collect(),
        "pascal" => words.iter().map(|w| title(w)).collect(),
        "screaming" => words.join("_").to_ascii_uppercase(),
        "screaming_kebab" => words.join("-").to_ascii_uppercase(),
        "lower" => words.concat(),
        "upper" => words.concat().to_ascii_uppercase(),
        _ => written.to_owned(),
    }
}

/// The `via` mark of how a format spells the members `made` of a record or an enum in `file`,
/// which it writes as `spelt`, and each member with its own.
fn marked<T>(
    writer: &mut Writer,
    file: &DesignPath,
    made: Vec<(Name, T)>,
    spelt: Vec<Option<String>>,
) -> Marked<T> {
    let plain = made
        .iter()
        .zip(&spelt)
        .filter(|((name, _), wire)| wire.as_deref() == Some(name.as_str()))
        .count();
    let mut best_case: Option<&str> = None;
    let mut best_count = plain;
    for case in WIRE_CASES {
        let count = made
            .iter()
            .zip(&spelt)
            .filter(|((name, _), wire)| {
                wire.as_deref()
                    .is_some_and(|w| w == spell_wire_case(case, name.as_str()))
            })
            .count();
        if count > best_count {
            best_count = count;
            best_case = Some(case);
        }
    }
    let holder = best_case.and_then(|case| {
        let case_name = case.parse::<Name>().ok()?;
        writer.wire_mark(
            file,
            fair_base::fixed!(Name, "wire"),
            vec![(fair_base::fixed!(Name, "case"), MadeValue::name(case_name))],
        )
    });
    let members = made
        .into_iter()
        .zip(spelt)
        .map(|((name, member), wire)| {
            let via = wire.and_then(|wire| {
                let expected = best_case.map_or_else(
                    || name.as_str().to_owned(),
                    |case| spell_wire_case(case, name.as_str()),
                );
                if wire == expected {
                    return None;
                }
                writer.wire_mark(
                    file,
                    fair_base::fixed!(Name, "wire_name"),
                    vec![(fair_base::fixed!(Name, "name"), MadeValue::text(&wire))],
                )
            });
            (name, member, via)
        })
        .collect();
    (holder, members)
}

/// An impl of a trait: its type, its trait, and each method's key with its name.
type ImplTie<'a> = (ItemKey, ItemKey, Vec<(ItemKey, &'a CodeIdent)>);

/// What a tied node of the design is to the lift: its kind, at the top of its
/// file or under another node.
#[derive(Clone, Copy)]
enum TiedKind {
    /// A node under no other.
    Top(PartKind),
    /// A node under another (such as an op of an interface).
    Nested(PartKind),
}

impl TiedKind {
    fn kind(self) -> PartKind {
        match self {
            TiedKind::Top(kind) | TiedKind::Nested(kind) => kind,
        }
    }

    fn top(self) -> Option<PartKind> {
        match self {
            TiedKind::Top(kind) => Some(kind),
            TiedKind::Nested(_) => None,
        }
    }
}

/// Lifts `scope` from `code` into `design`, whose ties are `ties`.
pub(crate) fn lift(
    code: &CodeFiles,
    design: &Design,
    ties: &TiesAt,
    scope: &LiftScope,
    reach: LiftReach,
    kinds: LiftKinds,
    outside: Option<Outside<'_>>,
) -> Result<Lifted, LiftError> {
    let folders = scope.folders(code)?;
    let mut surface = CodeLanguage::RUST.surface(code, &folders)?;
    if let Some(outside) = outside {
        surface = surface.joined(outside);
    }
    let scoped = scope.packages(&surface)?;
    let plan = Plan::of(code, &surface, ties, scope, reach, &scoped);
    let mut writer = Writer::new(design);
    // The folder of crates outside the repository is a top folder of every design the lift writes.
    writer.hold_folder(&FolderPath::of([fair_base::fixed!(Name, "outside")]));
    let mut layout = Layout::new(design, &surface, kinds)?;
    layout.place(code, &plan, &mut writer);
    let held = HeldFunctions::of(code, &surface, Held { design, ties });
    let written = (plan.items())
        .filter(|(key, _)| code.item(key).is_some_and(calls_through))
        .filter_map(|(key, _)| {
            let home = layout.home(key)?;
            Some((key.clone(), (home.folder.clone(), home.name.clone())))
        });
    let functions = written.chain(held.effects.clone()).collect();
    let mut lifting = Lifting {
        code,
        design,
        held: Held { design, ties },
        surface: &surface,
        plan,
        layout,
        writer,
        outside: OutsideUses::of(code, &surface),
        bodies: surface.index().bodies(),
        effects: BTreeMap::new(),
        results: BTreeSet::new(),
        heads: Heads::of(functions),
    };
    lifting.write();
    let effects: BTreeSet<ItemKey> = lifting.effects.keys().cloned().collect();
    let targets: BTreeSet<ItemKey> = effects.iter().chain(held.effects.keys()).cloned().collect();
    // A function with a node states its own calls, whether this lift or an earlier one wrote it.
    let through = |key: &ItemKey| {
        !lifting.layout.placed(key)
            && !held.effects.contains_key(key)
            && !held.pure.contains(key)
            && lifting.code.item(key).is_some_and(calls_through)
    };
    let read = match lifting.bodies {
        CodeBodies::Unread => None,
        CodeBodies::Mentioned => Some(Calls::mentioned(
            surface.index(),
            &effects,
            &targets,
            through,
        )),
        CodeBodies::Compiled(compiled) => Some(Calls::compiled(
            compiled,
            &effects,
            &targets,
            through,
            |key: &ItemKey| lifting.results.contains(key),
        )),
    };
    if let Some(calls) = read {
        lifting.state_calls(&calls);
    }
    let left_out = lifting.left_out();
    lifting.writer.finish(left_out)
}

/// The functions of the code root that the design holds a node of at the top of a file.
struct HeldFunctions {
    /// Those it holds as an effect, each with the folder and the name of its node.
    effects: BTreeMap<ItemKey, (FolderPath, Name)>,
    /// Those it holds as a `fn`, which makes no call.
    pure: BTreeSet<ItemKey>,
}

impl HeldFunctions {
    /// The functions the modules of `surface` declare in `code`, as `held` has them.
    fn of(code: &CodeFiles, surface: &CodeSurface, held: Held<'_>) -> HeldFunctions {
        let mut functions = HeldFunctions {
            effects: BTreeMap::new(),
            pure: BTreeSet::new(),
        };
        for path in surface.modules() {
            let Some(items) = code.file(path).and_then(|file| file.items()) else {
                continue;
            };
            for item in items.every().filter(|item| calls_through(item)) {
                let Some(symbol) = item.symbol() else {
                    continue;
                };
                let key = ItemKey::new(path.clone(), symbol.clone());
                let top = |kind: PartKind| {
                    held.node(&key, |tied| tied.top() == Some(kind))
                        .map(|(folder, node)| (folder.clone(), node.last().clone()))
                };
                if let Some(at) = top(PartKind::Effect) {
                    functions.effects.insert(key, at);
                } else if top(PartKind::Fn).is_some() {
                    functions.pure.insert(key);
                }
            }
        }
        functions
    }
}

/// The nodes a design holds and the rows that tie the code's items to them.
#[derive(Clone, Copy)]
struct Held<'a> {
    design: &'a Design,
    ties: &'a TiesAt,
}

impl<'a> Held<'a> {
    /// The first node a row ties to `key` whose kind `fits`, with its file's folder and its path
    /// in the design folder.
    fn node(
        self,
        key: &ItemKey,
        fits: impl Fn(TiedKind) -> bool,
    ) -> Option<(&'a FolderPath, &'a NodePath)> {
        self.nodes(key, fits).next()
    }

    /// Each node a row ties to `key` whose kind `fits`, as [`Held::node`] gives the first.
    fn nodes(
        self,
        key: &ItemKey,
        fits: impl Fn(TiedKind) -> bool,
    ) -> impl Iterator<Item = (&'a FolderPath, &'a NodePath)> {
        self.ties.of_item(key).filter_map(move |row| {
            let part = self.design.part(&PartKey::Section(row.tie().node()?))?;
            let at = part.as_node()?;
            let tied = if at.parent.is_none() {
                TiedKind::Top(at.kind)
            } else {
                TiedKind::Nested(at.kind)
            };
            if !fits(tied) {
                return None;
            }
            Some((part.file.folder(), at.label.path()?))
        })
    }
}

impl<'a> Lifting<'a> {
    /// Writes each planned item's node, in the order of the code, then the
    /// rows of the methods of each impl of a trait.
    fn write(&mut self) {
        let mut order: Vec<(DesignPath, SourceOrder, ItemKey)> = (self.plan.items())
            .filter_map(|(key, _)| {
                let home = self.layout.home(key)?;
                let start = self
                    .code
                    .item(key)
                    .map_or_else(SourceOrder::default, CodeItem::source_order);
                Some((home.node.file.clone(), start, key.clone()))
            })
            .collect();
        order.sort();
        for (_, _, key) in order {
            self.write_item(&key);
        }
        let impls: Vec<ImplTie<'a>> = (self.plan.impls().iter())
            .filter_map(|at| {
                let ty = at.of.as_ref()?;
                let tr = at.implements.as_ref()?;
                Some((ty.clone(), tr.clone(), at.methods().collect()))
            })
            .collect();
        for (ty, tr, methods) in impls {
            self.tie_impl(&ty, &tr, &methods);
        }
    }

    /// The node of the planned item `key`, in the form its shape takes.
    fn write_item(&mut self, key: &ItemKey) {
        let (Some(item), Some(home)) = (self.code.item(key), self.layout.home(key).cloned()) else {
            return;
        };
        let Some(shape) = item.shape() else {
            return;
        };
        if let Some(dir) = package_dir(self.surface, key.path()) {
            self.layout.receives(&dir, &mut self.writer);
        }
        let name = home.name.clone();
        let place = TypeAt::of(key, &home, &name);
        let written = match shape {
            ItemShape::Fn(signature) => {
                self.write_function(key, &home, signature);
                None
            }
            ItemShape::Fields { generics, fields } => {
                let all = home.node.reach.shows_private();
                let written = self.fields(item, fields, &place, all);
                let (wire, fields) = marked(
                    &mut self.writer,
                    &home.node.file,
                    written.made,
                    written.spelt,
                );
                let more = written.more;
                // A record on the wire is open already, and a record takes one mark.
                let via = match wire {
                    None if more => self.writer.open(&home.node.file),
                    wire => wire,
                };
                Some(MadeLine::marked_record(
                    name,
                    params(generics),
                    fields,
                    more,
                    via,
                ))
            }
            ItemShape::Variants { generics } => {
                let variants = self.variants(key, item, &place);
                let (via, variants) = marked(
                    &mut self.writer,
                    &home.node.file,
                    variants.made,
                    variants.spelt,
                );
                let line =
                    MadeLine::marked_enumeration(name.clone(), params(generics), variants, via);
                Some(line.unwrap_or_else(|| MadeLine::opaque(name)))
            }
            ItemShape::Alias { generics, to } => {
                let to = self.ty(to, &place.slot("type"));
                Some(MadeLine::alias(name, params(generics), to))
            }
            ItemShape::Value(ty) => {
                let mut place = place;
                let generics = if let Some((block, block_shape)) =
                    (self.plan.owner(key)).map(|owner| (owner.block.clone(), owner.shape))
                {
                    let own = self.ty(&block_shape.ty, &place.slot("this").from(&block));
                    place.own = Some(own);
                    params(&block_shape.generics)
                } else {
                    Vec::new()
                };
                let ty = self.ty(ty, &place.slot("type"));
                let value = item.value().and_then(|value| literal(value, &ty));
                if generics.is_empty() {
                    Some(MadeLine::constant(name, ty, value))
                } else {
                    Some(MadeLine::constant_fn(name, generics, ty, value))
                }
            }
            ItemShape::Trait {
                generics,
                supertraits,
            } => {
                self.write_trait(key, item, &home, generics, supertraits);
                None
            }
            ItemShape::Impl(_) => None,
        };
        if let Some(written) = written {
            self.writer.item(&home.node, key.clone(), written);
        }
    }

    /// A struct's or a variant's fields as a record writes them: its public
    /// ones, all of them where `all` (a variant's, or an inside record's),
    /// and whether more stand, with the name serde writes each as.
    fn fields(
        &mut self,
        holder: &CodeItem,
        fields: &[FieldShape],
        place: &TypeAt,
        all: bool,
    ) -> WrittenFields {
        let mut out = Vec::new();
        let mut spelt = Vec::new();
        for (own, name, field) in shown_fields(fields, all) {
            let ty = self.ty(&field.ty, &place.slot(&own));
            spelt.push(holder.serde_name(&own).map(str::to_owned));
            out.push((name, ty));
        }
        WrittenFields {
            more: out.len() < fields.len(),
            made: out,
            spelt,
        }
    }

    /// An enum's variants as its line writes them, with the name serde writes each as.
    fn variants(&mut self, key: &ItemKey, item: &CodeItem, place: &TypeAt) -> WrittenVariants {
        let mut out = Vec::new();
        let mut spelt = Vec::new();
        let mut taken = BTreeSet::new();
        for member in item.members() {
            let Some(rust) = member.name() else { continue };
            let Some(case) = member.kind().case() else {
                continue;
            };
            let wanted = candidates(rust, case, None, place.node.reach);
            let name = unused(&wanted, fair_base::fixed!(Name, "variant"), |name| {
                !taken.contains(name)
            });
            taken.insert(name.clone());
            let fields = match (key.member(member), member.shape()) {
                (Some(at), Some(shape)) => {
                    let place = place.slot(&rust.to_string()).from(&at);
                    match shape.fields() {
                        [one] if one.name.is_none() && self.spreadable(&one.ty, &place) => {
                            vec![MadeSlot::Spread(self.ty(&one.ty, &place.slot("p0")))]
                        }
                        fields => {
                            let written = self.fields(member, fields, &place, true).made;
                            (written.into_iter())
                                .map(|(name, ty)| MadeSlot::Field(name, ty))
                                .collect()
                        }
                    }
                }
                (None, _) | (_, None) => Vec::new(),
            };
            spelt.push(item.serde_name(&rust.to_string()).map(str::to_owned));
            out.push((name, fields));
        }
        WrittenVariants { made: out, spelt }
    }

    /// A function or method by its signature: one that does not act beyond its result as a
    /// `fn`, whose signature shows it gives one value for each argument, and with no result
    /// where it is a check; any other as an effect, which claims no such thing. Where
    /// the compiler read the bodies, a `&mut` parameter is written only
    /// where the body writes under it; else every one is. Its parameters
    /// take the names [`Heads::params`] gives them.
    fn write_function(&mut self, key: &ItemKey, home: &Home, signature: &CodeSignature) {
        let mut place = TypeAt::of(key, home, &home.name);
        let mut generics: Vec<Name> = Vec::new();
        let mut types: Vec<MadeType> = Vec::new();
        let has_receiver = signature.has_receiver;
        let first = usize::from(has_receiver);
        let mut receiver = SelfParam::of(has_receiver);
        if let Some((block, block_shape)) =
            (self.plan.owner(key)).map(|owner| (owner.block.clone(), owner.shape))
        {
            generics.extend(
                block_shape
                    .generics
                    .iter()
                    .filter_map(|param| param.name.to_design_name()),
            );
            let own = self.ty(&block_shape.ty, &place.slot("this").from(&block));
            if let Some(written) = receiver.written() {
                types.push(own.clone());
                receiver = written;
            }
            place.own = Some(own);
        }
        generics.extend(
            signature
                .generics
                .iter()
                .filter_map(|param| param.name.to_design_name()),
        );
        generics.dedup();
        let own = signature
            .params
            .iter()
            .map(|param| param.name.as_ref().map(ToString::to_string));
        let params = self.heads.params(home, receiver, own, []);
        let mut writes: Vec<Name> = Vec::new();
        if self.bodies.writes_receiver(key, signature)
            && let Some(name) = params.at(0)
        {
            writes.push(name.clone());
        }
        for (at, (param, written)) in signature.params.iter().zip(params.others()).enumerate() {
            types.push(self.ty(&param.ty, &place.slot(&written.slot)));
            if self.bodies.writes_param(key, signature, at)
                && let Some(name) = params.at(first + at)
            {
                writes.push(name.clone());
            }
        }
        let acts = self.surface.index().acts(key);
        // A check gives no result: its design `fn` is true where the code returns `Ok`.
        let result = (signature.gives()).and_then(|result| {
            match self.result_ty(result, &place.slot("result"), !acts) {
                Gives::Type(made) => Some(made),
                Gives::Result(made) => {
                    if acts {
                        self.results.insert(key.clone());
                    }
                    Some(made)
                }
                Gives::Check => None,
            }
        });
        let name = home.name.clone();
        let inputs = |params: &Params| -> Vec<(Name, MadeType)> {
            params.written().cloned().zip(types).collect()
        };
        if !acts {
            let made = MadeLine::function(name, generics, inputs(&params), result);
            self.writer.item(&home.node, key.clone(), made);
            return;
        }
        let made = MadeLine::effect(name, generics, inputs(&params), result, writes);
        let effect = self.writer.effect(key.clone(), made, params);
        self.effects.insert(key.clone(), effect);
    }

    /// States each effect's calls of the others it wrote, as `calls` has
    /// them from the root's index `read`: the rule on `ok` of those made
    /// unless an error returned, a boolean hole plus guarded rule for those it
    /// may make, and the `do` of those made always, or a rule that names them
    /// where the effect has either of the others, since an effect with a `do`
    /// makes no call beside it.
    fn state_calls(&mut self, calls: &Calls) {
        let mut does = Vec::new();
        let mut always = Vec::new();
        let mut when_ok = Vec::new();
        let mut may = Vec::new();
        for (key, effect) in &self.effects {
            let stated = |form| self.heads.calls(effect, calls.stated(key, form));
            let made = stated(CallForm::Does);
            let (on_ok, perhaps) = (stated(CallForm::WhenOk), stated(CallForm::May));
            if on_ok.is_none() && perhaps.is_none() {
                does.extend(made);
            } else {
                always.extend(made);
            }
            when_ok.extend(on_ok);
            may.extend(perhaps);
        }
        for called in does {
            self.writer.calls(called);
        }
        for called in always {
            self.writer.calls_always(called);
        }
        for called in when_ok {
            self.writer.calls_when(called);
        }
        for called in may {
            self.writer.calls_may(called);
        }
    }

    /// Adds the row that ties `item` to the node `node`, where no row ties `item` yet.
    pub(crate) fn carry(&mut self, node: NodePath, item: ItemKey) {
        if !self.held.ties.ties_item(&item) {
            self.writer.carries(node, item);
        }
    }

    /// The op node, by its path in the design folder, of the method `name` of the trait `tr`: the one
    /// this lift wrote, else the op a row ties that method to.
    pub(crate) fn op_of(&self, tr: &ItemKey, name: &CodeIdent) -> Option<NodePath> {
        let (member, _) =
            (self.code.item(tr)?.methods()).find(|(member, _)| member.name() == Some(name))?;
        let key = tr.member(member)?;
        if let Some(node) = self.writer.carrier(&key) {
            return Some(node.clone());
        }
        let (_, path) = self.held.node(&key, |tied| tied.kind().is_op())?;
        Some(path.clone())
    }

    // ---- naming what a node refers to ----

    /// Whether the design has a node that stands for a value of `key`: a
    /// planned type, a trait's value record, or a record, enum or type a row
    /// ties to it.
    pub(crate) fn has_type(&self, key: &ItemKey) -> bool {
        self.layout.placed(key)
            || (self.held)
                .node(key, |tied| tied.top().is_some_and(PartKind::is_type))
                .is_some()
    }

    /// How a node of `from` names the node of the item `key` that stands
    /// for a value of it: a planned type, a trait's value record, or the
    /// record, enum or type a row ties to it.
    pub(crate) fn type_ref(&self, key: &ItemKey, from: &FolderPath) -> Option<NodePath> {
        if let Some(home) = self.layout.home(key) {
            let name = home.value.as_ref().unwrap_or(&home.name);
            return Some(qualified(from, &home.folder, name));
        }
        self.tied_ref(key, from, PartKind::is_type)
    }

    /// How a node of `from` names the interface of the trait `key`.
    pub(crate) fn interface_ref(&self, key: &ItemKey, from: &FolderPath) -> Option<NodePath> {
        if let Some(home) = self.layout.home(key) {
            return Some(qualified(from, &home.folder, &home.name));
        }
        self.tied_ref(key, from, PartKind::is_interface)
    }

    /// How a node of `from` names the first node under no other that a row
    /// ties to `key` and whose kind `fits`.
    fn tied_ref(
        &self,
        key: &ItemKey,
        from: &FolderPath,
        fits: impl Fn(PartKind) -> bool,
    ) -> Option<NodePath> {
        (self.held)
            .node(key, |tied| tied.top().is_some_and(&fits))
            .map(|(folder, path)| qualified(from, folder, path.last()))
    }

    // ---- what the design holds and the lift does not change ----

    /// Each member the code shows of an item the plan covers and no node the design ties to that item
    /// states: a method of a trait that no row ties, a variant of an enum, a field of a struct. A
    /// tied item of another form has no members to state.
    fn left_out(&self) -> Vec<LeftOut> {
        let mut out = Vec::new();
        for (key, reach) in self.plan.tied() {
            let Some(item) = self.code.item(key) else {
                continue;
            };
            let kind = match item.shape() {
                Some(ItemShape::Trait { .. }) => PartKind::Interface,
                Some(ItemShape::Variants { .. }) => PartKind::Enum,
                Some(ItemShape::Fields { .. }) => PartKind::Record,
                Some(
                    ItemShape::Fn(_)
                    | ItemShape::Alias { .. }
                    | ItemShape::Value(_)
                    | ItemShape::Impl(_),
                )
                | None => continue,
            };
            let nodes: Vec<&NodePath> = (self.held)
                .nodes(key, |tied| tied.top() == Some(kind))
                .map(|(_, node)| node)
                .collect();
            let Some(first) = nodes.first() else {
                continue;
            };
            for (member, names) in self.shown_members(key, item, *reach) {
                let states = |node: &&NodePath| {
                    names.iter().any(|name| {
                        let at = NodePath::under(node.steps().iter().cloned(), name.clone());
                        self.design.selected(&at).is_some()
                    })
                };
                if !names.is_empty() && !nodes.iter().any(states) {
                    out.push(LeftOut {
                        node: (*first).clone(),
                        item: key.clone(),
                        member,
                    });
                }
            }
        }
        out
    }

    /// Each member the code shows of the item `item` at `key` as far in as `reach` says, as the code
    /// names it, with the names its node may state it by; one a row ties to a node is left out.
    fn shown_members(
        &self,
        key: &ItemKey,
        item: &CodeItem,
        reach: LiftReach,
    ) -> Vec<(String, Vec<Name>)> {
        let words = |texts: &[String]| texts.iter().filter_map(|text| word(text)).collect();
        if let Some(ItemShape::Fields { fields, .. }) = item.shape() {
            return (shown_fields(fields, reach.shows_private()).into_iter())
                .map(|(own, name, _)| (own, vec![name]))
                .collect();
        }
        let untied = |member: &&CodeItem| {
            (key.member(member)).is_some_and(|member| !self.held.ties.ties_item(&member))
        };
        if let Some(ItemShape::Trait { .. }) = item.shape() {
            return (item.methods().map(|(member, _)| member))
                .filter(untied)
                .filter_map(|member| member.name())
                .map(|rust| (rust.to_string(), words(&op_names(rust))))
                .collect();
        }
        (item.members().iter())
            .filter(untied)
            .filter_map(|member| {
                let (rust, case) = (member.name()?, member.kind().case()?);
                let names = words(&candidates(rust, case, None, reach));
                Some((rust.to_string(), names))
            })
            .collect()
    }
}

/// The fields a record shows, all of them where `all` and else its public ones, each by its own
/// name in the code, or `p` and its place where it has none, and the name its record states it by.
/// A record that shows only some of its fields states none by the name the mark of an open record
/// starts with.
fn shown_fields(fields: &[FieldShape], all: bool) -> Vec<(String, Name, &FieldShape)> {
    let shown = |field: &FieldShape| all || field.is_public;
    let mut taken = BTreeSet::new();
    if !fields.iter().all(shown) {
        taken.insert(BELOW_MODULE.clone());
    }
    (fields.iter().enumerate())
        .filter(|(_, field)| shown(field))
        .map(|(at, field)| {
            let own = (field.name.as_ref()).map_or_else(|| format!("p{at}"), ToString::to_string);
            let wanted = std::slice::from_ref(&own);
            let name = unused(wanted, fair_base::fixed!(Name, "field"), |name| {
                !taken.contains(name)
            });
            taken.insert(name.clone());
            (own, name, field)
        })
        .collect()
}

/// The type parameters of a declaration.
fn params(generics: &[fair_code::TypeParam]) -> Vec<Name> {
    generics
        .iter()
        .filter_map(|param| param.name.to_design_name())
        .collect()
}

/// A constant's value as the design writes a value of the type `ty`, where
/// it is one.
fn literal(value: &CodeConst, ty: &MadeType) -> Option<MadeValue> {
    let is = |scalar: Scalar| *ty == scalar.made();
    match value {
        CodeConst::Int(n) => (is(Scalar::Int) || is(Scalar::Ratio)).then(|| MadeValue::int(*n)),
        CodeConst::Ratio(n) => is(Scalar::Ratio).then(|| MadeValue::ratio(*n)),
        CodeConst::Millis(n) => is(Scalar::Duration).then(|| MadeValue::millis(*n)),
        CodeConst::Bool(b) => is(Scalar::Bool).then(|| MadeValue::truth(*b)),
        CodeConst::Text(text) => {
            ((is(Scalar::Text) || is(Scalar::Path)) && written(text)).then(|| MadeValue::text(text))
        }
        CodeConst::Texts(list) => {
            let texts = MadeType::applied(
                core_name(fair_base::fixed!(Name, "list")),
                vec![Scalar::Text.made()],
            );
            (*ty == texts && list.iter().all(|text| written(text))).then(|| MadeValue::texts(list))
        }
    }
}

/// Whether a design's text literal holds `text`: it holds no control
/// character but a line's end.
fn written(text: &str) -> bool {
    !text.chars().any(|c| c.is_control() && c != '\n')
}
