//! The references of one item, read from its parse tree with the names its
//! scopes bind left out, and the items and macro functions its own code
//! holds, which the item reading reads as its members.

use tree_sitter::Node;

use super::attrs::{Attrs, Serde};
use super::nodes::{
    ItemNode, MacroItem, is_attribute, is_comment, is_literal, is_token_group, macro_items, opens,
};
use super::shape::Shapes;
use crate::reader::items::{CodeIdent, CodeRef, Field, Receiver, RefShape};
use crate::reader::{CodeType, PathSegment, TypePath, children};

/// The references of one item, read from its parse tree with the names its
/// scopes bind left out.
pub(super) struct Refs<'s, 't> {
    src: &'s str,
    pub(super) generics: Vec<String>,
    /// The names bound here, innermost last, each with what the code writes of its type.
    locals: Vec<(String, Receiver)>,
    pub(super) out: Vec<CodeRef>,
    /// The items a body declares, which keep references of their own.
    pub(super) inner: Vec<Node<'t>>,
    /// The functions, constants and macros in the token groups the item's
    /// own code holds.
    pub(super) flat: Vec<MacroItem<'t>>,
}

impl<'s, 't> Refs<'s, 't> {
    pub(super) fn new(src: &'s str, generics: &[String]) -> Self {
        Self {
            src,
            generics: generics.to_vec(),
            locals: Vec::new(),
            out: Vec::new(),
            inner: Vec::new(),
            flat: Vec::new(),
        }
    }

    fn push(&mut self, path: Vec<String>, shape: RefShape) {
        if !self.out.iter().any(|r| r.path == path && r.shape == shape) {
            self.out.push(CodeRef { path, shape });
        }
    }

    fn word(&self, node: Node<'_>) -> String {
        crate::reader::text(self.src, node).to_owned()
    }

    /// The functions serde calls for the fields of `holder`, a struct, a union or an enum's
    /// variant, each named by its field's attribute.
    pub(super) fn plumbing(&mut self, holder: Node<'t>) {
        let Some(body) = holder.child_by_field_name("body") else {
            return;
        };
        let serde = Serde::of(self.src, holder);
        for field in children(body) {
            if field.kind() != "field_declaration" {
                continue;
            }
            let own = Attrs::before(self.src, field);
            for path in serde.plumbing(&own) {
                self.push(path, RefShape::Plumbing);
            }
        }
    }

    /// Notes the generic names an item declares.
    pub(super) fn generics_of(&mut self, node: Node<'_>) {
        let params = node.child_by_field_name("type_parameters");
        for param in params.map_or_else(Vec::new, children) {
            if let Some(name) = param.child_by_field_name("name") {
                self.generics.push(self.word(name));
            }
        }
    }

    /// Reads an item's children but its name and the `skip` fields.
    pub(super) fn header(&mut self, node: Node<'t>, skip: &[&str]) {
        let skipped: Vec<usize> = ["name"]
            .iter()
            .chain(skip)
            .filter_map(|f| node.child_by_field_name(f))
            .map(|n| n.id())
            .collect();
        for child in children(node) {
            if !skipped.contains(&child.id()) {
                self.visit(child);
            }
        }
    }

    pub(super) fn visit_field(&mut self, node: Node<'t>, field: &str) {
        if let Some(child) = node.child_by_field_name(field) {
            self.visit(child);
        }
    }

    fn visit_children(&mut self, node: Node<'t>) {
        for child in children(node) {
            self.visit(child);
        }
    }

    /// Runs `read` and drops the names it bound.
    fn scoped(&mut self, read: impl FnOnce(&mut Self)) {
        let mark = self.locals.len();
        read(self);
        self.locals.truncate(mark);
    }

