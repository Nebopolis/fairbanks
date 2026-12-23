//! The words the shared types are written in, which verification tables, writer claims, and
//! judge rulings read and write.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use fair_base::Unparsed;

use crate::{Direction, Failure, ItemPath, TestKind, TestTarget, Verdict};

impl fmt::Display for TestKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TestKind::Inline => "inline",
            TestKind::Crate => "crate",
            TestKind::Integration => "integration",
        })
    }
}

impl FromStr for TestKind {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<TestKind, Unparsed> {
        match word {
            "inline" => Ok(TestKind::Inline),
            "crate" => Ok(TestKind::Crate),
            "integration" => Ok(TestKind::Integration),
            _ => Err(Unparsed::new("test kind", word)),
        }
    }
}

/// `lib`, `test:<file>`, `bin:<name>` or `compile-fail`.
impl fmt::Display for TestTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TestTarget::Lib => f.write_str("lib"),
            TestTarget::Test(file) => write!(f, "test:{file}"),
            TestTarget::Bin(name) => write!(f, "bin:{name}"),
            TestTarget::CompileFail => f.write_str("compile-fail"),
        }
    }
}

impl FromStr for TestTarget {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<TestTarget, Unparsed> {
        match word.split_once(':') {
            None if word == "lib" => Ok(TestTarget::Lib),
            None if word == "compile-fail" => Ok(TestTarget::CompileFail),
            Some(("test", file)) => Ok(TestTarget::Test(file.to_owned())),
            Some(("bin", name)) => Ok(TestTarget::Bin(name.to_owned())),
            _ => Err(Unparsed::new("test target", word)),
        }
    }
}

/// `<krate>::<path>`.
impl fmt::Display for ItemPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}::{}", self.krate.display(), self.path)
    }
}

impl FromStr for ItemPath {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<ItemPath, Unparsed> {
        let (krate, path) = word
            .split_once("::")
            .ok_or_else(|| Unparsed::new("item path", word))?;
        Ok(ItemPath {
            krate: PathBuf::from(krate),
            path: path.to_owned(),
        })
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Direction::Wrong => "wrong",
            Direction::Permitted => "permitted",
        })
    }
}

impl FromStr for Direction {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<Direction, Unparsed> {
        match word {
            "wrong" => Ok(Direction::Wrong),
            "permitted" => Ok(Direction::Permitted),
            _ => Err(Unparsed::new("patch direction", word)),
        }
    }
}

impl Verdict {
    /// Its call: `upheld`, `slip`, `contrived`, `typed:<type>` or `overturned`.
    #[must_use]
    pub fn call(&self) -> String {
        match self {
            Verdict::Upheld(_) => "upheld".to_owned(),
            Verdict::Slip(_) => "slip".to_owned(),
            Verdict::Contrived(_) => "contrived".to_owned(),
            Verdict::Typed { by, .. } => format!("typed:{by}"),
            Verdict::Overturned(_) => "overturned".to_owned(),
        }
    }

    /// Its rationale.
    #[must_use]
    pub fn rationale(&self) -> &str {
        match self {
            Verdict::Upheld(why)
            | Verdict::Slip(why)
            | Verdict::Contrived(why)
            | Verdict::Typed { why, .. }
            | Verdict::Overturned(why) => why,
        }
    }

    /// The verdict on a patch of `direction` whose call is `call`, with the rationale `why`.
    ///
    /// # Errors
    /// `call` is not `slip`, `contrived`, `typed:<type>` or `overturned` for a wrong patch, nor
    /// `upheld` or `overturned` for a permitted one.
    pub fn read(direction: Direction, call: &str, why: String) -> Result<Verdict, Unparsed> {
        let typed = (call.strip_prefix("typed:").map(str::trim)).filter(|by| !by.is_empty());
        if let (Direction::Wrong, Some(by)) = (direction, typed) {
            return Ok(Verdict::Typed {
                by: by.to_owned(),
                why,
            });
        }
        match (direction, call) {
            (_, "overturned") => Ok(Verdict::Overturned(why)),
            (Direction::Wrong, "slip") => Ok(Verdict::Slip(why)),
            (Direction::Wrong, "contrived") => Ok(Verdict::Contrived(why)),
            (Direction::Permitted, "upheld") => Ok(Verdict::Upheld(why)),
            (Direction::Wrong, _) => Err(Unparsed::new("verdict on a wrong patch", call)),
            (Direction::Permitted, _) => Err(Unparsed::new("verdict on a permitted patch", call)),
        }
    }
}

impl Failure {
    /// Its call: `code` where the code is at fault, `test` where the test is.
    #[must_use]
    pub fn call(&self) -> &'static str {
        match self {
            Failure::Code(_) => "code",
            Failure::Test(_) => "test",
        }
    }

    /// Its rationale.
    #[must_use]
    pub fn rationale(&self) -> &str {
        match self {
            Failure::Code(why) | Failure::Test(why) => why,
        }
    }

    /// The ruling whose call is `call`, with the rationale `why`.
    ///
    /// # Errors
    /// `call` is neither `code` nor `test`.
    pub fn read(call: &str, why: String) -> Result<Failure, Unparsed> {
        match call {
            "code" => Ok(Failure::Code(why)),
            "test" => Ok(Failure::Test(why)),
            _ => Err(Unparsed::new("ruling on a failure on the real code", call)),
        }
    }
}
