//! The Craft runtime shared by the native shell, the browser and the headless editor.
//! The document, command registry, palette and font stack belong to AniCraft.
use std::sync::{Arc, OnceLock};

use craft::theme::{AppSizes, ColorToken as C, ModePins, Pins, Rgba, ThemeId};
use craft::ui::runtime::env::{RootEnv, Scale};
use craft::ui::runtime::focus::{EditSet, KeepKeys, KeyUse};
use craft::ui::runtime::frame::FrameInput;
use egui::{Context, Id};

use crate::theme::Tokens;

pub fn install(ctx: &Context) {
    ctx.add_plugin(HostNavigation::default());
    let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), Arc::new(craft::window::system::NoWindows)).app_id("anicraft");
    match craft::ui::install(ctx, spec) {
        Ok(()) => ctx.add_plugin(EditorKeys),
        Err(craft::ui::InstallError::AlreadyInstalled) => (),
        Err(error) => eprintln!("AniCraft UI: {error}"), // i18n-exempt: startup diagnostic
    }
}

/// Close editor menus immediately. On the pinned Craft version a fading
/// menu can still run a queued accessibility action after Escape.
pub fn menu_scope<R>(ui: &mut egui::Ui, show: impl FnOnce(&mut egui::Ui) -> R) -> R {
    // This layer is outside the opener's layout. The environment scope must
    // not reserve an empty row below every filter or library entry.
    let mut layer = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
    craft::ui::runtime::env::with_env(&mut layer, |env| env.motion = Some(craft::behavior::MotionMode::Off), show)
}

fn environment() -> Id {
    Id::unique("anicraft_ui_environment")
}

pub fn before_input(ctx: &Context, scale: f32) {
    if let Some(root) = ctx.data(|d| d.get_temp::<RootEnv>(environment())) {
        craft::ui::shell::embed::before_input(ctx, |_| FrameInput::new(root.scale(Scale::new(scale))));
    }
}

/// With no field focused the stage keeps the clipboard, editing chords and Tab
/// (which traverses the artwork). A focused field gets its own editing keys.
pub fn stage(ctx: &Context, id: Id) {
    let keys = KeyUse::CANVAS.with_edits(EditSet::ALL).with_keep(KeepKeys::Tab);
    craft::ui::runtime::focus::host_canvas(ctx, id, keys);
}

/// A painted drag target participates in egui focus, outside Craft's component
/// key routing. Offer the same context action on its accessibility node and take
/// only an exact context chord while the target has focus.
pub fn context_requested(target: &egui::Response) -> bool {
    use egui::{Event, Key, Modifiers, accesskit::Action};
    if !target.enabled() || !target.interact_rect.is_positive() {
        return false;
    }
    let ctx = &target.ctx;
    ctx.accesskit_node_builder(target.id, |n| n.add_action(Action::ShowContextMenu));
    let focused = target.has_focus();
    ctx.input_mut(|input| {
        let mut requested = false;
        input.events.retain(|event| {
            let matches = match event {
                Event::AccessKitActionRequest(req) => req.target_node == target.id.accesskit_id() && req.action == Action::ShowContextMenu,
                Event::Key { key, pressed: true, repeat: false, modifiers, .. } if focused => {
                    (*key == Key::Menu && modifiers.matches_exact(Modifiers::NONE)) || (*key == Key::F10 && modifiers.matches_exact(Modifiers::SHIFT))
                }
                _ => false,
            };
            requested |= matches;
            !matches
        });
        requested
    })
}

