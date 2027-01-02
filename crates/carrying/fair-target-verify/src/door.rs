//! A small design the tests of this crate judge traces of: a door that opens, shuts and locks.

use std::sync::OnceLock;

use fair_base::{DesignFile, TextFile};
use fair_form::Format as _;
use fair_lang::{Declarations, Design, DesignFiles, DesignText, Kinds, MachineSpec, Std};

const DOOR: &str = "\
# fair
enum st = closed | open | locked
enum ev = unlatch | shut | lock
record door { state: st, bolted: bool = false }
effect bolts writes bolted
  rule r_bolts must then bolted' := true
machine life over door.state on ev initial closed terminal locked otherwise refuse
  closed on unlatch → open
  open on shut → closed
  closed on lock → locked do bolts
";

/// The design of the door with `old` of its text as `new`, and its nodes keyed as in every other.
pub(crate) fn door_with(old: &str, new: &str) -> Design {
    static IDS: OnceLock<DesignText> = OnceLock::new();
    let kinds = Kinds::new(Vec::new()).unwrap();
    let std = Std::load(&Declarations::new(kinds, Vec::new()).unwrap()).unwrap();
    let file = DesignFile::fair("door/door.fair".parse().unwrap());
    let read = |text: &str| DesignText::read_bytes(text.as_bytes()).unwrap();
    let ids = IDS.get_or_init(|| {
        let unkeyed = Design::load(&std, [(file.clone(), read(DOOR))].into_iter().collect());
        let minted = unkeyed.minted(None).unwrap();
        let ids = minted.files().get(&TextFile::Ids).cloned().flatten();
        ids.unwrap()
    });
    assert!(DOOR.contains(old), "{old}");
    let text = read(&DOOR.replace(old, new));
    let files: DesignFiles = [(file, text), (DesignFile::IDS, ids.clone())]
        .into_iter()
        .collect();
    Design::load(&std, files)
}

pub(crate) fn door() -> Design {
    door_with("", "")
}

/// The machine of `design`, which declares one.
pub(crate) fn machine_of(design: &Design) -> MachineSpec {
    let mut each = design.machines();
    assert_eq!(each.len(), 1);
    each.remove(0)
}
