//! What a Rust item states as structure, read from its node while the parse
//! lives: its type parameters, its signature, its fields, the type an alias
//! or a constant names, a trait's supertraits and an impl's type and trait.

use tree_sitter::Node;

use super::attrs::Attrs;
use super::nodes::{is_attribute, is_comment, visibility, visibility_of};
use crate::reader::shape::{Qualifier, Receiving};
use crate::reader::{
    CodeIdent, CodeParam, CodeSignature, CodeType, FieldShape, ImplShape, ItemShape, PathSegment,
    TypeParam, TypePath, Visibility, children, text,
};

/// The types of one item, read with the type parameters in scope.
pub(super) struct Shapes<'s, 'g> {
    src: &'s str,
    /// The type parameters of the item and of the items around it.
    generics: &'g [String],
}

impl<'s, 'g> Shapes<'s, 'g> {
    pub(super) fn new(src: &'s str, generics: &'g [String]) -> Self {
        Shapes { src, generics }
    }

    /// What the item `node` states as structure, none for a kind that
    /// states none.
    pub(super) fn of(&self, node: Node<'_>) -> Option<ItemShape> {
        let generics = || self.params(node).into_boxed_slice();
        let shape = match node.kind() {
            "function_item" | "function_signature_item" => ItemShape::Fn(self.signature(node)),
            "struct_item" | "union_item" => ItemShape::Fields {
                generics: generics(),
                fields: self.fields(node.child_by_field_name("body")).into(),
            },
            "enum_variant" => ItemShape::Fields {
                generics: Box::new([]),
                fields: self.fields(node.child_by_field_name("body")).into(),
            },
            "enum_item" => ItemShape::Variants {
                generics: generics(),
            },
            "type_item" => ItemShape::Alias {
                generics: generics(),
                to: self.field_type(node, "type"),
            },
            "const_item" | "static_item" => ItemShape::Value(self.field_type(node, "type")),
            "trait_item" => ItemShape::Trait {
                generics: generics(),
                supertraits: self.bounds(node.child_by_field_name("bounds")).into(),
            },
            "impl_item" => ItemShape::Impl(ImplShape::new(
                self.params(node),
                self.field_type(node, "type"),
                node.child_by_field_name("trait")
                    .and_then(|tr| self.path(tr)),
            )),
            _ => return None,
        };
        Some(shape)
    }

    /// The type in the field `field` of `node`, unread where there is none.
    fn field_type(&self, node: Node<'_>, field: &str) -> CodeType {
        node.child_by_field_name(field)
            .map_or(CodeType::Unread, |ty| self.ty(ty))
    }

    /// The item's own type parameters, each with the bounds its `where`
    /// clause adds.
    fn params(&self, node: Node<'_>) -> Vec<TypeParam> {
        let declared = node.child_by_field_name("type_parameters");
        let mut params: Vec<TypeParam> = (declared.map_or_else(Vec::new, children).into_iter())
            .filter(|param| param.kind() == "type_parameter")
            .filter_map(|param| {
                let name = text(self.src, param.child_by_field_name("name")?);
                Some(TypeParam::new(
                    name,
                    self.bounds(param.child_by_field_name("bounds")),
                ))
            })
            .collect();
        let clause = children(node)
            .into_iter()
            .find(|child| child.kind() == "where_clause");
        for predicate in clause.map_or_else(Vec::new, children) {
            if predicate.kind() != "where_predicate" {
                continue;
            }
            let Some(left) = predicate.child_by_field_name("left") else {
                continue;
            };
            let named = CodeIdent::new(text(self.src, left));
            let bounds = self.bounds(predicate.child_by_field_name("bounds"));
            if let Some(param) = params.iter_mut().find(|param| param.name == named) {
                param.bind(bounds);
            }
        }
        params
    }

    /// The traits a bound list names, lifetimes and `?Sized` left out.
    fn bounds(&self, node: Option<Node<'_>>) -> Vec<TypePath> {
        let mut out = Vec::new();
        for bound in node.map_or_else(Vec::new, children) {
            let bound = match bound.kind() {
                "higher_ranked_trait_bound" => bound.child_by_field_name("type"),
                _ => Some(bound),
            };
            let Some(bound) = bound else {
                continue;
            };
            if bound.kind() == "function_type" {
                out.extend(
                    bound
                        .child_by_field_name("trait")
                        .and_then(|tr| self.path(tr)),
                );
            } else {
                out.extend(self.path(bound));
            }
        }
        out
    }

