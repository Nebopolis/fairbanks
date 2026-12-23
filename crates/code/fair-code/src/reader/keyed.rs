//! Files a row names an item in by a key its format writes: a protobuf
//! file's messages and enums, a Python, Java, Kotlin, C++ or TypeScript
//! file's items by their names within it, a JSON file's values by pointer,
//! and a file of no format, which a row names whole.

use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU32;

use fair_base::{FileOf, Files, FilesAs as _, RepoPath, ShortHash, Unreadable};
use fair_form::{Fault, Format, Json, Raw};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use super::outline::OutlineLanguage;
use super::stepped::{NamedFile, NamedItem};
use super::{Facts, ItemFacts, Parsing, proto};

/// A file read for the items a row names in it by a key, in its format.
pub(super) enum KeyedFile {
    /// A protobuf file, or a source file of a language read for its
    /// outline: its items by the steps of their names.
    Named(NamedFile),
    /// A JSON file: an item is a JSON pointer.
    Json(JsonValues),
    /// A file of no format the reader knows, which holds no item: its hash.
    Plain(ShortHash),
}

/// An item a keyed file holds.
#[derive(Clone)]
pub(super) enum KeyedItem<'f> {
    /// A named item, and the file that names it.
    Named(&'f NamedFile, &'f NamedItem),
    /// A JSON value, by the pointer that found it, with its hash.
    Json(Box<str>, ShortHash),
}

/// A JSON file as a row names its values: the hash of each value's compact JSON, an object's keys in order, by its JSON pointer, and the whole file's.
pub(super) struct JsonValues {
    whole: ShortHash,
    below: BTreeMap<Box<str>, ShortHash>,
}

impl<'de> serde::Deserialize<'de> for JsonValues {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<JsonValues, D::Error> {
        let mut below = BTreeMap::new();
        let whole = Pointed {
            at: String::new(),
            hashes: &mut below,
        }
        .deserialize(from)?;
        Ok(JsonValues {
            whole: ShortHash::of(whole),
            below,
        })
    }
}

/// One value at its pointer `at`, read into its compact JSON, which records the hash of every value under it.
struct Pointed<'h> {
    at: String,
    hashes: &'h mut BTreeMap<Box<str>, ShortHash>,
}

impl Pointed<'_> {
    /// The value at `step` under this one, as RFC 6901 escapes the step.
    fn below(&mut self, step: &str) -> Pointed<'_> {
        let step = step.replace('~', "~0").replace('/', "~1");
        Pointed {
            at: format!("{}/{step}", self.at),
            hashes: self.hashes,
        }
    }

    /// The value `compact` this one holds, its hash recorded under its pointer.
    fn held(self, compact: String) -> String {
        if !self.at.is_empty() {
            self.hashes
                .insert(self.at.into(), ShortHash::of(compact.as_str()));
        }
        compact
    }
}

/// A scalar's compact JSON.
fn compact<E: de::Error>(value: &impl serde::Serialize) -> Result<String, E> {
    serde_json::to_string(value).map_err(E::custom)
}

