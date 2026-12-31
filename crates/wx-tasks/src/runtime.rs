use std::{sync::LazyLock, thread};

use tokio::runtime::{Builder, Runtime};

use crate::Background;

/// An app's futures mostly wait on the network, so a few threads are enough, and Tokio would start one for every core.
const MAX_THREADS: usize = 4;

/// Started by the first `background`, and never shut down, so work can't be refused as the app closes.
static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
	Builder::new_multi_thread()
		.worker_threads(thread::available_parallelism().map_or(1, |cores| cores.get().min(MAX_THREADS)))
		.enable_all()
		.thread_name("wx-tasks-runtime")
		.build()
		.expect("the background runtime's threads should start")
});

/// Runs `future` on a shared Tokio runtime, which async clients such as `reqwest` and
/// `tokio-tungstenite` need.
///
/// The runtime starts with the first call and has at most four threads, so don't block in
/// `future`. Use [`background_blocking`](crate::background_blocking) for that. A future still
/// running when the app exits is cut off.
///
/// # Panics
///
/// If the runtime's threads can't be started.
pub fn background<F>(future: F) -> Background<F::Output>
where
	F: Future + Send + 'static,
	F::Output: Send + 'static,
{
	Background::spawned(RUNTIME.spawn(future))
}

#[cfg(test)]
mod tests {
	use std::{
		future::pending,
		panic::{AssertUnwindSafe, catch_unwind},
		sync::mpsc,
		time::Duration,
	};

	use super::background;

	#[test]
	fn a_future_gives_its_output() {
		assert_eq!(pollster::block_on(background(async { 7 })), 7);
	}

	#[test]
	fn a_future_hands_on_its_panic() {
		let work = background(async { panic!("the future failed") });
		let panic = catch_unwind(AssertUnwindSafe(|| pollster::block_on(work))).unwrap_err();
		assert_eq!(panic.downcast_ref(), Some(&"the future failed"));
	}

	#[test]
	fn dropping_a_future_s_output_cancels_it() {
		struct Dropped(mpsc::Sender<()>);
		impl Drop for Dropped {
			fn drop(&mut self) {
				let _ = self.0.send(());
			}
		}
		let (sender, dropped) = mpsc::channel();
		let guard = Dropped(sender);
		drop(background(async move {
			let _guard = guard;
			pending::<()>().await;
		}));
		dropped.recv_timeout(Duration::from_secs(10)).unwrap();
	}
}
