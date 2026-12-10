//! Small pictures of documents, for a host application's file list: the first
//! page of a text document, the start of a workbook's content.
//!
//! This is not the editor. At this size what matters is the shape of the page,
//! its headings, tables, colours and pictures, so layout is approximate. Text
//! is drawn from the bundled fonts, never the machine's, so Vietnamese comes
//! out the same everywhere.

mod canvas;
mod fonts;
mod grid;
mod page;

use pp_office_core::Doc;
use pp_office_text::model::{Block, PageSetup};

/// Goes up when the same document would be drawn differently, so that stored
/// pictures are drawn again.
pub const VERSION: u32 = 2;

/// The long edge of a picture, in pixels: enough for a card on a high density
/// screen.
pub const EDGE: u32 = 640;

/// The first page of a text document, as a PNG with the paper's proportions.
/// `image` gives the bytes of a picture by its `src`.
pub fn text_document(blocks: &[Block], setup: &PageSetup, image: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    page::draw(blocks, setup, image)?.png()
}

/// Where the content of a workbook's first visible sheet begins, as a 16:9 PNG.
pub fn workbook(doc: &Doc) -> Result<Vec<u8>, String> {
    grid::draw(doc)?.png()
}