    pub(super) fn visit(&mut self, n: Node<'t>) {
        let kind = n.kind();
        match kind {
            _ if is_comment(kind) || is_attribute(kind) || is_literal(kind) => {}
            "visibility_modifier"
            | "lifetime"
            | "label"
            | "primitive_type"
            | "field_identifier"
            | "self_parameter"
            | "metavariable"
            | "lifetime_parameter" => {}
            _ if ItemNode::declared(n) => self.inner.push(n),
            "block" | "if_expression" | "while_expression" => {
                self.scoped(|s| s.visit_children(n));
            }
            "let_declaration" | "let_condition" | "for_expression" | "closure_expression"
            | "match_expression" | "parameter" => self.binding(n),
            "type_parameter" => {
                self.visit_field(n, "bounds");
                self.visit_field(n, "default_type");
            }
            "const_parameter" => {
                self.visit_field(n, "type");
                self.visit_field(n, "value");
            }
            "type_binding" => {
                self.visit_field(n, "type_arguments");
                self.visit_field(n, "type");
            }
            "call_expression" => self.call(n),
            "field_expression" => self.visit_field(n, "value"),
            "identifier" => {
                let word = self.word(n);
                if !self.is_local(&word) {
                    self.push(vec![word], RefShape::Value);
                }
            }
            "scoped_identifier" => self.path(n, RefShape::Either),
            "type_identifier" | "scoped_type_identifier" => self.path(n, RefShape::Type),
            "generic_type" | "generic_type_with_turbofish" => {
                if let Some(ty) = n.child_by_field_name("type") {
                    self.path(ty, RefShape::Type);
                }
                self.visit_field(n, "type_arguments");
            }
            "macro_invocation" => {
                if let Some(name) = n.child_by_field_name("macro") {
                    self.path(name, RefShape::Macro);
                }
                for tree in children(n) {
                    if tree.kind() == "token_tree" {
                        self.tokens(tree);
                    }
                }
            }
            _ => self.visit_children(n),
        }
    }

    /// A node that binds names: a let, a loop, a closure, a match or a
    /// parameter.
    fn binding(&mut self, n: Node<'t>) {
        match n.kind() {
            "let_declaration" => {
                self.visit_field(n, "type");
                self.visit_field(n, "value");
                self.visit_field(n, "alternative");
                let seen = match (
                    n.child_by_field_name("type"),
                    n.child_by_field_name("value"),
                ) {
                    (Some(ty), _) => self.typed(ty),
                    (None, Some(value)) => self.receiver(value),
                    (None, None) => Receiver::Unseen,
                };
                self.pattern_field(n, seen);
            }
            "let_condition" => {
                self.visit_field(n, "value");
                let seen = self.value_of(n);
                self.pattern_field(n, seen);
            }
            "for_expression" => {
                self.visit_field(n, "value");
                let seen = self.value_of(n).then(Receiver::Iterated);
                self.scoped(|s| {
                    s.pattern_field(n, seen);
                    s.visit_field(n, "body");
                });
            }
            "closure_expression" => self.scoped(|s| {
                let parameters = n.child_by_field_name("parameters");
                for param in parameters.map_or_else(Vec::new, children) {
                    if param.kind() == "parameter" {
                        s.visit(param);
                    } else if param.is_named() {
                        s.pattern(param, Receiver::Unseen);
                    }
                }
                s.visit_field(n, "return_type");
                s.visit_field(n, "body");
            }),
            "match_expression" => {
                self.visit_field(n, "value");
                let seen = self.value_of(n);
                let arms = (n.child_by_field_name("body")).map_or_else(Vec::new, children);
                for arm in arms {
                    if arm.kind() == "match_arm" {
                        self.arm(arm, &seen);
                    } else {
                        self.visit(arm);
                    }
                }
            }
            _ => {
                let seen =
                    (n.child_by_field_name("type")).map_or(Receiver::Unseen, |ty| self.typed(ty));
                self.pattern_field(n, seen);
                self.visit_field(n, "type");
            }
        }
    }

