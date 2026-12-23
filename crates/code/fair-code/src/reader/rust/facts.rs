//! What a Rust file states of its items beside their signatures, read once
//! while its parse is alive: a constant's value, and the members of an
//! enum, struct or variant with how serde and a command line spell them. A
//! constant or function the code names is found by its symbol among the
//! file's items, by the address the items keep of it.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use fair_base::{Decimal, Digits, Has, Sign};
use fair_form::Format as _;
use tree_sitter::Node;

use super::attrs::{Attrs, MemberForm, Serde, clap_name, steps};
use super::items::{NodeAt, Parsed};
use super::names::IntType;
use super::nodes::{is_comment, type_name};
use crate::reader::facts::Stated;
use crate::reader::items::Address;
use crate::reader::{
    CodeConst, CodeField, CodeItem, CodeItems, CodeMember, MemberKind, Parsing, Symbol, children,
    item_kind, text,
};

/// How many constants deep one value may name others before the reader stops.
const DEPTH: usize = 8;

/// The items of `parsed`, a parse of `src`, each with what it states beside
/// its signature, a fragment parsed through `parsing`.
pub(super) fn state(parsed: Parsed<'_>, src: &str, parsing: &Parsing) -> CodeItems {
    let stated: Vec<(Address, Stated)> = {
        let file = File {
            src,
            parsed: &parsed,
            parsing,
            typed: OnceCell::new(),
            arms: OnceCell::new(),
        };
        (parsed.items.addressed())
            .filter_map(|(at, item)| {
                let stated = file.stated(&at, item)?;
                Some((at, stated))
            })
            .collect()
    };
    let mut items = parsed.items;
    for (at, stated) in stated {
        items.state(&at, stated);
    }
    items
}

/// A Rust file's text and items with its parse, for the one reading of what
/// its items state.
struct File<'f, 't> {
    src: &'f str,
    parsed: &'f Parsed<'t>,
    parsing: &'f Parsing,
    /// The address of each item by its steps as code names it through a
    /// type, the first of two, made the first time a name is not found as
    /// written.
    typed: OnceCell<BTreeMap<Vec<String>, Address>>,
    /// The file's match arms that map a text to a variant, read the first
    /// time an enum's words are asked for.
    arms: OnceCell<Vec<Arm<'f>>>,
}

impl<'f, 't> File<'f, 't> {
    fn items(&self) -> &CodeItems {
        &self.parsed.items
    }

