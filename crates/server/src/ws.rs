//! The socket a browser tab (or any live replica) edits through.
//!
//! Client → server: `{"t":"op","id":N,"cid":"…","base":R,"tx":[…]}` (workbook),
//! `{"t":"update","id":N,"cid":"…","u":"<base64 Yjs update>"}` (text document),
//! `{"t":"presence","sel":…}`.
//! Server → client: `welcome`, `ack`, `op` / `update`, `reject`, `presence`,
//! `peer`, `reload`.
//!
//! Text updates travel as base64 inside the same JSON frames as everything
//! else: edits are keystroke-sized, and one framing keeps one code path.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use base64::Engine;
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
    Update { id: u64, cid: String, u: String },
    Presence { sel: Value },
    Ping,
}

/// Frames waiting for a slow client; past this it is disconnected.
const OUT_BUFFER: usize = 2048;

/// Waits for the time a token expires; for ever without one.
async fn until(expires: Option<i64>) {
    match expires {
        Some(at) => {
            let left = at.saturating_mul(1000).saturating_sub(crate::store::now_ms() as _).max(0);
            tokio::time::sleep(std::time::Duration::from_millis(left as u64)).await
        }
        None => std::future::pending().await,
    }
}

pub async fn serve(socket: WebSocket, rooms: Arc<Rooms>, doc: String, who: Identity, since: u64) {
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<String>(OUT_BUFFER);
    let (reply_tx, reply_rx) = oneshot::channel();
    let access = who.access;
    let join = Msg::Join { user: who.user.clone(), name: who.name.clone(), access, since, out: out_tx, reply: reply_tx };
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
        Some(ops) => json!({"t": "welcome", "kind": joined.kind, "peer": joined.peer, "rev": joined.rev, "peers": joined.peers, "ops": ops}),
        None => json!({"t": "reload", "reason": "behind"}),
    };
    let behind = joined.catch_up.is_none();
    if sink.send(Message::Text(welcome.to_string().into())).await.is_err() || behind {
        let _ = rooms.send(&doc, Msg::Leave { peer: peer_id });
        return;
    }
    // A socket lasts no longer than the token that opened it: this is how a
    // host takes access away. The page reconnects with its newest token.
    let expired = until(who.expires);
    tokio::pin!(expired);
    loop {
        tokio::select! {
            _ = &mut expired => break,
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
                    Ok(ClientFrame::Update { id, cid, u }) => {
                        let update = match base64::engine::general_purpose::STANDARD.decode(u.as_bytes()) {
                            Ok(bytes) => bytes,
                            Err(e) => {
                                let detail = format!("update is not base64: {e}");
                                let frame = json!({"t": "reject", "id": id, "reason": "invalid", "detail": detail});
                                if sink.send(Message::Text(frame.to_string().into())).await.is_err() {
                                    break;
                                }
                                continue;
                            }
                        };
                        if rooms.send(&doc, Msg::Update { peer: peer_id.clone(), id, cid, update }).is_err() {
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
