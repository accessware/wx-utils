# wx-keymap

A Customize Keyboard Shortcuts dialog for [wxDragon](https://github.com/AllenDang/wxDragon) apps. It has a tab for each group of actions, a list of the actions with their shortcuts, and buttons to set, clear, and reset them. The user presses a key combination to choose it, and a screen reader announces it.

The app keeps its own action type and its own storage. Implement `ShortcutModel` over your config, and the dialog returns an edited copy when the user chooses OK:

```rust
use wx_keymap::{KeyChord, ShortcutModel, TabScope, prompt_for_shortcuts};

#[derive(Clone)]
struct Shortcuts(HashMap<Action, Option<KeyChord>>);

impl ShortcutModel for Shortcuts {
	type Action = Action;

	fn tabs(&self) -> Vec<String> {
		vec![t("General")]
	}

	fn tab_scope(&self, _tab: usize) -> TabScope {
		TabScope::Mode(0)
	}

	fn actions(&self, _tab: usize) -> Vec<Action> {
		vec![Action::Open, Action::Find]
	}

	fn action_name(&self, action: Action) -> String {
		action.name()
	}

	fn chord(&self, _tab: usize, action: Action) -> Option<KeyChord> {
		self.0.get(&action).copied().unwrap_or_else(|| action.default_chord())
	}

	fn set_chord(&mut self, _tab: usize, action: Action, chord: Option<KeyChord>) {
		self.0.insert(action, chord);
	}

	fn reset_action(&mut self, _tab: usize, action: Action) {
		self.0.remove(&action);
	}
}

if let Some(updated) = prompt_for_shortcuts(&frame, &shortcuts) {
	// Save `updated`, and use it from now on.
}
```

`KeyChord` is from [key-chord](https://github.com/accessware/key-chord), which also matches key events against chords. wx-keymap re-exports it, as `wx_keymap::key_chord`.

To change a single shortcut, call `prompt_for_shortcut`, which needs no `ShortcutModel`. To try both dialogs, run `cargo run --example shortcuts`.

## Ctrl on macOS

On macOS, `Ctrl` in a chord is Cmd, and `RawCtrl` is the Control key. The dialog has a check box for each, so the user can choose either or both. wxDragon's `control_down()` is Cmd there, so to match a shortcut with Control, also give `KeyChord::matches` the modifier `Modifiers::RAW_CTRL` if `get_raw_key_flags()` has the bit `1 << 18`.

## Conflicts

Two shortcuts conflict if they use the same keys and can be active at the same time. `tab_scope` says when each tab's shortcuts are active:

- `TabScope::Mode(n)`: while the app is in mode `n`. Give tabs that only group one keymap the same mode, so a shortcut must be unique across them. Give each input mode a number of its own, so that the same key can mean something different in each.
- `TabScope::Global`: always, whichever program has focus. These conflict with every other tab. Each one needs a modifier besides Shift, and on Windows and Linux the dialog offers a check box for the Windows key, which it calls Super on Linux. To register them, use [patchboard](https://github.com/accessware/patchboard).

When the user sets or resets a shortcut that something else has, the dialog asks whether to reassign it. If the user says no, nothing changes.

Reset All covers every tab in the same mode, or a single global tab.

To refuse some shortcuts for reasons of your own, return the reason from `ShortcutModel::refuse_chord`, and the dialog shows it.

## Keyboard layouts

A chord names its key by the character the key types, so a punctuation shortcut can be on a different key in another layout, or on none. The list marks shortcuts that the layout in use can't type.

To let users press those shortcuts anyway, match them by place. `us_punctuation_at` takes a key event's `get_raw_key_flags()` and returns the key that types the same punctuation on a US keyboard, on Windows and Linux. Use it when a key's own character matches no shortcut, and return `true` from `ShortcutModel::matches_by_place`. The list then stops marking those shortcuts, and names each one by the key that the user presses. `display_chord` gives the same names for your menus.

## Limitations

- In the key field, Tab moves to the next control and Escape closes the dialog, so users can't choose them, even with modifiers.
- The arrow keys move the caret in the key field unless the user also holds Ctrl or Alt. To choose an arrow key with only Win or Shift, or with no modifier, the user presses Ctrl and the arrow key, and then clears the Ctrl check box.
- Checking which characters a layout can type works only on Windows. On other platforms, the list marks nothing.

## Translation

The dialogs' strings are translated with [patois](https://github.com/accessware/patois). If your app calls `patois_build::gen_pot` over its workspace, the strings are added to its catalog. Your app must use patois 0.3, the same version as wx-keymap, or these strings stay in English.

## License

MIT
