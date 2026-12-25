use fair_base::{CitedText, Render, TypedText};
use fair_lang::FindingCites;

/// An appendix's name in a brief: one line, not empty. Saved as its name, its word.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::SavedWord)]
pub struct Appendix(std::borrow::Cow<'static, str>);

/// Whether `name` names an appendix: one line, with more than white space.
const fn is_appendix(name: &str) -> bool {
    todo!()
}

/// The appendix a name names: one line, not empty.
impl std::str::FromStr for Appendix {
    type Err = fair_base::Unparsed;

    fn from_str(name: &str) -> Result<Appendix, fair_base::Unparsed> {
        todo!()
    }
}

/// Its name.
impl fair_base::Word for Appendix {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

impl Appendix {
    /// The appendix `name` names, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(name: &'static str) -> Appendix {
        todo!()
    }

    /// Its name.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        todo!()
    }

    /// Adds `text`, in `brief`'s teller's words, to this appendix of `brief`, after what it holds; empty text adds nothing.
    pub fn add_to(self, brief: &mut BriefText, text: CitedText<FindingCites>) {
        todo!()
    }
}

/// A brief in two parts: what the worker must do, read first, and the named appendices it looks things up in, in the order first written. Its text is its teller's: a layer's brief is made by [`crate::TaskOver::new_brief`], stamped with the layer, and the engine's own by [`BriefText::of_crate`]; words another crate adds keep their own teller. It is the brief's words as they travel to the worker's session, which renders them ([`TypedText`]): what it must do, then a line that names the appendices in order, then each under a line `Appendix: <name>`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BriefText {
    by: crate::Teller,
    body: Vec<crate::LayerWords>,
    appendices: Vec<(Appendix, Vec<crate::LayerWords>)>,
}

impl BriefText {
    /// An empty brief whose text `by` tells.
    pub(crate) fn told_by(by: crate::Teller) -> BriefText {
        todo!()
    }

    /// An empty brief of the crate `by`'s own, such as the engine's for a reader.
    #[must_use]
    pub fn of_crate(by: fair_base::OwnCrate) -> BriefText {
        todo!()
    }

    /// Adds `text`, in its teller's words, to what the worker must do.
    pub fn push(&mut self, text: CitedText<FindingCites>) {
        todo!()
    }

    /// Adds `words`, told by their own teller, such as the engine's lines, a layer's batch or a person's note in a layer's brief.
    pub fn push_own(&mut self, words: crate::LayerWords) {
        todo!()
    }
}

/// What the worker must do, then a line that names the appendices in order, then each under a line `Appendix: <name>`, each piece as its teller said it.
impl TypedText for BriefText {
    type Ref = FindingCites;

    fn render<T: Render<FindingCites> + ?Sized>(&self, to: &mut T) -> std::fmt::Result {
        todo!()
    }
}

/// A renderer that hands each piece on, and records whether the last piece ended a line.
struct EndsLine<'t, T: ?Sized> {
    to: &'t mut T,
    ended: bool,
}

impl<T: Render<FindingCites> + ?Sized> Render<FindingCites> for EndsLine<'_, T> {
    fn text(&mut self, text: &str) -> std::fmt::Result {
        todo!()
    }

    fn reference(&mut self, to: &FindingCites) -> std::fmt::Result {
        todo!()
    }
}

/// The brief as a reader reads it plainly.
impl std::fmt::Display for BriefText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}