/// The active palette can be a user file. Use its resolved colours in both modes
/// so that a system appearance change cannot mix two palettes within one frame.
pub fn palette(ctx: &Context, t: Tokens) {
    static SIZES: OnceLock<Arc<AppSizes>> = OnceLock::new();
    let mut root = RootEnv::new()
        .density(craft::theme::Size::Compact)
        .mode(if t.dark { craft::theme::Mode::Dark } else { craft::theme::Mode::Light })
        .pointer_scoped_field_wheel(true);
    root.sizes = SIZES.get_or_init(|| Arc::new(AppSizes::parse_or_default(include_bytes!("interface/sizes.json")))).clone();
    root.values.set(craft::ui::buttons::PushButtonLook::Filled);
    root.values.set(craft::ui::buttons::TextToggleLook::new(craft::ui::buttons::ActiveLook::Pressed).flat());
    root.values.set(craft::ui::choice::ChoiceLook::Well);
    // Menus light the row under the pointer with the hover fill and keep its ink, rather than Craft's default accent
    // highlight.
    root.values.set(craft::ui::list::CommandHighlight::Hover);
    // Value lists (Swap…, the zoom presets) light the current entry with the selection fill and draw no radio circles.
    root.values.set(craft::ui::menu::ValueMark::Fill);
    if let Some(theme) = library_theme(t) {
        root = root.library_theme(Arc::new(theme));
    }
    ctx.data_mut(|d| d.insert_temp(environment(), root));
}

/// The suite theme with the palette's colours pinned in both modes.
fn library_theme(t: Tokens) -> Option<craft::theme::ThemeDef> {
    let mut theme = craft::theme::builtins().iter().find(|theme| theme.id == ThemeId::suite_default()).cloned()?;
    let id = ThemeId::parse("anicraft.interface").ok()?;
    let pins: Pins = [
        (C::SurfaceBackground, t.field),
        (C::SurfaceChrome, t.chrome),
        (C::SurfacePanel, t.panel),
        (C::SurfaceRaised, t.panel_alt),
        (C::SurfaceSunken, t.header),
        (C::SurfaceControl, t.header),
        (C::TextNormal, t.text),
        (C::TextMuted, t.text_dim),
        (C::TextFaint, t.text_faint),
        (C::TextDisabled, t.text_faint),
        (C::TextOnSelected, t.text),
        (C::LineBorder, t.border),
        (C::LineDivider, t.border),
        (C::LineFocus, t.accent),
        (
            C::LineControlEdge,
            if t.control_outline {
                t.control_edge
            } else if t.control_hairline {
                t.border
            } else {
                egui::Color32::TRANSPARENT
            },
        ),
        (C::StatusBadFg, t.error),
        (C::StatusBadBorder, t.error),
        (C::StatusBadSolid, t.danger),
        (C::StatusGoodFg, t.ok),
        (C::StatusGoodBorder, t.ok),
        (C::StatusGoodSolid, t.ok),
        (C::AccentSolid, t.accent),
        (C::AccentSoft, t.accent_dim),
        (C::AccentBorder, t.accent),
        (C::StateHover, t.hover),
        (C::StatePressed, t.accent_dim),
        (C::StateSelected, t.accent_dim),
        // Selected text in a field, as the editor's egui fields draw it (theme::restyle):
        // the theme file's "text on accent_dim" check then covers Craft fields too.
        (C::StateTextSelection, t.accent_dim),
        (C::StateTextSelectionInk, t.text),
        (C::StateDisabledFill, t.panel),
    ]
    .into_iter()
    .map(|(key, color)| (key, Rgba(color.to_srgba_unmultiplied())))
    .collect();
    theme
        .shape
        .get_or_insert(craft::theme::ShapeSeed { radius: None, radius_offset: None, button_radius: None, edge: None, knob: None, wells: None })
        .button_radius = Some(t.rc());
    theme.id = id;
    theme.name = "AniCraft".into();
    theme.pins = ModePins { dark: pins.clone(), light: pins };
    Some(theme)
}

mod controls;
pub use controls::{
    Action, EditorUi, Picker, TextTone, caption, disabled_radio_reason, error_notice, hang, hung, radio, radio_group, selectable_caption,
};
mod fields;
pub use fields::{Input, LIVE_EDITS, Number, edit_ended, entered, escaped, number_committed, prefix_scrubbed};

