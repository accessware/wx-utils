//! Async tasks on the UI thread of a wxDragon app, and the background work they wait on.
//!
//! [`spawn_for`] runs a future on the UI thread and cancels it when a window is destroyed, so the
//! future can use the window's widgets directly. Work that would block the UI goes to
//! [`background_blocking`] or a [`Queue`], and the task picks up on the UI thread when it's done:
//!
//! ```no_run
//! use wx_tasks::{background_blocking, spawn_for};
//! use wxdragon::prelude::*;
//!
//! # fn fetch() -> String { String::new() }
//! fn load(frame: &Frame, text: TextCtrl) {
//!     spawn_for(frame, async move {
//!         let contents = background_blocking(fetch).await;
//!         text.set_value(&contents);
//!     });
//! }
//! ```
//!
//! # Threads and event loops
//!
//! Tasks belong to the UI thread. Each time one is polled, the first included, is a
//! [`post_to_ui`] callback of its own, never part of the code that spawned or woke it, which may
//! still be borrowing what the task uses.
//!
//! A modal dialog runs an event loop of its own, which goes on polling tasks and running
//! callbacks. That's also true of a dialog that a task opens. So don't hold a `RefCell` borrow
//! across an await, or while showing a dialog.
//!
//! Tasks only run while wxWidgets handles idle events. On Windows, that isn't the case while a
//! menu is open or the user drags a window.
//!
//! A task that panics ends there. wxDragon catches the panic, and the other tasks go on.
//!
//! # Features
//!
//! * `async`, on by default: everything but [`post_to_ui`] and `background`.
//! * `tokio`: `background`, which runs a future on a shared Tokio runtime. Nothing else here uses
//!   Tokio.
//!
//! Without either, there's only [`post_to_ui`] and no dependency besides wxDragon.

#[cfg(feature = "async")]
mod background;
#[cfg(feature = "tokio")]
mod runtime;
#[cfg(feature = "async")]
mod task;
mod ui_thread;

#[cfg(feature = "async")]
pub use async_task::Task;
#[cfg(feature = "async")]
pub use background::{Background, Queue, Sleep, background_blocking, sleep};
#[cfg(feature = "tokio")]
pub use runtime::background;
#[cfg(feature = "async")]
pub use task::{spawn_for, spawn_local};
pub use ui_thread::post_to_ui;
