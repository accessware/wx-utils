//! A Customize Keyboard Shortcuts dialog for any app that can describe its own keymap.
//!
//! The app keeps its own action type and its own storage; this crate owns the window. Implement
//! [`ShortcutModel`] over whatever your config already looks like and hand it to
//! [`prompt_for_shortcuts`], which returns an edited copy when the user confirms.
//!
//! ```no_run
//! # use wx_keymap::{KeyChord, ShortcutModel, TabScope, prompt_for_shortcuts};
//! # use wxdragon::prelude::*;
//! # #[derive(Clone)]
//! # struct MyShortcuts;
//! impl ShortcutModel for MyShortcuts {
//!     type Action = u32;
//!     fn tabs(&self) -> Vec<String> { vec!["File".to_string(), "Go".to_string()] }
//!     // Two category tabs over one keymap: both are always in the same mode.
//!     fn tab_scope(&self, _tab: usize) -> TabScope { TabScope::Mode(0) }
//!     # fn actions(&self, _tab: usize) -> Vec<u32> { vec![] }
//!     # fn action_name(&self, _action: u32) -> String { String::new() }
//!     # fn chord(&self, _tab: usize, _action: u32) -> Option<KeyChord> { None }
//!     # fn set_chord(&mut self, _tab: usize, _action: u32, _chord: Option<KeyChord>) {}
//!     # fn reset_action(&mut self, _tab: usize, _action: u32) {}
//!     // ... the rest of the trait
//! }
//!
//! # fn example(parent: &Frame, current: &MyShortcuts) {
//! if let Some(updated) = prompt_for_shortcuts(parent, current) {
//!     // save `updated`
//! }
//! # }
//! ```
//!
//! An app with a single shortcut to change can call [`prompt_for_shortcut`] instead, which needs no
//! model.
//!
//! Tab and Escape can't be chosen, even with modifiers, since they work the dialog. The arrow keys
//! can be pressed with Ctrl or Alt. Without either, they move around the key field.
//!
//! This only edits [`TabScope::Global`] shortcuts. Registering them with the system is for another
//! crate, such as patchboard.

use std::{cell::RefCell, rc::Rc};

use patois::t;
use wx_utils::{DestroyOnDrop, add_ok_cancel_footer, build_ok_cancel_buttons, confirm, dialog_padding, show_warning};
use wxdragon::prelude::*;

mod capture;
mod layout;

use key_chord::Modifiers;
pub use key_chord::{self, KeyChord};
pub use layout::{display_chord, display_key_name, us_punctuation_at};

/// When a tab's shortcuts are active, which is what decides whether two bindings can collide:
/// two chords only conflict if their tabs can be active at the same time.
///
/// * Category tabs that group one keymap put every tab in the same [`Mode`](TabScope::Mode).
/// * Input modes, where only one is on at a time and the same key can mean different things in
///   each, give each tab a mode of its own.
/// * System-wide hotkeys are [`Global`](TabScope::Global). They fire even while the app's own
///   window has focus, so they conflict with every other tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabScope {
	/// Active whenever the app is running, whether or not its window has focus.
	///
	/// The dialog requires a modifier besides Shift on these chords, since a bare key would take that
	/// key from every other program. It also offers the Win modifier, which only global hotkeys can
	/// use, as Win on Windows and Super on Linux.
	Global,
	/// Active while the app is in this mode. Tabs in the same mode share a keymap and conflict
	/// with each other; tabs in different modes never do.
	Mode(u32),
}

impl TabScope {
	/// Whether a binding in one scope can collide with a binding in the other.
	#[must_use]
	pub const fn overlaps(self, other: Self) -> bool {
		match (self, other) {
			(Self::Global, _) | (_, Self::Global) => true,
			(Self::Mode(a), Self::Mode(b)) => a == b,
		}
	}
}

/// An app's keymap, as much of it as the dialog needs to see.
///
/// `tab` is an index into [`tabs`](ShortcutModel::tabs) throughout. When several tabs share a
/// [`TabScope::Mode`] it only says which tab the user is looking at and the lookups can ignore it;
/// otherwise it selects which keymap to read or write.
pub trait ShortcutModel: Clone {
	/// The app's action identifier. Usually a fieldless enum.
	type Action: Copy + Eq;