/// Whether a Craft overlay (such as a field edit context menu or a Craft menu/select) is open.
pub fn overlay_open(ctx: &Context) -> bool {
    craft::ui::runtime::overlay::top(ctx).is_some()
}

/// Whether either an egui popup or a Craft overlay is open in this viewport.
pub fn any_popup_open(ctx: &Context) -> bool {
    egui::Popup::is_any_open(ctx) || overlay_open(ctx)
}

/// Keep a host egui popup open while a Craft overlay (such as a field's edit context menu)
/// sits above it, so clicking a menu row that extends past the popup bounds runs the command
/// instead of dismissing the popup.
pub fn popup_close_behavior(ctx: &Context, base: egui::PopupCloseBehavior) -> egui::PopupCloseBehavior {
    if overlay_open(ctx) { egui::PopupCloseBehavior::IgnoreClicks } else { base }
}

/// Whether keyboard focus is on a read-only selectable text stop (such as
/// `SelectableText` or `Notice`), which accepts Copy, Select All and caret
/// movement without editing text.
pub fn read_only_text_focused(ctx: &Context) -> bool {
    craft::ui::runtime::focus::focused_rec(ctx).is_some_and(|rec| rec.stop.press_only && !rec.stop.host)
}

/// Whether an editable text widget holds keyboard focus in this viewport.
/// Read-only selectable captions do not count as text fields so editor
/// shortcuts and single-Escape cancellation stay active.
pub fn editing_text(ctx: &Context) -> bool {
    ctx.text_edit_focused() && !read_only_text_focused(ctx)
}

/// Whether `key` is a caret or selection navigation key that stays with a
/// focused read-only selectable text stop rather than firing editor shortcuts.
pub fn is_caret_key(key: egui::Key) -> bool {
    matches!(key, egui::Key::Home | egui::Key::End | egui::Key::ArrowLeft | egui::Key::ArrowRight | egui::Key::ArrowUp | egui::Key::ArrowDown)
}

pub fn context_menu_was_open(ui: &egui::Ui, id: Id) -> bool {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data(|d| d.get_temp::<(bool, u64)>(id)).is_some_and(|(open, last)| open && last.saturating_add(1) == pass)
}

/// Record whether a lazily-built context menu stays open after this pass.
pub fn set_context_menu_open(ui: &egui::Ui, id: Id, open: bool) {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| {
        if open {
            d.insert_temp(id, (true, pass));
        } else {
            d.remove_temp::<(bool, u64)>(id);
        }
    });
}

pub(crate) fn key_activated(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(Id::unique("anicraft_pass_key_activate"))) == Some(ctx.cumulative_pass_nr())
}

pub(crate) fn clear_key_activated(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<u64>(Id::unique("anicraft_pass_key_activate")));
}

pub(crate) fn accesskit_clicked(ctx: &Context, id: Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let target = id.accesskit_id();
    ctx.data(|d| d.get_temp::<(u64, Vec<egui::accesskit::NodeId>)>(Id::unique("anicraft_pass_access_clicks")))
        .is_some_and(|(at, targets)| at == pass && targets.contains(&target))
}

/// egui owns the focus order in its popups and modal layers. Record the traversal
/// before Craft handles input, then apply it after its focus pass.
#[derive(Default)]
struct HostNavigation {
    /// Physical keys currently held per viewport, tracked before Craft consumes
    /// events (such as Space on a menu item) so desktop auto-repeats arriving with
    /// `repeat: false` are recognized accurately even when egui never sees the press.
    keys_down: std::collections::HashMap<egui::ViewportId, std::collections::HashSet<egui::Key>>,
}

