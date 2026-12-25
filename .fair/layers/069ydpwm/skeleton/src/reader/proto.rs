//! The proto reader: the messages and enums a `.proto` file declares, a
//! nested one by its dotted name, `Outer.Inner`, read from tree-sitter's
//! parse with no import resolved.

use fair_base::ShortHash;
use tree_sitter::Node;

use super::stepped::{Declares, Found, NamedFile, Naming};
use super::{Parsing, ProtoKind, children, line, text, tokens};

/// The messages and enums of a `.proto` file, in order, as far as it
/// parses through `parsing`. Its whole is the hash of its items' tokens.
#[must_use]
pub(super) fn items(src: &str, parsing: &Parsing) -> NamedFile {
    todo!()
}

/// Adds the messages and enums declared directly in `holder` under the
/// steps `above`, each before those nested in it.
fn declared<'s>(
    src: &'s str,
    holder: Node<'_>,
    above: &mut Vec<Box<str>>,
    out: &mut Vec<Found<'s>>,
) {
    todo!()
}

/// The names of a message's fields, a oneof's and a group's among them, or
/// of an enum's values.
fn members(src: &str, body: Node<'_>) -> Vec<String> {
    todo!()
}

/// The first child of `node` of the kind `kind`.
fn child<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fair_base::{Cell, RepoPath};

    use crate::ItemFacts;
    use crate::reader::{Facts, testing};

    #[test]
    fn messages_and_enums_read_with_nested_names_and_oneof_fields() {
        todo!()
    }
}
