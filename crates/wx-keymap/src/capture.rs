//! The Set Shortcut dialog: a modifier row plus a field that captures whatever key you press.

use std::{cell::Cell, rc::Rc};

use key_chord::{Key, Modifiers, wx};
use live_region::LiveRegion;
use patois::t;
use wx_utils::{DestroyOnDrop, build_ok_cancel_buttons_on, dialog_padding};
use wxdragon::{
	keycode::{
		WXK_DOWN, WXK_ESCAPE, WXK_LEFT, WXK_NUMPAD_DOWN, WXK_NUMPAD_LEFT, WXK_NUMPAD_RIGHT, WXK_NUMPAD_UP, WXK_RIGHT,
		WXK_TAB, WXK_UP,
	},
	prelude::*,
};

use super::{KeyChord, layout};

/// Modal return code for the Clear button, telling [`prompt_for_key_chord`] the user wants the
/// action unbound rather than canceled. Well above `wxID_HIGHEST` (5999) so it cannot collide
/// with a stock wx ID, and private to this dialog, so it cannot collide with an app's own.
const ID_CLEAR_SHORTCUT: i32 = 10099;

/// Whether the capture field must let a key through rather than record it.
///
/// Tab and Escape keep the dialog operable by keyboard, and the arrow keys on their own or with
/// Shift, the numeric keypad's included, keep a screen reader's own navigation working. Anything
/// else the user presses is a shortcut they meant.
const fn is_reserved(key_code: i32, ctrl: bool, alt: bool) -> bool {
	match key_code {
		WXK_TAB | WXK_ESCAPE => true,
		WXK_LEFT | WXK_UP | WXK_RIGHT | WXK_DOWN | WXK_NUMPAD_LEFT | WXK_NUMPAD_UP | WXK_NUMPAD_RIGHT
		| WXK_NUMPAD_DOWN => !ctrl && !alt,
		_ => false,
	}
}

/// Whether this is macOS, where Cmd and Control are two keys, and Ctrl is Cmd.
const MAC: bool = cfg!(target_os = "macos");

/// Whether a key event has the physical Control key held, where that isn't the same key as Ctrl.
///
/// wxDragon has no `RawControlDown`, but on macOS the raw flags are the event's `modifierFlags`.
fn raw_control_down(raw_key_flags: Option<u32>) -> bool {
	const NS_EVENT_MODIFIER_FLAG_CONTROL: u32 = 1 << 18;
	MAC && raw_key_flags.is_some_and(|flags| flags & NS_EVENT_MODIFIER_FLAG_CONTROL != 0)
}

/// The label of the checkbox for the logo key, which is what [`KeyChord::to_platform_string`]
/// calls it: Super on Linux, and Win elsewhere.
fn logo_key_label() -> String {
	if cfg!(windows) || MAC {
		// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Windows logo key in a system-wide shortcut.
		t("&Win")
	} else {
		// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Super (logo) key in a system-wide shortcut, on Linux.
		t("S&uper")
	}
}

