# wx-tasks

Runs async tasks on the UI thread of a [wxDragon](https://github.com/AllenDang/wxDragon) app, ties them to windows, and gives them background threads to wait on.

```rust
use wx_tasks::{background_blocking, spawn_for};

spawn_for(&dialog, async move {
	let accounts = background_blocking(move || client.followers(&id)).await;
	list.show(&accounts);
});
```

- `spawn_for` runs a future on the UI thread and cancels it when a window is destroyed, so the future never touches a widget that's gone. `spawn_local` does the same without a window, and returns a `Task` that cancels the future when you drop it.
- `background_blocking` runs a closure on a background thread, for calls that would block the UI.
- `Queue` runs closures on one background thread, in order.
- `background` runs a future on a shared Tokio runtime, for async clients such as `reqwest`.
- `sleep` waits without holding up the UI thread.
- `post_to_ui` runs a closure on the UI thread from any thread, without async.

To try them, run `cargo run --example tasks`.

## Features

| Feature | Adds | Dependencies |
| --- | --- | --- |
| `async` (default) | Everything but `post_to_ui` and `background` | `async-task`, `futures-timer` |
| `tokio` | `background` | `tokio` |

If you only need `post_to_ui`, turn off the default features:

```toml
wx-tasks = { version = "0.1", default-features = false }
```

## Running code on the UI thread

`wxdragon::call_after` only queues a closure, and an idle event loop doesn't run the queue until the next event, such as the mouse moving. `post_to_ui` also wakes the loop, so a worker thread's result shows up at once.

Closures run one at a time, in the order you post them. If one panics or opens a modal dialog, the ones behind it still run. With `call_after` alone, up to nine others are lost to the panic, or wait until the dialog closes.

## Tasks and event loops

Each time a task runs, it runs from a `post_to_ui` callback of its own. It never runs inside the code that spawned or woke it, which might still be borrowing what the task uses.

A modal dialog has an event loop of its own, which also runs tasks. Don't hold a `RefCell` borrow across an await, or while a dialog is open.

Tasks run while wxWidgets handles idle events. On Windows, they pause while a menu is open or the user drags a window.

## Work that must run in order

Each `background_blocking` call has a thread of its own, so two calls made one after the other can finish in either order. Use a `Queue` for calls whose order matters, such as a favorite and the unfavorite after it:

```rust
let queue = Queue::new();
let favorited = queue.run(move || client.favorite(&id));
let unfavorited = queue.run(move || client.unfavorite(&id));
spawn_for(&frame, async move {
	show(favorited.await);
	show(unfavorited.await);
});
```

- `run` returns a future for the job's output. `push` queues work that nobody waits for.
- Clones of a queue share its thread, which ends once every clone is dropped and the queued jobs are done.

## Cancellation and panics

- Dropping a `background` future stops the work at its next await. Closures can't be stopped part way, so they finish, and their output is dropped.
- Work that panics passes the panic to the task awaiting it. In a queue, the jobs behind it still run.
- Work that's still running when the app exits is cut off. If a job must finish, such as saving a file, wait for it before you close the last window.

## License

MIT
