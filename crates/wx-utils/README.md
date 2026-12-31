# wx-utils

Dialogs, forms, progress windows, a tray icon, and other helpers for desktop apps built with [wxDragon](https://github.com/AllenDang/wxDragon). Everything works with a screen reader and the keyboard, and the built-in text is translated with [patois](https://github.com/accessware/patois).

For keyboard shortcuts that the user can change, see [wx-keymap](https://github.com/accessware/wx-utils/tree/master/crates/wx-keymap). For async tasks and running code on the UI thread, see [wx-tasks](https://github.com/accessware/wx-utils/tree/master/crates/wx-tasks). For system-wide hotkeys, see [patchboard](https://github.com/accessware/patchboard).

## Quick start

```rust
use wx_utils::AboutBoxBuilder;
use wxdragon::prelude::*;

// Inside a Frame event handler or menu callback
pub fn on_about(parent: &Frame) {
	AboutBoxBuilder::new(parent)
		.name("Paperback")
		.version(env!("CARGO_PKG_VERSION"))
		.description("An accessible, lightweight, fast ebook and document reader.")
		.copyright("Copyright (C) 2025-2026 Quin Gillespie")
		.website("https://paperback.dev")
		.add_developer("Quin Gillespie")
		.show();
}
```

```rust
use wx_utils::confirm;
use wxdragon::prelude::*;

pub fn confirm_delete(parent: &Frame) -> bool {
	confirm(parent, "Delete this file permanently?", "Delete File")
}
```

For a dialog of your own, the button helpers lay out the footer, and `DestroyOnDrop` destroys the dialog when the function returns:

```rust
use wx_utils::{DestroyOnDrop, add_ok_cancel_footer, build_ok_cancel_buttons, dialog_padding};
use wxdragon::prelude::*;

pub fn prompt_for_name(parent: &Frame) -> Option<String> {
	let dialog = Dialog::builder(parent, "Rename").build();
	let _destroy = DestroyOnDrop(dialog);
	let padding = dialog_padding(&dialog);
	let entry = TextCtrl::builder(&dialog).build();
	let (ok_button, cancel_button) = build_ok_cancel_buttons(&dialog, "Rename");
	let content = BoxSizer::builder(Orientation::Vertical).build();
	content.add(&entry, 0, SizerFlag::Expand | SizerFlag::All, padding);
	add_ok_cancel_footer(content, ok_button, cancel_button);
	dialog.set_sizer_and_fit(content, true);
	dialog.centre();
	if dialog.show_modal() == ID_OK { Some(entry.get_value()) } else { None }
}
```

## Features

### About box

`AboutBoxBuilder` shows the platform's own about box. Set the fields you have, then call `show`. The setters take `impl Into<String>`, so translated and plain strings both work.

### Dialog button footers

Build and lay out a standard OK/Cancel row in two steps, which are meant to be used together:

* `build_ok_cancel_buttons` constructs the pair and wires up the behavior that's the same on every platform: `ID_OK` and `ID_CANCEL`, Escape cancels, and Enter confirms. It doesn't decide the on-screen order.
* `add_ok_cancel_footer` (and `add_single_button_footer`, for a single dismiss button) then lays the buttons out with a native `wxStdDialogButtonSizer`. That sizer is what enforces the platform's order (Cancel then OK on macOS, OK then Cancel on Windows), whatever order you pass the buttons in.
* `bind_enter_confirms` submits a dialog when the user presses Enter in a text or spin control.
* `build_yes_no_buttons` and `add_yes_no_footer` are the Yes/No counterparts, and `confirm` is the whole dialog in one call.
* `ask` is a question with two buttons you label and Cancel, such as Accept, Reject and Cancel. It returns an `Answer`.
* `DestroyOnDrop` destroys a dialog when it goes out of scope, however the function returns. A wxDragon `Dialog` is only a handle, so otherwise the hidden window stays for as long as its parent does.
* `dialog_padding` returns the padding these functions use, scaled for the display that the given window is on, so your own sizers can match.

Each `build_*_buttons` function has an `_on` variant that parents the buttons to a `Panel` (or any other window) instead of to the dialog itself, for dialogs whose content lives in a panel.

The Cancel label is translated automatically (see [Translation](#translation)). You only supply the OK label, because it varies by dialog, for example "OK" or "Go".

### Laying out a form

`Form` adds a dialog's or panel's controls top to bottom, with `dialog_padding` between everything:

* `labeled` puts a label beside the control it names. Labelled rows in a row line up in two columns.
* `labeled_above` puts the label on a line of its own, above a control that needs the whole width, such as a list or a multi-line text box.
* `add` and `check_box` add a control across the whole width.
* `sizer` gives the layout to a footer such as `add_ok_cancel_footer`, and then to the parent's `set_sizer_and_fit`.

You build each control in a closure the form calls after it creates the label. A screen reader names a control after the label created just before it, and the tab order follows the order of creation, so both come out right without extra work.

```rust
let form = Form::new(dialog);
let voice = form.labeled(&t("&Voice:"), |parent| Choice::builder(parent).build());
let rate = form.labeled(&t("&Rate:"), |parent| Slider::builder(parent).build());
let book_only = form.check_box(&t("For this &book only"));
```

### Window geometry

`window_geometry` puts a frame back where the user left it. `apply_defaults` sets its size and smallest size in device-independent pixels before it's shown. `restore` moves it to the saved rectangle, still hidden, and maximizes it if it was. A window partly off the left or top edge stays there, and one whose monitor has gone keeps its size and is centred on the primary display. `capture` gives what to save as it closes. Its rectangle is `None` while the frame is maximized or minimized, so keep the one saved before, or un-maximizing loses the user's size.

Where it's saved is up to the app:

```rust
window_geometry::apply_defaults(&frame, Size::new(800, 600), Size::new(400, 300));
window_geometry::restore(&frame, WindowGeometry { rect: config.window_rect(), maximized: config.window_maximized() });
// …and as the frame closes:
let geometry = window_geometry::capture(&frame);
config.set_window_maximized(geometry.maximized);
if let Some(rect) = geometry.rect {
	config.set_window_rect(rect);
}
```

### Why `confirm` instead of a Yes/No `MessageDialog`

On Windows, `MessageDialogStyle::YesNo` is the native task dialog, and the *operating system* labels its buttons, in the system language. An app translated into French and running on English Windows shows a French question above English Yes and No buttons. `confirm` builds real `Button`s labeled through patois, so they read in the app's own language like the rest of the dialog.

### Hiding to the tray

`tray::Visibility` hides your main frame and brings it back, along with whichever dialog the user was in. Hiding a frame on its own leaves its dialogs on screen.

* `toggle` hides the app when it's the window in front, and otherwise brings it forward. Use it for a system-wide hotkey.
* `show_or_hide` hides the app whenever it's shown. Use it for the tray menu, which takes the foreground itself, so `toggle` could never tell the app was in front.
* `come_forward` shows, restores and raises the app, back onto the dialog the user was last in. Use it for clicking the tray icon, or when a second copy of the app starts.
* `close_dialog` asks the open dialog to close, as Escape would, and returns whether there was one. To exit from the tray, call it until it returns `false`, then close the frame, since closing the frame under a modal dialog upsets wxWidgets.
* `has_dialog` says whether a dialog is open over the frame, shown or hidden with it.
* `hide_when_minimized` hides the app whenever it's minimized and a closure you give says to, for a "minimize to the tray" setting. Another closure runs first, such as to put up the tray icon.

`tray::Tray::builder(name)` puts the app's icon in the notification area, with a translated Show/Hide and Exit menu. Give it `on_click` and `on_show_hide`, then `build(&frame)`. Set what Exit does with `on_exit`, which can come later, once whatever it closes exists. The icon takes itself out when the frame closes, since an icon left there keeps the process running. That's safe from the icon's own click or menu, so Exit can close the frame.

* `icon` or `icon_bundle` sets the picture, one size or several. Without either, the stock information icon stands in.
* `show_hide_label` relabels Show/Hide, such as "&Restore" for an icon that's only up while the app is hidden.
* `hide` takes the icon away for now and `show` puts it back, for just such an icon. Both are safe there too.
* `show_balloon` shows a notification from the icon, which only Windows does.

A click on the icon is the button coming up on Windows and going down on Linux. A macOS status item only has its menu.

```rust
use std::rc::Rc;
use wx_utils::tray::{Tray, Visibility};

let visibility = Rc::new(Visibility::new(frame));
let (clicked, menu) = (Rc::clone(&visibility), Rc::clone(&visibility));
let tray = Tray::builder("My App")
	.on_click(move || clicked.come_forward())
	.on_show_hide(move || menu.show_or_hide())
	.build(&frame);
```

This is behind the `tray` feature. The dialog handling, and telling whether the app is in front, are Windows only. On other platforms the frame is shown and hidden alone, and the app counts as in front when the frame has focus.

### Menus

* `menu_label` joins an item's text and its shortcut into the `"Open	Ctrl+O"` form that wx expects. An empty shortcut gives back a bare label instead of one with a trailing tab.
* `set_menu_item_label` relabels an existing item in a `MenuBar`, and does nothing if the ID isn't there, so you can relabel a menu that varies by platform in one pass.

### Recent documents on macOS

`mac::note_recent_document` adds a file to macOS's recent documents, which the Dock icon's menu and Apple menu > Recent Items list. wxWidgets has no way to reach them. macOS lists only files of a type the app's `Info.plist` declares in `CFBundleDocumentTypes`.

### Durations

`format_duration_seconds` and `format_duration_ms` write a duration as a localized list of its nonzero parts, such as "1 hour, 5 minutes, 3 seconds". They use words instead of `1:05:03` because screen readers read this text aloud, and a colon-separated form is likely to be read as a time of day.

### Prompts and messages

* `prompt_number` shows a dialog with a labeled spin control, and returns the value entered, or `None` if the user cancels.
* `prompt_text` shows a single-line text entry dialog, and returns the trimmed value, or `None` if the user cancels or leaves it blank.
* `show_error`, `show_warning` and `show_info` show a modal message dialog with the matching icon, centred on its parent.
* `show_text` shows text in a read-only box with a Close button, such as a report before it's sent or a document's details. The box has the focus, so a screen reader user can read it line by line.

### Progress window

`progress::run_with_progress` runs work on a worker thread behind a native progress window. When the work returns and the progress window is gone, it calls you back on the UI thread with the result, and whether the user pressed Cancel. By then the application's windows are enabled again, so the callback can open windows and move focus. The work gets a `Progress` handle:

* `set` moves the gauge, or makes it pulse when the total is unknown.
* `set_message` replaces the text in the window.
* `is_cancelled` and `cancel_flag` tell the work that the user pressed Cancel.
* `ask` shows a dialog of your own, such as `confirm`, over the progress window, and hands its result back to the work.

One progress window shows at a time. A run started while another one shows waits until that one has ended. If its parent window is destroyed while it waits, the run is dropped, and neither the work nor the callback is called.

`progress::run_without_estimate` is the same, without the estimate of the time remaining. Use it for work whose length can't be known, such as a single network request, where the window would otherwise show "Remaining time: unknown" the whole time.

To try it, run `cargo run --example progress`. The example shows fake downloads.

## Translation

wx-utils is marked `[package.metadata.patois] translatable = true`. If your app uses [patois](https://github.com/accessware/patois) and calls `patois_build::gen_pot` over your workspace, wx-utils's own translatable strings, such as "Cancel", are added to your app's catalog automatically. You don't need to set anything up. Your app must use patois 0.3, the same version as wx-utils. With another version, Cargo builds two copies of patois, and these strings stay in English.

## Planned

* ReadmeOpener: open local or remote readmes in the user's default browser.
* Automatic help menu generation.

## License

MIT
