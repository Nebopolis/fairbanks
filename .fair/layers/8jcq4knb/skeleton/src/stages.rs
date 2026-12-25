//! The crate's layers as one closed enum: each layer's name and value live here once, and a layer names another's stage by its variant.

use fair_lang::{CodeFolder, Covering, LayerName};
use fair_layer::engine::LayerOf;

use crate::bodies::BodiesLayer;
use crate::cli_docs::CliDocsLayer;
use crate::comments::CommentsLayer;
use crate::module_map::ModuleMap;
use crate::skeleton::Skeleton;
use crate::ties::Ties;

/// The layers of the code target's `crate` kind, in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum CodeLayer {
    /// The module map, which places the crate's nodes in its files.
    ModuleMap,
    /// The skeleton, which keeps the crate's tree of signatures in its part.
    Skeleton,
    /// The bodies, which write the crate's code.
    Bodies,
    /// The CLI help polish pass, active only on Rust crates declaring clap CLI types.
    CliDocs,
    /// The comments pass, which strips/builds the dossier and writes caller docs and maintainer notes.
    Comments,
    /// The ties pass, which ties the crate's nodes to its code.
    Ties,
}

impl CodeLayer {
    /// Every layer of the `crate` kind, in the order they run.
    pub(crate) const ALL: [CodeLayer; 6] = [
        CodeLayer::ModuleMap,
        CodeLayer::Skeleton,
        CodeLayer::Bodies,
        CodeLayer::CliDocs,
        CodeLayer::Comments,
        CodeLayer::Ties,
    ];

    /// Its layer name.
    pub(crate) const fn name(self) -> LayerName {
        todo!()
    }

    /// Its layer value.
    pub(crate) fn into_layer(self) -> Box<dyn LayerOf<CodeFolder, Covering>> {
        todo!()
    }
}
