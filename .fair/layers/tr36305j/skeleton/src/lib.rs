//! The one tiling rule: a layer's work starts whole for one unit and splits at the next bound below while a tile is over its room. A caller describes its structure as a tree of [`Part`]s in the structure's order, gives the room one tile holds and the tiles that stand from the last cut, and [`Part::cut`] cuts it into [`Tile`]s, the one shape of a tile: its parts and its bound. The cut decides which parts share a tile, when a settled tile over its room is cut again, and which new tile goes on from a settled one. A part's key is the caller's own type.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// A tree of parts and its cut into tiles.
mod part;
/// A tile and what a cut gives of it.
mod tile;

pub use part::Part;
pub use tile::{Cut, Root, Tile};