    /// A function's signature.
    fn signature(&self, node: Node<'_>) -> CodeSignature {
        let modifiers = children(node)
            .into_iter()
            .find(|child| child.kind() == "function_modifiers")
            .map_or_else(Vec::new, children);
        let contains = |word: &str| modifiers.iter().any(|m| m.kind() == word);
        let qualifier = if contains("const") {
            Qualifier::Const
        } else if contains("async") {
            Qualifier::Async
        } else {
            Qualifier::Plain
        };
        let mut receiver = None;
        let mut ordinary_borrow = false;
        let mut params = Vec::new();
        let list = node.child_by_field_name("parameters");
        for param in list.map_or_else(Vec::new, children) {
            match param.kind() {
                "self_parameter" => {
                    let parts = children(param);
                    ordinary_borrow = !parts.iter().any(|part| part.kind() == "lifetime");
                    let by_ref = parts.iter().any(|part| part.kind() == "&");
                    let mutable = parts.iter().any(|part| part.kind() == "mutable_specifier");
                    receiver = Some(match (by_ref, mutable) {
                        (true, true) => Receiving::Unique,
                        (true, false) => Receiving::Shared,
                        (false, _) => Receiving::Owned,
                    });
                }
                "parameter" => {
                    let pattern = param.child_by_field_name("pattern");
                    let ty = self.field_type(param, "type");
                    if pattern.is_some_and(|p| p.kind() == "self") {
                        receiver = Some(match &ty {
                            _ if ty.writes_through() => Receiving::Unique,
                            CodeType::Ref { .. } => Receiving::Shared,
                            _ => Receiving::Owned,
                        });
                        continue;
                    }
                    let name =
                        (pattern.filter(|p| p.kind() == "identifier")).map(|p| text(self.src, p));
                    params.push(CodeParam::new(name, ty));
                }
                _ => {}
            }
        }
        let result = (node.child_by_field_name("return_type"))
            .map(|ty| self.ty(ty))
            .filter(|ty| !ty.is_unit());
        let direct_inherent = self.generics.is_empty()
            && (receiver.is_none()
                || (ordinary_borrow && node.child_by_field_name("type_parameters").is_none()))
            && modifiers.iter().all(|m| m.kind() == "const")
            && node
                .parent()
                .and_then(|body| body.parent())
                .is_some_and(|owner| {
                    owner.kind() == "impl_item"
                        && owner.child_by_field_name("trait").is_none()
                        && owner
                            .child_by_field_name("type")
                            .is_some_and(|ty| ty.kind() != "generic_type")
                });
        CodeSignature::new(
            self.params(node),
            receiver,
            params,
            result,
            qualifier,
            direct_inherent,
        )
    }

    /// The fields of a struct's, a union's or a variant's body, named or
    /// in order.
    fn fields(&self, body: Option<Node<'_>>) -> Vec<FieldShape> {
        let Some(body) = body else {
            return Vec::new();
        };
        let mut out = Vec::new();
        match body.kind() {
            "field_declaration_list" => {
                for field in children(body) {
                    if field.kind() != "field_declaration" {
                        continue;
                    }
                    let name = field.child_by_field_name("name").map(|n| text(self.src, n));
                    let visibility = visibility_of(field).unwrap_or(Visibility::PRIVATE);
                    out.push(FieldShape::new(
                        name,
                        visibility,
                        self.field_type(field, "type"),
                        Attrs::before(self.src, field).conditional(),
                    ));
                }
            }
            "ordered_field_declaration_list" => {
                let mut modifier = None;
                for part in children(body) {
                    let kind = part.kind();
                    if kind == "visibility_modifier" {
                        modifier = Some(part);
                    } else if part.is_named() && !is_attribute(kind) && !is_comment(kind) {
                        let stated = modifier.take();
                        out.push(FieldShape::new(
                            None,
                            stated.map_or(Visibility::PRIVATE, visibility),
                            self.ty(part),
                            Attrs::before(self.src, stated.unwrap_or(part)).conditional(),
                        ));
                    }
                }
            }
            _ => {}
        }
        out
    }

