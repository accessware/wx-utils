//! Progress runs in a real event loop, so it needs a desktop, or `xvfb-run` on Linux.

use std::{cell::RefCell, process, rc::Rc, sync::mpsc, thread, time::Duration};

use wx_utils::progress::{Ended, run_without_estimate};
use wxdragon::prelude::*;

fn main() {
	thread::spawn(|| {
		thread::sleep(Duration::from_secs(20));
		eprintln!("the progress runs took too long");
		process::exit(1);
	});
	SystemOptions::set_option_by_int("msw.no-manifest-check", 1);
	let ran = Rc::new(RefCell::new(Vec::new()));
	let ran_in_loop = Rc::clone(&ran);
	wxdragon::main(move |app| {
		let frame = Frame::builder().with_title("Progress tests").build();
		frame.show(true);
		let other = Frame::builder().with_title("Closed while its run waits").build();
		let (destroyed, wait) = mpsc::channel();
		other.on_destroy(move |event| {
			let _ = destroyed.send(());
			event.skip(true);
		});
		let run = |parent: &Frame, name: &'static str, work: Box<dyn FnOnce() + Send>, then: Box<dyn FnOnce()>| {
			let ran = Rc::clone(&ran_in_loop);
			run_without_estimate(
				parent,
				name,
				"Working...",
				move |_| work(),
				move |(), ended| {
					ran.borrow_mut().push((name, ended));
					then();
				},
			);
		};
		// Holds the other two up until the second one's parent has gone.
		let wait = move || wait.recv().expect("the other frame is destroyed");
		run(&frame, "first", Box::new(wait), Box::new(|| {}));
		run(&other, "parent gone", Box::new(|| {}), Box::new(|| {}));
		let finish = move || {
			frame.destroy();
			app.exit_main_loop();
		};
		run(&frame, "last", Box::new(|| {}), Box::new(finish));
		other.destroy();
	})
	.expect("wxWidgets should start");
	assert_eq!(*ran.borrow(), [("first", Ended::Completed), ("last", Ended::Completed)]);
	println!("progress tests passed");
}