	/// Tab labels, in order, already translated. One tab is fine.
	fn tabs(&self) -> Vec<String>;

	/// When `tab`'s shortcuts are active. See [`TabScope`].
	fn tab_scope(&self, tab: usize) -> TabScope;

	/// The actions listed under `tab`, in the order they should appear.
	fn actions(&self, tab: usize) -> Vec<Self::Action>;

	/// The action's name as the user should read it, already translated.
	fn action_name(&self, action: Self::Action) -> String;

	/// The chord currently bound to `action`, or `None` when it is unbound.
	fn chord(&self, tab: usize, action: Self::Action) -> Option<KeyChord>;

	/// Binds `action` to `chord`, or unbinds it when `chord` is `None`.
	///
	/// Unbinding is not the same as resetting: this has to survive as an explicit "no shortcut"
	/// rather than falling back to the default, which is what
	/// [`reset_action`](ShortcutModel::reset_action) is for.
	fn set_chord(&mut self, tab: usize, action: Self::Action, chord: Option<KeyChord>);

	/// Drops any override on `action`, so it goes back to its default chord.
	fn reset_action(&mut self, tab: usize, action: Self::Action);

	/// Drops every override the user could have reached from `tab`.
	///
	/// That is every tab in the same [`TabScope::Mode`] as `tab`, or only `tab` itself when it is
	/// [`TabScope::Global`]. Unless you say otherwise, each action listed there is reset with
	/// [`reset_action`](ShortcutModel::reset_action).
	fn reset_all(&mut self, tab: usize) {
		for tab in tabs_reset_with(self, tab) {
			for action in self.actions(tab) {
				self.reset_action(tab, action);
			}
		}
	}

	/// Why `chord` can't be bound to `action`, already translated, for an app with rules of its
	/// own, such as keeping letters for typing. The dialog shows the reason and changes nothing.
	/// `None`, the default, allows it.
	///
	/// It's only asked about chords the user enters, after the dialog's own rule that a
	/// [`TabScope::Global`] chord needs a modifier, and before looking for conflicts.
	fn refuse_chord(&self, _tab: usize, _action: Self::Action, _chord: KeyChord) -> Option<String> {
		None
	}

	/// Whether the app also matches a punctuation chord by the key's place on a US keyboard, with
	/// [`us_punctuation_at`]. Then such a chord can be pressed on any layout, and the list doesn't
	/// mark it as missing from the one in use. Off by default.
	fn matches_by_place(&self) -> bool {
		false
	}
}

/// Shows the Customize Keyboard Shortcuts dialog for `initial`.
///
/// Edits are made against a copy, so nothing changes unless the user confirms, in which case the
/// edited model is returned for the caller to save.
///
/// Setting or resetting a shortcut that something else has asks whether to reassign it. Unless
/// the user agrees, nothing changes.
#[must_use]
pub fn prompt_for_shortcuts<M: ShortcutModel + 'static>(parent: &dyn WxWidget, initial: &M) -> Option<M> {
	// TRANSLATORS: Title of the Keyboard Shortcuts dialog.
	let dialog = Dialog::builder(parent, &t("Customize Keyboard Shortcuts"))
		.with_size(parent.from_dip_int(600), parent.from_dip_int(560))
		.build();
	let _destroy = DestroyOnDrop(dialog);
	let editor = Rc::new(Editor { dialog, model: RefCell::new(initial.clone()), lists: RefCell::default() });
	let notebook = Notebook::builder(&dialog).build();
	for (tab, label) in initial.tabs().iter().enumerate() {
		let panel = build_tab(notebook, &editor, tab);
		notebook.add_page(&panel, label, tab == 0, None);
	}
	// TRANSLATORS: OK button that saves the customized shortcuts in the Keyboard Shortcuts dialog.
	let (ok_button, cancel_button) = build_ok_cancel_buttons(&dialog, &t("OK"));
	let content_sizer = BoxSizer::builder(Orientation::Vertical).build();
	content_sizer.add(&notebook, 1, SizerFlag::Expand | SizerFlag::All, dialog_padding(&dialog));
	add_ok_cancel_footer(content_sizer, ok_button, cancel_button);
	dialog.set_sizer(content_sizer, true);
	dialog.centre();
	(dialog.show_modal() == ID_OK).then(|| editor.model.borrow().clone())
}

