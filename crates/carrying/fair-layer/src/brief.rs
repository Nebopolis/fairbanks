use fair_base::{CitedText, Render, TypedText};
use fair_lang::FindingCites;

/// An appendix's name in a brief: one line, not empty. Saved as its name, its word.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::SavedWord)]
pub struct Appendix(std::borrow::Cow<'static, str>);

/// Whether `name` names an appendix: one line, with more than white space.
const fn is_appendix(name: &str) -> bool {
    let bytes = name.as_bytes();
    let mut shown = false;
    let mut at = 0;
    while at < bytes.len() {
        if matches!(bytes[at], b'\n' | b'\r') {
            return false;
        }
        shown = shown || !bytes[at].is_ascii_whitespace();
        at += 1;
    }
    shown
}

/// The appendix a name names: one line, not empty.
impl std::str::FromStr for Appendix {
    type Err = fair_base::Unparsed;

    fn from_str(name: &str) -> Result<Appendix, fair_base::Unparsed> {
        if is_appendix(name) {
            Ok(Appendix(name.to_owned().into()))
        } else {
            Err(fair_base::Unparsed::new("appendix's name", name))
        }
    }
}

/// Its name.
impl fair_base::Word for Appendix {
    fn word(&self) -> impl std::fmt::Display + '_ {
        self.as_str()
    }
}

impl Appendix {
    /// The appendix `name` names, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(name: &'static str) -> Appendix {
        assert!(is_appendix(name), "an appendix's name is one line");
        Appendix(std::borrow::Cow::Borrowed(name))
    }

    /// Its name.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// Adds `text`, in `brief`'s teller's words, to this appendix of `brief`, after what it holds; empty text adds nothing.
    pub fn add_to(self, brief: &mut BriefText, text: CitedText<FindingCites>) {
        if text.is_empty() {
            return;
        }
        let said = crate::LayerWords::new(brief.by.clone(), text);
        match brief.appendices.iter_mut().find(|(held, _)| *held == self) {
            Some((_, held)) => held.push(said),
            None => brief.appendices.push((self, vec![said])),
        }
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
        BriefText {
            by,
            body: Vec::new(),
            appendices: Vec::new(),
        }
    }

    /// An empty brief of the crate `by`'s own, such as the engine's for a reader.
    #[must_use]
    pub fn of_crate(by: fair_base::OwnCrate) -> BriefText {
        BriefText::told_by(crate::Teller::from(by))
    }

    /// Adds `text`, in its teller's words, to what the worker must do.
    pub fn push(&mut self, text: CitedText<FindingCites>) {
        let said = crate::LayerWords::new(self.by.clone(), text);
        self.body.push(said);
    }

    /// Adds `words`, told by their own teller, such as the engine's lines, a layer's batch or a person's note in a layer's brief.
    pub fn push_own(&mut self, words: crate::LayerWords) {
        self.body.push(words);
    }
}

/// What the worker must do, then a line that names the appendices in order, then each under a line `Appendix: <name>`, each piece as its teller said it.
impl TypedText for BriefText {
    type Ref = FindingCites;

    fn render<T: Render<FindingCites> + ?Sized>(&self, to: &mut T) -> std::fmt::Result {
        for said in &self.body {
            said.render(to)?;
        }
        if self.appendices.is_empty() {
            return Ok(());
        }
        let names: Vec<&str> = (self.appendices.iter())
            .map(|(name, _)| name.as_str())
            .collect();
        to.text(&format!(
            "\nThe appendices follow, in this order: {}. Each starts with a line `Appendix: <name>`.\n",
            names.join(", ")
        ))?;
        for (name, held) in &self.appendices {
            to.text(&format!("\nAppendix: {}\n", name.as_str()))?;
            let mut lines = EndsLine {
                to: &mut *to,
                ended: false,
            };
            for said in held {
                said.render(&mut lines)?;
            }
            if !lines.ended {
                to.text("\n")?;
            }
        }
        Ok(())
    }
}

/// A renderer that hands each piece on, and records whether the last piece ended a line.
struct EndsLine<'t, T: ?Sized> {
    to: &'t mut T,
    ended: bool,
}

impl<T: Render<FindingCites> + ?Sized> Render<FindingCites> for EndsLine<'_, T> {
    fn text(&mut self, text: &str) -> std::fmt::Result {
        if !text.is_empty() {
            self.ended = text.ends_with('\n');
        }
        self.to.text(text)
    }

    fn reference(&mut self, to: &FindingCites) -> std::fmt::Result {
        self.ended = false;
        self.to.reference(to)
    }
}

/// The brief as a reader reads it plainly.
impl std::fmt::Display for BriefText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fair_base::Plainly(self).fmt(f)
    }
}