    /// A match arm, its pattern matched against a value of `seen`.
    fn arm(&mut self, n: Node<'t>, seen: &Receiver) {
        self.scoped(|s| {
            let head = n.child_by_field_name("pattern");
            let condition = head.and_then(|h| h.child_by_field_name("condition"));
            for part in head.map_or_else(Vec::new, children) {
                if part.is_named() && Some(part.id()) != condition.map(|c| c.id()) {
                    s.pattern(part, seen.clone());
                }
            }
            if let Some(condition) = condition {
                s.visit(condition);
            }
            s.visit_field(n, "value");
        });
    }

    /// What the code writes of the type of the value the node `n` binds or matches.
    fn value_of(&self, n: Node<'t>) -> Receiver {
        (n.child_by_field_name("value")).map_or(Receiver::Unseen, |value| self.receiver(value))
    }

    /// What the code writes of the type of the local `word`.
    fn local(&self, word: &str) -> Receiver {
        (self.locals.iter().rev())
            .find(|(local, _)| local == word)
            .map_or(Receiver::Unseen, |(_, seen)| seen.clone())
    }

    /// A value of the type `ty` writes.
    fn typed(&self, ty: Node<'t>) -> Receiver {
        Receiver::Of(Shapes::new(self.src, &self.generics).ty(ty))
    }

    /// What the code writes of the type of the value of the expression `n`: a local's, `self`'s,
    /// a struct literal's, what a call of a path or a method gives, a field's, or what `?` gives,
    /// through references and parentheses.
    fn receiver(&self, n: Node<'t>) -> Receiver {
        let inner = |field: &str| {
            (n.child_by_field_name(field)).map_or(Receiver::Unseen, |v| self.receiver(v))
        };
        match n.kind() {
            "identifier" => self.local(&self.word(n)),
            "self" => of_self(),
            "struct_expression" => {
                let mut name = n.child_by_field_name("name");
                if let Some(generic) = name.filter(|f| f.kind() == "generic_type_with_turbofish") {
                    name = generic.child_by_field_name("type");
                }
                name.map_or(Receiver::Unseen, |name| self.typed(name))
            }
            "call_expression" => {
                let mut function = n.child_by_field_name("function");
                if let Some(generic) = function.filter(|f| f.kind() == "generic_function") {
                    function = generic.child_by_field_name("function");
                }
                match function {
                    Some(f) if f.kind() == "field_expression" => {
                        let method = f.child_by_field_name("field").map(|name| self.word(name));
                        let on = (f.child_by_field_name("value"))
                            .map_or(Receiver::Unseen, |v| self.receiver(v));
                        method.map_or(Receiver::Unseen, |method| {
                            on.then(|on| Receiver::Returned(on, method))
                        })
                    }
                    Some(f) if f.kind() == "identifier" && self.is_local(&self.word(f)) => {
                        Receiver::Unseen
                    }
                    Some(f) if matches!(f.kind(), "identifier" | "scoped_identifier") => {
                        self.written(f).map_or(Receiver::Unseen, Receiver::Given)
                    }
                    _ => Receiver::Unseen,
                }
            }
            "field_expression" => match n.child_by_field_name("field") {
                Some(field) => inner("value").then(|on| Receiver::Field(on, self.field(field))),
                None => Receiver::Unseen,
            },
            "try_expression" => (children(n).into_iter().find(Node::is_named))
                .map_or(Receiver::Unseen, |tried| self.receiver(tried))
                .then(Receiver::Tried),
            "reference_expression" => inner("value"),
            "unary_expression" if children(n).first().is_some_and(|op| op.kind() == "*") => {
                (children(n).into_iter().find(Node::is_named))
                    .map_or(Receiver::Unseen, |value| self.receiver(value))
            }
            "parenthesized_expression" => (children(n).into_iter().find(Node::is_named))
                .map_or(Receiver::Unseen, |within| self.receiver(within)),
            _ => Receiver::Unseen,
        }
    }

