//! The dialogs, driven by window messages as a user would from the keyboard. Needs a Windows desktop.

#[cfg(windows)]
#[path = "dialog/windows.rs"]
mod windows_test;

fn main() {
	#[cfg(windows)]
	windows_test::run();
}
