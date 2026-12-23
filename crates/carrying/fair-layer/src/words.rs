//! The words of a change's carrying: a layer's refusals, advice, batches
//! and briefs, and the rows a layer, the engine or a worker opens. They
//! name what a finding names, and their teller is a crate, a layer or a
//! sender.

use fair_base::{OwnCrate, Sent, WordsOf};
use fair_lang::{FindingCites, LayerName};

/// The words of a change's carrying, by their teller.
pub type LayerWords = WordsOf<FindingCites, Teller>;

/// Plain-English prose style rubric for documentation passes.
pub const PLAIN_PROSE_STYLE: &str = "Write plain technical English:\n\
- Keep sentences short, about 20 words. Use active voice and the present tense.\n\
- Use plain verbs such as is, has, adds, sets and returns. Do not use inflated verbs or filler words such as delve, pivotal, crucial, robust, seamless, comprehensive, enhance, leverage, foster, underscore or streamline.\n\
- Do not use em-dashes. Do not join clauses with a semicolon. Split the sentence instead.\n\
- Use one term for one concept, the design's own term, and write code names in backticks.\n\
- Do not hard-wrap a paragraph: keep each paragraph and each list item on one line.\n\
- Use a list or a table only for content that is a list or a table, such as the values of an enum.\n\
- Describe the project as it is. Leave out history, plans and how the design was written.\n";

/// Each teller, which only [`Teller`]'s own answers match.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tells {
    /// A crate, in its own words.
    Crate(OwnCrate),
    /// A layer, which only this crate's face stamps on what its target writes.
    Layer(LayerName),
    /// A worker or a person.
    Sent(Sent),
}

/// Who tells words of a change's carrying: a crate, a layer or a sender. Made by `From` of an [`OwnCrate`] or a [`Sent`]; a layer is a teller only where this crate's face stamps the layer a target writes for, through [`Teller::layer`]; a saved mark of a layer reads back as that layer, the rows file's teller cell. A reader asks it, through [`fair_base::Citation`] and [`fair_base::Word`], its phrase, its kind and its mark's word, and none reads its kind's value.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Teller(Tells);

impl Teller {
    /// The layer `layer`, as the teller of what its target writes: the face's stamp, which no other crate makes.
    pub(crate) fn layer(layer: LayerName) -> Teller {
        Teller(Tells::Layer(layer))
    }
}

/// A crate tells its own words.
impl From<OwnCrate> for Teller {
    fn from(by: OwnCrate) -> Teller {
        Teller(Tells::Crate(by))
    }
}

/// A worker or a person tells what it sent.
impl From<Sent> for Teller {
    fn from(by: Sent) -> Teller {
        Teller(Tells::Sent(by))
    }
}

fair_base::citation_sum!(Teller(Tells) {
    Crate(OwnCrate),
    Layer(LayerName),
    Sent(Sent),
});
