use std::{
	cell::RefCell,
	process,
	rc::Rc,
	thread,
	time::{Duration, Instant},
};

use windows::{
	Win32::{
		Foundation::{HWND, LPARAM, WPARAM},
		System::Threading::{AttachThreadInput, GetCurrentThreadId},
		UI::{
			Input::KeyboardAndMouse::{SetKeyboardState, VK_CONTROL, VK_LEFT, VK_PRIOR, VK_UP},
			WindowsAndMessaging::{
				BM_CLICK, FindWindowExW, FindWindowW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, LB_GETCOUNT,
				LB_GETTEXT, LB_SETCURSEL, PostMessageW, SendMessageW, WM_GETTEXT, WM_KEYDOWN,
			},
		},
	},
	core::{HSTRING, PCWSTR},
};
use wx_keymap::{KeyChord, ShortcutModel, TabScope, prompt_for_shortcuts};
use wxdragon::prelude::*;

const NAMES: [&str; 3] = ["Open", "Bookmark", "Show"];
/// Open has the other kind of Ctrl, which Windows shows as the same one.
const DEFAULTS: [&str; 3] = ["RawCtrl+O", "Ctrl+B", "Ctrl+Alt+S"];

/// Open and Bookmark in the window, and Show system-wide.
#[derive(Clone)]
struct Model([Option<KeyChord>; 3]);

fn parse(chord: &str) -> Option<KeyChord> {
	KeyChord::parse_optional(chord).expect("the chord is valid")
}

impl ShortcutModel for Model {
	type Action = usize;

	fn tabs(&self) -> Vec<String> {
		vec!["Window".to_owned(), "Global".to_owned()]
	}

	fn tab_scope(&self, tab: usize) -> TabScope {
		if tab == 0 { TabScope::Mode(0) } else { TabScope::Global }
	}

	fn actions(&self, tab: usize) -> Vec<usize> {
		if tab == 0 { vec![0, 1] } else { vec![2] }
	}

	fn action_name(&self, action: usize) -> String {
		NAMES[action].to_owned()
	}

	fn chord(&self, _tab: usize, action: usize) -> Option<KeyChord> {
		self.0[action]
	}

	fn set_chord(&mut self, _tab: usize, action: usize, chord: Option<KeyChord>) {
		self.0[action] = chord;
	}

	fn reset_action(&mut self, _tab: usize, action: usize) {
		self.0[action] = parse(DEFAULTS[action]);
	}

	fn refuse_chord(&self, _tab: usize, _action: usize, chord: KeyChord) -> Option<String> {
		(chord.key().as_char() == Some('Q')).then(|| "Q is taken.".to_owned())
	}
}

pub fn run() {
	SystemOptions::set_option_by_int("msw.no-manifest-check", 1);
	let user = thread::spawn(|| {
		if std::panic::catch_unwind(act_as_the_user).is_err() {
			// A dialog is still open, so the event loop would never end.
			process::exit(1);
		}
	});
	let result = Rc::new(RefCell::new(None));
	let result_in_loop = Rc::clone(&result);
	wxdragon::main(move |app| {
		let frame = Frame::builder().with_title("wx-keymap tests").build();
		frame.show(true);
		wxdragon::call_after(Box::new(|| {}));
		let timer = Timer::new(&frame);
		timer.on_tick(move |_| {
			let initial = Model(DEFAULTS.map(parse));
			*result_in_loop.borrow_mut() = prompt_for_shortcuts(&frame, &initial);
			frame.destroy();
			app.exit_main_loop();
		});
		timer.start(50, true);
		std::mem::forget(timer);
	})
	.expect("wxWidgets should start");
	user.join().unwrap();
	let edited = result.take().expect("OK gives the edited model back");
	assert_eq!(edited.0, ["RawCtrl+O", "none", "Ctrl+Alt+S"].map(parse));
	println!("dialog tests passed");
}

fn act_as_the_user() {
	let dialog = window("Customize Keyboard Shortcuts");
	assert_eq!(dialog.rows(), ["Open: Ctrl+O", "Bookmark: Ctrl+B"]);

	// A key the app refuses changes nothing.
	dialog.select(1);
	dialog.click("&Set Shortcut...");
	let capture = window("Set Shortcut for Bookmark");
	let field = capture.descendant("Edit", None).expect("the capture dialog has a key field");
	field.press('Q' as u16, false);
	capture.click("OK");
	window("Shortcut Not Allowed").click_any(&["OK"]);
	capture.wait_until_closed();
	assert_eq!(dialog.rows(), ["Open: Ctrl+O", "Bookmark: Ctrl+B"]);

	// Arrow keys on the numeric keypad move around the field, and Page Up there is a shortcut.
	dialog.click("&Set Shortcut...");
	let capture = window("Set Shortcut for Bookmark");
	let field = capture.descendant("Edit", None).expect("the capture dialog has a key field");
	field.press(VK_LEFT.0, false);
	assert_eq!(field.text(), "B");
	field.press(VK_PRIOR.0, false);
	wait_for("PageUp to be captured", || field.text() == "PageUp");
	// With Ctrl, an arrow key is a shortcut too.
	field.press_with_ctrl(VK_UP.0);
	wait_for("Ctrl+Up to be captured", || capture.descendant("Static", Some("Detected: Ctrl+Up")).is_some());
	capture.click("&Ctrl");
	wait_for("Ctrl to be cleared", || capture.descendant("Static", Some("Detected: Up")).is_some());
	// Taking Open's shortcut asks first.
	field.press('O' as u16, false);
	wait_for("O to be captured", || field.text() == "O");
	capture.click("&Ctrl");
	wait_for("Ctrl to be added", || capture.descendant("Static", Some("Detected: Ctrl+O")).is_some());
	capture.click("OK");
	window("Shortcut Conflict").click("&Yes");
	wait_for("the reassignment", || dialog.rows() == ["Open: None", "Bookmark: Ctrl+O"]);

	// So does taking it back with Reset, and No leaves both as they were.
	dialog.select(0);
	for (answer, rows) in [("&No", ["Open: None", "Bookmark: Ctrl+O"]), ("&Yes", ["Open: Ctrl+O", "Bookmark: None"])] {
		dialog.click("&Reset to Default");
		let conflict = window("Shortcut Conflict");
		conflict.click(answer);
		conflict.wait_until_closed();
		wait_for("the reset", || dialog.rows() == rows);
	}

	// OK without a change keeps the kind of Ctrl that the shortcut has.
	dialog.click("&Set Shortcut...");
	let capture = window("Set Shortcut for Open");
	assert!(capture.descendant("Static", Some("Detected: Ctrl+O")).is_some());
	capture.click("OK");
	capture.wait_until_closed();
	dialog.click("OK");
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
	let start = Instant::now();
	while !done() {
		assert!(start.elapsed() < Duration::from_secs(10), "waited too long for {what}");
		thread::sleep(Duration::from_millis(20));
	}
}

