//! A trait and its impls as the design states them until an interface is a
//! type values provide: an interface with an op per method, a record that
//! stands for `dyn T` and `impl T`, an ask record per op of several inputs,
//! and a row from each op to its method and to each method of an impl of the trait for a type the
//! design has a node of.

use std::collections::BTreeSet;

use fair_base::{Name, NodePath};
use fair_code::{CodeIdent, CodeItem, ItemKey, NameCase, TypeParam, TypePath};
use fair_lang::{MadeLine, MadeOp, MadeType};

use crate::layout::Home;
use crate::lifting::Lifting;
use crate::types::TypeAt;
use crate::writer::unused;

/// The names the op of the method `rust` takes, the first its interface leaves free.
pub(crate) fn op_names(rust: &CodeIdent) -> [String; 2] {
    let pascal = NameCase::Pascal.ident(rust);
    [pascal.to_string(), format!("{pascal}Op")]
}

impl Lifting<'_> {
    /// A trait's value record, its interface with an op per method, the ask
    /// records of ops of more than one input, and the row that ties each op to its method.
    pub(crate) fn write_trait(
        &mut self,
        key: &ItemKey,
        item: &CodeItem,
        home: &Home,
        generics: &[TypeParam],
        supertraits: &[TypePath],
    ) {
        let Some(value) = home.value.clone() else {
            return;
        };
        let params: Vec<Name> = generics
            .iter()
            .filter_map(|param| param.name.to_design_name())
            .collect();
        let open = self.writer.open(&home.node.file);
        let record = MadeLine::marked_record(value.clone(), params, Vec::new(), true, open);
        self.writer.item(&home.node, key.clone(), record);
        let base = TypeAt::of(key, home, &home.name);
        let args: Vec<MadeType> = (generics.iter())
            .map(|param| self.opaque(&base.slot(&param.name.to_string()), "type"))
            .collect();
        let own = MadeType::applied(NodePath::under([], value.clone()), args);
        let mut includes = Vec::new();
        for path in supertraits {
            if let Some(of) = self.surface.item_of(key, path).cloned()
                && let Some(included) = self.interface_ref(&of, &home.folder)
            {
                includes.push(included);
            }
        }
        let mut ops = Vec::new();
        let mut taken: BTreeSet<Name> = BTreeSet::new();
        for (member, signature) in item.methods() {
            let (Some(rust), Some(at)) = (member.name(), key.member(member)) else {
                continue;
            };
            // An op's name hides a node of its folder's name inside its interface.
            let op = unused(&op_names(rust), fair_base::fixed!(Name, "Op"), |op| {
                !self.writer.holds(&home.folder, op) && !taken.contains(op)
            });
            taken.insert(op.clone());
            let place = TypeAt {
                at: at.clone(),
                op: true,
                own: Some(own.clone()),
                ..TypeAt::of(&at, home, &value).slot(&rust.to_string())
            };
            let mut inputs: Vec<(Name, MadeType)> = Vec::new();
            if signature.has_receiver {
                inputs.push((fair_base::fixed!(Name, "this"), own.clone()));
            }
            for (at, param) in signature.params.iter().enumerate() {
                let own = param
                    .name
                    .as_ref()
                    .map_or_else(|| format!("p{at}"), ToString::to_string);
                let ty = self.ty(&param.ty, &place.slot(&own));
                let name = unused(&[own], fair_base::fixed!(Name, "input"), |name| {
                    inputs.iter().all(|(taken, _)| taken != name)
                });
                inputs.push((name, ty));
            }
            let input = match inputs.as_slice() {
                [] => None,
                [(_, only)] => Some(only.clone()),
                _ => {
                    let wanted = format!("{value}_{}", NameCase::Snake.ident(rust));
                    let ask = self.writer.fresh(&home.folder, &[wanted]);
                    let record = MadeLine::record(ask.clone(), Vec::new(), inputs, false);
                    self.writer.node(&home.node, record);
                    Some(MadeType::named(NodePath::under([], ask)))
                }
            };
            let result = (signature.gives()).map(|result| self.ty(result, &place.slot("result")));
            let node = home.node.path(std::slice::from_ref(&home.name), op.clone());
            self.carry(node, at.clone());
            ops.push(MadeOp::new(op, input, result));
        }
        let includes = includes.into_iter().map(MadeType::named).collect();
        let interface = MadeLine::interface(home.name.clone(), Vec::new(), includes, ops);
        self.writer.item(&home.node, key.clone(), interface);
    }

    /// Ties each method of an impl of the trait `tr` for the type `ty`, by its key, to the op node
    /// of the trait's method of its name, where the design has a node of `ty` and that op has a
    /// node.
    pub(crate) fn tie_impl(
        &mut self,
        ty: &ItemKey,
        tr: &ItemKey,
        methods: &[(ItemKey, &CodeIdent)],
    ) {
        if !self.has_type(ty) {
            return;
        }
        for (member, name) in methods {
            if let Some(op) = self.op_of(tr, name) {
                self.carry(op, member.clone());
            }
        }
    }
}
