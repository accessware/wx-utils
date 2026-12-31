use std::{
	pin::Pin,
	sync::mpsc,
	task::{Context, Poll},
	thread,
	time::Duration,
};

use async_task::{Runnable, Task};
use futures_timer::Delay;

/// Work running on a background thread, which a task awaits for its output.
///
/// Dropping a `background` future's stops the future at its next await. Blocking work, from
/// [`background_blocking`] or a [`Queue`], can't be stopped part way, so it still runs and its
/// output is dropped.
///
/// Work that panics hands the panic on to the task awaiting it.
#[must_use = "the work's output goes to whoever awaits this"]
pub struct Background<T>(Work<T>);

enum Work<T> {
	/// `None` only while it's being dropped.
	Blocking(Option<Task<T>>),
	#[cfg(feature = "tokio")]
	Spawned(tokio::task::JoinHandle<T>),
}

impl<T> Background<T> {
	#[cfg(feature = "tokio")]
	pub(crate) const fn spawned(handle: tokio::task::JoinHandle<T>) -> Self {
		Self(Work::Spawned(handle))
	}
}

impl<T> Future for Background<T> {
	type Output = T;

	fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
		match &mut self.0 {
			Work::Blocking(task) => Pin::new(task.as_mut().expect("the work is only taken by drop")).poll(cx),
			// Nothing else aborts the work, so the only error is a panic, which goes on to the
			// awaiting task.
			#[cfg(feature = "tokio")]
			Work::Spawned(handle) => Pin::new(handle)
				.poll(cx)
				.map(|result| result.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))),
		}
	}
}

impl<T> Drop for Background<T> {
	fn drop(&mut self) {
		match &mut self.0 {
			// Dropping the task instead would cancel work that hasn't started.
			Work::Blocking(task) => {
				if let Some(task) = task.take() {
					task.detach();
				}
			}
			#[cfg(feature = "tokio")]
			Work::Spawned(handle) => handle.abort(),
		}
	}
}

/// `work` as something a thread can run once, and its output. A panic is caught and goes to the
/// output, so it doesn't reach the thread.
fn prepare<T, F>(work: F) -> (Runnable, Background<T>)
where
	F: FnOnce() -> T + Send + 'static,
	T: Send + 'static,
{
	// The work never waits, so it's never scheduled again.
	let (runnable, task) =
		async_task::Builder::new().propagate_panic(true).spawn(|()| async move { work() }, |_: Runnable| {});
	(runnable, Background(Work::Blocking(Some(task))))
}

/// Runs `work` on a background thread, for calls that would block the UI, such as a blocking HTTP
/// client's.
///
/// Each call has a thread of its own, so calls made one after the other can finish in either
/// order. Use a [`Queue`] when the order matters. Work still running when the app exits is cut
/// off.
///
/// # Panics
///
/// If the thread can't be started.
pub fn background_blocking<T, F>(work: F) -> Background<T>
where
	F: FnOnce() -> T + Send + 'static,
	T: Send + 'static,
{
	let (runnable, output) = prepare(work);
	thread::Builder::new()
		.name("wx-tasks-blocking".into())
		.spawn(move || runnable.run())
		.expect("the background thread should start");
	output
}

/// Runs blocking work on a background thread of its own, one job at a time and in the order it
/// was queued, for calls whose order matters, such as a favorite and the unfavorite after it.
///
/// A job that panics stops only itself. Clones share the thread, which ends once every clone is
/// dropped and the jobs already queued are done. Jobs still queued when the app exits are never
/// run, so await the last one first if it matters.
#[derive(Clone)]
pub struct Queue(mpsc::Sender<Runnable>);

impl Queue {
	/// # Panics
	///
	/// If the queue's thread can't be started, since the queue would otherwise never run anything.
	#[must_use]
	pub fn new() -> Self {
		let (jobs, queued) = mpsc::channel::<Runnable>();
		thread::Builder::new()
			.name("wx-tasks-queue".into())
			.spawn(move || {
				for job in queued {
					job.run();
				}
			})
			.expect("the queue's thread should start");
		Self(jobs)
	}

	/// Queues `work` without waiting for it, for work that reports back some other way.
	pub fn push(&self, work: impl FnOnce() + Send + 'static) {
		drop(self.run(work));
	}

	/// Queues `work`, and gives back its output once it has run. Dropping the output leaves the
	/// work in the queue.
	///
	/// Tasks waiting on one queue wake in the order their jobs finished, which is the order they
	/// were queued.
	pub fn run<T, F>(&self, work: F) -> Background<T>
	where
		F: FnOnce() -> T + Send + 'static,
		T: Send + 'static,
	{
		let (runnable, output) = prepare(work);
		// The thread only stops once every sender is gone, and this queue holds one.
		let _ = self.0.send(runnable);
		output
	}
}