impl<'de> DeserializeSeed<'de> for Pointed<'_> {
    type Value = String;

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<String, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Pointed<'_> {
    type Value = String;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<String, E> {
        Ok(self.held("null".to_owned()))
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<String, E> {
        Ok(self.held(value.to_string()))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<String, E> {
        Ok(self.held(value.to_string()))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<String, E> {
        Ok(self.held(value.to_string()))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<String, E> {
        let text = compact(&value)?;
        Ok(self.held(text))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<String, E> {
        let text = compact(&value)?;
        Ok(self.held(text))
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut items: A) -> Result<String, A::Error> {
        let mut parts = Vec::new();
        while let Some(part) = items.next_element_seed(self.below(&parts.len().to_string()))? {
            parts.push(part);
        }
        Ok(self.held(format!("[{}]", parts.join(","))))
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut fields: A) -> Result<String, A::Error> {
        let mut parts: BTreeMap<String, String> = BTreeMap::new();
        while let Some(key) = fields.next_key::<String>()? {
            let part = fields.next_value_seed(self.below(&key))?;
            parts.insert(key, part);
        }
        let mut entries = Vec::with_capacity(parts.len());
        for (key, part) in parts {
            entries.push(format!("{}:{part}", compact::<A::Error>(&key)?));
        }
        Ok(self.held(format!("{{{}}}", entries.join(","))))
    }
}

impl KeyedFile {
    /// The file at `path` among `files`, read in its format through
    /// `parsing`, or `None` when no file is there. A file of a language
    /// [`super::outline::OutlineLanguage::of`] knows is read for its outline.
    /// A JSON file that does not parse, and a proto file or a file of an
    /// outline's language that is not text, is a file of no format.
    ///
    /// # Errors
    /// The file does not read.
    pub(super) fn read(
        files: &dyn Files,
        path: &RepoPath,
        parsing: &Parsing,
    ) -> Result<Option<KeyedFile>, Unreadable> {
        let read = match path.extension() {
            Some("proto") => present(path, files.read_as::<TextData>(path)?)?
                .map(|data| data.read(|src, _| proto::items(src, parsing))),
            Some("json") => present(path, files.read_as::<JsonData>(path)?)?.map(|data| data.0),
            _ => match OutlineLanguage::of(path) {
                Some(language) => present(path, files.read_as::<TextData>(path)?)?
                    .map(|data| data.read(|src, whole| language.outline(src, whole, parsing))),
                None => present(path, files.read_as::<PlainData>(path)?)?.map(|data| data.0),
            },
        };
        Ok(read)
    }

    /// The item `key` names: a named item as [`NamedFile::find`] finds it,
    /// or a JSON value by its pointer.
    pub(super) fn find(&self, key: &str) -> Option<KeyedItem<'_>> {
        match self {
            KeyedFile::Named(file) => file.find(key).map(|item| KeyedItem::Named(file, item)),
            KeyedFile::Json(values) => {
                let found = if key.is_empty() {
                    Some(values.whole)
                } else {
                    values.below.get(key).copied()
                };
                found.map(|hash| KeyedItem::Json(key.into(), hash))
            }
            KeyedFile::Plain(_) => None,
        }
    }

    /// The item whose own name is `name`, as [`KeyedItem::name`] gave it:
    /// the file finding again a name it gave, which no cell rule reads.
    pub(super) fn named(&self, name: &str) -> Option<KeyedItem<'_>> {
        match self {
            KeyedFile::Named(file) => file.named(name).map(|item| KeyedItem::Named(file, item)),
            KeyedFile::Json(_) | KeyedFile::Plain(_) => self.find(name),
        }
    }

    /// The whole file's hash: of a proto file's items' tokens, of a JSON
    /// file's value, or of the bytes, an outline's file's among them.
    pub(super) fn hash(&self) -> ShortHash {
        match self {
            KeyedFile::Named(file) => file.whole,
            KeyedFile::Json(values) => values.whole,
            KeyedFile::Plain(hash) => *hash,
        }
    }
}

/// The value a read found, `None` where no file is there.
///
/// # Errors
/// The file is there and is not of the form.
pub(super) fn present<F: Format<Fault = Fault>>(
    path: &RepoPath,
    read: FileOf<F>,
) -> Result<Option<F>, Unreadable> {
    read.present()
        .map_err(|why| Unreadable::undecodable(path, fair_base::said!(&why)))
}

/// A JSON file read as its value, or, where it does not parse, as a file of no format.
struct JsonData(KeyedFile);

impl Format for JsonData {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<JsonData, Fault> {
        Ok(JsonData(match Json::<JsonValues>::read(raw) {
            Ok(Json(value)) => KeyedFile::Json(value),
            Err(_) => KeyedFile::Plain(ShortHash::of(raw.bytes())),
        }))
    }
}

/// A file of no format, read as its hash.
struct PlainData(KeyedFile);

impl Format for PlainData {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainData, Fault> {
        Ok(PlainData(KeyedFile::Plain(ShortHash::of(raw.bytes()))))
    }
}

/// A proto or source file as text with the hash of its bytes, or, where it
/// is not text, as a file of no format.
enum TextData {
    Text(String, ShortHash),
    Bytes(ShortHash),
}

impl TextData {
    /// The file read through `named`, given its text and the hash of its bytes.
    fn read(self, named: impl FnOnce(&str, ShortHash) -> NamedFile) -> KeyedFile {
        match self {
            TextData::Text(src, whole) => KeyedFile::Named(named(&src, whole)),
            TextData::Bytes(whole) => KeyedFile::Plain(whole),
        }
    }
}

impl Format for TextData {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<TextData, Fault> {
        let whole = ShortHash::of(raw.bytes());
        Ok(match raw.text() {
            Ok(src) => TextData::Text(src.to_owned(), whole),
            Err(_) => TextData::Bytes(whole),
        })
    }
}

impl KeyedItem<'_> {
    /// The name the file knows it by: a named item's steps joined by the
    /// file's separator, or a JSON value's pointer.
    pub(super) fn name(&self) -> Box<str> {
        match self {
            KeyedItem::Named(file, item) => file.name_of(item),
            KeyedItem::Json(pointer, _) => pointer.clone(),
        }
    }

    /// Its hash: of a named item's tokens, or of a JSON value.
    pub(super) fn hash(&self) -> ShortHash {
        match self {
            KeyedItem::Named(_, item) => item.hash,
            KeyedItem::Json(_, hash) => *hash,
        }
    }

    /// What it states: a proto item's kind and members, else its own name
    /// and line, or the pointer of a JSON value.
    pub(super) fn facts(&self) -> ItemFacts {
        ItemFacts(match self {
            KeyedItem::Named(_, item) => match &item.naming.declares {
                Some(declares) => Facts::Proto {
                    kind: declares.kind,
                    members: declares.members.clone(),
                },
                None => Facts::Named {
                    name: self.name(),
                    line: item.naming.line,
                },
            },
            KeyedItem::Json(pointer, _) => Facts::Value {
                pointer: pointer.clone(),
            },
        })
    }

    /// The line its file declares its name on, counted from one. A JSON
    /// value, which a pointer names, has none.
    pub(super) fn line(&self) -> Option<NonZeroU32> {
        match self {
            KeyedItem::Named(_, item) => Some(item.naming.line),
            KeyedItem::Json(..) => None,
        }
    }
}
