//! The deck library: decks of well-known characters and bundles of decks.
//!
//! The on-disk / import-export JSON shape matches the Headcase web prototype,
//! so a library exported there can be imported here unchanged:
//!
//! ```json
//! {"decks":[{"id":"marvel","name":"Marvel movies","blurb":"…",
//!   "chars":[{"id":"thor","name":"Thor","aliases":["Thor Odinson"],
//!             "clues":["Is a god","Wields a hammer"],"obscure":false}]}],
//!  "bundles":[{"id":"game-night","name":"Game night","decks":["marvel","dc"]}]}
//! ```
//!
//! Everything here is pure data manipulation. Persistence lives in
//! [`crate::store`].

mod builtin;
mod edit;
mod error;
mod model;
mod text;

pub use builtin::builtin_library;
pub use edit::ImportSummary;
pub use error::CatalogError;
pub use model::{Bundle, Character, Deck, Library};
pub use text::{norm, slugify, split_list};
