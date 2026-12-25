//! The lift of one scope: its plan placed, each planned item written in the
//! form its shape takes, and each effect's calls of the others where a SCIP
//! index or the rustc driver's index joins the code's.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{DesignPath, FolderPath, Name, NodePath, PartKey};
use fair_code::{
    CodeBodies, CodeConst, CodeFiles, CodeIdent, CodeItem, CodeLanguage, CodeSignature,
    CodeSurface, FieldShape, ItemKey, ItemShape, Outside, SourceOrder,
};
use fair_lang::{Design, MadeLine, MadeSlot, MadeType, MadeValue, MadeVia, PartKind, wire_marks};
use fair_ties::TiesAt;

use crate::calls::{CallForm, Calls};
use crate::heads::{Heads, Params, SelfParam, qualified};
use crate::layout::{Home, Layout, candidates};
use crate::plan::{Plan, calls_through, package_dir};
use crate::types::{Gives, Scalar, TypeAt, core_name};
use crate::writer::{Writer, WrittenEffect, word};
use crate::{LiftError, LiftKinds, LiftReach, LiftScope, Lifted};

/// The lift of one scope: what it reads, where its nodes go, and the one
/// writer of what it adds.
pub(crate) struct Lifting<'a> {
    pub(crate) code: &'a CodeFiles,
    design: &'a Design,
    ties: &'a TiesAt,
    pub(crate) surface: &'a CodeSurface,
    plan: Plan<'a>,
    pub(crate) layout: Layout<'a>,
    pub(crate) writer: Writer,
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

/// The `via` mark of how a format spells the members `made` of a record or an enum, which it
/// writes as `spelt`, and each member with its own.
fn marked<T>(made: Vec<(Name, T)>, spelt: Vec<Option<String>>) -> Marked<T> {
    let named: Vec<(Name, Option<String>)> = (made.iter())
        .map(|(name, _)| name.clone())
        .zip(spelt)
        .collect();
    let (holder, marks) = wire_marks(&named);
    let members = (made.into_iter().zip(marks))
        .map(|((name, member), via)| (name, member, via))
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
    let functions = (plan.items())
        .filter(|(key, _)| code.item(key).is_some_and(calls_through))
        .filter_map(|(key, _)| {
            let home = layout.home(key)?;
            Some((key.clone(), (home.folder.clone(), home.name.clone())))
        })
        .collect();
    let mut lifting = Lifting {
        code,
        design,
        ties,
        surface: &surface,
        plan,
        layout,
        writer,
        bodies: surface.index().bodies(),
        effects: BTreeMap::new(),
        results: BTreeSet::new(),
        heads: Heads::of(functions),
    };
    lifting.write();
    let effects: BTreeSet<ItemKey> = lifting.effects.keys().cloned().collect();
    let through = |key: &ItemKey| {
        !lifting.layout.placed(key) && lifting.code.item(key).is_some_and(calls_through)
    };
    let read = match lifting.bodies {
        CodeBodies::Unread => None,
        CodeBodies::Mentioned => Some(Calls::mentioned(surface.index(), &effects, through)),
        CodeBodies::Compiled(compiled) => Some(Calls::compiled(
            compiled,
            &effects,
            through,
            |key: &ItemKey| lifting.results.contains(key),
        )),
    };
    if let Some(calls) = read {
        lifting.state_calls(&calls);
    }
    lifting.writer.finish()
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
                let (via, fields) = marked(written.made, written.spelt);
                let more = written.more;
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
                let (via, variants) = marked(variants.made, variants.spelt);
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
        let mut more = false;
        for (at, field) in fields.iter().enumerate() {
            if !all && !field.is_public {
                more = true;
                continue;
            }
            let own = field
                .name
                .as_ref()
                .map_or_else(|| format!("p{at}"), ToString::to_string);
            let name = word(&own).unwrap_or(fair_base::fixed!(Name, "field"));
            let ty = self.ty(&field.ty, &place.slot(&own));
            spelt.push(holder.serde_name(&own).map(str::to_owned));
            out.push((name, ty));
        }
        WrittenFields {
            made: out,
            more,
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
            let name = (candidates(rust, case, None, place.node.reach).iter())
                .filter_map(|text| word(text))
                .find(|name| !taken.contains(name))
                .unwrap_or(fair_base::fixed!(Name, "variant"));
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
    /// them from the root's index `read`: the `do` of those made always,
    /// the rule on `ok` of those made unless an error returned, and a boolean
    /// hole plus guarded rule for those it may make.
    fn state_calls(&mut self, calls: &Calls) {
        let mut does = Vec::new();
        let mut when_ok = Vec::new();
        let mut may = Vec::new();
        for (key, effect) in &self.effects {
            if let Some(called) = self.heads.calls(effect, calls.stated(key, CallForm::Does)) {
                does.push(called);
            }
            if let Some(called) = self
                .heads
                .calls(effect, calls.stated(key, CallForm::WhenOk))
            {
                when_ok.push(called);
            }
            if let Some(called) = self.heads.calls(effect, calls.stated(key, CallForm::May)) {
                may.push(called);
            }
        }
        for called in does {
            self.writer.calls(called);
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
        if !self.ties.ties_item(&item) {
            self.writer.carries(node, item);
        }
    }

    /// The op node, by its path from the design folder, of the method `name` of the trait `tr`: the one
    /// this lift wrote, else the op a row ties that method to.
    pub(crate) fn op_of(&self, tr: &ItemKey, name: &CodeIdent) -> Option<NodePath> {
        let (member, _) =
            (self.code.item(tr)?.methods()).find(|(member, _)| member.name() == Some(name))?;
        let key = tr.member(member)?;
        if let Some(node) = self.writer.carrier(&key) {
            return Some(node.clone());
        }
        let (_, path) = self.tied_node(&key, |tied| tied.kind().is_op())?;
        Some(path.clone())
    }

    // ---- naming what a node refers to ----

    /// Whether the design has a node that stands for a value of `key`: a
    /// planned type, a trait's value record, or a record, enum or type a row
    /// ties to it.
    pub(crate) fn has_type(&self, key: &ItemKey) -> bool {
        self.layout.placed(key)
            || self
                .tied_node(key, |tied| tied.top().is_some_and(PartKind::is_type))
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
        self.tied_node(key, |tied| tied.top().is_some_and(&fits))
            .map(|(folder, path)| qualified(from, folder, path.last()))
    }

    /// The first node a row ties to `key` whose kind `fits`, with its file's folder and its path
    /// from the design folder.
    fn tied_node(
        &self,
        key: &ItemKey,
        fits: impl Fn(TiedKind) -> bool,
    ) -> Option<(&'a FolderPath, &'a NodePath)> {
        self.ties.of_item(key).find_map(|row| {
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