    /// The field a field expression's name `field` writes: a tuple's by its index, or a
    /// struct's by its name.
    fn field(&self, field: Node<'_>) -> Field {
        let word = self.word(field);
        match (field.kind(), word.parse()) {
            ("integer_literal", Ok(at)) => Field::At(at),
            _ => Field::Named(word),
        }
    }

    /// A call: of a method on a value, or of a path.
    fn call(&mut self, n: Node<'t>) {
        let mut function = n.child_by_field_name("function");
        if let Some(generic) = function.filter(|f| f.kind() == "generic_function") {
            self.visit_field(generic, "type_arguments");
            function = generic.child_by_field_name("function");
        }
        match function {
            Some(f) if f.kind() == "field_expression" => self.method(f),
            Some(f) => self.visit(f),
            None => {}
        }
        self.visit_field(n, "arguments");
    }

    fn is_local(&self, word: &str) -> bool {
        self.locals.iter().any(|(l, _)| l == word) || self.generics.iter().any(|g| g == word)
    }

    /// A call on a value: its method's name, and `self` when that is the value, with what the
    /// code writes of the value's type.
    fn method(&mut self, field: Node<'t>) {
        let Some(name) = field.child_by_field_name("field") else {
            return;
        };
        let value = field.child_by_field_name("value");
        let (path, receiver) = match value {
            Some(v) if v.kind() == "self" => {
                (vec!["self".to_owned(), self.word(name)], Receiver::Unseen)
            }
            Some(v) => (vec![self.word(name)], self.receiver(v)),
            None => (vec![self.word(name)], Receiver::Unseen),
        };
        self.push(path, RefShape::Method(receiver));
        if let Some(value) = value {
            self.visit(value);
        }
    }

    /// One path, unless it starts from a generic name or a macro's variable.
    fn path(&mut self, n: Node<'t>, shape: RefShape) {
        let mut path = Vec::new();
        self.segments(n, &mut path);
        if let Some(path) = self.unbound(path) {
            self.push(path, shape);
        }
    }

    /// The path `n` writes, unless it starts from a generic name or a macro's variable, reading
    /// none of the references inside it.
    fn written(&self, n: Node<'t>) -> Option<Vec<String>> {
        let mut path = Vec::new();
        self.spelled(n, &mut path, &mut Vec::new());
        self.unbound(path)
    }

    /// `path`, unless it starts from a generic name or a macro's variable.
    fn unbound(&self, path: Vec<String>) -> Option<Vec<String>> {
        let first = path.first()?;
        let bound = self.generics.contains(first)
            || first == "_"
            || (first.starts_with('$') && first != "$crate");
        (!bound).then_some(path)
    }

    /// The segments of the path `n` into `out`, then the references inside it.
    fn segments(&mut self, n: Node<'t>, out: &mut Vec<String>) {
        let mut inner = Vec::new();
        self.spelled(n, out, &mut inner);
        for node in inner {
            self.visit(node);
        }
    }

    /// The segments of the path `n` into `out`, and into `inner` the type arguments and
    /// qualified types inside it, which hold references of their own.
    fn spelled(&self, n: Node<'t>, out: &mut Vec<String>, inner: &mut Vec<Node<'t>>) {
        match n.kind() {
            "scoped_identifier" | "scoped_type_identifier" => {
                match n.child_by_field_name("path") {
                    Some(path) => self.spelled(path, out, inner),
                    None if children(n).first().is_some_and(|c| c.kind() == "::") => {
                        out.push("::".to_owned());
                    }
                    None => {}
                }
                out.extend(n.child_by_field_name("name").map(|name| self.word(name)));
            }
            "generic_type" | "generic_type_with_turbofish" => {
                if let Some(ty) = n.child_by_field_name("type") {
                    self.spelled(ty, out, inner);
                }
                inner.extend(n.child_by_field_name("type_arguments"));
            }
            "bracketed_type" => {
                let within = children(n).into_iter().find(Node::is_named);
                match within {
                    Some(q) if q.kind() == "qualified_type" => {
                        inner.extend(q.child_by_field_name("type"));
                        if let Some(alias) = q.child_by_field_name("alias") {
                            self.spelled(alias, out, inner);
                        }
                    }
                    Some(ty) => self.spelled(ty, out, inner),
                    None => {}
                }
            }
            _ => out.push(self.word(n)),
        }
    }

