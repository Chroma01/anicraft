//! Compact fields for the editor. One edit changes the caller's typed value
//! only when Craft reports a new value, including when a scrub is cancelled.
use crate::theme::{T, Type, font};
use craft::ui::contract::{Bind, Props, Show};
use craft::ui::text::{NumberField, NumberFit, TextField};
use egui::{Response, Ui, Widget, emath::Numeric};
use std::ops::RangeInclusive;

pub const LIVE_EDITS: &str = "anicraft.live_edits";

pub struct Number<'a, N> {
    value: &'a mut N,
    range: Option<RangeInclusive<f64>>,
    prefix: String,
    suffix: String,
    decimals: Option<usize>,
    least: Option<usize>,
    fixed: bool,
    speed: f64,
    name: String,
    immediate: bool,
}

impl<'a, N: Numeric> Number<'a, N> {
    pub fn new(value: &'a mut N) -> Self {
        Self {
            value,
            range: None,
            prefix: String::new(),
            suffix: String::new(),
            decimals: None,
            least: None,
            fixed: false,
            speed: if N::INTEGRAL { 0.25 } else { 1.0 },
            name: String::new(),
            immediate: false,
        }
    }
    /// Editors with immediate host-owned focus use the same gestures as their
    /// slider or dialog (including submitting a dialog on focus loss).
    pub fn live(mut self) -> Self {
        self.immediate = true;
        self
    }
    /// The value is set in the face and colour its scope gives text (`override_font_id`,
    /// `override_text_color`), as the timeline's current frame is in the accent data face.
    /// Craft's NumberField chooses its own face and ink from its look, so such a readout keeps
    /// egui's field, which draws with the scope's style and keeps a value outside the range.
    pub fn scope_text_style(mut self) -> Self {
        self.immediate = true;
        self
    }
    pub fn name(mut self, label: &str) -> Self {
        self.name = label.to_owned();
        self
    }
    pub fn range<R: Numeric>(mut self, range: RangeInclusive<R>) -> Self {
        self.range = Some(range.start().to_f64()..=range.end().to_f64());
        self
    }
    pub fn max_decimals(mut self, count: usize) -> Self {
        self.decimals = Some(count);
        self
    }
    pub fn fixed_decimals(mut self, count: usize) -> Self {
        self.fixed = true;
        self.max_decimals(count)
    }
    /// The fewest decimals the value shows, in place of the ones its drag speed implies:
    /// `least_decimals(0)` writes a whole value without ".0" ("100 %") and keeps up to the
    /// maximum decimals for any other ("33.3 %").
    pub fn least_decimals(mut self, count: usize) -> Self {
        self.least = Some(count);
        self
    }
    pub fn speed(mut self, step: impl Into<f64>) -> Self {
        self.speed = step.into();
        self
    }
    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.prefix = text.into();
        self
    }
    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.suffix = text.into();
        self
    }
}

/// Craft's inner text part holds egui focus. Release only that part, so a
/// subsequent Undo reaches the editor even when a form has several fields.
fn finish_edit(response: &Response) {
    if craft::ui::runtime::focus::is_focused(&response.ctx, response.id) {
        response.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }
}

/// A discrete step, such as an accessibility action, is a complete edit
/// even when the control stays focused for the next step.
pub fn number_committed(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(egui::Id::unique("anicraft_number_commit"))) == Some(ctx.cumulative_pass_nr())
}

