//! Ordering updates on the server: replicas converge, the log replays to the
//! same document, and nothing changes when an update cannot be written down.

use base64::Engine;
use pp_office_text::{TextDoc, TextError, TextRoom, FIELD};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update, XmlElementPrelim, XmlFragment, XmlTextPrelim};

fn b64(s: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(s).unwrap()
}

fn xml(doc: &Doc) -> String {
    let txn = doc.transact();
    txn.get_xml_fragment(FIELD).map(|f| f.get_string(&txn)).unwrap_or_default()
}

/// A replica that keeps the updates it makes, as a browser tab sends them.
struct Client {
    doc: Doc,
    outbox: Vec<Vec<u8>>,
}

impl Client {
    fn new(id: u64) -> Client {
        Client { doc: Doc::with_client_id(id), outbox: vec![] }
    }
    fn edit(&mut self, f: impl FnOnce(&mut yrs::TransactionMut, yrs::XmlFragmentRef)) {
        let frag = self.doc.get_or_insert_xml_fragment(FIELD);
        let before = self.doc.transact().state_vector();
        {
            let mut txn = self.doc.transact_mut();
            f(&mut txn, frag);
        }
        self.outbox.push(self.doc.transact().encode_diff_v1(&before));
    }
    fn receive(&self, update: &[u8]) {
        self.doc.transact_mut().apply_update(Update::decode_v1(update).unwrap()).unwrap();
    }
}

fn paragraph(txn: &mut yrs::TransactionMut, frag: &yrs::XmlFragmentRef, at: u32, text: &str) {
    let p = frag.insert(txn, at, XmlElementPrelim::empty("paragraph"));
    p.insert(txn, 0, XmlTextPrelim::new(text));
}

#[test]
fn concurrent_clients_converge_through_the_room() {
    let mut room = TextRoom::new(TextDoc::new(), 0);
    let mut a = Client::new(1);
    let mut b = Client::new(2);
    a.edit(|txn, frag| paragraph(txn, &frag, 0, "một"));
    for u in a.outbox.drain(..) {
        room.submit(&u).unwrap();
        b.receive(&u);
    }
    // Both edit without seeing each other, then the room orders b before a.
    a.edit(|txn, frag| paragraph(txn, &frag, 1, "hai"));
    b.edit(|txn, frag| {
        let p: yrs::XmlElementRef = frag.get(txn, 0).unwrap().into_xml_element().unwrap();
        let t: yrs::XmlTextRef = p.get(txn, 0).unwrap().into_xml_text().unwrap();
        t.push(txn, " (b)");
    });
    b.edit(|txn, frag| paragraph(txn, &frag, 0, "ba"));
    let (from_a, from_b): (Vec<_>, Vec<_>) = (a.outbox.drain(..).collect(), b.outbox.drain(..).collect());
    for u in &from_b {
        room.submit(u).unwrap();
        a.receive(u);
    }
    for u in &from_a {
        room.submit(u).unwrap();
        b.receive(u);
    }
    assert_eq!(room.rev, 4);
    let server = room.doc.xml();
    assert_eq!(server, xml(&a.doc));
    assert_eq!(server, xml(&b.doc));
    assert!(server.contains("một (b)") && server.contains("hai") && server.contains("ba"), "{server}");
}

#[test]
fn the_log_replays_to_the_same_document() {
    let mut room = TextRoom::new(TextDoc::new(), 0);
    let mut log = vec![];
    let mut c = Client::new(7);
    for i in 0..20 {
        c.edit(|txn, frag| paragraph(txn, &frag, i / 2, &format!("đoạn {i}")));
    }
    for u in c.outbox.drain(..) {
        room.submit_with(&u, |rev| {
            log.push((rev, u.clone()));
            Ok(())
        })
        .unwrap();
    }
    // From the empty document, and from a snapshot halfway.
    let mut replayed = TextRoom::new(TextDoc::new(), 0);
    for (rev, u) in &log {
        replayed.replay(*rev, u).unwrap();
    }
    assert_eq!(replayed.doc.xml(), room.doc.xml());
    assert_eq!(TextDoc::from_snapshot(&room.doc.snapshot()).unwrap().xml(), room.doc.xml());
    assert!(replayed.replay(99, &log[0].1).is_err(), "a gap in the log is an error");
}

#[test]
fn an_update_that_is_not_written_down_does_not_happen() {
    let mut room = TextRoom::new(TextDoc::new(), 0);
    let mut c = Client::new(3);
    c.edit(|txn, frag| paragraph(txn, &frag, 0, "giữ"));
    c.edit(|txn, frag| paragraph(txn, &frag, 1, "mất"));
    room.submit(&c.outbox[0]).unwrap();
    let before = room.doc.xml();
    let err = room.submit_with(&c.outbox[1], |_| Err("disk full".into())).unwrap_err();
    assert_eq!(err, TextError::Storage("disk full".into()));
    assert_eq!(room.rev, 1);
    assert_eq!(room.doc.xml(), before);
    // Sent again once the disk is fine, it lands.
    assert_eq!(room.submit(&c.outbox[1]).unwrap(), Some(2));
    assert!(room.doc.xml().contains("mất"));
}

#[test]
fn bad_and_empty_updates() {
    let mut room = TextRoom::new(TextDoc::new(), 0);
    assert!(matches!(room.submit(b"\xff\xff\xff not yjs"), Err(TextError::Invalid(_))));
    let empty = Update::new().encode_v1();
    assert_eq!(room.submit(&empty).unwrap(), None, "an empty update is not logged");
    assert!(matches!(room.submit(&vec![0u8; pp_office_text::MAX_UPDATE + 1]), Err(TextError::Invalid(_))));
    assert_eq!(room.rev, 0);
}

#[test]
fn reads_what_javascript_yjs_wrote() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("fixtures/yjs.json")).unwrap();
    let mut room = TextRoom::new(TextDoc::from_snapshot(&b64(fixture["base"].as_str().unwrap())).unwrap(), 0);
    // In the order the browsers produced them, duplicates included.
    for u in fixture["updates"].as_array().unwrap() {
        room.submit(&b64(u.as_str().unwrap())).unwrap();
    }
    // Yjs prints element names in lower case.
    let merged = fixture["merged"].as_str().unwrap();
    assert_eq!(room.doc.xml().to_lowercase(), merged.to_lowercase());
    assert!(room.doc.xml().contains("Hai Việc <bold>quan trọng nhất</bold>"), "{}", room.doc.xml());
    // Yjs's own encoding of the merged state reads as the same document, and
    // what the server sends back reads the same in another replica.
    let state = TextDoc::from_snapshot(&b64(fixture["state"].as_str().unwrap())).unwrap();
    assert_eq!(state.xml(), room.doc.xml());
    let fresh = Doc::new();
    fresh.transact_mut().apply_update(Update::decode_v1(&room.doc.diff(&StateVector::default().encode_v1()).unwrap()).unwrap()).unwrap();
    assert_eq!(xml(&fresh), room.doc.xml());
}
