# Changelog

Each crate in this repository has its own version, so each release is listed by crate.

## wx-keymap (unreleased)

### Changed

- On Linux, the Set Shortcut dialog's Win check box is now Super, and shortcuts are shown with that name. On macOS, the check box only shows for a shortcut that already has Win.
- The message about a system-wide shortcut without a modifier names the platform's own modifiers.

### Added

- On macOS, the Set Shortcut dialog has a Control check box, and the key field recognizes Control.

## wx-keymap 0.2.1

### Changed

- The Set Shortcut dialog announces through live-region 0.4.

## wx-keymap 0.2.0

### Changed

- `KeyChord` is from key-chord 0.3, which has a new API. For example, `KeyChord::new(true, false, true, "O")` is now `KeyChord::new("O").ctrl().shift()`, and `to_display_string` is now `to_platform_string`. An app that uses key-chord itself has to update it at the same time, and patchboard to 0.2.
- `prompt_for_shortcut`, `ShortcutModel::refuse_chord`, and `display_chord` take a `KeyChord` instead of a reference to one.
- `us_punctuation_at` returns a `Key`, which `KeyChord::matches` takes.
- `display_key_name` takes a `Key`, and returns a `String`.

### Added

- The user can choose `*` and `+` on the numeric keypad.
- The crate re-exports key-chord.

### Fixed

- On macOS, choosing OK for a shortcut with both Cmd and Control took Cmd away from it, and one with Control was shown with Cmd.

## wx-utils 0.6.0

wx-utils is now about windows and dialogs. Tasks and keyboard shortcuts are in crates of their own, and system-wide hotkeys are in a repository of their own. To move an app from 0.5, see [Move from wx-utils 0.5 to 0.6](#move-from-wx-utils-05-to-06).

### Removed

- The `tasks` feature and module, and `post_to_ui`, which are now [wx-tasks](crates/wx-tasks).
- The `shortcuts` feature and module, which are now [wx-keymap](crates/wx-keymap).
- The `global-hotkeys` feature and module, which are now [patchboard](https://github.com/accessware/patchboard).

### Changed

- `form::Form` is now `Form`.
- A progress run whose parent window is destroyed while the run waits for its turn is dropped.
- `AboutBoxBuilder` leaves NUL characters out of a field, instead of leaving out the field.

### Added

- `DestroyOnDrop`, which destroys a dialog when it goes out of scope.

### Fixed

- A progress run that waited for another one crashed the app if its parent window was destroyed in the meantime.
- `tray::Visibility` took a dialog that closed while it was hidden for one that was still open.

## wx-tasks 0.1.0

The first release, from the `tasks` module and `post_to_ui` of wx-utils 0.5.5. These are the changes since then:

### Changed

- Only `background` uses Tokio, and it needs the `tokio` feature.
- `background_blocking` starts a thread for each call, instead of using Tokio's pool.
- The Tokio runtime has at most four worker threads, instead of one for each processor core.
- `sleep` returns `Sleep` instead of `Background<()>`, and its time starts at the call instead of the first await.
- `spawn_local` and `spawn_for` panic when they're called off the UI thread, instead of later on the UI thread.

### Fixed

- A `post_to_ui` callback or a task that panicked could lose up to nine others that were waiting to run.
- A `post_to_ui` callback or a task that opened a modal dialog could hold up the others until the dialog closed.

## wx-keymap 0.1.0

The first release, from the `shortcuts` module of wx-utils 0.5.5. These are the changes since then:

### Added

- `ShortcutModel::refuse_chord`, for an app that doesn't allow some shortcuts.
- The user can choose the arrow keys, by pressing them with Ctrl or Alt.

### Changed

- `ShortcutModel::reset_all` has a default implementation.

### Fixed

- Reset to Default and Reset All to Defaults could give two actions the same shortcut. They now ask, as Set Shortcut does.
- When a system-wide shortcut conflicted with shortcuts in several modes, only the first one was found.
- Saying no to a conflict after agreeing to another now leaves every shortcut as it was.
- In the key field, some arrow keys on the numeric keypad were taken as shortcuts without a modifier, and Page Up and End weren't.

## Move from wx-utils 0.5 to 0.6

### Dependencies

Depend on the crates you use:

```toml
# Before
wx-utils = { version = "0.5", features = ["global-hotkeys", "shortcuts", "tasks", "tray"] }

# After
patchboard = "0.2"
wx-keymap = "0.2"
wx-tasks = "0.1"
wx-utils = { version = "0.6", features = ["tray"] }
```

| Feature in 0.5 | In 0.6 |
| --- | --- |
| None, for `post_to_ui` alone | `wx-tasks` with `default-features = false` |
| `tasks` | `wx-tasks`. If you call `background`, add its `tokio` feature |
| `shortcuts` | `wx-keymap` |
| `global-hotkeys` | `patchboard` |
| `tray` | `tray`, as before |

If you use [ship-shape](https://github.com/accessware/ship-shape), update it to a version that uses wx-utils 0.6 at the same time. Otherwise your app builds with both versions of wx-utils, and their progress windows don't wait for each other.

### Imports

| Before | After |
| --- | --- |
| `wx_utils::post_to_ui` | `wx_tasks::post_to_ui` |
| `wx_utils::tasks::*` | `wx_tasks::*` |
| `wx_utils::shortcuts::*` | `wx_keymap::*` |
| `wx_utils::shortcuts::KeyChord` | `wx_keymap::KeyChord`, or `key_chord::KeyChord` |
| `wx_utils::global_hotkeys::GlobalHotkeys` | `patchboard::Hotkeys` |
| `wx_utils::form::Form` | `wx_utils::Form` |

If you extract strings with `patois_build::gen_pot`, the strings of wx-keymap are collected as those of wx-utils were. They're the same strings, so your translations still match.

### Global hotkeys

`Hotkeys` is made once, and each hotkey is registered on its own, so each failure has a reason. To change the hotkeys, call `clear` and register the new ones.

```rust
// Before
let (hotkeys, failed) = GlobalHotkeys::register(vec![(chord, Action::Next)], |action| send(action));
for chord in failed {
	warn(&format!("{} is in use.", chord.to_display_string()));
}

// After
let hotkeys = Hotkeys::new(|&action| send(action));
if let Err(error) = hotkeys.register(chord, Action::Next) {
	warn(&format!("{}: {error}.", chord.to_platform_string()));
}
```

- The type names the value, so a field that holds the hotkeys is `Hotkeys<Action>`.
- `register_without_repeat` is chosen for each hotkey, instead of for all of them.
- The callback gets a reference to the value, which no longer has to be `Clone`.
- On platforms without hotkeys, `register` returns `Error::Unsupported`. Check for it if you don't want to warn about every hotkey there.
- Dropping `Hotkeys` waits at most a second for a running callback. If you leaked the handle to keep it from hanging as the app closed, drop it instead.
- The error messages are in English. To translate them, match on `Error`.

### Keyboard shortcuts

- `KeyChord` is from key-chord 0.3. See its [readme](https://github.com/accessware/key-chord) for the new API.
- You can remove `reset_all` from your `ShortcutModel` if it only resets the actions in the same mode.
- If your `set_chord` refuses some chords by showing a message, return the message from `refuse_chord` instead. The dialog shows it.

### Tasks

- If you kept what `sleep` returns, its type is now `Sleep`.
- If you relied on `background_blocking` to limit how many calls run at once, which Tokio did at 512, use a `Queue`.
