use std::{
	cell::RefCell,
	collections::{HashMap, hash_map::Entry},
};

use async_task::{Runnable, Task};
use wxdragon::{event::EventType, prelude::*};

use crate::post_to_ui;

thread_local! {
	/// The tasks started by `spawn_for`, by the window they belong to.
	static OWNED: RefCell<HashMap<usize, Vec<Task<()>>>> = RefCell::new(HashMap::new());
}

/// Runs `future` on the UI thread, so it can keep widgets, `Rc`s and other values that can't
/// cross threads between its awaits.
///
/// Dropping the returned [`Task`] cancels the future, so call [`Task::detach`] to let it run on
/// its own, or use [`spawn_for`] to tie it to a window. A cancelled future is never polled again,
/// and is dropped on the UI thread soon after, from a [`post_to_ui`] callback of its own.
///
/// # Panics
///
/// If it isn't called on the UI thread, which is the only one that could run the future.
pub fn spawn_local<F>(future: F) -> Task<F::Output>
where
	F: Future + 'static,
	F::Output: 'static,
{
	assert!(wxdragon::is_main_thread(), "tasks can only be spawned on the UI thread");
	let (runnable, task) = async_task::spawn_local(future, schedule);
	runnable.schedule();
	task
}

// Every poll, the first included, is a callback of its own rather than part of whoever spawned or
// woke the task, which may still be borrowing what the task uses.
fn schedule(runnable: Runnable) {
	post_to_ui(move || {
		runnable.run();
	});
}

/// Runs `future` on the UI thread like [`spawn_local`], and cancels it when `window` is destroyed,
/// so it can use the window and its children without checking that they still exist.
///
/// Cancelling stops the future at the await it is waiting on. It's dropped soon after, along with
/// whatever it was waiting for, by when the window is gone. If the app ends first, it's never
/// dropped.
///
/// A window that has already been destroyed runs nothing.
///
/// # Panics
///
/// If it isn't called on the UI thread.
pub fn spawn_for<W, F>(window: &W, future: F)
where
	W: WxWidget + WxEvtHandler,
	F: Future<Output = ()> + 'static,
{
	let window_ptr = window.handle_ptr();
	if window_ptr.is_null() {
		return;
	}
	let task = spawn_local(future);
	let first = OWNED.with_borrow_mut(|owned| match owned.entry(window_ptr as usize) {
		Entry::Occupied(mut tasks) => {
			tasks.get_mut().retain(|task| !task.is_finished());
			tasks.get_mut().push(task);
			false
		}
		Entry::Vacant(slot) => {
			slot.insert(vec![task]);
			true
		}
	});
	if first {
		window.bind_internal(EventType::DESTROY, move |event| {
			// Destroy events from the window's children reach it too.
			if event.event_object_ptr() == window_ptr {
				drop(OWNED.with_borrow_mut(|owned| owned.remove(&(window_ptr as usize))));
			}
			event.skip(true);
		});
	}
}
