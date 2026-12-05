//! pp-office text: the word-processing document and how the server orders its edits.
//!
//! A document is a Yjs document. Browsers edit it with Yjs (JavaScript) and the
//! server holds the same state with Yrs; the two share the binary update format,
//! so replicas converge without the server transforming anything. The server's
//! job is the same as for workbooks: give every update a revision and write it
//! down before anybody hears about it.

pub mod access;
#[cfg(feature = "docx")]
pub mod docx;
#[cfg(feature = "docx")]
mod docx_comments;
pub mod edit;
pub mod html;
pub mod markdown;
pub mod model;
pub mod yjs;

pub use edit::{Edit, Message, Thread};
pub use model::Block;

use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Any, Doc, GetString, Map, Out, ReadTxn, StateVector, Transact, Update, XmlFragment};

/// The Yjs field the editor's content lives in. Tiptap's collaboration
/// extension uses this name unless told otherwise.
pub const FIELD: &str = "default";

/// The Yjs map holding the page setup (millimetres).
pub const PAGE: &str = "page";

/// The Yjs fragments holding the header and footer every page shows; the
/// editor (`web/src/text/headers.ts`) edits them like the body.
pub const HEADER: &str = "header";
pub const FOOTER: &str = "footer";
/// Those of a first page that differs (`firstPage` in the page map).
pub const FIRST_HEADER: &str = "firstHeader";
pub const FIRST_FOOTER: &str = "firstFooter";
/// Those of even pages that differ (`evenPages` in the page map).
pub const EVEN_HEADER: &str = "evenHeader";
pub const EVEN_FOOTER: &str = "evenFooter";

/// The largest update accepted in one piece. Images are stored outside the
/// document, so ordinary edits are far below this.
pub const MAX_UPDATE: usize = 4 << 20;

#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum TextError {
    #[error("{0}")]
    Invalid(String),
    /// The update could not be written down, so it did not happen.
    #[error("storage: {0}")]
    Storage(String),
}

/// One word-processing document.
pub struct TextDoc {
    doc: Doc,
}

impl Default for TextDoc {
    fn default() -> Self {
        TextDoc::new()
    }
}

impl TextDoc {
    pub fn new() -> TextDoc {
        let doc = Doc::new();
        doc.get_or_insert_xml_fragment(FIELD);
        TextDoc { doc }
    }

    pub fn from_snapshot(bytes: &[u8]) -> Result<TextDoc, String> {
        let text = TextDoc::new();
        let update = Update::decode_v1(bytes).map_err(|e| format!("cannot read document snapshot: {e}"))?;
        text.doc.transact_mut().apply_update(update).map_err(|e| format!("cannot read document snapshot: {e}"))?;
        Ok(text)
    }

    /// The whole state as one Yjs update (v1); also what a new replica loads.
    pub fn snapshot(&self) -> Vec<u8> {
        self.doc.transact().encode_state_as_update_v1(&StateVector::default())
    }

    /// What a replica that has `state_vector` (Yjs v1 encoding) is missing.
    pub fn diff(&self, state_vector: &[u8]) -> Result<Vec<u8>, String> {
        let sv = StateVector::decode_v1(state_vector).map_err(|e| format!("bad state vector: {e}"))?;
        Ok(self.doc.transact().encode_diff_v1(&sv))
    }

