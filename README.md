# soso

A minimal Rust + GTK4 greeter for [greetd](https://sr.ht/~kennylevinsen/greetd/)
on Wayland. One full-screen background image, a centered login card, and GTK CSS
for styling — nothing more.

## Building

```sh
cargo build --release
# binary at target/release/soso
```

Requires Rust, GTK 4, and greetd. soso draws inside a single full-screen window,
so it relies on a nested compositor such as [cage](https://github.com/cage-kiosk/cage)
to host it (the same model regreet/gtkgreet use); no layer-shell needed.

## Configuration

soso reads `/etc/greetd/soso.toml` by default (override with `--config PATH`).
See [`soso.toml`](./soso.toml):

| Key               | Meaning                                                          |
| ----------------- | ---------------------------------------------------------------- |
| `background`      | Path to the background image (scaled to cover).                  |
| `background_blur` | Gaussian blur radius (px) applied to the background; 0 = off.     |
| `session_command` | argv launched as the session after a successful login.           |
| `default_user`    | Username pre-filled (empty = reuse the last login's user).       |
| `state_file`      | Where the last login (user + time) is recorded.                  |

The card shows the machine **hostname** as its title and a **Last login** line
beneath it. Because the greeter user typically can't read the system login logs
(wtmp/lastlog), soso records its own last-login state in `state_file` on each
successful login — so the "Last login" line and username prefill appear from the
second login onward. The directory must be writable by the greeter user:

```sh
sudo install -d -o greeter -g greeter /var/cache/soso
```

Missing or invalid config falls back to built-in defaults — the greeter always
starts.

## Styling

All visuals live in [`style.css`](./style.css) (GTK CSS), compiled into the
binary as a baseline. To restyle without recompiling, drop a stylesheet at
`/etc/greetd/soso.css` — it's auto-loaded when present and layered on top of the
baseline, so it only needs to override what you want to change. A `--style PATH`
argument overrides that default location.

Override hooks: `window`, `.card`, `.title`, `.subtitle`, `.field` (the bordered
group), `.field-label` (the small caption), `.field-input` (the text entry),
`.log` (the progress/error log) with `.log-line` / `.log-error` per line,
`.info-panel` and `.info-value` (the system-info readout).

## System info panel

To the right of the login card, soso lists read-only system facts (hostname, OS
+ kernel, CPU, total memory, root-filesystem usage, battery, and a live clock).
Everything comes from `/proc`, `/sys`, `/etc/os-release`, and `statvfs`, all
readable by the unprivileged greeter user. Run `soso --print-info` to dump the
same readout to the terminal without launching the UI.

## Installing as the greetd greeter

```sh
sudo install -Dm755 target/release/soso /usr/local/bin/soso
sudo install -Dm644 soso.toml /etc/greetd/soso.toml
# optional: a stylesheet to tweak the look without recompiling
sudo install -Dm644 style.css /etc/greetd/soso.css
```

Then point greetd at it in `/etc/greetd/config.toml`:

```toml
[default_session]
command = "cage -s -- soso --config /etc/greetd/soso.toml"
user = "greeter"
```

The `greeter` user needs read access to the binary, the config, and the
background image.

## Development

Run the UI inside your existing desktop (normal window, no screen takeover, no
greetd connection needed):

```sh
SOSO_WINDOWED=1 cargo run -- --config ./soso.toml
```

Pressing Enter in the password field will report, in the card's log line, that
`GREETD_SOCK` is unset — that's expected outside a real greetd session.

## Status / limitations

- The greetd conversation (connect → authenticate → start) runs on a worker
  thread, so the card stays responsive while PAM works. Progress and any PAM
  info/error messages stream into a small log at the bottom of the card. Note
  that once greetd starts the session it replaces the greeter, so the log covers
  the auth phase only — not the incoming compositor's own startup.
- Single hard-coded session command — no session picker yet.
- Standard password (PAM `Secret`) flow only; multi-prompt / OTP auth isn't
  handled.
