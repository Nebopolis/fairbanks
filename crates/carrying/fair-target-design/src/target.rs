use fair_base::Name;
use fair_lang::{Covering, FieldType, KindDecl, KindField, KindName, PlainFolder};
use fair_layer::{AnyKind, Target, TargetKind};

use crate::layers::OnDesign;

/// What the design is for and where its sources lie.
pub(crate) static ABOUT: KindField = KindField {
    name: fair_base::fixed!(Name, "about"),
    ty: FieldType::text(),
    about: "what the design is for, and the files or addresses that say how things really are",
};

/// A design that workers question and build on, and that ships nothing by itself.
static DESIGN: KindDecl<PlainFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "design"),
    about: "a design that workers question and build on as it stands, whether or not anything is built from it",
    fields: &[&ABOUT],
    scope: Covering,
    form: PlainFolder,
    codes: &[],
};

/// The design target, whose one kind is `design`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Design;

impl Target for Design {
    fn kinds(&self) -> Vec<AnyKind> {
        vec![
            TargetKind {
                decl: &DESIGN,
                layers: vec![
                    Box::new(OnDesign::critique()),
                    Box::new(OnDesign::build_on()),
                ],
                rows: Vec::new(),
                indexer: None,
                kept: fair_base::fixed!(Name, "designs"),
            }
            .into_any(),
        ]
    }
}