    /// The type or trait an impl block names, past its references.
    pub(super) fn impl_part(&mut self, node: Option<Node<'t>>, shape: &RefShape) {
        let Some(node) = node else { return };
        match node.kind() {
            "reference_type" => self.impl_part(node.child_by_field_name("type"), shape),
            "dynamic_type" => self.impl_part(node.child_by_field_name("trait"), shape),
            "type_identifier" | "scoped_type_identifier" | "generic_type" => {
                self.path(node, shape.clone());
            }
            _ => self.visit(node),
        }
    }

    /// An explicit crate rename binds the crate root, even inside a module.
    pub(super) fn crate_alias(&mut self, node: Node<'t>) {
        let (Some(name), Some(alias)) = (
            node.child_by_field_name("name"),
            node.child_by_field_name("alias"),
        ) else {
            return;
        };
        let name = CodeIdent::bare(crate::reader::text(self.src, name));
        let alias = CodeIdent::bare(crate::reader::text(self.src, alias));
        let path = if name == "self" {
            vec!["crate".to_owned()]
        } else {
            vec!["::".to_owned(), name.to_owned()]
        };
        self.push(path, RefShape::Import(alias.to_owned()));
    }

    pub(super) fn use_tree(&mut self, n: Node<'t>, prefix: &mut Vec<String>) {
        let len = prefix.len();
        match n.kind() {
            "scoped_use_list" => {
                if let Some(path) = n.child_by_field_name("path") {
                    self.segments(path, prefix);
                }
                if let Some(list) = n.child_by_field_name("list") {
                    self.use_tree(list, prefix);
                }
            }
            "use_list" => {
                for child in children(n).into_iter().filter(Node::is_named) {
                    self.use_tree(child, prefix);
                }
            }
            "use_wildcard" => {
                if let Some(path) = children(n).into_iter().find(Node::is_named) {
                    self.segments(path, prefix);
                }
                self.push(prefix.clone(), RefShape::Glob);
            }
            "use_as_clause" => {
                if let Some(path) = n.child_by_field_name("path") {
                    self.segments(path, prefix);
                }
                let alias = n.child_by_field_name("alias").map(|a| self.word(a));
                self.import(prefix, alias);
            }
            _ if is_comment(n.kind()) => {}
            _ => {
                self.segments(n, prefix);
                self.import(prefix, None);
            }
        }
        prefix.truncate(len);
    }

    /// One name a use item brings in, by `alias` or its last segment.
    fn import(&mut self, path: &[String], alias: Option<String>) {
        let mut path = path.to_vec();
        if path.len() > 1 && path.last().is_some_and(|l| l == "self") {
            path.pop();
        }
        if let Some(name) = alias.or_else(|| path.last().cloned()) {
            self.push(path, RefShape::Import(name));
        }
    }

    fn pattern_field(&mut self, n: Node<'t>, seen: Receiver) {
        if let Some(pattern) = n.child_by_field_name("pattern") {
            self.pattern(pattern, seen);
        }
    }