impl<N: Numeric> Widget for Number<'_, N> {
    fn ui(self, ui: &mut Ui) -> Response {
        // Array preview history observes egui's drag id and text focus on each
        // individual event. Keep those edits live, including the first motion.
        if self.immediate || ui.stack().iter().any(|node| node.tags().contains(LIVE_EDITS)) {
            use crate::a11y::Named;
            let mut field = egui::DragValue::new(self.value).speed(self.speed).prefix(self.prefix).suffix(self.suffix);
            if let Some(range) = self.range {
                field = field.range(range).clamp_existing_to_range(false);
            }
            if let Some(d) = self.decimals {
                field = if self.fixed { field.fixed_decimals(d) } else { field.max_decimals(d) };
            }
            if let Some(least) = self.least.filter(|_| !self.fixed) {
                field = field.min_decimals(least);
            }
            let response = ui.add(field);
            return if self.name.is_empty() { response } else { response.named(&self.name) };
        }
        let old = self.value.to_f64();
        let digits = if N::INTEGRAL { 0 } else { self.decimals.unwrap_or(3) };
        let minimum = if self.fixed { digits } else { self.least.unwrap_or_else(|| (-self.speed.log10()).ceil() as usize).min(digits) };
        let mut number = if self.fixed { format!("{old:.digits$}") } else { egui::emath::format_with_decimals_in_range(old, minimum..=digits) };
        number.push_str(&self.suffix);
        let width = |s: &str| ui.painter().layout_no_wrap(s.to_owned(), font(Type::Data), T.text).size().x;
        let prefix_width = if self.prefix.is_empty() { 0. } else { width(&self.prefix) };
        let size = egui::vec2(width(&number) + prefix_width + 2. * ui.spacing().button_padding.x, ui.spacing().interact_size.y);
        let (id, mut rect) = ui.allocate_space(size.max(ui.spacing().interact_size));
        if prefix_width > 0. {
            let mut label = rect;
            label.max.x = label.left() + prefix_width;
            // In the flat palette a prefix shares the well with its value.
            // Keep it outside the outline when the palette outlines fields.
            let flat = !T.control_outline && !T.control_hairline;
            let (offset, ink) = if flat {
                ui.painter().rect_filled(rect, T.rc(), T.header);
                (ui.spacing().button_padding.x.min(ui.spacing().item_spacing.x), T.text)
            } else {
                (0.0, T.text_dim)
            };
            ui.painter().text(label.left_center() + egui::vec2(offset, 0.0), egui::Align2::LEFT_CENTER, self.prefix, font(Type::Data), ink);
            rect.min.x = label.max.x;
        }
        let mut shown = old;
        let mut field = NumberField::named(self.name, Bind::bound(&mut shown))
            .id(id)
            .fit(NumberFit::Value)
            .step(self.speed.max(10_f64.powf(-(digits as f64))))
            .scrub_step(self.speed)
            .max_decimals(digits)
            .submits()
            .cancel_rejected_submit()
            .select_on_focus();
        if let Some(range) = self.range {
            field = field.range(range);
        }
        if minimum > 0 && (self.fixed || format!("{old:.minimum$}").parse::<f64>() == Ok(old)) {
            field = field.fixed_decimals(minimum);
        }
        if N::INTEGRAL {
            field = field.whole_only(true);
        }
        if !self.suffix.is_empty() {
            field = field.unit(self.suffix.trim().to_owned());
        }
        let edit = field.show_at(ui, rect).edit;
        let mut r = edit.response;
        if (edit.submitted && !edit.unparsed) || edit.rejected {
            finish_edit(&r);
        }
        if edit.events.committed().is_some() {
            let pass = ui.ctx().cumulative_pass_nr();
            ui.data_mut(|d| d.insert_temp(egui::Id::unique("anicraft_number_commit"), pass));
        }
        if shown != old && shown.is_finite() {
            *self.value = N::from_f64(if N::INTEGRAL { shown.round() } else { shown });
            if self.value.to_f64() != old {
                r.mark_changed();
            }
        }
        r
    }
}

/// A single-line editor. Names, paths and search expressions have no implicit
/// length limit. A document field can supply its own limit.
pub struct Input<'a> {
    field: TextField<'a>,
    width: f32,
    height: Option<f32>,
    key: Option<egui::IdSalt>,
}

impl<'a> Input<'a> {
    pub fn new(value: &'a mut String) -> Self {
        Self {
            field: TextField::new("", Bind::bound(value)).look(craft::ui::text::FieldLook::Quiet).limit(None).keeps_on_escape().submits(),
            width: f32::INFINITY,
            height: None,
            key: None,
        }
    }
    /// A stable identity, so focus and the edit in progress survive the row being rebuilt.
    pub fn persistent_id(mut self, key: impl egui::AsIdSalt) -> Self {
        self.key = Some(egui::IdSalt::new(key));
        self
    }
    /// Give the editor the keyboard as it opens, before Craft processes the first edit.
    pub fn focus_once(mut self, pending: bool) -> Self {
        if pending {
            self.field = self.field.request_focus(craft::ui::runtime::focus::FocusRequest::Take);
        }
        self
    }
    /// Opens ready to type over what it offers (a name to change, a default name; #196, #322), as production's
    /// dialogs opened their egui name field with `theme::focus_selected`: in the pass `once` is true the field takes
    /// the keyboard as [`Self::focus_once`] does and selects its whole text, so typing replaces it and the arrow keys
    /// still edit it. Craft keeps a select asked for in the pass that brings the focus. Same one-shot rule as
    /// `focus_once`.
    pub fn focus_selected_once(mut self, once: bool) -> Self {
        self.field = self.field.select_all(once);
        self.focus_once(once)
    }
    /// Selects the whole text in a pass where `on` is true, before that pass's typing, without asking for focus: a field
    /// that replaces its text as focus arrives (the zoom's bare number, #1094) selects the new text in the next pass.
    pub fn select_all(mut self, on: bool) -> Self {
        self.field = self.field.select_all(on);
        self
    }
    pub fn name(mut self, name: &str) -> Self {
        self.field = self.field.label(name.to_owned());
        self
    }
    pub fn desired_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    pub fn hint_text(mut self, hint: impl Into<egui::WidgetText>) -> Self {
        self.field = self.field.placeholder(hint.into().text().to_owned());
        self
    }
    pub fn char_limit(mut self, limit: usize) -> Self {
        self.field = self.field.limit(limit);
        self
    }
    pub fn mono(mut self) -> Self {
        self.field = self.field.mono();
        self
    }
    /// A prominent field, as the command palette's: the heading's type, with room for its line.
    pub fn heading(mut self, height: f32) -> Self {
        self.field = self.field.role(craft::theme::TypeRole::Heading);
        self.height = Some(height);
        self
    }
    /// A field that fits a row `height` tall: an inline rename over a list row's name (the Library's), where the
    /// standard control height would spill onto the next row.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    pub fn invalid(mut self, reason: &str) -> Self {
        self.field = self.field.unparsed(reason.to_owned());
        self
    }
}