    pub fn state_vector(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    fn apply(&self, update: Update) -> Result<(), String> {
        self.doc.transact_mut().apply_update(update).map_err(|e| e.to_string())
    }

    /// The content as the editor's XML, for tests and debugging.
    pub fn xml(&self) -> String {
        let txn = self.doc.transact();
        match txn.get_xml_fragment(FIELD) {
            Some(fragment) => fragment.get_string(&txn),
            None => String::new(),
        }
    }

    /// The underlying Yrs document, for reading and for server-side edits.
    pub fn yrs(&self) -> &Doc {
        &self.doc
    }

    /// A new document holding `blocks`. An empty one still has a paragraph:
    /// the editor needs one to type into, and if the first keystroke made it,
    /// undoing that keystroke would take the paragraph away too.
    pub fn from_blocks(mut blocks: Vec<Block>) -> TextDoc {
        if blocks.is_empty() {
            blocks.push(Block::paragraph(vec![]));
        }
        let text = TextDoc::new();
        let fragment = text.doc.get_or_insert_xml_fragment(FIELD);
        yjs::write(&mut text.doc.transact_mut(), &fragment, 0, blocks);
        text
    }

    pub fn from_markdown(md: &str) -> TextDoc {
        TextDoc::from_blocks(markdown::parse(md))
    }

    /// The top-level blocks with their ids.
    pub fn blocks_with_ids(&self) -> Vec<(String, Block)> {
        let txn = self.doc.transact();
        match txn.get_xml_fragment(FIELD) {
            Some(fragment) => yjs::read(&txn, &fragment),
            None => vec![],
        }
    }

    pub fn blocks(&self) -> Vec<Block> {
        self.blocks_with_ids().into_iter().map(|(_, b)| b).collect()
    }

    pub fn markdown(&self) -> String {
        markdown::blocks_md(&self.blocks())
    }

    /// The page setup as the editor left it: paper, margins, colour, header and footer.
    pub fn page(&self) -> model::PageSetup {
        let mut setup = self.paper();
        (setup.header, setup.footer) = (self.part(HEADER), self.part(FOOTER));
        if setup.first_page {
            (setup.first_header, setup.first_footer) = (self.part(FIRST_HEADER), self.part(FIRST_FOOTER));
        }
        if setup.even_pages {
            (setup.even_header, setup.even_footer) = (self.part(EVEN_HEADER), self.part(EVEN_FOOTER));
        }
        setup
    }

    /// The paper, margins and colour of the page setup.
    fn paper(&self) -> model::PageSetup {
        let txn = self.doc.transact();
        let mut setup = model::PageSetup::default();
        let Some(map) = txn.get_map(PAGE) else { return setup };
        let get = |key: &str| match map.get(&txn, key) {
            Some(Out::Any(Any::Number(n))) => n.as_f64(),
            _ => None,
        }
        .filter(|n| n.is_finite() && *n >= 0.0 && *n < 2000.0);
        for (key, field) in [("width", &mut setup.width), ("height", &mut setup.height), ("top", &mut setup.top), ("right", &mut setup.right), ("bottom", &mut setup.bottom), ("left", &mut setup.left)] {
            if let Some(v) = get(key) {
                *field = v;
            }
        }
        if setup.width < 50.0 || setup.height < 50.0 {
            return model::PageSetup::default();
        }
        setup.first_page = matches!(map.get(&txn, "firstPage"), Some(Out::Any(Any::Bool(true))));
        setup.even_pages = matches!(map.get(&txn, "evenPages"), Some(Out::Any(Any::Bool(true))));
        setup.color = match map.get(&txn, "color") {
            Some(Out::Any(Any::String(s))) => model::hex_color(&s).filter(|c| c != "#ffffff"),
            _ => None,
        };
        setup
    }

    /// Sets the paper and margins. Only a new document is set this way; the
    /// editor changes it with Yjs like everything else.
    pub fn set_page(&self, setup: &model::PageSetup) {
        let map = self.doc.get_or_insert_map(PAGE);
        let mut txn = self.doc.transact_mut();
        for (key, v) in [("width", setup.width), ("height", setup.height), ("top", setup.top), ("right", setup.right), ("bottom", setup.bottom), ("left", setup.left)] {
            map.insert(&mut txn, key, Any::Number(yrs::Number::Float(v)));
        }
        if let Some(c) = &setup.color {
            map.insert(&mut txn, "color", Any::String(c.as_str().into()));
        }
        if setup.first_page {
            map.insert(&mut txn, "firstPage", Any::Bool(true));
        }
        if setup.even_pages {
            map.insert(&mut txn, "evenPages", Any::Bool(true));
        }
        drop(txn);
        for (name, blocks) in [(HEADER, &setup.header), (FOOTER, &setup.footer), (FIRST_HEADER, &setup.first_header), (FIRST_FOOTER, &setup.first_footer), (EVEN_HEADER, &setup.even_header), (EVEN_FOOTER, &setup.even_footer)] {
            let fragment = self.doc.get_or_insert_xml_fragment(name);
            let mut txn = self.doc.transact_mut();
            let len = fragment.len(&txn);
            fragment.remove_range(&mut txn, 0, len);
            if !blocks.is_empty() {
                yjs::write(&mut txn, &fragment, 0, blocks.clone());
            }
        }
    }

    /// The blocks of a header or footer; none when it is empty.
    fn part(&self, name: &str) -> Vec<Block> {
        let txn = self.doc.transact();
        let blocks: Vec<Block> = match txn.get_xml_fragment(name) {
            Some(fragment) => yjs::read(&txn, &fragment).into_iter().map(|(_, b)| b).collect(),
            None => vec![],
        };
        // An empty paragraph left from editing is no header.
        if blocks.iter().all(|b| matches!(b, Block::Paragraph { inlines, .. } if inlines.is_empty())) {
            vec![]
        } else {
            blocks
        }
    }

    /// Adds comment threads, as the editor stores them. Only a new document is
    /// given threads this way; their marks are in its blocks.
    pub fn add_threads(&self, threads: &[Thread]) {
        edit::write_threads(&self.doc, threads);
    }

    /// Comment threads, oldest first.
    pub fn threads(&self) -> Vec<Thread> {
        let txn = self.doc.transact();
        match txn.get_map("comments") {
            Some(comments) => edit::read_threads(&txn, &comments),
            None => vec![],
        }
    }
}

/// Checks that bytes are one Yjs update (v1) of a sensible size.
pub fn decode(update: &[u8]) -> Result<Update, TextError> {
    if update.len() > MAX_UPDATE {
        return Err(TextError::Invalid(format!("update is larger than {} MB", MAX_UPDATE >> 20)));
    }
    Update::decode_v1(update).map_err(|e| TextError::Invalid(format!("not a Yjs update: {e}")))
}

/// The server's side of a document being edited: one order for everybody.
pub struct TextRoom {
    pub doc: TextDoc,
    /// The number of updates applied since the document was created.
    pub rev: u64,
}

impl TextRoom {
    pub fn new(doc: TextDoc, rev: u64) -> TextRoom {
        TextRoom { doc, rev }
    }