    /// A pattern matched against a value of `seen`: its lower case words bind, each to what the
    /// code writes of the part of the value it takes, and the rest refer.
    fn pattern(&mut self, n: Node<'t>, seen: Receiver) {
        match n.kind() {
            "identifier" => {
                let word = self.word(n);
                if word.starts_with(char::is_lowercase) || word.starts_with('_') {
                    self.locals.push((word, seen));
                } else {
                    self.push(vec![word], RefShape::Either);
                }
            }
            "shorthand_field_identifier" => self.locals.push((self.word(n), Receiver::Unseen)),
            "scoped_identifier" => self.path(n, RefShape::Either),
            "tuple_struct_pattern" | "struct_pattern" => self.unpacked(n, &seen),
            "tuple_pattern" => {
                for (part, at) in positions(n, None) {
                    let taken = match at {
                        Some(at) => seen.clone().then(|on| Receiver::Field(on, Field::At(at))),
                        None => Receiver::Unseen,
                    };
                    self.pattern(part, taken);
                }
            }
            "reference_pattern" | "mut_pattern" | "ref_pattern" | "captured_pattern"
            | "or_pattern" => {
                for child in children(n).into_iter().filter(Node::is_named) {
                    self.pattern(child, seen.clone());
                }
            }
            kind if is_comment(kind) || is_literal(kind) => {}
            "macro_invocation" | "const_block" => self.visit(n),
            _ => {
                for child in children(n).into_iter().filter(Node::is_named) {
                    self.pattern(child, Receiver::Unseen);
                }
            }
        }
    }

    /// A tuple struct or struct pattern matched against a value of `seen`: each part takes the
    /// field of the struct or variant the pattern's path names.
    fn unpacked(&mut self, n: Node<'t>, seen: &Receiver) {
        let ty = n.child_by_field_name("type");
        if let Some(ty) = ty {
            self.path(ty, RefShape::Either);
        }
        let path = ty.and_then(|ty| self.written(ty));
        let taken = |field: Field| {
            (path.clone()).map_or(Receiver::Unseen, |path| {
                Receiver::Matched(Box::new(seen.clone()), path, field)
            })
        };
        for (part, at) in positions(n, ty) {
            if part.kind() != "field_pattern" {
                self.pattern(part, at.map_or(Receiver::Unseen, |at| taken(Field::At(at))));
                continue;
            }
            let name = part.child_by_field_name("name").map(|name| self.word(name));
            let field = name
                .clone()
                .map_or(Receiver::Unseen, |name| taken(Field::Named(name)));
            match (part.child_by_field_name("pattern"), name) {
                (Some(pattern), _) => self.pattern(pattern, field),
                (None, Some(name)) => self.locals.push((name, field)),
                (None, None) => {}
            }
        }
    }

    /// A macro's flat tokens: the functions, constants and macros they
    /// declare, kept, and their references.
    pub(super) fn tokens(&mut self, tree: Node<'t>) {
        let declared = macro_items(self.src, tree).into_iter();
        self.flat.extend(declared.filter(MacroItem::is_member));
        self.scan(tree);
    }