/// Asks for one shortcut, for an app with a single one to change, where a list to pick it from
/// would only be in the way.
///
/// `action_name` is what the shortcut does, already translated. A [`TabScope::Global`] `scope`
/// offers the Win modifier, except on macOS, and refuses a chord without a modifier besides Shift,
/// asking again. There's no keymap to look in here, so checking for conflicts is up to the app.
///
/// The two levels of `Option` are different answers: `None` means the user canceled and nothing
/// should change, `Some(None)` means they cleared the shortcut on purpose, and `Some(Some(chord))`
/// is the new one.
#[must_use]
#[allow(clippy::option_option)]
pub fn prompt_for_shortcut(
	parent: &dyn WxWidget,
	action_name: &str,
	current: Option<KeyChord>,
	scope: TabScope,
) -> Option<Option<KeyChord>> {
	let mut shown = current;
	loop {
		let answer = capture::prompt_for_key_chord(parent, action_name, shown, scope == TabScope::Global, false)?;
		match answer {
			Some(chord) if takes_a_bare_key(chord, scope) => {
				warn_bare_key(parent);
				shown = Some(chord);
			}
			answer => return Some(answer),
		}
	}
}

/// Whether `chord` would take a key from every other program, by being system-wide without a
/// modifier that sets it apart from typing.
const fn takes_a_bare_key(chord: KeyChord, scope: TabScope) -> bool {
	matches!(scope, TabScope::Global) && chord.modifiers().with(Modifiers::SHIFT, false).is_empty()
}

fn warn_bare_key(parent: &dyn WxWidget) {
	let reason = if cfg!(windows) {
		// TRANSLATORS: Shown when a system-wide shortcut has no Ctrl, Alt, or Win modifier.
		t("A system-wide shortcut needs Ctrl, Alt, or Win, or it would take that key from every other program.")
	} else if cfg!(target_os = "macos") {
		// TRANSLATORS: Shown when a system-wide shortcut has no Cmd, Option, or Control modifier, on macOS.
		t("A system-wide shortcut needs Cmd, Option, or Control, or it would take that key from every other program.")
	} else {
		// TRANSLATORS: Shown when a system-wide shortcut has no Ctrl, Alt, or Super modifier, on Linux.
		t("A system-wide shortcut needs Ctrl, Alt, or Super, or it would take that key from every other program.")
	};
	warn_not_allowed(parent, &reason);
}

fn warn_not_allowed(parent: &dyn WxWidget, reason: &str) {
	// TRANSLATORS: Title of the dialog refusing a shortcut that can't be used.
	show_warning(parent, reason, &t("Shortcut Not Allowed"));
}

/// What the open dialog's handlers share.
struct Editor<M: ShortcutModel> {
	dialog: Dialog,
	model: RefCell<M>,
	/// Each tab's list, with the actions its rows show.
	lists: RefCell<Vec<(ListBox, Vec<M::Action>)>>,
}

impl<M: ShortcutModel> Editor<M> {
	/// The action selected in `tab`'s list.
	fn selected(&self, tab: usize) -> Option<M::Action> {
		let lists = self.lists.borrow();
		let (list_box, actions) = lists.get(tab)?;
		actions.get(usize::try_from(list_box.get_selection()?).ok()?).copied()
	}

	/// Keeps `edited`, and shows it.
	///
	/// Every tab is refreshed rather than just the edited one, because reassigning a chord away
	/// from another action changes a row the user may be able to see in a different tab. Each row
	/// is rewritten in place, so the selection and the screen reader's position in the list
	/// survive.
	fn keep(&self, edited: M) {
		for (tab, (list_box, actions)) in self.lists.borrow().iter().enumerate() {
			for (row, &action) in (0..).zip(actions) {
				list_box.set_string(row, &format_list_item(&edited, tab, action));
			}
		}
		*self.model.borrow_mut() = edited;
	}

