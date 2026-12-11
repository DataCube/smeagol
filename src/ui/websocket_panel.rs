use crate::i18n::tr;
use crate::models::{WsDirection, WsMessage};
use crate::ui::theme::{ACCENT_ORANGE, DANGER_RED, INFO_BLUE, Palette, SUCCESS_GREEN};
use crate::ui::widgets::{badge_pill, code_frame, empty_state, surface_card};
use egui::{Color32, Margin, RichText, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsPanelAction {
    None,
    SendMessage,
    ClearLog,
}

pub fn show_websocket_panel(
    ui: &mut Ui,
    connected: bool,
    outgoing: &mut String,
    messages: &[WsMessage],
    palette: Palette,
) -> WsPanelAction {
    let mut action = WsPanelAction::None;

    ui.horizontal(|ui| {
        if connected {
            badge_pill(
                ui,
                tr("CONNECTED", "CONECTADO"),
                SUCCESS_GREEN,
                palette.dark,
                82.0,
            );
        } else {
            badge_pill(
                ui,
                tr("DISCONNECTED", "DESCONECTADO"),
                palette.text_muted,
                palette.dark,
                96.0,
            );
        }
        ui.label(
            RichText::new(format!(
                "{} {}",
                messages.len(),
                if messages.len() == 1 {
                    tr("message", "mensagem")
                } else {
                    tr("messages", "mensagens")
                }
            ))
            .size(11.5)
            .color(palette.text_muted),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button(tr("Clear Log", "Limpar Log")).clicked() {
                action = WsPanelAction::ClearLog;
            }
        });
    });

    ui.add_space(6.0);

    // Outgoing message editor + Send button
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 108.0).max(120.0);
        code_frame(palette).show(ui, |ui| {
            ui.set_width(width);
            ui.add(
                egui::TextEdit::multiline(outgoing)
                    .hint_text(tr(
                        "Type a text or JSON message to send over WebSocket...",
                        "Digite uma mensagem texto ou JSON para enviar pelo WebSocket...",
                    ))
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .frame(egui::Frame::NONE)
                    .code_editor(),
            );
        });
        let send_btn = egui::Button::new(
            RichText::new(tr("Send WS", "Enviar WS"))
                .color(Color32::WHITE)
                .strong(),
        )
        .fill(ACCENT_ORANGE);
        if ui
            .add_enabled(connected && !outgoing.is_empty(), send_btn)
            .clicked()
        {
            action = WsPanelAction::SendMessage;
        }
    });

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);

    // Live message stream
    if messages.is_empty() {
        empty_state(
            ui,
            palette,
            tr("WebSocket idle", "WebSocket em espera"),
            tr(
                "Connect to a ws:// or wss:// server to exchange messages in real time.",
                "Conecte-se a um servidor ws:// ou wss:// para trocar mensagens em tempo real.",
            ),
        );
        return action;
    }

    egui::ScrollArea::vertical()
        .id_salt("ws_log_scroll")
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for msg in messages {
                let (tag, col) = match msg.direction {
                    WsDirection::Sent => (tr("↑ SENT", "↑ ENVIADA"), INFO_BLUE),
                    WsDirection::Received => (tr("↓ RECEIVED", "↓ RECEBIDA"), SUCCESS_GREEN),
                    WsDirection::System => (tr("SYSTEM", "SISTEMA"), palette.text_muted),
                    WsDirection::Error => (tr("ERROR", "ERRO"), DANGER_RED),
                };
                surface_card(palette)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            badge_pill(ui, tag, col, palette.dark, 74.0);
                            ui.label(
                                RichText::new(msg.timestamp.format("%H:%M:%S%.3f").to_string())
                                    .size(11.0)
                                    .monospace()
                                    .color(palette.text_muted),
                            );
                        });
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&msg.content)
                                    .monospace()
                                    .size(12.0)
                                    .color(palette.text_primary),
                            )
                            .selectable(true)
                            .wrap(),
                        );
                    });
                ui.add_space(4.0);
            }
        });

    action
}