    /// Gives an update its place in the order. `persist` runs before the
    /// update touches the document: if it fails nothing has changed. Returns
    /// `None` for an update that carries nothing, which is not logged.
    ///
    /// Unlike workbook edits there is no base revision: a Yjs update means the
    /// same thing whatever it is applied after.
    pub fn submit_with(&mut self, update: &[u8], persist: impl FnOnce(u64) -> Result<(), String>) -> Result<Option<u64>, TextError> {
        let decoded = decode(update)?;
        if decoded.is_empty() {
            return Ok(None);
        }
        persist(self.rev + 1).map_err(TextError::Storage)?;
        self.rev += 1;
        // Written down, so it is applied exactly as a replay of the log will
        // apply it: an update Yrs refuses is kept in the order and has no effect.
        if let Err(e) = self.doc.apply(decoded) {
            return Err(TextError::Invalid(format!("update at revision {} was logged but not applied: {e}", self.rev)));
        }
        Ok(Some(self.rev))
    }

    pub fn submit(&mut self, update: &[u8]) -> Result<Option<u64>, TextError> {
        self.submit_with(update, |_| Ok(()))
    }

    /// Applies an update that already has its place: replaying a log.
    pub fn replay(&mut self, rev: u64, update: &[u8]) -> Result<(), String> {
        if rev != self.rev + 1 {
            return Err(format!("log gap: at {} got {}", self.rev, rev));
        }
        if let Ok(decoded) = decode(update) {
            let _ = self.doc.apply(decoded);
        }
        self.rev = rev;
        Ok(())
    }
}