	/// Asks for a new chord for the selected action.
	fn set(&self, tab: usize) {
		let Some(action) = self.selected(tab) else { return };
		// A copy, so that nothing is borrowed while a dialog is open, and nothing has changed if
		// the user backs out half way.
		let mut edited = self.model.borrow().clone();
		let scope = edited.tab_scope(tab);
		let Some(result) = capture::prompt_for_key_chord(
			&self.dialog,
			&edited.action_name(action),
			edited.chord(tab, action),
			scope == TabScope::Global,
			uses_layout_names(&edited, tab),
		) else {
			return;
		};
		if let Some(chord) = result {
			if takes_a_bare_key(chord, scope) {
				warn_bare_key(&self.dialog);
				return;
			}
			if let Some(reason) = edited.refuse_chord(tab, action, chord) {
				warn_not_allowed(&self.dialog, &reason);
				return;
			}
			let clash = Clash::find(&edited, tab, action, chord);
			if !self.reassign(&mut edited, clash) {
				return;
			}
		}
		edited.set_chord(tab, action, result);
		self.keep(edited);
	}

	fn clear(&self, tab: usize) {
		let Some(action) = self.selected(tab) else { return };
		let mut edited = self.model.borrow().clone();
		edited.set_chord(tab, action, None);
		self.keep(edited);
	}

	fn reset(&self, tab: usize) {
		let Some(action) = self.selected(tab) else { return };
		let mut edited = self.model.borrow().clone();
		edited.reset_action(tab, action);
		// The user may have given the default to something else since.
		if let Some(chord) = edited.chord(tab, action) {
			let clash = Clash::find(&edited, tab, action, chord);
			if !self.reassign(&mut edited, clash) {
				return;
			}
		}
		self.keep(edited);
	}

	fn reset_all(&self, tab: usize) {
		let mut edited = self.model.borrow().clone();
		let tabs = tabs_reset_with(&edited, tab);
		let message = if tabs.len() > 1 {
			// TRANSLATORS: Confirmation prompt shown when resetting keyboard shortcuts that span more than one tab to their defaults.
			t("Reset all shortcuts to their default values?")
		} else {
			// TRANSLATORS: Confirmation prompt shown when resetting the current tab's keyboard shortcuts to their defaults.
			t("Reset all shortcuts in this tab to their default values?")
		};
		// TRANSLATORS: Title of the confirmation dialog for resetting keyboard shortcuts to their defaults.
		if !confirm(&self.dialog, &message, &t("Reset Shortcuts")) {
			return;
		}
		edited.reset_all(tab);
		for clash in clashes_after_reset(&edited, &tabs) {
			if !self.reassign(&mut edited, clash) {
				return;
			}
		}
		self.keep(edited);
	}

	/// Unbinds the actions `clash` is with, asking about each, so the one it's for can have the
	/// chord. Returns `false` if the user wants one kept, which leaves `model` half done.
	fn reassign(&self, model: &mut M, clash: Clash<M::Action>) -> bool {
		let Clash { tab, action, chord, others } = clash;
		others.into_iter().all(|(other_tab, other)| {
			// TRANSLATORS: the three {} are, in order: the key chord, the action it's currently assigned to, and the action being (re)assigned to it
			let message = t("'{}' is already assigned to '{}'. Reassign it to '{}'?")
				.replacen("{}", &format_chord(chord, uses_layout_names(model, tab)), 1)
				.replacen("{}", &model.action_name(other), 1)
				.replacen("{}", &model.action_name(action), 1);
			// TRANSLATORS: Title of the dialog warning that a shortcut is already taken
			let agreed = confirm(&self.dialog, &message, &t("Shortcut Conflict"));
			if agreed {
				model.set_chord(other_tab, other, None);
			}
			agreed
		})
	}
}