/// Asks the user for a key combination for `action_name`.
///
/// `allow_win` adds a checkbox for the logo key, for system-wide hotkeys: Win on Windows, and Super
/// on Linux. It has to be a checkbox: wx key events don't report that key, and Windows takes many
/// Win combinations before the capture field could see them. macOS has no such key, so there the
/// checkbox only shows for a chord that already has it, from a keymap shared with other platforms.
///
/// The two levels of `Option` are different answers: `None` means the user canceled and
/// nothing should change, `Some(None)` means they cleared the binding on purpose, and
/// `Some(Some(chord))` is a new binding.
// The nested Option carries three distinct answers, spelled out above; and the body is one
// linear run of widget construction, which splitting would scatter rather than clarify.
#[allow(clippy::option_option, clippy::too_many_lines)]
pub fn prompt_for_key_chord(
	parent: &dyn WxWidget,
	action_name: &str,
	initial: Option<KeyChord>,
	allow_win: bool,
	use_layout_names: bool,
) -> Option<Option<KeyChord>> {
	// TRANSLATORS: Title of the Set Shortcut dialog. The {} placeholder is replaced with the action's display name.
	let title = t("Set Shortcut for {}").replace("{}", action_name);
	let dialog = Dialog::builder(parent, &title).with_size(parent.from_dip_int(400), parent.from_dip_int(260)).build();
	let _destroy = DestroyOnDrop(dialog);
	let padding = dialog_padding(&dialog);
	let panel = Panel::builder(&dialog).build();
	let main_sizer = BoxSizer::builder(Orientation::Vertical).build();
	// Updating a visible StaticText's text is silent to assistive tech, so without this the
	// detected chord would never be spoken as the user types it.
	let live_region = LiveRegion::new(&panel);
	// TRANSLATORS: Instruction text in the Set Shortcut dialog. The {} placeholder is replaced with the action's display name.
	let info_text = t("Configure shortcut for {}:").replace("{}", action_name);
	let info_label = StaticText::builder(&panel).with_label(&info_text).build();
	main_sizer.add(&info_label, 0, SizerFlag::Expand | SizerFlag::All, padding);
	// wx's Ctrl is Cmd on macOS, and Alt is the key Macs label Option.
	let (ctrl_label, alt_label) = if MAC {
		(
			// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Command modifier in the shortcut, on macOS.
			t("&Cmd"),
			// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Option modifier in the shortcut, on macOS.
			t("&Option"),
		)
	} else {
		(
			// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Ctrl modifier in the shortcut.
			t("&Ctrl"),
			// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Alt modifier in the shortcut.
			t("&Alt"),
		)
	};
	let ctrl_cb = CheckBox::builder(&panel).with_label(&ctrl_label).build();
	let alt_cb = CheckBox::builder(&panel).with_label(&alt_label).build();
	// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Shift modifier in the shortcut.
	let shift_cb = CheckBox::builder(&panel).with_label(&t("&Shift")).build();
	let allow_win = allow_win && (!MAC || initial.is_some_and(|chord| chord.modifiers().contains(Modifiers::WIN)));
	let win_cb = CheckBox::builder(&panel).with_label(&logo_key_label()).build();
	win_cb.show(allow_win);
	// On macOS, Ctrl above is Cmd, so the key the Mac labels Control is a checkbox of its own.
	// TRANSLATORS: Checkbox in the Set Shortcut dialog that includes the Control modifier in the shortcut, on macOS.
	let control_cb = CheckBox::builder(&panel).with_label(&t("Co&ntrol")).build();
	control_cb.show(MAC);
	// Off macOS, one checkbox stands for both Ctrl and physical Control, since they are the same key
	// there and the distinction would be noise in the UI. A chord that arrived with physical
	// Control keeps what it had until the user touches the checkbox or captures a new key, at which
	// point it becomes an ordinary Ctrl chord like anything else they could have typed here.
	let ctrl_kind = Rc::new(Cell::new(initial.filter(|_| !MAC).map_or(Modifiers::CTRL, ctrl_kind_of)));
	if let Some(chord) = initial {
		let held = |modifiers| chord.modifiers().intersects(modifiers);
		ctrl_cb.set_value(held(ctrl_kind.get()));
		control_cb.set_value(MAC && held(Modifiers::RAW_CTRL));
		alt_cb.set_value(held(Modifiers::ALT));
		shift_cb.set_value(held(Modifiers::SHIFT));
		win_cb.set_value(allow_win && held(Modifiers::WIN));
	}
	let mod_sizer = BoxSizer::builder(Orientation::Horizontal).build();
	let mod_gap = dialog.from_dip_int(12);
	mod_sizer.add(&ctrl_cb, 0, SizerFlag::Right, mod_gap);
	mod_sizer.add(&alt_cb, 0, SizerFlag::Right, mod_gap);
	mod_sizer.add(&shift_cb, 0, SizerFlag::Right, mod_gap);
	mod_sizer.add(&control_cb, 0, SizerFlag::Right, mod_gap);
	mod_sizer.add(&win_cb, 0, SizerFlag::Right, mod_gap);
	main_sizer.add_sizer(
		&mod_sizer,
		0,
		SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
		padding,
	);
	// TRANSLATORS: Label next to the key field in the Set Shortcut dialog.
	let key_label = StaticText::builder(&panel).with_label(&t("&Key:")).build();
	let key_text_ctrl = TextCtrl::builder(&panel)
		.with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
		.build();
	// Keep the canonical stored key separate from the layout-localized label shown in the field.
	let current_key = Rc::new(Cell::new(initial.map(KeyChord::key)));
	if let Some(chord) = initial {
		key_text_ctrl.set_value(&key_label_text(chord.key(), use_layout_names));
	}
	let key_sizer = BoxSizer::builder(Orientation::Horizontal).build();
	key_sizer.add(&key_label, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, padding);
	key_sizer.add(&key_text_ctrl, 1, SizerFlag::Expand, 0);
	main_sizer.add_sizer(&key_sizer, 0, SizerFlag::Expand | SizerFlag::All, padding);
	// TRANSLATORS: Hint text in the Set Shortcut dialog explaining how to capture a new key combination.
	let hint_label = StaticText::builder(&panel)
		.with_label(&t("Tip: click in the key field and press the key combination you want."))
		.build();
	main_sizer.add(&hint_label, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, padding);
	// TRANSLATORS: Placeholder shown in the Set Shortcut dialog before any key combination has been captured
	let preview_label = StaticText::builder(&panel).with_label(&t("Detected: (none)")).build();
	main_sizer.add(&preview_label, 0, SizerFlag::Expand | SizerFlag::All, padding);
	let chosen_modifiers = {
		let ctrl_kind = ctrl_kind.clone();
		move || {
			// Control comes before Ctrl, which can include it: a modifier that isn't held is removed.
			Modifiers::NONE
				.with(Modifiers::RAW_CTRL, control_cb.get_value())
				.with(ctrl_kind.get(), ctrl_cb.get_value())
				.with(Modifiers::ALT, alt_cb.get_value())
				.with(Modifiers::SHIFT, shift_cb.get_value())
				.with(Modifiers::WIN, win_cb.get_value())
		}
	};
	let current_shortcut_text = {
		let current_key = current_key.clone();
		let chosen_modifiers = chosen_modifiers.clone();
		move || {
			let chord = KeyChord::from(current_key.get()?).with_modifiers(chosen_modifiers());
			Some(if use_layout_names { layout::display_chord(chord) } else { chord.to_platform_string() })
		}
	};
	let refresh_preview_label = {
		let current_shortcut_text = current_shortcut_text.clone();
		move || {
			// TRANSLATORS: Preview text in the Set Shortcut dialog showing the key combination captured so far. The {} placeholder is replaced with the shortcut, for example "Ctrl+Shift+K".
			let text =
				current_shortcut_text().map_or_else(|| t("Detected: (none)"), |s| t("Detected: {}").replace("{}", &s));
			preview_label.set_label(&text);
		}
	};
	refresh_preview_label();
	let update_preview = move || {
		refresh_preview_label();
		// TRANSLATORS: Accessibility announcement in the Set Shortcut dialog spoken when no key combination has been captured yet
		let announce_text =
			current_shortcut_text().map_or_else(|| t("No key detected"), |s| t("Detected: {}").replace("{}", &s));
		live_region.announce(&announce_text);
	};
	let update_preview = Rc::new(update_preview);
	let update_preview_key = update_preview.clone();
	let ctrl_kind_key = ctrl_kind.clone();
	let current_key_on_press = current_key.clone();
	key_text_ctrl.on_key_down(move |event| {
		if let WindowEventData::Keyboard(ref key_event) = event
			&& let Some(k) = key_event.get_key_code()
			&& let control_down = raw_control_down(key_event.get_raw_key_flags())
			&& !is_reserved(k, key_event.control_down() || control_down, key_event.alt_down())
			&& let Some(key) = wx::capture_key(k).or_else(|| {
				use_layout_names.then(|| fallback_punctuation_key(k, key_event.get_raw_key_flags())).flatten()
			}) {
			ctrl_kind_key.set(Modifiers::CTRL);
			ctrl_cb.set_value(key_event.control_down());
			control_cb.set_value(control_down);
			alt_cb.set_value(key_event.alt_down());
			shift_cb.set_value(key_event.shift_down());
			current_key_on_press.set(Some(key));
			key_text_ctrl.set_value(&key_label_text(key, use_layout_names));
			update_preview_key();
			event.skip(false);
			return;
		}
		event.skip(true);
	});
	let update_preview_ctrl = update_preview.clone();
	let ctrl_kind_toggle = ctrl_kind;
	ctrl_cb.on_toggled(move |_| {
		ctrl_kind_toggle.set(Modifiers::CTRL);
		update_preview_ctrl();
	});
	let update_preview_alt = update_preview.clone();
	alt_cb.on_toggled(move |_| update_preview_alt());
	let update_preview_shift = update_preview.clone();
	shift_cb.on_toggled(move |_| update_preview_shift());
	let update_preview_control = update_preview.clone();
	control_cb.on_toggled(move |_| update_preview_control());
	let update_preview_win = update_preview;
	win_cb.on_toggled(move |_| update_preview_win());
	// TRANSLATORS: OK button in the Set Shortcut dialog that accepts the captured key combination.
	let (ok_button, cancel_button) = build_ok_cancel_buttons_on(&panel, &dialog, &t("OK"));
	// TRANSLATORS: Button in the Set Shortcut dialog that clears the captured key combination.
	let clear_button = Button::builder(&panel).with_id(ID_CLEAR_SHORTCUT).with_label(&t("&Clear")).build();
	// Clear is not a stock ID, so it can't go in the wxStdDialogButtonSizer. It sits to the
	// left of one instead, which still leaves OK and Cancel in the platform's own order.
	let std_button_sizer = StdDialogButtonSizerBuilder::new().build();
	std_button_sizer.add_button(&ok_button);
	std_button_sizer.add_button(&cancel_button);
	std_button_sizer.realize();
	let button_sizer = BoxSizer::builder(Orientation::Horizontal).build();
	button_sizer.add(&clear_button, 0, SizerFlag::AlignCenterVertical, 0);
	button_sizer.add_stretch_spacer(1);
	button_sizer.add_sizer(&std_button_sizer, 0, SizerFlag::Expand, 0);
	main_sizer.add_sizer(&button_sizer, 0, SizerFlag::Expand | SizerFlag::All, padding);
	panel.set_sizer(main_sizer, true);
	let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
	dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
	dialog.set_sizer(dialog_sizer, true);
	let dialog_clear = dialog;
	clear_button.on_click(move |_| {
		dialog_clear.end_modal(ID_CLEAR_SHORTCUT);
	});
	dialog.centre();
	key_text_ctrl.set_focus();
	let res = dialog.show_modal();
	if res == ID_CLEAR_SHORTCUT {
		return Some(None);
	}
	if res != ID_OK {
		return None;
	}
	Some(current_key.get().map(|key| KeyChord::from(key).with_modifiers(chosen_modifiers())))
}