    /// The node the item at `at` was read from.
    fn node(&self, at: &Address) -> Option<Node<'t>> {
        self.parsed.node(at).node()
    }

    /// What `item`, at `at`, states beside its signature, when it states
    /// anything.
    fn stated(&self, at: &Address, item: &CodeItem) -> Option<Stated> {
        let (members, value) = match item.kind().facts::<Beside>().states {
            States::Members => (self.members(at, item).unwrap_or_default(), None),
            States::Value | States::InputValue => (Vec::new(), self.value_of(at, item, 0)),
            States::Nothing => return None,
        };
        (!members.is_empty() || value.is_some()).then_some(Stated { members, value })
    }

    /// The value of a constant, a static, or a macro call that goes by a
    /// constant in its input.
    fn value_of(&self, at: &Address, item: &CodeItem, depth: usize) -> Option<CodeConst> {
        match item.kind().facts::<Beside>().states {
            States::Value => match self.parsed.node(at) {
                NodeAt::Node(node) => self
                    .values(self.src, depth)
                    .of(node.child_by_field_name("value")?),
                NodeAt::Tokens(value) => self.value_text(self.src.get(value.clone())?, depth),
                NodeAt::Flat => None,
            },
            // A macro call goes by the first item in its input, and states its value.
            States::InputValue => {
                let name = item.name_str()?;
                let (member, first) = (item.members().iter().enumerate()).find(|(_, member)| {
                    member.kind().facts::<Beside>().goes_by && member.name_str() == Some(name)
                })?;
                self.value_of(&at.member(member), first, depth)
            }
            States::Members | States::Nothing => None,
        }
    }

    /// The value of an expression written as text, read in this file.
    fn value_text(&self, expression: &str, depth: usize) -> Option<CodeConst> {
        // An expression a macro's flat tokens or an attribute hold has no parse of its own.
        let source = format!("const V: i64 = {expression};");
        let tree = self.parsing.rust(&source)?;
        let item = children(tree.root_node()).into_iter().next()?;
        self.values(&source, depth)
            .of(item.child_by_field_name("value")?)
    }

    /// The item code names by `path`, with its address: the one of that
    /// symbol, else the one it names through a type.
    fn named_item(&self, path: &str) -> Option<(&Address, &CodeItem)> {
        let written: Symbol = path.parse().ok()?;
        let at = (self.items().address(&written))
            .or_else(|| self.typed().get(&written.written_words()))?;
        Some((at, self.items().at(at)?))
    }

    /// The address of each item by its steps as code names it through a type.
    fn typed(&self) -> &BTreeMap<Vec<String>, Address> {
        self.typed.get_or_init(|| {
            let mut out = BTreeMap::new();
            for (at, item) in self.items().addressed() {
                if let Some(symbol) = item.symbol() {
                    out.entry(symbol.typed_words()).or_insert(at);
                }
            }
            out
        })
    }

    /// The value of the constant this file declares at `path`.
    fn named(&self, path: &str, depth: usize) -> Option<CodeConst> {
        let (at, item) = self.named_item(path)?;
        (depth < DEPTH).then(|| self.value_of(at, item, depth + 1))?
    }

    /// The value of the tail expression of the function at `path`.
    fn returned(&self, path: &str) -> Option<CodeConst> {
        let (at, _) = self.named_item(path)?;
        self.values(self.src, 0).of(self.tail(at)?)
    }

    /// The expression the body of the function at `at` ends with.
    fn tail(&self, at: &Address) -> Option<Node<'t>> {
        let body = self.node(at)?.child_by_field_name("body")?;
        operands(body).pop()
    }

    fn values<'v>(&'v self, src: &'v str, depth: usize) -> Values<'v, 'f, 't> {
        Values {
            file: self,
            src,
            depth,
        }
    }

    /// The variants of the enum `item`, at `at`, or the fields of the
    /// struct or of the variant, each with how serde and a command line
    /// spell it.
    fn members(&self, at: &Address, item: &CodeItem) -> Option<Vec<CodeMember>> {
        let src = self.src;
        let node = self.node(at)?;
        // A variant `Enum::Variant` with fields holds them as a struct does, as clap's subcommands do.
        let owner = match item.kind().facts::<Beside>().states {
            States::Members if item.kind().is_variant() => self.node(&at.owner()?)?,
            States::Members => node,
            States::Value | States::InputValue | States::Nothing => return None,
        };
        let body = node.child_by_field_name("body")?;
        let named = if body.kind() == "enum_variant_list" {
            MemberForm::Variant
        } else {
            MemberForm::Field
        };
        let outer = Attrs::before(src, owner);
        let serde = Serde::of(src, node);
        let clap = outer.derives(&["Parser", "Args", "Subcommand"]);
        let owner_name = owner.child_by_field_name("name").map(|n| text(src, n));
        let words = match (owner_name, named) {
            (Some(name), MemberForm::Variant) if !clap => self.words(name),
            (Some(_) | None, MemberForm::Variant | MemberForm::Field) => BTreeMap::new(),
        };
        let defaults = if item.kind().facts::<Beside>().defaults {
            self.defaults(item)
        } else {
            BTreeMap::new()
        };
        // A variant is an item of its own, read once; a field is none.
        let nodes: Vec<Node<'t>> = match named {
            MemberForm::Variant => (item.members().iter().enumerate())
                .filter(|(_, member)| member.kind().is_variant())
                .filter_map(|(place, _)| self.node(&at.member(place)))
                .collect(),
            MemberForm::Field => (children(body).into_iter())
                .filter(|m| m.kind() == "field_declaration")
                .collect(),
        };
        let mut out = Vec::new();
        for member in nodes {
            let Some(name) = member.child_by_field_name("name") else {
                continue;
            };
            let name = text(src, name).to_owned();
            let own = Attrs::before(src, member);
            let given = |path, key| own.value(path, key).or_else(|| own.value("clap", key));
            let cli = if clap {
                match named {
                    MemberForm::Variant => {
                        given("command", "name").or_else(|| Some(clap_name(&name)))
                    }
                    MemberForm::Field
                        if own.has_key("arg", "long") || own.has_key("clap", "long") =>
                    {
                        given("arg", "long").or_else(|| Some(clap_name(&name)))
                    }
                    MemberForm::Field => None,
                }
            } else {
                words.get(&name).cloned()
            };
            let kind = match named {
                MemberForm::Variant => MemberKind::Variant,
                MemberForm::Field => MemberKind::Field(CodeField {
                    default: (given("arg", "default_value").map(CodeConst::Text))
                        .or_else(|| {
                            given("arg", "default_value_t").and_then(|v| self.value_text(&v, 0))
                        })
                        .or_else(|| {
                            own.value("serde", "default")
                                .and_then(|f| self.returned(&f))
                        })
                        .or_else(|| defaults.get(&name).cloned()),
                    ty: (member.child_by_field_name("type"))
                        .map_or_default(|t| text(src, t).split_whitespace().collect()),
                    flatten: serde.flattens(&own),
                }),
            };
            out.push(CodeMember {
                serde: serde.spells(&own, &name, named),
                name,
                cli,
                kind,
            });
        }
        Some(out)
    }

    /// The value the `Default` impl of the struct `item` gives each field it
    /// writes out.
    fn defaults(&self, item: &CodeItem) -> BTreeMap<String, CodeConst> {
        let Some(name) = item.name_str() else {
            return BTreeMap::new();
        };
        let symbol = item
            .symbol()
            .and_then(|s| s.trait_member("Default", "default"));
        let found = symbol.and_then(|symbol| self.items().address(&symbol));
        let Some(value) = found.and_then(|at| self.tail(at)) else {
            return BTreeMap::new();
        };
        let built = (value.kind() == "struct_expression")
            .then(|| value.child_by_field_name("name"))
            .flatten()
            .is_some_and(|n| [name, "Self"].contains(&text(self.src, n)));
        let fields = value.child_by_field_name("body").filter(|_| built);
        let values = self.values(self.src, 0);
        let fields = fields.map_or_else(Vec::new, children).into_iter();
        fields
            .filter(|f| f.kind() == "field_initializer")
            .filter_map(|f| {
                let field = text(self.src, f.child_by_field_name("field")?).to_owned();
                Some((field, values.of(f.child_by_field_name("value")?)?))
            })
            .collect()
    }

    /// The word each variant of the enum `name` is read by, where a `match`
    /// on a text maps one to it: the arm's first text.
    fn words(&self, name: &str) -> BTreeMap<String, String> {
        let arms = self.arms.get_or_init(|| {
            (self.parsed.arms.iter())
                .filter_map(|&arm| Arm::read(self.src, arm))
                .collect()
        });
        let mut out = BTreeMap::new();
        for arm in arms.iter().filter(|arm| arm.owner == name) {
            out.entry(arm.variant.to_owned())
                .or_insert_with(|| arm.word.clone());
        }
        out
    }
}