fn build_tab<M: ShortcutModel + 'static>(notebook: Notebook, editor: &Rc<Editor<M>>, tab: usize) -> Panel {
	let panel = Panel::builder(&notebook).with_style(PanelStyle::TabTraversal).build();
	let padding = dialog_padding(&panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();
	// TRANSLATORS: Label above the list of shortcuts for a tab in the Keyboard Shortcuts dialog.
	let list_label = StaticText::builder(&panel).with_label(&t("&Shortcuts:")).build();
	sizer.add(&list_label, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, padding);
	let list_box = ListBox::builder(&panel).build();
	let actions = editor.model.borrow().actions(tab);
	for &action in &actions {
		list_box.append(&format_list_item(&*editor.model.borrow(), tab, action));
	}
	if !actions.is_empty() {
		list_box.set_selection(0, true);
	}
	editor.lists.borrow_mut().push((list_box, actions));
	sizer.add(&list_box, 1, SizerFlag::Expand | SizerFlag::All, padding);
	// TRANSLATORS: Button in the Keyboard Shortcuts dialog that opens a prompt to assign a new shortcut to the selected action.
	let set_button = Button::builder(&panel).with_label(&t("&Set Shortcut...")).build();
	// TRANSLATORS: Button in the Keyboard Shortcuts dialog that removes the shortcut assigned to the selected action.
	let clear_button = Button::builder(&panel).with_label(&t("&Clear Shortcut")).build();
	// TRANSLATORS: Button in the Keyboard Shortcuts dialog that restores the selected action's shortcut to its default.
	let reset_button = Button::builder(&panel).with_label(&t("&Reset to Default")).build();
	// TRANSLATORS: Button in the Keyboard Shortcuts dialog that restores every action's shortcut to its default.
	let reset_all_button = Button::builder(&panel).with_label(&t("Reset &All to Defaults")).build();
	let buttons_sizer = BoxSizer::builder(Orientation::Horizontal).build();
	for button in [&set_button, &clear_button, &reset_button, &reset_all_button] {
		buttons_sizer.add(button, 0, SizerFlag::Right, padding);
	}
	sizer.add_sizer(&buttons_sizer, 0, SizerFlag::Expand | SizerFlag::All, padding);
	panel.set_sizer(sizer, true);
	let on = |act: fn(&Editor<M>, usize)| {
		let editor = Rc::clone(editor);
		move || act(&editor, tab)
	};
	let (set, set_from_list) = (on(Editor::set), on(Editor::set));
	set_button.on_click(move |_| set());
	list_box.on_item_double_clicked(move |_| set_from_list());
	let clear = on(Editor::clear);
	clear_button.on_click(move |_| clear());
	let reset = on(Editor::reset);
	reset_button.on_click(move |_| reset());
	let reset_all = on(Editor::reset_all);
	reset_all_button.on_click(move |_| reset_all());
	panel
}

/// Whether `tab`'s chords are shown by the key they're on in the layout in use. A global hotkey is
/// registered through the key `VkKeyScan` names instead, so it keeps its literal key name.
fn uses_layout_names<M: ShortcutModel>(model: &M, tab: usize) -> bool {
	model.tab_scope(tab) != TabScope::Global && model.matches_by_place()
}

fn format_chord(chord: KeyChord, use_layout_names: bool) -> String {
	if use_layout_names { layout::display_chord(chord) } else { chord.to_platform_string() }
}

fn format_list_item<M: ShortcutModel>(model: &M, tab: usize, action: M::Action) -> String {
	let chord = model.chord(tab, action);
	// TRANSLATORS: Shown in the Customize Keyboard Shortcuts list in place of a key combination when an action has no shortcut assigned
	let chord_str = chord.map_or_else(|| t("None"), |c| format_chord(c, uses_layout_names(model, tab)));
	let stranded = model.tab_scope(tab) != TabScope::Global
		&& chord.is_some_and(|c| !layout::is_typable(c, model.matches_by_place()));
	let chord_str = if stranded {
		// TRANSLATORS: A shortcut in the Customize Keyboard Shortcuts list whose key is not on the keyboard layout in use, so it cannot be pressed. The {} placeholder is replaced with the shortcut, for example "Ctrl+;".
		t("{} (not on this keyboard layout)").replace("{}", &chord_str)
	} else {
		chord_str
	};
	format!("{}: {}", model.action_name(action), chord_str)
}

/// An action, and a tab that lists it.
type Binding<A> = (usize, A);

/// The tabs that Reset All in `tab` covers. See [`ShortcutModel::reset_all`].
fn tabs_reset_with<M: ShortcutModel>(model: &M, tab: usize) -> Vec<usize> {
	match model.tab_scope(tab) {
		TabScope::Global => vec![tab],
		scope @ TabScope::Mode(_) => (0..model.tabs().len()).filter(|&other| model.tab_scope(other) == scope).collect(),
	}
}

/// A chord wanted for `action`, and every other binding that would collide with it.
#[derive(Debug, PartialEq, Eq)]
struct Clash<A> {
	tab: usize,
	action: A,
	chord: KeyChord,
	others: Vec<Binding<A>>,
}