impl egui::plugin::Plugin for HostNavigation {
    fn debug_name(&self) -> &'static str {
        "AniCraft dialog navigation" // i18n-exempt: internal plugin name
    }

    fn input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        use egui::{Event, FocusDirection, Key};
        // A focused read-only selectable text stop registers under OwnerClass::Text so
        // Copy, Select All and caret keys stay with it. Drop typed Text events before
        // Craft runs so paired letter presses (Key + Text) are not withdrawn as typing
        // into the read-only text and still reach editor shortcuts.
        let read_only_key = Id::unique(("anicraft_read_only_text_focus", raw.viewport_id));
        if ctx.data(|d| d.get_temp::<bool>(read_only_key)).unwrap_or(false) {
            let mut focus_moved = false;
            raw.events.retain(|event| match event {
                Event::PointerButton { pressed: true, .. } | Event::Key { key: Key::Tab, pressed: true, .. } | Event::AccessKitActionRequest(_) => {
                    focus_moved = true;
                    true
                }
                Event::Text(_) if !focus_moved => false,
                _ => true,
            });
        }
        let down = self.keys_down.entry(raw.viewport_id).or_default();
        let repeated: Vec<bool> = raw
            .events
            .iter()
            .map(|event| match event {
                Event::WindowFocused(false) => {
                    down.clear();
                    false
                }
                Event::Key { key, pressed: true, repeat, .. } => *repeat || !down.insert(*key),
                Event::Key { key, pressed: false, .. } => {
                    down.remove(key);
                    false
                }
                _ => false,
            })
            .collect();
        let popup = egui::Popup::is_any_open(ctx);
        if let Some(top) = craft::ui::runtime::overlay::top(ctx) {
            // Craft's overlay (e.g. a field's edit context menu or a Craft menu/select) owns
            // arrows and Tab; never redirect them to an enclosing egui popup or modal.
            // While an egui popup is also open beneath it, Craft treats the pass as foreign
            // (`areas::popup_open`) and leaves plain Escape/Enter to egui: forward non-repeat
            // Escape to the overlay and translate non-repeat Enter on a Space-activatable Craft
            // item to Space so Craft activates it without dismissing the host popup behind it.
            if popup && !ctx.text_edit_focused() {
                let space_activates = craft::ui::runtime::focus::focused_rec(ctx).is_some_and(|rec| !rec.stop.host && rec.stop.keys.activate.space());
                let mut close_overlay = false;
                let mut idx = 0usize;
                raw.events.retain_mut(|event| {
                    let is_repeat = repeated[idx];
                    idx += 1;
                    let Event::Key { key, physical_key, pressed: true, modifiers, .. } = event else {
                        return true;
                    };
                    if modifiers.any() {
                        return true;
                    }
                    if *key == Key::Escape {
                        if !is_repeat {
                            close_overlay = true;
                        }
                        return false;
                    }
                    if *key == Key::Enter {
                        if is_repeat {
                            return false;
                        }
                        if space_activates {
                            *key = Key::Space;
                            *physical_key = Some(Key::Space);
                        }
                    }
                    true
                });
                if close_overlay {
                    ctx.data_mut(|d| d.insert_temp(Id::unique("anicraft_close_overlay"), top));
                }
            }
            return;
        }
        if !popup && ctx.memory(|m| m.top_modal_layer().is_none()) {
            return;
        }
        // Inside an open egui popup, Craft leaves plain Enter to egui (`record.foreign`), where
        // egui's `key_pressed` would otherwise fire focused buttons/toggles on key auto-repeat,
        // and Craft itself sees Space with `repeat: false` on desktop. Drop repeated Enter/Space
        // presses tracked against physical key state before Craft and egui read them.
        let mut kept_repeated = repeated;
        if popup && !ctx.text_edit_focused() {
            let mut next_repeated = Vec::with_capacity(kept_repeated.len());
            let mut idx = 0usize;
            raw.events.retain(|event| {
                let is_repeat = kept_repeated[idx];
                idx += 1;
                let drop_repeat = matches!(
                    event,
                    Event::Key { key: Key::Enter | Key::Space, pressed: true, modifiers, .. } if is_repeat && !modifiers.any()
                );
                if !drop_repeat {
                    next_repeated.push(is_repeat);
                }
                !drop_repeat
            });
            kept_repeated = next_repeated;
        }
        // Record AccessKit Click targets and unmodified non-repeat Enter/Space before Craft
        // consumes them, so submenu rows in egui menus can distinguish keyboard/screen-reader
        // opens from hover.
        let mut access_clicks = Vec::new();
        let mut key_activate = false;
        for (event, is_repeat) in raw.events.iter().zip(kept_repeated.iter().copied()) {
            match event {
                Event::AccessKitActionRequest(req) if req.action == egui::accesskit::Action::Click => {
                    access_clicks.push(req.target_node);
                }
                Event::Key { key: Key::Enter | Key::Space, pressed: true, modifiers, .. } if !is_repeat && !modifiers.any() => {
                    key_activate = true;
                }
                _ => {}
            }
        }
        if !access_clicks.is_empty() || key_activate {
            ctx.data_mut(|d| {
                if !access_clicks.is_empty() {
                    d.insert_temp(Id::unique("anicraft_raw_access_clicks"), access_clicks);
                }
                if key_activate {
                    d.insert_temp(Id::unique("anicraft_raw_key_activate"), true);
                }
            });
        }
        // Pass all four plain arrows on for every open egui menu/popup, except while a text field
        // inside it has focus or the focused widget explicitly locks that arrow axis (menu bar, flyouts).
        let editing_text = ctx.text_edit_focused();
        let filter = ctx.memory(|m| m.focus_lock_filter()).unwrap_or_default();
        let vertical = popup && !editing_text && !filter.vertical_arrows;
        let horizontal = popup && !editing_text && !filter.horizontal_arrows;
        raw.events.retain(|event| {
            let Event::Key { key, pressed: true, modifiers, .. } = event else { return true };
            let direction = match key {
                Key::Tab if modifiers.shift_only() => FocusDirection::Previous,
                Key::Tab if !modifiers.any() => FocusDirection::Next,
                Key::ArrowDown if vertical && !modifiers.any() => FocusDirection::Down,
                Key::ArrowUp if vertical && !modifiers.any() => FocusDirection::Up,
                Key::ArrowRight if horizontal && !modifiers.any() => FocusDirection::Right,
                Key::ArrowLeft if horizontal && !modifiers.any() => FocusDirection::Left,
                _ => return true,
            };
            let tab = (*key == Key::Tab).then(|| event.clone());
            ctx.data_mut(|d| d.insert_temp(Id::unique("anicraft_navigation"), (direction, tab)));
            // A popup arrow moves focus. It must not also step a number on the way out.
            false
        });
    }
}

