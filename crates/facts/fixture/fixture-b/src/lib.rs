//! The rustc driver's fixture: an impl of a trait, a match over an enum, and the calls, writes and type paths the lift reads.

/// An enum of the fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A unit variant.
    A,
    /// A tuple variant.
    B(u8),
    /// A struct variant.
    C {
        /// Its field.
        x: u8,
    },
}

/// A positional field destructured.
pub struct Destructured(pub u8);

/// A positional field built.
pub struct Built(pub u8);

/// A trait the fixture implements twice.
pub trait Named {
    /// Its name.
    fn name(&self) -> String;
}

impl Named for Kind {
    fn name(&self) -> String {
        String::from("kind")
    }
}

/// A match with a catch-all.
pub fn decide(kind: Kind) -> u8 {
    match kind {
        Kind::A => 0,
        Kind::B(n) => n,
        Kind::C { .. } => 9,
    }
}

/// Destructures one positional field and builds another.
pub fn positional(destructured: Destructured) -> Built {
    let Destructured(value) = destructured;
    Built(value)
}

/// A second type that implements the trait.
pub struct Other;

impl Named for Other {
    fn name(&self) -> String {
        String::new()
    }
}

/// A match over the enum, with a binding as its catch-all, and a call through the trait.
pub fn other(kind: Kind) -> u8 {
    let named = kind.name().len();
    match kind {
        Kind::A => u8::try_from(named).unwrap_or(0),
        other => decide(other),
    }
}

/// A count the lift's sites write, and an enum it holds.
pub struct Counter {
    /// The count.
    count: u8,
    /// The enum.
    kind: Kind,
    /// The enum it held before, if any.
    last: Option<Kind>,
}

impl Counter {
    /// Writes the count.
    pub fn bump(&mut self) {
        self.count = self.count.wrapping_add(1);
    }

    /// The count, lent to be written.
    pub fn count_mut(&mut self) -> &mut u8 {
        &mut self.count
    }

    /// One callee called in each branch on another receiver: each call made sometimes, its callee always.
    pub fn either(&self, other: &Counter, first: bool) -> usize {
        let name = if first {
            self.kind.name()
        } else {
            other.kind.name()
        };
        name.len()
    }
}

/// A trait whose impl names its associated type by `Self::Held`.
pub trait Holds {
    /// What it holds.
    type Held;
    /// It.
    fn held(&self) -> Self::Held;
}

impl Holds for Counter {
    type Held = Kind;

    fn held(&self) -> Self::Held {
        self.kind
    }
}

/// A call of each kind: made always and tried, made always and lent `&mut`, made sometimes, made unless a `?` returned through a trait object, through a trait to an impl with a receiver from a field, and a function passed as a value.
pub fn calls(counter: &mut Counter, named: &dyn Named, again: bool) -> Result<u8, u8> {
    let first = tried(again)?;
    counter.bump();
    if again {
        counter.bump();
    }
    let _ = named.name();
    let _ = counter.kind.name();
    let doubled = [first].map(double);
    Ok(doubled[0])
}

/// A call made in each branch, so always; a receiver below a field, in a variant; a write through the borrow a call returns; and a call made after an explicit `return Err`, so unless an error returned.
pub fn returned(counter: &mut Counter, again: bool) -> Result<u8, u8> {
    let first = if again { double(1) } else { double(2) };
    if let Some(last) = &counter.last {
        let _ = last.name();
    }
    *counter.count_mut() = first;
    if again {
        return Err(u8::from(again));
    }
    counter.bump();
    Ok(first)
}

/// A result a `?` takes.
fn tried(again: bool) -> Result<u8, u8> {
    if again { Ok(1) } else { Err(0) }
}

/// A function passed as a value.
pub fn double(value: u8) -> u8 {
    value.wrapping_mul(2)
}

/// Calls `Counter::bump` directly in one arm and through a helper that always calls it in the other.
pub fn direct_or_helper(counter: &mut Counter, direct: bool) {
    if direct {
        counter.bump();
    } else {
        bump_helper(counter);
    }
}

/// Helper that always calls `Counter::bump`.
fn bump_helper(counter: &mut Counter) {
    counter.bump();
}
