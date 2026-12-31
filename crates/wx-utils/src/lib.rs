//! Dialogs, forms, progress windows, a tray icon, and other helpers for desktop apps built with
//! wxDragon.
//!
//! * Whole dialogs: [`confirm`], [`ask`], [`prompt_text`], [`prompt_number`], [`show_text`],
//!   [`show_error`], [`show_warning`], [`show_info`], and [`AboutBoxBuilder`].
//! * Parts of your own dialogs: [`Form`], the button and footer functions such as
//!   [`build_ok_cancel_buttons`] and [`add_ok_cancel_footer`], and [`DestroyOnDrop`].
//! * [`progress`]: a progress window for work on a background thread.
//! * [`window_geometry`]: puts a window back where the user left it.
//! * `tray`, with the `tray` feature: hides the app to the notification area.
//! * [`menu_label`], [`set_menu_item_label`], and [`seq_ids!`] for menus.
//! * [`format_duration_seconds`] and [`format_duration_ms`]: durations in words.
//! * `mac`, on macOS: the system's recent documents.
//!
//! The text these have of their own, such as "Cancel", is translated with patois, in the app's
//! language. Text you pass in is shown as it is, so translate it first.
//!
//! Call everything here on the UI thread, apart from the methods of [`progress::Progress`].

mod about;
mod dialogs;
mod duration;
mod form;
mod ids;
#[cfg(target_os = "macos")]
pub mod mac;
mod menu;
pub mod progress;
#[cfg(feature = "tray")]
pub mod tray;
pub mod window_geometry;

pub use about::AboutBoxBuilder;
pub use dialogs::{
	Answer, DestroyOnDrop, add_ok_cancel_footer, add_single_button_footer, add_yes_no_footer, ask, bind_enter_confirms,
	build_ok_cancel_buttons, build_ok_cancel_buttons_on, build_yes_no_buttons, build_yes_no_buttons_on, confirm,
	dialog_padding, prompt_number, prompt_text, show_error, show_info, show_text, show_warning,
};
pub use duration::{format_duration_ms, format_duration_seconds};
pub use form::Form;
pub use menu::{menu_label, set_menu_item_label};