/// A host widget immediately before a composite field in a popup. Record this
/// only until the next pass, while this field holds keyboard focus.
pub fn preceding_stop(field: &egui::Response, previous: &egui::Response) {
    if craft::ui::runtime::focus::is_focused(&field.ctx, field.id) {
        field.ctx.data_mut(|d| d.insert_temp(Id::unique("anicraft_preceding_stop"), (field.id, previous.id)));
    }
}

/// A dialog can own Escape even when its focused field handled the cancel
/// intent. Forward one press to the editor's normal cancellation path.
struct EditorKeys;

impl egui::plugin::Plugin for EditorKeys {
    fn debug_name(&self) -> &'static str {
        "AniCraft editor keys" // i18n-exempt: internal egui plugin debug name
    }
    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        let pass = ctx.cumulative_pass_nr();
        use craft::ui::runtime::keys::{Intent, with_window_intents};
        type Traversal = (egui::FocusDirection, Option<egui::Event>);
        if let Some(clicks) = ctx.data_mut(|d| d.remove_temp::<Vec<egui::accesskit::NodeId>>(Id::unique("anicraft_raw_access_clicks"))) {
            ctx.data_mut(|d| d.insert_temp(Id::unique("anicraft_pass_access_clicks"), (pass, clicks)));
        }
        if ctx.data_mut(|d| d.remove_temp::<bool>(Id::unique("anicraft_raw_key_activate"))).unwrap_or(false) {
            ctx.data_mut(|d| d.insert_temp(Id::unique("anicraft_pass_key_activate"), pass));
        }
        let preceding = ctx.data_mut(|d| {
            let key = Id::unique("anicraft_preceding_stop");
            let stop = d.get_temp::<(Id, Id)>(key);
            d.remove::<(Id, Id)>(key);
            stop
        });
        if let Some((direction, tab)) = ctx.data_mut(|d| d.remove_temp::<Traversal>(Id::unique("anicraft_navigation"))) {
            // Decide before egui walks the field and its editable part. A queued
            // Previous would move back to the field again on key release.
            if matches!(direction, egui::FocusDirection::Previous)
                && let Some((field, previous)) = preceding
                && craft::ui::runtime::focus::is_focused(ctx, field)
            {
                ctx.memory_mut(|m| m.request_focus(previous));
            } else {
                // Tool flyouts handle Tab by closing and traversing from the anchor.
                if let Some(tab) = tab {
                    ctx.input_mut(|input| input.events.push(tab));
                }
                ctx.memory_mut(|m| m.move_focus(direction));
            }
        }
        // A menu above the host owns the first Escape. Taking the window
        // intent here would pass it through to the artwork behind the menu.
        let close_overlay = ctx.data_mut(|d| {
            let key = Id::unique("anicraft_close_overlay");
            let id = d.get_temp::<Id>(key);
            d.remove::<Id>(key);
            id
        });
        if let Some(top) = close_overlay {
            craft::ui::runtime::overlay::request_close(ctx, top, craft::ui::runtime::overlay::CloseReason::Escape);
            return;
        }
        if craft::ui::runtime::overlay::top(ctx).is_some() {
            return;
        }
        if with_window_intents(ctx, false, |queue| queue.take(Intent::Cancel)) || !craft::ui::runtime::keys::escape_places(ctx).is_empty() {
            ctx.input_mut(|input| {
                if !input.key_pressed(egui::Key::Escape) {
                    input.events.push(egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        modifiers: input.modifiers,
                        pressed: true,
                        repeat: false,
                    });
                }
            });
        }
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        let key = Id::unique(("anicraft_read_only_text_focus", ctx.viewport_id()));
        let read_only = read_only_text_focused(ctx);
        ctx.data_mut(|d| {
            if read_only {
                d.insert_temp(key, true);
            } else {
                d.remove_temp::<bool>(key);
            }
        });
    }
}

