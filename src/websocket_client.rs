use crate::models::{WsDirection, WsMessage};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use std::sync::mpsc as std_mpsc;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};

pub enum WsCommand {
    SendText(String),
    Close,
}

#[derive(Debug, Clone)]
pub enum WsEvent {
    Connected,
    Message(WsMessage),
    Disconnected(String),
}

pub struct WsHandle {
    pub cmd_tx: tokio_mpsc::UnboundedSender<WsCommand>,
    pub event_rx: std_mpsc::Receiver<WsEvent>,
    pub connected: bool,
}

pub fn spawn_websocket(
    runtime: &tokio::runtime::Handle,
    url: String,
    headers: Vec<(String, String)>,
    repaint_ctx: Option<egui::Context>,
) -> WsHandle {
    let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel::<WsCommand>();
    let (event_tx, event_rx) = std_mpsc::channel::<WsEvent>();

    runtime.spawn(async move {
        let notify = |tx: &std_mpsc::Sender<WsEvent>, ev: WsEvent| {
            let _ = tx.send(ev);
            if let Some(ctx) = &repaint_ctx {
                ctx.request_repaint();
            }
        };

        let mut ws_url = url.trim().to_string();
        if !ws_url.starts_with("ws://") && !ws_url.starts_with("wss://") {
            if let Some(rest) = ws_url.strip_prefix("https://") {
                ws_url = format!("wss://{rest}");
            } else if let Some(rest) = ws_url.strip_prefix("http://") {
                ws_url = format!("ws://{rest}");
            } else {
                ws_url = format!("ws://{ws_url}");
            }
        }

        let mut req = match ws_url.as_str().into_client_request() {
            Ok(r) => r,
            Err(e) => {
                notify(
                    &event_tx,
                    WsEvent::Disconnected(format!("URL WebSocket inválida: {e}")),
                );
                return;
            }
        };

        for (k, v) in headers {
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(&v),
            ) {
                req.headers_mut().insert(name, val);
            }
        }

        let (ws_stream, _resp) = match connect_async(req).await {
            Ok(pair) => pair,
            Err(e) => {
                notify(
                    &event_tx,
                    WsEvent::Disconnected(format!("Falha ao conectar WebSocket: {e}")),
                );
                return;
            }
        };

        notify(&event_tx, WsEvent::Connected);
        notify(
            &event_tx,
            WsEvent::Message(WsMessage {
                timestamp: Utc::now(),
                direction: WsDirection::System,
                content: format!("Conectado a {ws_url}"),
            }),
        );

        let (mut write, mut read) = ws_stream.split();

        loop {
            tokio::select! {
                Some(cmd) = cmd_rx.recv() => {
                    match cmd {
                        WsCommand::SendText(text) => {
                            if let Err(e) = write.send(Message::Text(text.clone().into())).await {
                                notify(&event_tx, WsEvent::Message(WsMessage {
                                    timestamp: Utc::now(),
                                    direction: WsDirection::Error,
                                    content: format!("Erro ao enviar: {e}"),
                                }));
                                break;
                            } else {
                                notify(&event_tx, WsEvent::Message(WsMessage {
                                    timestamp: Utc::now(),
                                    direction: WsDirection::Sent,
                                    content: text,
                                }));
                            }
                        }
                        WsCommand::Close => {
                            let _ = write.send(Message::Close(None)).await;
                            notify(&event_tx, WsEvent::Disconnected("Desconectado pelo usuário.".to_string()));
                            return;
                        }
                    }
                }
                incoming = read.next() => {
                    match incoming {
                        Some(Ok(msg)) => {
                            match msg {
                                Message::Text(txt) => {
                                    notify(&event_tx, WsEvent::Message(WsMessage {
                                        timestamp: Utc::now(),
                                        direction: WsDirection::Received,
                                        content: txt.to_string(),
                                    }));
                                }
                                Message::Binary(bin) => {
                                    const MAX_BIN_PREVIEW: usize = 4096;
                                    let preview = if bin.len() > MAX_BIN_PREVIEW {
                                        format!(
                                            "{}… (truncated)",
                                            String::from_utf8_lossy(&bin[..MAX_BIN_PREVIEW])
                                        )
                                    } else {
                                        String::from_utf8_lossy(&bin).to_string()
                                    };
                                    notify(&event_tx, WsEvent::Message(WsMessage {
                                        timestamp: Utc::now(),
                                        direction: WsDirection::Received,
                                        content: format!("[Binary: {} bytes] {}", bin.len(), preview),
                                    }));
                                }
                                Message::Ping(payload) => {
                                    let _ = write.send(Message::Pong(payload)).await;
                                }
                                Message::Pong(_) => {}
                                Message::Close(frame) => {
                                    let reason = frame
                                        .map(|f| format!("{} ({})", f.code, f.reason))
                                        .unwrap_or_else(|| "conexão encerrada pelo servidor".to_string());
                                    notify(&event_tx, WsEvent::Disconnected(format!("Fechado: {reason}")));
                                    return;
                                }
                                _ => {}
                            }
                        }
                        Some(Err(e)) => {
                            notify(&event_tx, WsEvent::Disconnected(format!("Erro WebSocket: {e}")));
                            return;
                        }
                        None => {
                            notify(&event_tx, WsEvent::Disconnected("Conexão encerrada.".to_string()));
                            return;
                        }
                    }
                }
            }
        }

        notify(
            &event_tx,
            WsEvent::Disconnected("Conexão encerrada.".to_string()),
        );
    });

    WsHandle {
        cmd_tx,
        event_rx,
        connected: false,
    }
}
