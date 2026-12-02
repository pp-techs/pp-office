//! A workbook can be handed to another thread: the server runs each open
//! workbook on a thread of its own.
fn is_send<T: Send>() {}

#[test]
fn doc_is_send() {
    is_send::<pp_office_core::Doc>();
    is_send::<pp_office_core::Room>();
}