/// A match arm that maps a text to a variant, as an enum's words read it:
/// the arm's first text, and the variant its value gives, `Name::V` or, in
/// an impl of the enum, `Self::V`, alone or as the one argument of `Some` or
/// `Ok`.
struct Arm<'s> {
    word: String,
    /// The enum the path names: `Name`, or for `Self`, the type of the impl
    /// it stands in.
    owner: String,
    variant: &'s str,
}

impl<'s> Arm<'s> {
    /// What `arm` maps, when it maps a text to a variant.
    fn read(src: &'s str, arm: Node<'_>) -> Option<Arm<'s>> {
        let pattern = arm.child_by_field_name("pattern")?;
        let word = texts(src, pattern)?.into_iter().next()?;
        let value = arm.child_by_field_name("value")?;
        let value = match value.kind() {
            "call_expression" => {
                let function = text(src, value.child_by_field_name("function")?);
                let [argument] = operands(value.child_by_field_name("arguments")?)[..] else {
                    return None;
                };
                matches!(function, "Some" | "Ok").then_some(argument)?
            }
            _ => value,
        };
        if value.kind() != "scoped_identifier" {
            return None;
        }
        let owner = match text(src, value.child_by_field_name("path")?) {
            "Self" => {
                let mut at = value.parent();
                let found = loop {
                    let node = at?;
                    if node.kind() == "impl_item" {
                        break node;
                    }
                    at = node.parent();
                };
                type_name(src, found.child_by_field_name("type")?)
            }
            path => path.to_owned(),
        };
        let variant = text(src, value.child_by_field_name("name")?);
        Some(Arm {
            word,
            owner,
            variant,
        })
    }
}

