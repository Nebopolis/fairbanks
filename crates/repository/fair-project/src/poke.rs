//! The design tool's `poke`: each small change of a design made alone, and
//! those that no rule or type of it notices.

use std::fmt;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_base::FieldsSchema;
use fair_lang::{Design, EachBelow, Poked, Pokes, Poking};
use serde::{Deserialize, Serialize};

use crate::tool::no_such;
use crate::{Folder, NamedScope, Opening, ProjectAt, ProjectError, ToolRefused, ToolSaid, Wanted};

/// The words of a `poke`: a part of the design, or what its edit changed.
#[derive(Clone, Debug, clap::Args, Serialize, Deserialize, FieldsSchema)]
pub(crate) struct PokeArgs {
    /// The folder or node to change. Default: the whole design.
    scope: Option<NamedScope>,
    /// In place of a scope, only what the edit of the design left unnoticed: its nodes and those a changed rule reads.
    #[arg(long, conflicts_with = "scope")]
    #[serde(default)]
    changed: bool,
    /// The design directory before the edit, for `changed`. Default: the design where the branch forked.
    #[arg(long, requires = "changed")]
    base: Option<PathBuf>,
}

/// What the check says of the small changes of a design. Its `Display` is the text the tool prints, and it is sent as that phrase.
#[derive(Debug, fair_base::SaidPhrase)]
pub(crate) struct PokesSaid {
    /// None where the change since the design before touched nothing that a small change can.
    pokes: Option<Pokes>,
    /// How many more went unnoticed in the design before too.
    stood: usize,
}

impl fmt::Display for PokesSaid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(pokes) = &self.pokes else {
            return writeln!(
                f,
                "no small change to try: no node that one can change was edited"
            );
        };
        writeln!(f, "{pokes}")?;
        match self.stood {
            0 => Ok(()),
            stood => writeln!(f, "{stood} more went unnoticed before the edit too"),
        }
    }
}

/// `design` with a key for each node, a node of `since` under the key it has there.
fn keyed(design: &Design, since: Option<&Design>) -> Result<Design, fair_lang::Error> {
    let keyed = design.keyed_whole(since)?;
    Ok(keyed.unwrap_or_else(|| design.clone()))
}

/// What the check says of each small change of `poking` that `is_told` holds of, each asked by `each`.
fn met_where(
    poking: &Poking<'_>,
    each: EachBelow,
    is_told: impl Fn(&Poked) -> Result<bool, fair_lang::Error> + Sync,
) -> Result<Vec<Poked>, fair_lang::Error> {
    let met: Vec<OnceLock<_>> = (0..poking.count()).map(|_| OnceLock::new()).collect();
    each(met.len(), &|nth| {
        if let Some(slot) = met.get(nth) {
            slot.get_or_init(|| {
                let Some(one) = poking.poke(nth)? else {
                    return Ok(None);
                };
                Ok(is_told(&one)?.then_some(one))
            });
        }
    });
    let met = met.into_iter().filter_map(OnceLock::into_inner);
    let met: Vec<_> = met.collect::<Result<_, _>>()?;
    Ok(met.into_iter().flatten().collect())
}

/// The small changes of the part of `design` that `scope` names, of all of it when none.
fn poked(
    design: &Design,
    scope: Option<&NamedScope>,
    each: EachBelow,
) -> Result<ToolSaid, ProjectError> {
    let design = keyed(design, None)?;
    // A node is found by the key it has here, since one with no row yet has no other.
    let region = match scope.map(ToString::to_string) {
        None => None,
        Some(words) => match design.region(&words) {
            Ok(region) => Some(region),
            Err(_) => return Ok(ToolRefused::from(no_such(&words, Wanted::Region)).into()),
        },
    };
    let poking = design.poking(region.as_ref())?;
    if poking.count() == 0 {
        return Ok(ToolRefused::NOTHING_TO_POKE.into());
    }
    let met = met_where(&poking, each, |_| Ok(true))?;
    Ok(ToolSaid::poked(PokesSaid {
        pokes: Some(poking.reported(met)),
        stood: 0,
    }))
}

/// The small changes that the change from `before` to `design` can have left unnoticed, without those that went unnoticed there too.
fn poked_since(
    design: &Design,
    before: &Design,
    each: EachBelow,
) -> Result<ToolSaid, ProjectError> {
    let before = keyed(before, None)?;
    let design = keyed(design, Some(&before))?;
    let poking = design.poking_since(&before)?;
    if poking.count() == 0 {
        return Ok(ToolSaid::poked(PokesSaid {
            pokes: None,
            stood: 0,
        }));
    }
    let was = before.poking(None)?;
    let stood = AtomicUsize::new(0);
    let met = met_where(&poking, each, |one| {
        let is_new = !one.met.is_unnoticed() || !was.leaves(one)?;
        stood.fetch_add(usize::from(!is_new), Ordering::Relaxed);
        Ok(is_new)
    })?;
    Ok(ToolSaid::poked(PokesSaid {
        pokes: Some(poking.reported(met)),
        stood: stood.into_inner(),
    }))
}

impl Folder {
    /// What the check of the design of `at` says of the small changes that `words` ask for.
    pub(crate) fn poke(
        &self,
        at: &ProjectAt<'_>,
        words: &PokeArgs,
        opening: &Opening,
    ) -> Result<ToolSaid, ProjectError> {
        let PokeArgs {
            scope,
            changed,
            base,
        } = words;
        let said = if !changed && base.is_none() {
            poked(at.design(), scope.as_ref(), opening.each())
        } else if scope.is_some() {
            Ok(ToolRefused::POKES_ONE_OF_TWO.into())
        } else {
            match self.before(base.as_deref(), opening)? {
                Ok(before) => poked_since(at.design(), &before.design, opening.each()),
                Err(why) => Ok(ToolRefused::no_base(why).into()),
            }
        };
        Ok(said.unwrap_or_else(|why| ToolRefused::from(why).into()))
    }
}