    /// The type `node` writes.
    pub(super) fn ty(&self, node: Node<'_>) -> CodeType {
        match node.kind() {
            "type_identifier" | "primitive_type" | "scoped_type_identifier" | "generic_type" => {
                let Some(path) = self.path(node) else {
                    return CodeType::Unread;
                };
                match path.single_bare_name() {
                    Some(one) if self.generics.iter().any(|g| g == one) => {
                        CodeType::Param(CodeIdent::new(one))
                    }
                    _ => CodeType::Path(path),
                }
            }
            "reference_type" => {
                let mut mutable = false;
                let mut static_ref = false;
                for part in children(node) {
                    match part.kind() {
                        "mutable_specifier" => mutable = true,
                        "lifetime" => static_ref = text(self.src, part) == "'static",
                        _ => {}
                    }
                }
                CodeType::reference(mutable, static_ref, self.field_type(node, "type"))
            }
            "array_type" => CodeType::slice(
                self.field_type(node, "element"),
                node.child_by_field_name("length").is_some(),
            ),
            "tuple_type" => CodeType::tuple(
                (children(node).into_iter())
                    .filter(|part| part.is_named() && !is_comment(part.kind()))
                    .map(|part| self.ty(part))
                    .collect(),
            ),
            "unit_type" => CodeType::tuple(Vec::new()),
            "never_type" => CodeType::Never,
            "dynamic_type" | "abstract_type" => {
                CodeType::bounds(self.traits(node.child_by_field_name("trait")))
            }
            "bounded_type" => {
                let parts: Vec<Node<'_>> = children(node)
                    .into_iter()
                    .filter(|part| part.is_named() && part.kind() != "lifetime")
                    .collect();
                let traits: Vec<TypePath> = (parts.into_iter())
                    .flat_map(|part| match part.kind() {
                        "dynamic_type" | "abstract_type" => {
                            self.traits(part.child_by_field_name("trait"))
                        }
                        _ => self.traits(Some(part)),
                    })
                    .collect();
                CodeType::bounds(traits)
            }
            _ => CodeType::Unread,
        }
    }

    /// The traits one bound of `impl` or `dyn` names.
    fn traits(&self, node: Option<Node<'_>>) -> Vec<TypePath> {
        let Some(node) = node else {
            return Vec::new();
        };
        match node.kind() {
            "bounded_type" => (children(node).into_iter())
                .filter(Node::is_named)
                .flat_map(|part| self.traits(Some(part)))
                .collect(),
            "higher_ranked_trait_bound" => self.traits(node.child_by_field_name("type")),
            "function_type" => (node
                .child_by_field_name("trait")
                .and_then(|tr| self.path(tr)))
            .into_iter()
            .collect(),
            _ => self.path(node).into_iter().collect(),
        }
    }

    /// The path a type node names, each segment with its arguments.
    fn path(&self, node: Node<'_>) -> Option<TypePath> {
        let mut segments = Vec::new();
        self.segments(node, &mut segments)?;
        TypePath::new(segments)
    }

    fn segments(&self, node: Node<'_>, out: &mut Vec<PathSegment>) -> Option<()> {
        match node.kind() {
            "type_identifier" | "primitive_type" | "identifier" | "crate" | "self" | "super"
            | "metavariable" => {
                out.push(PathSegment::new(
                    text(self.src, node),
                    Vec::new(),
                    Vec::new(),
                ));
            }
            "scoped_type_identifier" | "scoped_identifier" => {
                match node.child_by_field_name("path") {
                    Some(path) => self.segments(path, out)?,
                    None if children(node).first().is_some_and(|c| c.kind() == "::") => {
                        out.push(PathSegment::new("::", Vec::new(), Vec::new()));
                    }
                    None => {}
                }
                let name = node.child_by_field_name("name")?;
                out.push(PathSegment::new(
                    text(self.src, name),
                    Vec::new(),
                    Vec::new(),
                ));
            }
            "generic_type" => {
                self.segments(node.child_by_field_name("type")?, out)?;
                self.arguments(node.child_by_field_name("type_arguments"), out.last_mut()?);
            }
            _ => return None,
        }
        Some(())
    }

    /// Record when a lifetime or constant prevents proving a full signature.
    fn arguments(&self, node: Option<Node<'_>>, segment: &mut PathSegment) {
        let (mut args, mut bindings) = (Vec::new(), Vec::new());
        for arg in node.map_or_else(Vec::new, children) {
            match arg.kind() {
                "type_binding" => {
                    let Some(name) = arg.child_by_field_name("name") else {
                        continue;
                    };
                    let ty = self.field_type(arg, "type");
                    bindings.push((text(self.src, name).into(), ty));
                }
                kind if !arg.is_named() || is_comment(kind) => {}
                "lifetime" if text(self.src, arg) == "'_" => {}
                "lifetime" | "block" | "trait_bounds" => segment.omitted_args = true,
                kind if kind.ends_with("_literal") => segment.omitted_args = true,
                _ => args.push(self.ty(arg)),
            }
        }
        segment.args = args.into();
        segment.bindings = bindings.into();
    }
}