/// Which of Ctrl and physical Control the Ctrl checkbox stands for, to begin with: those `chord` has, or Ctrl if it has neither.
fn ctrl_kind_of(chord: KeyChord) -> Modifiers {
	let kinds = chord.modifiers().with(Modifiers::ALT | Modifiers::SHIFT | Modifiers::WIN, false);
	if kinds.is_empty() { Modifiers::CTRL } else { kinds }
}

fn key_label_text(key: Key, use_layout_names: bool) -> String {
	if use_layout_names { layout::display_key_name(key) } else { key.to_string() }
}

fn fallback_punctuation_key(key_code: i32, raw_key_flags: Option<u32>) -> Option<Key> {
	if u8::try_from(key_code).is_ok_and(|key| key.is_ascii_alphanumeric()) {
		return None;
	}
	layout::us_punctuation_at(raw_key_flags?)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn arrow_keys_need_ctrl_or_alt_to_be_a_shortcut() {
		for arrow in [WXK_UP, WXK_NUMPAD_LEFT] {
			assert!(is_reserved(arrow, false, false));
			assert!(!is_reserved(arrow, true, false));
			assert!(!is_reserved(arrow, false, true));
		}
	}

	#[test]
	fn tab_and_escape_always_work_the_dialog() {
		for key in [WXK_TAB, WXK_ESCAPE] {
			assert!(is_reserved(key, true, true));
		}
	}

	#[test]
	fn only_macos_has_a_control_key_of_its_own() {
		// What macOS reports for Control+F and Cmd+F, with the bits for the left-hand keys.
		assert_eq!(raw_control_down(Some(0x0004_0101)), MAC);
		assert!(!raw_control_down(Some(0x0010_0108)));
		assert!(!raw_control_down(None));
	}

	#[test]
	fn a_chord_keeps_the_kinds_of_ctrl_it_has() {
		let key = KeyChord::new("F").shift();
		for chord in [key.ctrl(), key.raw_ctrl(), key.ctrl().raw_ctrl()] {
			assert_eq!(key.with_modifiers(Modifiers::SHIFT | ctrl_kind_of(chord)), chord);
		}
		assert_eq!(ctrl_kind_of(key), Modifiers::CTRL);
	}

	#[cfg(windows)]
	#[test]
	fn captures_layout_punctuation_by_us_place() {
		let scan_semicolon = 1 | (0x27 << 16);
		let o_umlaut = i32::from(b'\xD6');
		assert_eq!(fallback_punctuation_key(o_umlaut, Some(scan_semicolon)), Key::try_from(';').ok());
		assert_eq!(fallback_punctuation_key(i32::from(b'M'), Some(scan_semicolon)), None);
		assert_eq!(fallback_punctuation_key(o_umlaut, None), None);
	}
}
