//! Tasks and callbacks under a real event loop, which has to run on the process's main thread. Needs a desktop.
#![allow(clippy::future_not_send, reason = "these run on the UI thread")]

use std::{
	cell::{Cell, RefCell},
	future::pending,
	panic, process,
	rc::Rc,
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc,
	},
	thread,
	time::{Duration, Instant},
};

use wx_tasks::{Queue, background_blocking, post_to_ui, sleep, spawn_for, spawn_local};
use wxdragon::prelude::*;

/// Long enough for anything already posted to have run.
const A_WHILE: Duration = Duration::from_millis(200);

/// What happened, in order.
#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<&'static str>>>);

impl Log {
	fn add(&self, event: &'static str) {
		self.0.borrow_mut().push(event);
	}

	fn take(&self) -> Vec<&'static str> {
		self.0.take()
	}
}

struct OnDrop(Log, &'static str);

impl Drop for OnDrop {
	fn drop(&mut self) {
		self.0.add(self.1);
	}
}

fn main() {
	SystemOptions::set_option_by_int("msw.no-manifest-check", 1);
	thread::spawn(|| {
		thread::sleep(Duration::from_secs(20));
		eprintln!("the event loop tests hung");
		process::exit(2);
	});
	let before_loop = Arc::new(AtomicBool::new(false));
	post_to_ui({
		let before_loop = Arc::clone(&before_loop);
		move || before_loop.store(true, Ordering::Relaxed)
	});
	let finished = Rc::new(Cell::new(false));
	let finished_in_loop = Rc::clone(&finished);
	wxdragon::main(move |app| {
		let frame = Frame::builder().with_title("wx-tasks tests").build();
		frame.show(true);
		// Every check panics on failure, which only ends the task, so the loop has to be ended here either way.
		let tests = spawn_local(async move {
			assert!(before_loop.load(Ordering::Relaxed), "a callback posted before the loop started was lost");
			callbacks_outlive_a_panic().await;
			callbacks_run_under_a_dialog(frame).await;
			callbacks_stay_in_order().await;
			an_idle_loop_wakes_for_a_callback().await;
			a_task_never_runs_inside_its_caller().await;
			destroying_a_window_cancels_its_tasks(frame).await;
			a_panic_in_background_work_reaches_the_task().await;
			tasks_wake_in_a_queue_s_order().await;
			a_task_can_only_be_spawned_on_the_ui_thread().await;
			finished_in_loop.set(true);
		});
		spawn_local(async move {
			while !tests.is_finished() {
				sleep(Duration::from_millis(20)).await;
			}
			frame.destroy();
			app.exit_main_loop();
		})
		.detach();
	})
	.expect("wxWidgets should start");
	assert!(finished.get(), "a check failed");
	println!("event loop tests passed");
}

/// Runs `test` with panics it means to cause kept off stderr.
fn quietly<T>(test: impl FnOnce() -> T) -> T {
	let hook = panic::take_hook();
	panic::set_hook(Box::new(|_| {}));
	let result = test();
	panic::set_hook(hook);
	result
}

async fn callbacks_outlive_a_panic() {
	let (sender, ran) = mpsc::channel();
	post_to_ui(|| quietly(|| panic!("this callback fails")));
	for n in 0..5 {
		let sender = sender.clone();
		post_to_ui(move || sender.send(n).unwrap());
	}
	sleep(A_WHILE).await;
	assert_eq!(ran.try_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4], "callbacks behind a panic were lost");
}

/// The dialog closes from a callback posted along with the one that opens it, so it only closes if its own event loop runs callbacks already waiting. Otherwise this hangs.
async fn callbacks_run_under_a_dialog(frame: Frame) {
	let dialog = Dialog::builder(&frame, "Modal").build();
	let log = Log::default();
	let opener = log.clone();
	let opening = spawn_local(async move {
		opener.add("opened");
		dialog.show_modal();
		opener.add("closed");
	});
	let closer = log.clone();
	let closing = spawn_local(async move {
		closer.add("closing");
		dialog.end_modal(ID_OK);
	});
	opening.await;
	closing.await;
	dialog.destroy();
	assert_eq!(log.take(), ["opened", "closing", "closed"]);
}

async fn callbacks_stay_in_order() {
	let (sender, ran) = mpsc::channel();
	thread::spawn(move || {
		for n in 0..100 {
			let sender = sender.clone();
			post_to_ui(move || sender.send(n).unwrap());
		}
	});
	sleep(A_WHILE).await;
	assert_eq!(ran.try_iter().collect::<Vec<_>>(), (0..100).collect::<Vec<_>>());
}

async fn an_idle_loop_wakes_for_a_callback() {
	let asked = Instant::now();
	background_blocking(|| thread::sleep(Duration::from_millis(100))).await;
	let waited = asked.elapsed();
	assert!(waited < Duration::from_secs(2), "an idle event loop took {waited:?} to notice finished work");
}

async fn a_task_never_runs_inside_its_caller() {
	let log = Log::default();
	let spawned = log.clone();
	let task = spawn_local(async move { spawned.add("polled") });
	log.add("spawned");
	task.await;
	assert_eq!(log.take(), ["spawned", "polled"]);
}

async fn destroying_a_window_cancels_its_tasks(frame: Frame) {
	let panel = Panel::builder(&frame).build();
	let child = Button::builder(&panel).build();
	let log = Log::default();
	for _ in 0..2 {
		let dropped = OnDrop(log.clone(), "cancelled");
		spawn_for(&panel, async move {
			let _dropped = dropped;
			pending::<()>().await;
		});
	}
	let finishing = log.clone();
	spawn_for(&panel, async move { finishing.add("finished") });
	sleep(A_WHILE).await;
	assert_eq!(log.take(), ["finished"]);
	child.destroy();
	sleep(A_WHILE).await;
	assert_eq!(log.take(), [""; 0], "destroying a child cancelled its parent's tasks");
	panel.destroy();
	sleep(A_WHILE).await;
	assert_eq!(log.take(), ["cancelled", "cancelled"]);
	let late = log.clone();
	spawn_for(&panel, async move { late.add("ran for a dead window") });
	sleep(A_WHILE).await;
	assert_eq!(log.take(), [""; 0]);
}

async fn a_panic_in_background_work_reaches_the_task() {
	let log = Log::default();
	let after = log.clone();
	let unwound = OnDrop(log.clone(), "unwound");
	let task = spawn_local(async move {
		let _unwound = unwound;
		background_blocking(|| quietly(|| panic!("this work fails"))).await;
		after.add("went on");
	});
	sleep(A_WHILE).await;
	assert!(task.is_finished());
	assert_eq!(log.take(), ["unwound"]);
}

async fn tasks_wake_in_a_queue_s_order() {
	let queue = Queue::new();
	let log = Log::default();
	let tasks: Vec<_> = ["first", "second", "third"]
		.into_iter()
		.map(|name| {
			let (log, job) = (log.clone(), queue.run(|| ()));
			spawn_local(async move {
				job.await;
				log.add(name);
			})
		})
		.collect();
	for task in tasks {
		task.await;
	}
	assert_eq!(log.take(), ["first", "second", "third"]);
}

async fn a_task_can_only_be_spawned_on_the_ui_thread() {
	let refused = background_blocking(|| quietly(|| panic::catch_unwind(|| spawn_local(async {}).detach()).is_err()));
	assert!(refused.await);
}