impl<A: Copy + Eq> Clash<A> {
	/// Looks for bindings `chord` would collide with, giving each once.
	///
	/// Only tabs whose [`TabScope`] overlaps `tab`'s are searched, since a chord can't collide
	/// with one that is never active at the same time. There can still be several: a global chord
	/// overlaps modes that don't overlap each other, and so can share a chord.
	fn find(model: &impl ShortcutModel<Action = A>, tab: usize, action: A, chord: KeyChord) -> Self {
		let mut seen = vec![(model.tab_scope(tab), action)];
		let mut others = Vec::new();
		for other_tab in 0..model.tabs().len() {
			let scope = model.tab_scope(other_tab);
			if !scope.overlaps(model.tab_scope(tab)) {
				continue;
			}
			for other in model.actions(other_tab) {
				// The same action in another tab of one scope is the same binding, seen from there.
				if !seen.contains(&(scope, other))
					&& model.chord(other_tab, other).is_some_and(|taken| taken.conflicts_with(chord))
				{
					seen.push((scope, other));
					others.push((other_tab, other));
				}
			}
		}
		Self { tab, action, chord, others }
	}
}

/// Where the defaults in the `tabs` just reset collide with the other tabs, which weren't. The
/// defaults colliding with each other is the app's own doing.
fn clashes_after_reset<M: ShortcutModel>(model: &M, tabs: &[usize]) -> Vec<Clash<M::Action>> {
	let mut clashes: Vec<Clash<M::Action>> = Vec::new();
	for &tab in tabs {
		for action in model.actions(tab) {
			// Tabs reset together share a keymap, so an action listed in two of them is one binding.
			if clashes.iter().any(|clash| clash.action == action) {
				continue;
			}
			let Some(chord) = model.chord(tab, action) else { continue };
			let mut clash = Clash::find(model, tab, action, chord);
			clash.others.retain(|(other_tab, _)| !tabs.contains(other_tab));
			if !clash.others.is_empty() {
				clashes.push(clash);
			}
		}
	}
	clashes
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Tabs given as (scope, [(action, chord)]).
	#[derive(Clone)]
	struct Model(Vec<(TabScope, Vec<(u32, &'static str)>)>);

	impl ShortcutModel for Model {
		type Action = u32;

		fn tabs(&self) -> Vec<String> {
			(0..self.0.len()).map(|i| i.to_string()).collect()
		}

		fn tab_scope(&self, tab: usize) -> TabScope {
			self.0[tab].0
		}

		fn actions(&self, tab: usize) -> Vec<u32> {
			self.0[tab].1.iter().map(|(action, _)| *action).collect()
		}

		fn action_name(&self, action: u32) -> String {
			action.to_string()
		}

		fn chord(&self, tab: usize, action: u32) -> Option<KeyChord> {
			self.0[tab]
				.1
				.iter()
				.find(|(a, _)| *a == action)
				.and_then(|(_, chord)| KeyChord::parse_optional(chord).unwrap())
		}

		fn set_chord(&mut self, tab: usize, action: u32, chord: Option<KeyChord>) {
			assert_eq!(chord, None, "only unbinding is tested");
			self.rebind(tab, action, "");
		}

		/// Every action's default is F1.
		fn reset_action(&mut self, tab: usize, action: u32) {
			self.rebind(tab, action, "F1");
		}
	}

	impl Model {
		fn rebind(&mut self, tab: usize, action: u32, chord: &'static str) {
			self.0[tab].1.iter_mut().find(|(a, _)| *a == action).unwrap().1 = chord;
		}
	}

	fn conflicts(model: &Model, tab: usize, action: u32, text: &str) -> Vec<(usize, u32)> {
		Clash::find(model, tab, action, chord(text)).others
	}

	fn chord(text: &str) -> KeyChord {
		text.parse().unwrap()
	}

	#[test]
	fn global_overlaps_everything_and_modes_only_themselves() {
		assert!(TabScope::Global.overlaps(TabScope::Mode(0)));
		assert!(TabScope::Mode(1).overlaps(TabScope::Global));
		assert!(TabScope::Mode(2).overlaps(TabScope::Mode(2)));
		assert!(!TabScope::Mode(0).overlaps(TabScope::Mode(1)));
	}

	#[test]
	fn only_a_system_wide_chord_needs_a_modifier_besides_shift() {
		for bare in ["B", "Shift+B", "F5"] {
			assert!(takes_a_bare_key(chord(bare), TabScope::Global), "{bare}");
			assert!(!takes_a_bare_key(chord(bare), TabScope::Mode(0)), "{bare}");
		}
		for fine in ["Ctrl+B", "RawCtrl+B", "Alt+Shift+B", "Win+B"] {
			assert!(!takes_a_bare_key(chord(fine), TabScope::Global), "{fine}");
		}
	}

	#[test]
	fn separate_modes_can_reuse_a_chord() {
		let model = Model(vec![(TabScope::Mode(0), vec![(1, "Ctrl+R")]), (TabScope::Mode(1), vec![(2, "Ctrl+R")])]);
		assert_eq!(conflicts(&model, 1, 2, "Ctrl+R"), []);
	}

	#[test]
	fn a_global_chord_conflicts_with_every_mode() {
		let model = Model(vec![
			(TabScope::Mode(0), vec![(1, "Ctrl+Up")]),
			(TabScope::Mode(1), vec![(2, "Alt+R")]),
			(TabScope::Global, vec![(3, "Ctrl+Win+Up")]),
		]);
		assert_eq!(conflicts(&model, 2, 3, "Ctrl+Up"), [(0, 1)]);
		assert_eq!(conflicts(&model, 2, 3, "Alt+R"), [(1, 2)]);
		// And the other way round: a local chord runs into a global one.
		assert_eq!(conflicts(&model, 0, 1, "Ctrl+Win+Up"), [(2, 3)]);
	}

	#[test]
	fn tabs_in_one_mode_share_a_keymap() {
		// Two category tabs over one keymap, listing the same action.
		let model =
			Model(vec![(TabScope::Mode(0), vec![(1, "Ctrl+O")]), (TabScope::Mode(0), vec![(1, "Ctrl+O"), (2, "")])]);
		// Rebinding action 1 to its own chord isn't a conflict with itself in the other tab.
		assert_eq!(conflicts(&model, 1, 1, "Ctrl+O"), []);
		assert_eq!(conflicts(&model, 1, 2, "Ctrl+O"), [(0, 1)]);
	}
	#[test]
	fn a_global_chord_can_conflict_with_several_modes_at_once() {
		let model = Model(vec![
			(TabScope::Mode(0), vec![(1, "Ctrl+Up")]),
			(TabScope::Mode(1), vec![(1, "Ctrl+Up"), (2, "Ctrl+Up")]),
			(TabScope::Global, vec![(3, "")]),
		]);
		assert_eq!(conflicts(&model, 2, 3, "Ctrl+Up"), [(0, 1), (1, 1), (1, 2)]);
	}

	#[test]
	fn a_binding_listed_in_two_tabs_is_one_conflict() {
		let model =
			Model(vec![(TabScope::Mode(0), vec![(1, "Ctrl+O")]), (TabScope::Mode(0), vec![(1, "Ctrl+O"), (2, "")])]);
		assert_eq!(conflicts(&model, 1, 2, "Ctrl+O"), [(0, 1)]);
	}

	#[test]
	fn reset_all_covers_the_tabs_of_one_mode_or_a_single_global_tab() {
		let mut model = Model(vec![
			(TabScope::Mode(0), vec![(1, "A")]),
			(TabScope::Mode(1), vec![(2, "B")]),
			(TabScope::Mode(0), vec![(3, "C")]),
			(TabScope::Global, vec![(4, "Ctrl+D")]),
		]);
		assert_eq!(tabs_reset_with(&model, 2), [0, 2]);
		assert_eq!(tabs_reset_with(&model, 3), [3]);
		model.reset_all(0);
		let chords: Vec<_> = model.0.iter().map(|(_, bindings)| bindings[0].1).collect();
		assert_eq!(chords, ["F1", "B", "F1", "Ctrl+D"]);
	}

	#[test]
	fn a_reset_only_conflicts_with_what_was_not_reset() {
		let model = Model(vec![
			(TabScope::Mode(0), vec![(1, "F1"), (2, "F1")]),
			(TabScope::Mode(1), vec![(3, "F1")]),
			(TabScope::Global, vec![(4, "F1")]),
		]);
		let clash = |action| Clash { tab: 0, action, chord: chord("F1"), others: vec![(2, 4)] };
		assert_eq!(clashes_after_reset(&model, &[0]), [clash(1), clash(2)]);
	}
}
