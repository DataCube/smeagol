//! Right-click context menu (Cut / Copy / Paste / Select all) for text.
//!
//! egui treats *any* pointer press — including the secondary (right) button — as the
//! start of a new text selection, so a right-click on selected text simply wipes the
//! selection, and egui ships no built-in text context menu.
//!
//! This module fixes both problems at the raw-input level (before egui sees the
//! events): when the user right-clicks over the focused `TextEdit`, or over a
//! registered selectable-label zone while a label selection is active, the
//! right-button events are swallowed (so the selection survives) and a small menu is
//! shown instead. Clicks on the menu are swallowed too and translated into the
//! regular `Copy` / `Cut` / `Ctrl+A` events or a paste request, which egui then
//! handles exactly as if the user had used the keyboard shortcut.

use crate::i18n::tr;
use crate::ui::theme::Palette;
use egui::text_edit::TextEditState;
use egui::text_selection::LabelSelectionState;
use egui::{
    Context, CornerRadius, Event, Frame, Id, Key, Margin, Modifiers, PointerButton, Pos2, Rect,
    Stroke, Ui, vec2,
};

const ZONES_ID: &str = "smeagol_text_ctx_menu_zones";

/// Marks `rect` as an area containing selectable labels (e.g. the response body),
/// so a right-click there with an active label selection opens the copy menu.
pub fn register_selectable_zone(ui: &Ui, rect: Rect) {
    let rect = rect.intersect(ui.clip_rect());
    if !rect.is_positive() {
        return;
    }
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<Rect>>(Id::unique(ZONES_ID))
            .push(rect)
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[derive(Clone, Copy, Debug)]
enum Target {
    /// The focused `TextEdit`.
    TextEdit { has_selection: bool },
    /// Text selected across one or more selectable labels.
    Labels,
}

#[derive(Clone, Copy, Debug)]
struct OpenMenu {
    pos: Pos2,
    target: Target,
}

#[derive(Default)]
pub struct TextContextMenu {
    menu: Option<OpenMenu>,
    /// Rect of the menu as painted on the previous frame.
    menu_rect: Option<Rect>,
    /// Enabled items and their rects from the previous frame.
    item_rects: Vec<(MenuAction, Rect)>,
    swallow_secondary_release: bool,
    swallow_primary_release: bool,
}

impl TextContextMenu {
    /// Call from `eframe::App::raw_input_hook`.
    pub fn process_raw_input(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        let events = std::mem::take(&mut raw.events);
        let mut out = Vec::with_capacity(events.len());

        for event in events {
            match &event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed: true,
                    ..
                } => {
                    if let Some(target) = self.target_at(ctx, *pos) {
                        self.menu = Some(OpenMenu { pos: *pos, target });
                        self.menu_rect = None;
                        self.item_rects.clear();
                        self.swallow_secondary_release = true;
                        ctx.request_repaint();
                        continue;
                    }
                    self.close();
                }
                Event::PointerButton {
                    button: PointerButton::Secondary,
                    pressed: false,
                    ..
                } if self.swallow_secondary_release => {
                    self.swallow_secondary_release = false;
                    continue;
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } if self.menu.is_some() => {
                    if self.menu_rect.is_some_and(|r| r.contains(*pos)) {
                        self.swallow_primary_release = true;
                        continue;
                    }
                    // Click outside the menu: close it and let egui handle the press normally.
                    self.close();
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } if self.swallow_primary_release => {
                    self.swallow_primary_release = false;
                    if let Some(action) = self.action_at(*pos) {
                        self.close();
                        Self::emit(ctx, action, &mut out);
                        ctx.request_repaint();
                    }
                    continue;
                }
                Event::Key {
                    key: Key::Escape,
                    pressed,
                    ..
                } if self.menu.is_some() => {
                    if *pressed {
                        self.close();
                    }
                    continue;
                }
                _ => {}
            }
            out.push(event);
        }

        raw.events = out;
    }

    /// Call at the very start of each frame's UI code (after the raw input hook).
    pub fn begin_frame(&self, ctx: &Context) {
        ctx.data_mut(|d| d.remove_temp::<Vec<Rect>>(Id::unique(ZONES_ID)));
    }

    /// Call at the end of each frame's UI code to paint the menu.
    pub fn show(&mut self, ctx: &Context, palette: Palette) {
        let Some(menu) = self.menu else {
            return;
        };

        let items: &[(MenuAction, &str, &str, bool)] = match menu.target {
            Target::TextEdit { has_selection } => &[
                (
                    MenuAction::Cut,
                    tr("Cut", "Recortar"),
                    "Ctrl+X",
                    has_selection,
                ),
                (
                    MenuAction::Copy,
                    tr("Copy", "Copiar"),
                    "Ctrl+C",
                    has_selection,
                ),
                (MenuAction::Paste, tr("Paste", "Colar"), "Ctrl+V", true),
                (
                    MenuAction::SelectAll,
                    tr("Select all", "Selecionar tudo"),
                    "Ctrl+A",
                    true,
                ),
            ],
            Target::Labels => &[(MenuAction::Copy, tr("Copy", "Copiar"), "Ctrl+C", true)],
        };

        let mut item_rects = Vec::with_capacity(items.len());
        let area = egui::Area::new(Id::unique("smeagol_text_ctx_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.pos)
            .constrain(true)
            .interactable(true)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.border_strong))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(4))
                    .shadow(ui.visuals().popup_shadow)
                    .show(ui, |ui| {
                        ui.set_min_width(170.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for &(action, label, shortcut, enabled) in items {
                            let rect = menu_item(ui, label, shortcut, enabled, palette);
                            if enabled {
                                item_rects.push((action, rect));
                            }
                        }
                    });
            });

        self.menu_rect = Some(area.response.rect);
        self.item_rects = item_rects;
    }

    fn close(&mut self) {
        self.menu = None;
        self.menu_rect = None;
        self.item_rects.clear();
    }

    fn action_at(&self, pos: Pos2) -> Option<MenuAction> {
        self.item_rects
            .iter()
            .find(|(_, r)| r.contains(pos))
            .map(|(a, _)| *a)
    }

    fn target_at(&self, ctx: &Context, pos: Pos2) -> Option<Target> {
        if let Some(id) = ctx.memory(|m| m.focused())
            && let Some(state) = TextEditState::load(ctx, id)
            && ctx
                .read_response(id)
                .is_some_and(|r| r.interact_rect.contains(pos))
        {
            let has_selection = state.cursor.char_range().is_some_and(|r| !r.is_empty());
            return Some(Target::TextEdit { has_selection });
        }

        let label_selection = ctx.plugin::<LabelSelectionState>().lock().has_selection();
        if label_selection {
            let in_zone = ctx.data(|d| {
                d.get_temp::<Vec<Rect>>(Id::unique(ZONES_ID))
                    .is_some_and(|zones| zones.iter().any(|z| z.contains(pos)))
            });
            if in_zone {
                return Some(Target::Labels);
            }
        }
        None
    }

    fn emit(ctx: &Context, action: MenuAction, out: &mut Vec<Event>) {
        match action {
            MenuAction::Copy => out.push(Event::Copy),
            MenuAction::Cut => out.push(Event::Cut),
            MenuAction::Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            MenuAction::SelectAll => {
                for pressed in [true, false] {
                    out.push(Event::Key {
                        key: Key::A,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    });
                }
            }
        }
    }
}

/// Paints one menu row (hover highlight is driven by pointer position only, since
/// clicks are handled in the raw-input hook). Returns the row rect.
fn menu_item(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool, palette: Palette) -> Rect {
    let width = ui.available_width().max(170.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return rect;
    }
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), palette.surface_hover);
    }
    let text_color = if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };
    let painter = ui.painter();
    painter.text(
        rect.left_center() + vec2(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.0),
        text_color,
    );
    painter.text(
        rect.right_center() - vec2(10.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        shortcut,
        egui::FontId::proportional(11.5),
        palette.text_muted,
    );
    rect
}
