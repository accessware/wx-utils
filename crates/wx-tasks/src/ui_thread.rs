use std::{
	collections::VecDeque,
	sync::{Mutex, MutexGuard, PoisonError},
};

type Callback = Box<dyn FnOnce() + Send>;

/// Kept here rather than in wxDragon's own queue, which takes callbacks out ten at a time. The rest of the ten wait for a callback that opens a dialog until the dialog closes, and are lost if it panics.
static CALLBACKS: Mutex<VecDeque<Callback>> = Mutex::new(VecDeque::new());

/// Runs `callback` on the UI thread, soon. Call it from any thread.
///
/// [`wxdragon::call_after`] only queues the callback, and an event loop with nothing else to do doesn't look at the queue until the next event, such as the mouse moving. This also wakes the loop, so a worker thread's result shows up at once.
///
/// Callbacks run one at a time, in the order they were posted, and never from inside this call, even on the UI thread. A callback that opens a modal dialog doesn't hold up the ones behind it, which the dialog's event loop runs. One that panics doesn't stop them either. wxDragon catches the panic.
///
/// Callbacks posted before the event loop starts wait for it, and those still waiting when it ends are never run or dropped.
pub fn post_to_ui(callback: impl FnOnce() + Send + 'static) {
	callbacks().push_back(Box::new(callback));
	request_run();
}

fn callbacks() -> MutexGuard<'static, VecDeque<Callback>> {
	CALLBACKS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn request_run() {
	wxdragon::call_after(Box::new(run_next));
	wxdragon::wake_up_idle();
}

fn run_next() {
	let (callback, more) = {
		let mut callbacks = callbacks();
		(callbacks.pop_front(), !callbacks.is_empty())
	};
	// Asked for before the callback runs, since wxDragon can be holding the requests already made until it returns.
	if more {
		request_run();
	}
	if let Some(callback) = callback {
		callback();
	}
}
