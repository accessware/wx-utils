# wx-utils

Crates for building accessible desktop apps with [wxDragon](https://github.com/AllenDang/wxDragon). Each one works without the others and has its own version.

| Crate | Use it for |
| --- | --- |
| [`wx-utils`](crates/wx-utils) | Translated dialogs, forms, progress windows, a tray icon, and saved window positions |
| [`wx-tasks`](crates/wx-tasks) | Running code on the UI thread, and async tasks that wait on background work |
| [`wx-keymap`](crates/wx-keymap) | A dialog that lets the user change the app's keyboard shortcuts |

`wx-utils` and `wx-keymap` depend on `wx-tasks` for its `post_to_ui` function, and `wx-keymap` builds its dialogs with `wx-utils`. Only the `tokio` feature of `wx-tasks` depends on Tokio.

Shortcuts that work system-wide are in [patchboard](https://github.com/accessware/patchboard), which works with any GUI toolkit.

The [changelog](CHANGELOG.md) lists what changed in each release, and has a guide to moving from wx-utils 0.5 to 0.6.

## Development

The first build compiles wxWidgets, which takes several minutes. To check code without it, set `DOCS_RS=1` and use a separate target directory:

```sh
DOCS_RS=1 cargo check --workspace --all-features --target-dir target/check
```

The tests open windows, so on Linux without a desktop, run them with `xvfb-run -a cargo test --workspace --all-features`.

## License

MIT
