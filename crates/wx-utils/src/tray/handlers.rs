//! wxWidgets goes on using the icon once its handlers return, to put its menu away, and a handler
//! that opens a dialog runs the event loop under it. Keep the icon until all of that has returned,
//! whatever asks for it to go in the meantime.

use std::{
	cell::{Cell, RefCell},
	mem::ManuallyDrop,
};

use wx_tasks::post_to_ui;

type Waiting = Vec<Box<dyn FnOnce()>>;

thread_local! {
	/// How many of the icon's handlers are running, one under another's dialog.
	static RUNNING: Cell<usize> = const { Cell::new(0) };
	/// What waits for them to return. What's still here when the app ends is left alone, since
	/// wxWidgets has shut down by the time a thread local is dropped.
	static WAITING: RefCell<ManuallyDrop<Waiting>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) };
}

/// Runs one of the icon's handlers.
pub(super) fn run(handler: impl FnOnce()) {
	let _running = Running::start();
	handler();
}

/// Runs `callback` once none of the icon's handlers are running, which is now if none are.
pub(super) fn once_returned(callback: impl FnOnce() + 'static) {
	WAITING.with_borrow_mut(|waiting| waiting.push(Box::new(callback)));
	run_waiting();
}

/// Counts a handler as running until dropped, so one that panics still counts as returned.
struct Running;

impl Running {
	fn start() -> Self {
		RUNNING.set(RUNNING.get() + 1);
		Self
	}
}

impl Drop for Running {
	fn drop(&mut self) {
		RUNNING.set(RUNNING.get() - 1);
		if RUNNING.get() == 0 && WAITING.with_borrow(|waiting| !waiting.is_empty()) {
			// Posted, since wxWidgets is still under this handler and has yet to return itself.
			post_to_ui(run_waiting);
		}
	}
}

fn run_waiting() {
	// A handler can have started since this was posted. It posts this again as it returns.
	if RUNNING.get() == 0 {
		// Taken first, since these can end up back here.
		for callback in ManuallyDrop::into_inner(WAITING.take()) {
			callback();
		}
	}
}

#[cfg(test)]
mod tests {
	use std::{
		cell::Cell,
		panic::{AssertUnwindSafe, catch_unwind},
		rc::Rc,
	};

	use super::{once_returned, run, run_waiting};

	/// A flag, and a callback that sets it.
	fn flag() -> (Rc<Cell<bool>>, impl FnOnce() + 'static) {
		let flag = Rc::new(Cell::new(false));
		let set = Rc::clone(&flag);
		(flag, move || set.set(true))
	}

	#[test]
	fn runs_at_once_outside_a_handler() {
		let (removed, remove) = flag();
		once_returned(remove);
		assert!(removed.get());
	}

	#[test]
	fn waits_for_the_handler_and_what_called_it() {
		let (removed, remove) = flag();
		run(|| {
			once_returned(remove);
			assert!(!removed.get());
		});
		assert!(!removed.get(), "wxWidgets hasn't returned yet");
		run_waiting();
		assert!(removed.get());
	}

	#[test]
	fn waits_for_every_handler_under_a_dialog() {
		let (removed, remove) = flag();
		run(|| {
			run(|| once_returned(remove));
			// The dialog's event loop gets to what the inner handler posted.
			run_waiting();
			assert!(!removed.get());
		});
		run_waiting();
		assert!(removed.get());
	}

	#[test]
	fn a_panicking_handler_counts_as_returned() {
		let (removed, remove) = flag();
		assert!(catch_unwind(AssertUnwindSafe(|| run(|| panic!("the handler failed")))).is_err());
		once_returned(remove);
		assert!(removed.get());
	}
}
