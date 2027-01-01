//! The Customize Keyboard Shortcuts dialog over a small keymap, for trying it by hand.
//!
//! "Shortcuts" opens it with a tab for the window's shortcuts and one for system-wide ones, and logs them when you choose OK. "One shortcut" asks for a single chord.
use wx_keymap::{KeyChord, ShortcutModel, TabScope, prompt_for_shortcut, prompt_for_shortcuts};
use wxdragon::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
	Open,
	Find,
	ShowHide,
}

impl Action {
	const fn name(self) -> &'static str {
		match self {
			Self::Open => "Open a file",
			Self::Find => "Find text",
			Self::ShowHide => "Show or hide the window",
		}
	}

	fn default_chord(self) -> Option<KeyChord> {
		KeyChord::parse_optional(match self {
			Self::Open => "Ctrl+O",
			Self::Find => "Ctrl+F",
			Self::ShowHide => "Ctrl+Alt+H",
		})
		.expect("the chord is valid")
	}
}

const TABS: [(&str, TabScope, &[Action]); 2] = [
	("Window", TabScope::Mode(0), &[Action::Open, Action::Find]),
	("System-wide", TabScope::Global, &[Action::ShowHide]),
];

#[derive(Clone)]
struct Shortcuts(Vec<(Action, Option<KeyChord>)>);

impl ShortcutModel for Shortcuts {
	type Action = Action;

	fn tabs(&self) -> Vec<String> {
		TABS.iter().map(|(label, ..)| (*label).to_owned()).collect()
	}

	fn tab_scope(&self, tab: usize) -> TabScope {
		TABS[tab].1
	}

	fn actions(&self, tab: usize) -> Vec<Action> {
		TABS[tab].2.to_vec()
	}

	fn action_name(&self, action: Action) -> String {
		action.name().to_owned()
	}

	fn chord(&self, _tab: usize, action: Action) -> Option<KeyChord> {
		self.0.iter().find(|(other, _)| *other == action).and_then(|(_, chord)| *chord)
	}

	fn set_chord(&mut self, _tab: usize, action: Action, chord: Option<KeyChord>) {
		self.0.retain(|(other, _)| *other != action);
		self.0.push((action, chord));
	}

	fn reset_action(&mut self, tab: usize, action: Action) {
		self.set_chord(tab, action, action.default_chord());
	}

	fn refuse_chord(&self, _tab: usize, _action: Action, chord: &KeyChord) -> Option<String> {
		(chord.key().to_string() == "Space").then(|| "Space is for scrolling.".to_owned())
	}
}

fn describe(chord: Option<&KeyChord>) -> String {
	chord.map_or_else(|| "None".to_owned(), |chord| chord.to_platform_string())
}

fn main() {
	let _ = wxdragon::main(|_| {
		let frame = Frame::builder().with_title("Shortcuts example").build();
		let panel = Panel::builder(&frame).build();
		let all = Button::builder(&panel).with_label("&Shortcuts").build();
		let one = Button::builder(&panel).with_label("&One shortcut").build();
		let log = TextCtrl::builder(&panel)
			.with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
			.with_size(Size::new(400, 200))
			.build();
		let shortcuts = std::cell::RefCell::new(Shortcuts(
			[Action::Open, Action::Find, Action::ShowHide].map(|action| (action, action.default_chord())).to_vec(),
		));
		all.on_click(move |_| {
			let current = shortcuts.borrow().clone();
			if let Some(updated) = prompt_for_shortcuts(&frame, &current) {
				for (action, chord) in &updated.0 {
					log.append_text(&format!("{}: {}\n", action.name(), describe(chord.as_ref())));
				}
				shortcuts.replace(updated);
			}
			log.set_focus();
		});
		one.on_click(move |_| {
			if let Some(chord) = prompt_for_shortcut(&frame, "reading the status", None, TabScope::Global) {
				log.append_text(&format!("Reading the status: {}\n", describe(chord.as_ref())));
			}
			log.set_focus();
		});
		let sizer = BoxSizer::builder(Orientation::Vertical).build();
		sizer.add(&all, 0, SizerFlag::All, 8);
		sizer.add(&one, 0, SizerFlag::All, 8);
		sizer.add(&log, 1, SizerFlag::Expand | SizerFlag::All, 8);
		panel.set_sizer(sizer, true);
		frame.show(true);
	});
}