/// Whether Craft's focus is on the field: a form's one-shot `Input::focus_once` flag is spent only once it is.
pub fn holds_focus(r: &egui::Response) -> bool {
    craft::ui::runtime::focus::is_focused(&r.ctx, r.id)
}

/// Move both Craft and host focus when a form opens with a selected field.
pub fn focus(r: &egui::Response) {
    use craft::ui::runtime::focus::{FocusTarget, request};
    request(&r.ctx, FocusTarget::Id(r.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::theme::{Appearance, Contrast, Mode, Size, TextSize};

    #[test]
    fn a_picker_arrow_navigates_once_and_does_not_also_edit_the_current_field() {
        use egui::plugin::Plugin;
        use egui::{Event, FocusDirection, Key, Modifiers};

        let ctx = Context::default();
        let popup = Id::unique("test_number_picker");
        ctx.data_mut(|d| d.insert_temp(Id::unique("anicraft_picker"), popup));
        egui::Popup::open_id(&ctx, popup);
        let press = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        for (key, direction) in [(Key::ArrowDown, FocusDirection::Down), (Key::ArrowUp, FocusDirection::Up)] {
            let modified = press(key, Modifiers::SHIFT);
            let mut input = egui::RawInput { events: vec![press(key, Modifiers::NONE), modified.clone()], ..Default::default() };
            HostNavigation::default().input_hook(&ctx, &mut input);
            assert_eq!(input.events, vec![modified]);
            let nav = ctx.data_mut(|d| d.remove_temp::<(FocusDirection, Option<Event>)>(Id::unique("anicraft_navigation")));
            assert_eq!(nav, Some((direction, None)));
        }
    }

    #[test]
    fn open_egui_menus_forward_all_four_plain_arrows_unless_text_or_locked() {
        use egui::plugin::Plugin;
        use egui::{Event, FocusDirection, Key, Modifiers};

        let ctx = Context::default();
        let popup = Id::unique("test_context_menu");
        egui::Popup::open_id(&ctx, popup);
        let press = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        for (key, direction) in [
            (Key::ArrowDown, FocusDirection::Down),
            (Key::ArrowUp, FocusDirection::Up),
            (Key::ArrowRight, FocusDirection::Right),
            (Key::ArrowLeft, FocusDirection::Left),
        ] {
            let mut input = egui::RawInput { events: vec![press(key, Modifiers::NONE)], ..Default::default() };
            HostNavigation::default().input_hook(&ctx, &mut input);
            assert!(input.events.is_empty(), "plain {key:?} is routed for menu navigation");
            let nav = ctx.data_mut(|d| d.remove_temp::<(FocusDirection, Option<Event>)>(Id::unique("anicraft_navigation")));
            assert_eq!(nav, Some((direction, None)));
        }
        // When a widget inside the popup holds a text edit focus, arrows stay with the field.
        let mut buf = String::from("abc");
        let mut edit_id = Id::NULL;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let r = ui.text_edit_singleline(&mut buf);
            edit_id = r.id;
            r.request_focus();
        });
        out.textures_delta.clear();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = ui.text_edit_singleline(&mut buf);
        });
        out.textures_delta.clear();
        assert!(ctx.text_edit_focused(), "text edit is focused");
        let ev = press(Key::ArrowLeft, Modifiers::NONE);
        let mut input = egui::RawInput { events: vec![ev.clone()], ..Default::default() };
        HostNavigation::default().input_hook(&ctx, &mut input);
        assert_eq!(input.events, vec![ev], "focused text edit keeps its arrow keys");
        assert!(ctx.data(|d| d.get_temp::<(FocusDirection, Option<Event>)>(Id::unique("anicraft_navigation"))).is_none());
        ctx.memory_mut(|m| m.surrender_focus(edit_id));
    }

    /// Selected text in a Craft field is highlighted as the editor's egui fields highlight it
    /// (theme::restyle: `text` on `accent_dim`), in every built-in palette, not in Craft's faded
    /// accent, so the theme file's "text on accent_dim" contrast check covers both kinds of field.
    #[test]
    fn craft_fields_highlight_selected_text_in_the_editor_selection_colours() {
        for (palette, _, _) in crate::theme::Palette::ALL {
            let t = *palette.tokens();
            let theme = library_theme(t).expect("the suite theme with the palette pinned");
            let mode = if t.dark { Mode::Dark } else { Mode::Light };
            let appearance =
                Appearance { mode, contrast: Contrast::Standard, size: Size::Compact, text_size: TextSize::default(), reduced_motion: false };
            let tokens = craft::theme::resolve(&theme, appearance, None).tokens;
            assert_eq!(tokens.color(C::StatusBadBorder), Rgba(t.error.to_srgba_unmultiplied()), "{palette:?}: the invalid field");
            assert_eq!(tokens.color(C::StatusBadSolid), Rgba(t.danger.to_srgba_unmultiplied()), "{palette:?}: the destructive fill");
            assert_eq!(tokens.color(C::StatusGoodFg), Rgba(t.ok.to_srgba_unmultiplied()), "{palette:?}: the success message");
            assert_eq!(tokens.color(C::StateTextSelection), Rgba(t.accent_dim.to_srgba_unmultiplied()), "{palette:?}: the selection fill");
            assert_eq!(tokens.color(C::StateTextSelectionInk), Rgba(t.text.to_srgba_unmultiplied()), "{palette:?}: the selected text");
        }
    }
}