/// A string or byte string literal's value, a `concat!` of them, or such a
/// text made a `String`.
fn text_of(src: &str, node: Node<'_>) -> Option<String> {
    let literal = text(src, node);
    match node.kind() {
        "string_literal" | "raw_string_literal" if literal.starts_with('b') => {
            let bytes = litrs::ByteStringLit::parse(literal).ok()?;
            let text = crate::reader::read::SourceText::read_bytes(bytes.value()).ok()?;
            Some(text.0)
        }
        "string_literal" | "raw_string_literal" => {
            Some(litrs::StringLit::parse(literal).ok()?.value().to_owned())
        }
        "macro_invocation"
            if node
                .child_by_field_name("macro")
                .is_some_and(|m| text(src, m) == "concat") =>
        {
            let tree = children(node)
                .into_iter()
                .find(|n| n.kind() == "token_tree")?;
            operands(tree)
                .into_iter()
                .map(|t| text_of(src, t))
                .collect()
        }
        "call_expression" => {
            let function = node.child_by_field_name("function")?;
            let arguments = operands(node.child_by_field_name("arguments")?);
            match (function.kind(), &arguments[..]) {
                ("scoped_identifier", [text]) if steps(src, function) == ["String", "from"] => {
                    text_of(src, *text)
                }
                ("field_expression", []) => {
                    let method = text(src, function.child_by_field_name("field")?);
                    matches!(method, "into" | "to_owned" | "to_string")
                        .then(|| text_of(src, function.child_by_field_name("value")?))?
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The texts a pattern matches, when it is texts alone.
fn texts(src: &str, pattern: Node<'_>) -> Option<Vec<String>> {
    match pattern.kind() {
        "match_pattern" => texts(src, pattern.child(0)?),
        "or_pattern" => {
            let parts = operands(pattern).into_iter().map(|p| texts(src, p));
            Some(parts.collect::<Option<Vec<_>>>()?.concat())
        }
        _ => Some(vec![text_of(src, pattern)?]),
    }
}

/// Reads constant values in one source, naming the constants of a file.
struct Values<'a, 'f, 't> {
    file: &'a File<'f, 't>,
    src: &'a str,
    depth: usize,
}

impl Values<'_, '_, '_> {
    /// An expression's value: a literal, a text or a list of texts, a
    /// duration, an integer, or a constant of the file it names.
    fn of(&self, node: Node<'_>) -> Option<CodeConst> {
        if let Some(t) = text_of(self.src, node) {
            return Some(CodeConst::Text(t));
        }
        let literal = text(self.src, node);
        match node.kind() {
            "boolean_literal" => litrs::BoolLit::parse(literal)
                .ok()
                .map(|b| CodeConst::Bool(b.value())),
            "char_literal" => litrs::CharLit::parse(literal)
                .ok()
                .map(|c| CodeConst::Text(c.value().to_string())),
            "float_literal" => ratio(literal).map(CodeConst::Ratio),
            "reference_expression" => self.of(node.child_by_field_name("value")?),
            "array_expression" => (operands(node).into_iter())
                .map(|e| text_of(self.src, e))
                .collect::<Option<_>>()
                .map(CodeConst::Texts),
            "call_expression" => {
                let function = node.child_by_field_name("function")?;
                let [argument] = operands(node.child_by_field_name("arguments")?)[..] else {
                    return None;
                };
                let n = self.int(argument)?;
                let per = match duration(self.src, function)?.as_str() {
                    "from_millis" => 1,
                    "from_secs" => 1_000,
                    "from_mins" => 60_000,
                    "from_hours" => 3_600_000,
                    _ => return None,
                };
                n.checked_mul(per).map(CodeConst::Millis)
            }
            "scoped_identifier" if duration(self.src, node).as_deref() == Some("ZERO") => {
                Some(CodeConst::Millis(0))
            }
            "identifier" | "scoped_identifier" => (self.int(node).map(CodeConst::Int))
                .or_else(|| self.file.named(literal, self.depth)),
            _ => self.int(node).map(CodeConst::Int),
        }
    }

    /// An integer: literals, `+ - * / % << >> & | ^`, a cast to an integer
    /// type as Rust casts it, an integer type's `MIN`, `MAX` or `BITS`, and a
    /// constant of the file it names.
    fn int(&self, node: Node<'_>) -> Option<i128> {
        let literal = text(self.src, node);
        match node.kind() {
            "integer_literal" => {
                let value = litrs::IntegerLit::parse(literal).ok()?.value::<u128>()?;
                i128::try_from(value).ok()
            }
            "parenthesized_expression" => match operands(node)[..] {
                [inner] => self.int(inner),
                _ => None,
            },
            "unary_expression" if literal.starts_with('-') => match operands(node)[..] {
                [inner] => self.int(inner)?.checked_neg(),
                _ => None,
            },
            "binary_expression" => {
                let left = self.int(node.child_by_field_name("left")?)?;
                let right = self.int(node.child_by_field_name("right")?)?;
                let shift = u32::try_from(right).ok();
                match text(self.src, node.child_by_field_name("operator")?) {
                    "+" => left.checked_add(right),
                    "-" => left.checked_sub(right),
                    "*" => left.checked_mul(right),
                    "/" => left.checked_div(right),
                    "%" => left.checked_rem(right),
                    "<<" => left.checked_mul(2i128.checked_pow(shift?)?),
                    ">>" => left.checked_shr(shift?),
                    "&" => Some(left & right),
                    "|" => Some(left | right),
                    "^" => Some(left ^ right),
                    _ => None,
                }
            }
            "type_cast_expression" => {
                let to = IntType::named(text(self.src, node.child_by_field_name("type")?))?;
                to.cast(self.int(node.child_by_field_name("value")?)?)
            }
            "scoped_identifier" | "identifier" => {
                let bound = || {
                    let ty = IntType::named(text(self.src, node.child_by_field_name("path")?))?;
                    match text(self.src, node.child_by_field_name("name")?) {
                        "MIN" => Some(ty.min()),
                        "MAX" => ty.max(),
                        "BITS" => Some(ty.bits.into()),
                        _ => None,
                    }
                };
                bound().or_else(|| match self.file.named(literal, self.depth)? {
                    CodeConst::Int(n) => Some(n),
                    CodeConst::Ratio(_)
                    | CodeConst::Millis(_)
                    | CodeConst::Bool(_)
                    | CodeConst::Text(_)
                    | CodeConst::Texts(_) => None,
                })
            }
            _ => None,
        }
    }
}

/// The step a path takes past `Duration`, as `from_secs` in
/// `std::time::Duration::from_secs`.
fn duration(src: &str, path: Node<'_>) -> Option<String> {
    let mut steps = steps(src, path);
    let last = steps.pop()?;
    (steps.last()? == "Duration").then_some(last)
}

/// A float literal's number, exact, as written.
fn ratio(literal: &str) -> Option<Decimal> {
    let float = litrs::FloatLit::parse(literal).ok()?;
    // Rust parts digits with `_` anywhere, which a run of digits does not hold.
    let digits = |part: &str| Digits::read(&part.replace('_', ""))?.ok();
    let fraction = match float.fractional_part() {
        Some(f) if !f.is_empty() => Some(digits(f)?),
        _ => None,
    };
    let exponent = match float.exponent_part().get(1..) {
        Some(e) if !e.is_empty() => {
            let (sign, run) = Sign::split(e);
            Some((sign, digits(run)?))
        }
        _ => None,
    };
    Decimal::written(digits(float.integer_part())?, fraction, exponent).ok()
}

impl IntType {
    fn min(self) -> i128 {
        match (self.signed, self.bits) {
            (false, _) => 0,
            (true, 128) => i128::MIN,
            (true, bits) => -(1i128 << (bits - 1)),
        }
    }

    /// None for `u128::MAX`, which no `i128` holds.
    fn max(self) -> Option<i128> {
        match (self.signed, self.bits) {
            (true, 128) => Some(i128::MAX),
            (false, 128) => None,
            (true, bits) => Some((1i128 << (bits - 1)) - 1),
            (false, bits) => Some((1i128 << bits) - 1),
        }
    }

    /// `n as` this type, wrapped as Rust wraps it.
    fn cast(self, n: i128) -> Option<i128> {
        if self.bits == 128 {
            return (self.signed || n >= 0).then_some(n);
        }
        let span = 1i128 << self.bits;
        let low = n.rem_euclid(span);
        Some(if self.signed && Some(low) > self.max() {
            low - span
        } else {
            low
        })
    }
}

/// A node's named children, with no comments.
fn operands(node: Node<'_>) -> Vec<Node<'_>> {
    children(node)
        .into_iter()
        .filter(|k| k.is_named() && !is_comment(k.kind()))
        .collect()
}

/// What an item of a kind states beside its signature.
#[derive(Clone, Copy)]
struct Beside {
    /// What it states.
    states: States,
    /// Whether its fields' defaults are read: a struct's.
    defaults: bool,
    /// Whether a macro call goes by it, the first constant of its input.
    goes_by: bool,
}

/// What an item states beside its signature.
#[derive(Clone, Copy)]
enum States {
    /// Its members: a struct's fields, an enum's variants, a variant's
    /// fields.
    Members,
    /// Its value: a constant's or a static's.
    Value,
    /// The value of the constant its input goes by: a macro call's.
    InputValue,
    /// Nothing.
    Nothing,
}

/// One row per kind of item, each column a field of [`Beside`].
macro_rules! beside {
    ($($kind:ident: $states:ident, $defaults:literal, $goes:literal;)*) => {$(
        impl Has<Beside> for item_kind::$kind {
            const FACTS: Beside = Beside {
                states: States::$states,
                defaults: $defaults,
                goes_by: $goes,
            };
        }
    )*};
}

beside! {
    Function: Nothing, false, false;
    Method: Nothing, false, false;
    Test: Nothing, false, false;
    Struct: Members, true, false;
    Union: Nothing, false, false;
    Enum: Members, false, false;
    Variant: Members, false, false;
    Trait: Nothing, false, false;
    Impl: Nothing, false, false;
    TypeAlias: Nothing, false, false;
    Const: Value, false, true;
    Static: Value, false, false;
    Module: Nothing, false, false;
    Macro: Nothing, false, false;
    MacroCall: InputValue, false, false;
    ExternBlock: Nothing, false, false;
    Use: Nothing, false, false;
    Other: Nothing, false, false;
}