    /// Each path in a macro's flat tokens, a word called or in upper case,
    /// and each call on a value. A lone lower case word may be anything, so
    /// it does not count. A call on a value follows the chain of calls, fields
    /// and `?` before it, from a lone local, `self` or a called path.
    fn scan(&mut self, tree: Node<'t>) {
        let kids: Vec<Node<'t>> = children(tree)
            .into_iter()
            .filter(|k| !is_comment(k.kind()))
            .collect();
        let is_word = |k: Node<'t>| {
            matches!(
                k.kind(),
                "identifier" | "self" | "super" | "crate" | "metavariable" | "primitive_type"
            )
        };
        // The value a chain has reached, and the position of the token after it.
        let mut chain: Option<(usize, Receiver)> = None;
        let mut at = 0;
        while let Some(&kid) = kids.get(at) {
            if kid.kind() == "?" {
                chain = (chain.take())
                    .filter(|(end, _)| *end == at)
                    .map(|(_, value)| (at + 1, value.then(Receiver::Tried)));
                at += 1;
                continue;
            }
            if is_token_group(kid.kind()) {
                self.scan(kid);
                at += 1;
                continue;
            }
            if !is_word(kid) {
                at += 1;
                continue;
            }
            let start = at;
            let mut path = vec![self.word(kid)];
            while kids.get(at + 1).is_some_and(|k| k.kind() == "::")
                && kids.get(at + 2).copied().is_some_and(is_word)
            {
                path.push(self.word(kids[at + 2]));
                at += 2;
            }
            at += 1;
            let before = start.checked_sub(1).map(|b| kids[b]);
            let after = kids.get(at).copied();
            let called = after.is_some_and(|a| a.kind() == "token_tree" && opens(a, "("));
            if before.is_some_and(|b| b.kind() == ".") {
                let word = self.word(kid);
                // The value is a lone word: one that follows no `.` or `::`.
                let lone = start < 3 || !matches!(kids[start - 3].kind(), "." | "::");
                let on = start.checked_sub(2).map(|on| kids[on]);
                let on_self = on.is_some_and(|on| on.kind() == "self");
                let value = match (chain.take(), on) {
                    (Some((end, value)), _) if end + 1 == start => value,
                    _ if on_self => of_self(),
                    (_, Some(on)) if on.kind() == "identifier" && lone => {
                        self.local(&self.word(on))
                    }
                    _ => Receiver::Unseen,
                };
                if called || after.is_some_and(|a| a.kind() == "::") {
                    let (path, receiver) = if on_self {
                        (vec!["self".to_owned(), word.clone()], Receiver::Unseen)
                    } else {
                        (vec![word.clone()], value.clone())
                    };
                    self.push(path, RefShape::Method(receiver));
                    if called {
                        chain = Some((at + 1, value.then(|on| Receiver::Returned(on, word))));
                    }
                } else {
                    chain = Some((at, value.then(|on| Receiver::Field(on, Field::Named(word)))));
                }
            } else if before.is_some_and(|b| b.kind() == "::") {
                // After generics, as in `Vec::<u8>::new`.
            } else if after.is_some_and(|a| a.kind() == "!") {
                self.push_unbound(path, RefShape::Macro);
            } else if path.len() > 1 {
                if called && let Some(function) = self.unbound(path.clone()) {
                    chain = Some((at + 1, Receiver::Given(function)));
                }
                self.push_unbound(path, RefShape::Either);
            } else if kid.kind() == "identifier" {
                let word = &path[0];
                let upper = word.starts_with(char::is_uppercase);
                if (upper || called) && !self.is_local(word) {
                    let shape = if upper {
                        RefShape::Either
                    } else {
                        RefShape::Value
                    };
                    if called {
                        chain = Some((at + 1, Receiver::Given(path.clone())));
                    }
                    self.push(path, shape);
                }
            }
        }
    }

    fn push_unbound(&mut self, path: Vec<String>, shape: RefShape) {
        let first = &path[0];
        if !self.generics.contains(first) && (!first.starts_with('$') || first == "$crate") {
            self.push(path, shape);
        }
    }
}

/// The parts of the tuple or tuple struct pattern `n` but its path `ty`, a `_` among them, each
/// with its index, which a `..` before it hides.
fn positions<'t>(n: Node<'t>, ty: Option<Node<'t>>) -> Vec<(Node<'t>, Option<usize>)> {
    let mut at = Some(0);
    let mut out = Vec::new();
    for part in children(n) {
        let wildcard = part.kind() == "_";
        if !(part.is_named() || wildcard)
            || is_comment(part.kind())
            || Some(part.id()) == ty.map(|t| t.id())
        {
            continue;
        }
        out.push((part, at));
        at = at
            .filter(|_| part.kind() != "remaining_field_pattern")
            .map(|at| at + 1);
    }
    out
}

/// The value `self`, of the type `Self` names.
fn of_self() -> Receiver {
    let path = TypePath::new(vec![PathSegment::new("Self", Vec::new(), Vec::new())]);
    path.map_or(Receiver::Unseen, |path| Receiver::Of(CodeType::Path(path)))
}