impl Widget for Input<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let width = self.width.min(ui.available_width()).max(ui.spacing().interact_size.x);
        let (auto, rect) = ui.allocate_space(egui::vec2(width, self.height.unwrap_or(ui.spacing().interact_size.y)));
        let id = self.key.map_or(auto, |key| ui.make_persistent_id(key));
        let edit = self.field.id(id).show_at(ui, rect);
        let mut response = edit.response;
        if edit.events.landed().is_some() {
            response.mark_changed();
        }
        // Craft keeps the text on Escape (`keeps_on_escape`) and reports the Escape (`escaped`), which may come a pass
        // before the text part lets the focus go; the key itself reaches egui only in the next pass
        // (interface::EditorKeys). The fact is kept until the edit ends, so `escaped` answers in that pass.
        let seen = response.id.with("escape_seen");
        if edit.escaped {
            ui.data_mut(|d| d.insert_temp(seen, true));
        } else if response.gained_focus() {
            ui.data_mut(|d| d.remove_temp::<bool>(seen));
        }
        if edit.submitted || edit.text_lost_focus {
            let pass = ui.ctx().cumulative_pass_nr();
            let by_escape = ui.data_mut(|d| d.remove_temp::<bool>(seen)).unwrap_or(false) && !edit.submitted;
            ui.data_mut(|d| {
                d.insert_temp(response.id.with("edit_ended"), pass);
                if by_escape {
                    d.insert_temp(response.id.with("escaped"), pass);
                }
            });
        }
        if edit.submitted {
            finish_edit(&response);
            let pass = ui.ctx().cumulative_pass_nr();
            ui.data_mut(|d| d.insert_temp(response.id.with("submitted"), pass));
        }
        response
    }
}

/// A single-line draft becomes final on submission or when its text part loses focus.
pub fn edit_ended(response: &Response) -> bool {
    let ctx = &response.ctx;
    ctx.data(|d| d.get_temp::<u64>(response.id.with("edit_ended"))) == Some(ctx.cumulative_pass_nr())
}

/// The edit that ends in this pass ([`edit_ended`]) was left with Escape: a draft the caller drops, as production's
/// egui fields dropped it on the Escape that took their focus (the Library's inline rename).
pub fn escaped(response: &Response) -> bool {
    let ctx = &response.ctx;
    ctx.data(|d| d.get_temp::<u64>(response.id.with("escaped"))) == Some(ctx.cumulative_pass_nr())
}

/// The editor also contains native single-line fields with custom selections.
pub fn entered(response: &Response) -> bool {
    let ctx = &response.ctx;
    let submitted = ctx.data(|d| d.get_temp::<u64>(response.id.with("submitted")));
    submitted == Some(ctx.cumulative_pass_nr()) || (response.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command palette's field is the heading-height variant: it takes the room it was
    /// given, a plain `Input` keeps the row height, and both name themselves for assistive tech.
    #[test]
    fn the_heading_input_takes_its_own_height_and_a_plain_one_keeps_the_row() {
        let ctx = egui::Context::default();
        let (mut plain, mut big) = (String::new(), String::new());
        let (mut plain_rect, mut big_rect, mut row) = (egui::Rect::NOTHING, egui::Rect::NOTHING, 0.0);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            row = ui.spacing().interact_size.y;
            plain_rect = ui.add(Input::new(&mut plain).name("Plain")).rect;
            big_rect = ui.add(Input::new(&mut big).heading(row * 1.4).name("Command palette")).rect;
        });
        out.textures_delta.clear();
        assert!((plain_rect.height() - row).abs() < 0.5, "plain keeps the row height: {} vs {row}", plain_rect.height());
        assert!((big_rect.height() - row * 1.4).abs() < 0.5, "heading takes its height: {}", big_rect.height());
    }

    /// A salted field retains its identity when earlier controls change.
    #[test]
    fn a_salted_input_keeps_its_identity_when_its_row_is_rebuilt() {
        let ctx = egui::Context::default();
        let mut text = String::from("Layer 1");
        let (mut salted, mut auto) = (Vec::new(), Vec::new());
        for before in [0, 2] {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                for i in 0..before {
                    ui.label(format!("row {i}"));
                }
                salted.push(ui.add(Input::new(&mut text).persistent_id(("layer", 7)).name("Layer name")).id);
                auto.push(ui.add(Input::new(&mut text).name("Layer name")).id);
            });
            out.textures_delta.clear();
        }
        assert_eq!(salted[0], salted[1], "the salted field keeps its identity with widgets added before it");
        assert_ne!(auto[0], auto[1], "an unsalted field's identity follows its place in the row");
    }
}
