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
    let mut out = Vec::new();
    if let Some(tree) = parsing.proto(src) {
        declared(src, tree.root_node(), &mut Vec::new(), &mut out);
    }
    let all: Vec<&str> = out.iter().flat_map(|found| found.tokens.clone()).collect();
    NamedFile::of(out, ".", ShortHash::of(all.join(" ")))
}

/// Adds the messages and enums declared directly in `holder` under the
/// steps `above`, each before those nested in it.
fn declared<'s>(
    src: &'s str,
    holder: Node<'_>,
    above: &mut Vec<Box<str>>,
    out: &mut Vec<Found<'s>>,
) {
    for node in children(holder) {
        let (kind, named, body) = match node.kind() {
            "message" => (ProtoKind::Message, "message_name", "message_body"),
            "enum" => (ProtoKind::Enum, "enum_name", "enum_body"),
            // A part that does not parse may hold items that do.
            "ERROR" => {
                declared(src, node, above, out);
                continue;
            }
            _ => continue,
        };
        let Some(name) = child(node, named).and_then(|n| child(n, "identifier")) else {
            continue;
        };
        above.push(text(src, name).into());
        let body = child(node, body);
        out.push(Found {
            naming: Naming {
                steps: above.as_slice().into(),
                line: line(name.start_position().row),
                declares: Some(Declares {
                    kind,
                    members: body.map_or_else(Vec::new, |body| members(src, body)),
                }),
            },
            tokens: tokens(src, node, &["comment"], &["string"]),
        });
        if let Some(body) = body {
            declared(src, body, above, out);
        }
        above.pop();
    }
}

/// The names of a message's fields, a oneof's and a group's among them, or
/// of an enum's values.
fn members(src: &str, body: Node<'_>) -> Vec<String> {
    let mut out = Vec::new();
    for node in children(body) {
        let name = match node.kind() {
            "field" | "map_field" | "oneof_field" | "enum_field" => child(node, "identifier"),
            "group" => child(node, "message_name").and_then(|n| child(n, "identifier")),
            "oneof" => {
                out.extend(members(src, node));
                continue;
            }
            _ => None,
        };
        out.extend(name.map(|name| text(src, name).to_owned()));
    }
    out
}

/// The first child of `node` of the kind `kind`.
fn child<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    children(node).into_iter().find(|n| n.kind() == kind)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fair_base::{Cell, RepoPath};

    use crate::ItemFacts;
    use crate::reader::{Facts, testing};

    #[test]
    fn messages_and_enums_read_with_nested_names_and_oneof_fields() {
        let src = "syntax = \"proto3\";\n// a job\nmessage Job {\n  string key = 1; // the key\n  map<string, int64> counts = 2;\n  oneof result { Done done = 3; Failed failed = 4 [deprecated = true]; }\n  reserved 5;\n  enum State { STATE_UNSPECIFIED = 0; STATE_QUEUED = 1; }\n}\nservice Jobs { rpc Submit (Job) returns (Job) { option idempotency_level = IDEMPOTENT; } }\n";
        let at = fair_base::fixed!(RepoPath, "api/jobs.proto");
        let code = testing::reading(BTreeMap::from([(at.clone(), src.to_owned())]));
        let file = code.read(&at).unwrap().unwrap();
        let members = |name: &str| match file
            .find(&name.parse::<Cell>().unwrap())
            .map(|item| item.facts())
        {
            Some(ItemFacts(Facts::Proto { members, .. })) => members,
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(members("Job"), ["key", "counts", "done", "failed"]);
        assert_eq!(members("Job.State"), ["STATE_UNSPECIFIED", "STATE_QUEUED"]);
        assert!(file.find(&"Jobs".parse::<Cell>().unwrap()).is_none());
    }
}
