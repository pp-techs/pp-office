//! pp-office core: the workbook model, its edits, and how replicas stay equal.
//!
//! Compiles to native code (server, tools) and to WebAssembly (browser).

pub mod a1;
mod csv;
pub mod doc;
pub mod ops;
pub mod room;
pub mod session;
pub mod transform;
pub mod view;
#[cfg(feature = "xlsx")]
pub mod xlsx;
#[cfg(feature = "xlsx")]
mod xlsx_objects;

pub use ironcalc_base::function_names;
pub use doc::{Doc, Extras, Receipt};
pub use ops::{CellWrite, Op, OpError, Rect, SheetId};
pub use room::{Room, Sequenced, SubmitError};
pub use session::{Outgoing, Session, SyncError};