/// Waits for a window with this title to show, by when it has all its controls.
fn window(title: &str) -> Control {
	let mut found = None;
	wait_for(title, || {
		// SAFETY: only looks a window up.
		found = unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(title)) }
			.ok()
			.filter(|&window| unsafe { IsWindowVisible(window) }.as_bool());
		found.is_some()
	});
	Control(found.unwrap())
}

#[derive(Clone, Copy)]
struct Control(HWND);

// SAFETY, for every call below: messages to this process's own windows, which Windows allows from any thread, and which it ignores for a window that has gone.
impl Control {
	fn children(self) -> Vec<Self> {
		let mut children = Vec::new();
		let mut last = None;
		while let Ok(child) = unsafe { FindWindowExW(Some(self.0), last, PCWSTR::null(), PCWSTR::null()) } {
			children.push(Self(child));
			last = Some(child);
		}
		children
	}

	/// The first control of `class` below this one, and with `label` if it's given.
	fn descendant(self, class: &str, label: Option<&str>) -> Option<Self> {
		let label = label.map(HSTRING::from);
		let label = label.as_ref().map_or(PCWSTR::null(), |label| PCWSTR(label.as_ptr()));
		if let Ok(found) = unsafe { FindWindowExW(Some(self.0), None, &HSTRING::from(class), label) } {
			return Some(Self(found));
		}
		let label = (!label.is_null()).then(|| unsafe { label.to_string() }.unwrap());
		self.children().into_iter().find_map(|child| child.descendant(class, label.as_deref()))
	}

	fn click(self, label: &str) {
		self.click_any(&[label]);
	}

	fn click_any(self, labels: &[&str]) {
		let mut button = None;
		wait_for(labels[0], || {
			button = labels.iter().find_map(|label| self.descendant("Button", Some(label)));
			button.is_some()
		});
		unsafe { PostMessageW(Some(button.unwrap().0), BM_CLICK, WPARAM(0), LPARAM(0)) }.unwrap();
	}

	fn press(self, key: u16, extended: bool) {
		let flags = 1 | (isize::from(extended) << 24);
		unsafe { PostMessageW(Some(self.0), WM_KEYDOWN, WPARAM(usize::from(key)), LPARAM(flags)) }.unwrap();
		thread::sleep(Duration::from_millis(100));
	}

	/// Like [`press`](Self::press), with the window's own thread taking Ctrl to be down, and nothing else on the desktop.
	fn press_with_ctrl(self, key: u16) {
		let (this, ui) = unsafe { (GetCurrentThreadId(), GetWindowThreadProcessId(self.0, None)) };
		let set_ctrl = |state| {
			let mut keys = [0; 256];
			keys[usize::from(VK_CONTROL.0)] = state;
			unsafe { SetKeyboardState(&keys) }.unwrap();
		};
		unsafe { AttachThreadInput(this, ui, true) }.unwrap();
		set_ctrl(0x80);
		self.press(key, true);
		set_ctrl(0);
		unsafe { AttachThreadInput(this, ui, false) }.unwrap();
	}

	fn text(self) -> String {
		let mut text = [0_u16; 256];
		let length =
			unsafe { SendMessageW(self.0, WM_GETTEXT, Some(WPARAM(256)), Some(LPARAM(text.as_mut_ptr() as isize))) };
		String::from_utf16_lossy(&text[..usize::try_from(length.0).unwrap()])
	}

	fn list(self) -> HWND {
		self.descendant("ListBox", None).expect("the tab has a list").0
	}

	fn rows(self) -> Vec<String> {
		let list = self.list();
		let count = unsafe { SendMessageW(list, LB_GETCOUNT, None, None) }.0;
		(0..usize::try_from(count).unwrap())
			.map(|row| {
				let mut text = [0_u16; 256];
				let length = unsafe {
					SendMessageW(list, LB_GETTEXT, Some(WPARAM(row)), Some(LPARAM(text.as_mut_ptr() as isize)))
				};
				String::from_utf16_lossy(&text[..usize::try_from(length.0).unwrap()])
			})
			.collect()
	}

	fn select(self, row: usize) {
		unsafe { SendMessageW(self.list(), LB_SETCURSEL, Some(WPARAM(row)), None) };
	}

	fn wait_until_closed(self) {
		wait_for("a dialog to close", || !unsafe { IsWindow(Some(self.0)) }.as_bool());
	}
}
