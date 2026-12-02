//! The socket a browser tab (or any live replica) edits through.
//!
//! Client → server: `{"t":"op","id":N,"cid":"…","base":R,"tx":[…]}`,
//! `{"t":"presence","sel":…}`.
//! Server → client: `welcome`, `ack`, `op`, `reject`, `presence`, `peer`,
//! `reload`.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use pp_office_core::Op;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use crate::auth::Identity;
use crate::rooms::{Msg, Rooms};

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum ClientFrame {
    Op { id: u64, cid: String, base: u64, tx: Vec<Op> },
    Presence { sel: Value },
    Ping,
}

/// Frames waiting for a slow client; past this it is disconnected.
const OUT_BUFFER: usize = 2048;

pub async fn serve(socket: WebSocket, rooms: Arc<Rooms>, doc: String, who: Identity, since: u64) {
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<String>(OUT_BUFFER);
    let (reply_tx, reply_rx) = oneshot::channel();
    let can_write = who.may_write(&doc);
    let join = Msg::Join { user: who.user.clone(), name: who.name.clone(), can_write, since, out: out_tx, reply: reply_tx };
    let joined = match rooms.send(&doc, join) {
        Ok(()) => reply_rx.await.unwrap_or_else(|_| Err("room closed".into())),
        Err(e) => Err(e),
    };
    let joined = match joined {
        Ok(j) => j,
        Err(e) => {
            let _ = sink.send(Message::Text(json!({"t": "reload", "reason": e}).to_string().into())).await;
            return;
        }
    };
    let peer_id = joined.peer.id.clone();
    let welcome = match &joined.catch_up {
        Some(ops) => json!({"t": "welcome", "peer": joined.peer, "rev": joined.rev, "peers": joined.peers, "ops": ops}),
        None => json!({"t": "reload", "reason": "behind"}),
    };
    let behind = joined.catch_up.is_none();
    if sink.send(Message::Text(welcome.to_string().into())).await.is_err() || behind {
        let _ = rooms.send(&doc, Msg::Leave { peer: peer_id });
        return;
    }
    loop {
        tokio::select! {
            out = out_rx.recv() => match out {
                Some(text) => {
                    if sink.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                // The room dropped this connection (too slow) or closed.
                None => break,
            },
            frame = stream.next() => match frame {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<ClientFrame>(&text) {
                    Ok(ClientFrame::Op { id, cid, base, tx }) => {
                        if rooms.send(&doc, Msg::Submit { peer: peer_id.clone(), id, cid, base, tx }).is_err() {
                            break;
                        }
                    }
                    Ok(ClientFrame::Presence { sel }) => {
                        let _ = rooms.send(&doc, Msg::Presence { peer: peer_id.clone(), sel });
                    }
                    Ok(ClientFrame::Ping) => {
                        if sink.send(Message::Text(r#"{"t":"pong"}"#.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = sink.send(Message::Text(json!({"t": "reload", "reason": format!("bad frame: {e}")}).to_string().into())).await;
                        break;
                    }
                },
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
        }
    }
    let _ = rooms.send(&doc, Msg::Leave { peer: peer_id });
}