impl Default for Queue {
	fn default() -> Self {
		Self::new()
	}
}

/// Waits for `duration` without holding up the UI thread. The time starts now, not at the first
/// await.
pub fn sleep(duration: Duration) -> Sleep {
	Sleep(Delay::new(duration))
}

/// The future [`sleep`] gives. Dropping it stops the timer.
#[derive(Debug)]
#[must_use = "it only waits when awaited"]
pub struct Sleep(Delay);

impl Future for Sleep {
	type Output = ();

	fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
		Pin::new(&mut self.0).poll(cx)
	}
}

#[cfg(test)]
mod tests {
	use std::{
		panic::{AssertUnwindSafe, catch_unwind},
		sync::{Arc, Mutex, mpsc},
		thread,
		time::{Duration, Instant},
	};

	use super::{Queue, background_blocking, sleep};

	const SOON: Duration = Duration::from_secs(10);

	#[test]
	fn queue_runs_jobs_in_order() {
		let queue = Queue::new();
		let ran = Arc::new(Mutex::new(Vec::new()));
		let outputs: Vec<_> = (0..20_u64)
			.map(|n| {
				let ran = ran.clone();
				queue.run(move || {
					// Later jobs are quicker, so they'd overtake earlier ones if anything ran them at once.
					thread::sleep(Duration::from_millis(20 - n));
					ran.lock().unwrap().push(n);
					n * 2
				})
			})
			.collect();
		for (n, output) in (0..).zip(outputs) {
			assert_eq!(pollster::block_on(output), n * 2);
		}
		assert_eq!(*ran.lock().unwrap(), (0..20).collect::<Vec<_>>());
	}

	#[test]
	fn queue_goes_on_after_a_panic() {
		let queue = Queue::new();
		queue.push(|| panic!("the pushed job failed"));
		let panicked = queue.run(|| panic!("the job failed"));
		let next = queue.run(|| 7);
		let panic = catch_unwind(AssertUnwindSafe(|| pollster::block_on(panicked))).unwrap_err();
		assert_eq!(panic.downcast_ref(), Some(&"the job failed"));
		assert_eq!(pollster::block_on(next), 7);
	}

	#[test]
	fn dropping_a_job_s_output_leaves_it_in_the_queue() {
		let queue = Queue::new();
		let (release, blocked) = mpsc::channel::<()>();
		queue.push(move || blocked.recv().unwrap());
		let (ran, runs) = mpsc::channel();
		drop(queue.run(move || ran.send(()).unwrap()));
		release.send(()).unwrap();
		runs.recv_timeout(SOON).unwrap();
	}

	#[test]
	fn a_dropped_queue_finishes_its_jobs_and_its_thread_ends() {
		struct Ended(mpsc::Sender<&'static str>);
		impl Drop for Ended {
			fn drop(&mut self) {
				let _ = self.0.send("ended");
			}
		}
		thread_local!(static ENDED: std::cell::RefCell<Option<Ended>> = const { std::cell::RefCell::new(None) });
		let queue = Queue::new();
		let (events, seen) = mpsc::channel();
		let ended = Ended(events.clone());
		queue.push(move || ENDED.set(Some(ended)));
		let output = queue.run(move || events.send("ran").unwrap());
		drop(queue);
		assert_eq!(seen.recv_timeout(SOON), Ok("ran"));
		assert_eq!(seen.recv_timeout(SOON), Ok("ended"), "an output nobody awaited yet keeps the thread");
		drop(output);
	}

	#[test]
	fn blocking_work_runs_at_once_and_finishes_when_nobody_waits() {
		let (first, second) = (mpsc::channel(), mpsc::channel());
		// Each waits for the other, which only works side by side.
		drop(background_blocking(move || {
			first.0.send(()).unwrap();
			second.1.recv_timeout(SOON).unwrap();
		}));
		let done = background_blocking(move || {
			second.0.send(()).unwrap();
			first.1.recv_timeout(SOON).unwrap();
		});
		pollster::block_on(done);
	}

	#[test]
	fn blocking_work_hands_on_its_panic() {
		let work = background_blocking(|| panic!("the work failed"));
		let panic = catch_unwind(AssertUnwindSafe(|| pollster::block_on(work))).unwrap_err();
		assert_eq!(panic.downcast_ref(), Some(&"the work failed"));
	}

	#[test]
	fn sleep_starts_when_it_is_made() {
		let start = Instant::now();
		let nap = sleep(Duration::from_millis(100));
		thread::sleep(Duration::from_millis(100));
		pollster::block_on(nap);
		let slept = start.elapsed();
		assert!(slept >= Duration::from_millis(100) && slept < SOON, "{slept:?}");
	}
}
