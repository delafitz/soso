//! soso — a minimal GTK4 greeter for greetd on Wayland.
//!
//! The UI is deliberately tiny: a full-screen background image with a centered
//! login card (username, password, button). All styling lives in `style.css`
//! so the look can be changed without touching Rust.

mod blur;
mod config;
mod greetd;
mod state;
mod sysinfo;

use std::path::PathBuf;

use gtk::gdk::Display;
use gtk::prelude::*;
use gtk::{
    glib, Align, Application, ApplicationWindow, Box as GtkBox, ContentFit, CssProvider, Entry,
    InputPurpose, Label, Orientation, Overlay, Picture,
};

use blur::BlurBox;
use config::Config;
use greetd::Greetd;
use state::State;

const APP_ID: &str = "dev.soso.greeter";
/// Built-in stylesheet, always loaded first; an external `--style` file (or the
/// configured one) is layered on top so users can override it.
const DEFAULT_CSS: &str = include_str!("../style.css");
/// How many recent lines the in-card log keeps before dropping the oldest.
const LOG_MAX_LINES: usize = 6;

/// A message from the background greetd worker to the GTK main thread. The
/// worker drives the (blocking) login conversation off the UI thread and streams
/// these back so the card can stay responsive and show progress.
enum SessionEvent {
    /// A progress or PAM info line to append to the log.
    Log(String),
    /// The attempt failed; show the reason and re-enable the inputs.
    Error(String),
    /// greetd accepted the session; the greeter is about to be replaced.
    Started,
}

/// Command-line options. A greeter only needs to know where its config and
/// (optionally) an override stylesheet live.
struct Args {
    config: PathBuf,
    style: Option<PathBuf>,
    print_info: bool,
}

fn parse_args() -> Args {
    let mut config = PathBuf::from(config::DEFAULT_CONFIG_PATH);
    let mut style = None;
    let mut print_info = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                if let Some(p) = args.next() {
                    config = PathBuf::from(p);
                }
            }
            "--style" => style = args.next().map(PathBuf::from),
            // Dump the system-info readout and exit; handy for debugging.
            "--print-info" => print_info = true,
            other => eprintln!("soso: ignoring unknown argument '{other}'"),
        }
    }
    Args {
        config,
        style,
        print_info,
    }
}

/// Print the system-info readout (the right-hand panel's contents) to stdout.
fn print_info() {
    for line in [
        sysinfo::os_version(),
        sysinfo::cpu_model(),
        sysinfo::memory_total(),
        sysinfo::storage(),
        sysinfo::battery(),
        sysinfo::time_now(),
    ] {
        println!("{line}");
    }
}

fn main() -> glib::ExitCode {
    let args = parse_args();
    if args.print_info {
        print_info();
        return glib::ExitCode::SUCCESS;
    }
    let config = Config::load(&args.config);

    // Drop the harmless xdg-desktop-portal warnings GTK emits with no portal
    // present (the greeter's normal environment). Must run before GTK starts.
    filter_portal_warnings();

    // NON_UNIQUE: greeters run without a session bus, so we must not try to
    // become the single owner of the app id over D-Bus.
    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    // Resolve the override stylesheet: an explicit --style wins; otherwise use
    // the well-known /etc path if it exists. Either way it layers on top of the
    // baked-in baseline, so editing it restyles soso without a recompile.
    let style = args.style.or_else(|| {
        let path = PathBuf::from(config::DEFAULT_STYLE_PATH);
        path.exists().then_some(path)
    });
    app.connect_startup(move |_| load_css(style.as_deref()));
    app.connect_activate(move |app| build_ui(app, &config));
    app.run_with_args::<glib::GString>(&[])
}

/// GTK reaches for xdg-desktop-portal (Settings/Inhibit/Registry) over D-Bus on
/// startup. The greeter runs under cage/greetd with no portal and no session
/// bus, so each launch prints a few `Gdk-WARNING **: ... portal ...` lines.
/// They're harmless, so install a GLib log writer that drops exactly those and
/// forwards everything else to the default writer untouched.
fn filter_portal_warnings() {
    glib::log_set_writer_func(|level, fields| {
        let field = |key| {
            fields
                .iter()
                .find(|f| f.key() == key)
                .and_then(|f| f.value_str())
        };
        let is_gdk_portal = field("GLIB_DOMAIN") == Some("Gdk")
            && field("MESSAGE").is_some_and(|m| m.contains("portal"));
        if is_gdk_portal {
            glib::LogWriterOutput::Handled
        } else {
            glib::log_writer_default(level, fields)
        }
    });
}

/// Load the built-in CSS, then layer an optional override file on top.
fn load_css(style: Option<&std::path::Path>) {
    let display = match Display::default() {
        Some(d) => d,
        None => return,
    };

    let base = CssProvider::new();
    base.load_from_data(DEFAULT_CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &base,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    if let Some(path) = style {
        let user = CssProvider::new();
        user.load_from_path(path);
        gtk::style_context_add_provider_for_display(
            &display,
            &user,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

fn build_ui(app: &Application, config: &Config) {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("soso")
        .decorated(false)
        .build();

    // Background image, scaled to cover the whole screen.
    let background = Picture::for_filename(&config.background);
    background.set_content_fit(ContentFit::Cover);
    background.set_can_shrink(true);

    // Last successful login, used for the subtitle and the username prefill.
    let state = State::load(&config.state_file);

    // The login card: hostname title, "last login" subtitle, then the fields.
    // Header line: hostname on the left (aligned with the fields), last-login
    // pinned to the right edge.
    let title = Label::builder()
        .label(sysinfo::hostname())
        .halign(Align::Start)
        .valign(Align::Baseline)
        .css_classes(["title"])
        .build();

    let subtitle = Label::builder()
        .hexpand(true)
        .xalign(1.0)
        .valign(Align::Baseline)
        .css_classes(["subtitle"])
        .build();
    if state.last_login.is_empty() {
        subtitle.set_label("No prior login");
    } else {
        subtitle.set_label(&format!("Last login: {}", state.last_login));
    }

    let header = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .css_classes(["header"])
        .build();
    header.append(&title);
    header.append(&subtitle);

    // Prefer an explicit configured user, otherwise reuse whoever logged in last.
    let prefill = if config.default_user.is_empty() {
        state.last_user.clone()
    } else {
        config.default_user.clone()
    };

    let username = Entry::builder()
        .text(&prefill)
        .css_classes(["field-input"])
        .build();

    // No button: pressing Enter in the password field submits the login.
    let password = Entry::builder()
        .visibility(false)
        .input_purpose(InputPurpose::Password)
        .css_classes(["field-input"])
        .build();

    // Each field is a bordered group with a small label above the input.
    let username_field = labeled_field("username", &username);
    let password_field = labeled_field("password", &password);

    // Streaming log: validation errors, then auth/session progress and any PAM
    // messages, newest at the bottom. Driven by the background worker below. It
    // sits in its own transparent panel below the card (added to the overlay).
    let log = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(2)
        .halign(Align::Start)
        .css_classes(["log"])
        .build();

    // The two inputs grouped together with generous spacing so they don't crowd
    // each other.
    let form = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(20)
        .build();
    form.append(&username_field);
    form.append(&password_field);

    let card = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(24)
        .halign(Align::Center)
        .valign(Align::Center)
        .css_classes(["card"])
        .build();
    // The card has a fixed height (a third of the screen) but its content is
    // shorter; expanding spacers above and below center the header+form block
    // vertically instead of letting it cling to the top.
    let top_spacer = GtkBox::builder().vexpand(true).build();
    let bottom_spacer = GtkBox::builder().vexpand(true).build();
    card.append(&top_spacer);
    card.append(&header);
    card.append(&form);
    card.append(&bottom_spacer);

    // Fixed card size: 40% of the screen width, a third of its height. Set in
    // Rust because GTK CSS has no screen-relative units.
    if let Some((w, h)) = monitor_size() {
        card.set_size_request(w * 2 / 5, h / 3);
    }

    // Optionally blur the wallpaper behind the card for a frosted look.
    let backdrop: gtk::Widget = if config.background_blur > 0.0 {
        BlurBox::new(&background, config.background_blur).upcast()
    } else {
        background.upcast()
    };

    // Transparent system-info panel: a plain list of values, no labels.
    let info = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(3)
        .css_classes(["info-panel"])
        .build();
    info_value(&info, &sysinfo::os_version());
    info_value(&info, &sysinfo::cpu_model());
    info_value(&info, &sysinfo::memory_total());
    info_value(&info, &sysinfo::storage());
    let battery_value = info_value(&info, &sysinfo::battery());

    // Clock lives at the top-center of the window, not in the side panel.
    let clock = Label::builder()
        .label(sysinfo::time_now())
        .halign(Align::Center)
        .valign(Align::Start)
        .css_classes(["clock"])
        .build();
    clock.set_margin_top(24);

    // Keep the clock ticking and the battery reading fresh.
    glib::timeout_add_seconds_local(1, {
        let clock = clock.clone();
        move || {
            clock.set_label(&sysinfo::time_now());
            battery_value.set_label(&sysinfo::battery());
            glib::ControlFlow::Continue
        }
    });

    let overlay = Overlay::new();
    overlay.set_child(Some(&backdrop));

    // Login card stays centered in the window.
    overlay.add_overlay(&card);

    // Streaming log flows in a transparent panel just below the card, its left
    // edge aligned with the card. Like the info panel, monitor metrics place it
    // (under cage the window fills the monitor).
    log.set_halign(Align::Start);
    log.set_valign(Align::Start);
    if let Some((mw, mh)) = monitor_size() {
        let card_w = mw * 2 / 5;
        let card_h = mh / 3;
        log.set_margin_start((mw - card_w) / 2);
        log.set_margin_top((mh + card_h) / 2 + 16);
    }
    overlay.add_overlay(&log);

    // Info panel flows to the right of the card, aligned with its top edge.
    // Under cage the window fills the monitor, so monitor metrics place it.
    info.set_halign(Align::Start);
    info.set_valign(Align::Start);
    if let Some((mw, mh)) = monitor_size() {
        let card_w = mw * 2 / 5;
        let card_h = mh / 3;
        info.set_margin_start((mw + card_w) / 2 + 20);
        info.set_margin_top((mh - card_h) / 2);
    }
    overlay.add_overlay(&info);
    overlay.add_overlay(&clock);
    window.set_child(Some(&overlay));

    let session_command = config.session_command.clone();
    let state_file = config.state_file.clone();

    // Channel from the background greetd worker back to this (GTK main) thread.
    let (tx, rx) = async_channel::unbounded::<SessionEvent>();

    // Drain worker events on the main loop and reflect them in the log.
    glib::spawn_future_local({
        let log = log.clone();
        let username = username.clone();
        let password = password.clone();
        async move {
            while let Ok(event) = rx.recv().await {
                match event {
                    SessionEvent::Log(msg) => log_line(&log, &msg, false),
                    SessionEvent::Error(msg) => {
                        log_line(&log, &msg, true);
                        // Let the user try again.
                        username.set_sensitive(true);
                        password.set_sensitive(true);
                        password.set_text("");
                        password.grab_focus();
                    }
                    // greetd is tearing the greeter down; nothing left to do.
                    SessionEvent::Started => log_line(&log, "Session started.", false),
                }
            }
        }
    });

    // Enter in the username field just advances to the password field.
    username.connect_activate({
        let password = password.clone();
        move |_| {
            password.grab_focus();
        }
    });

    // Enter in the password field kicks off the login on a worker thread so the
    // UI stays live while PAM/greetd (which can take a second) does its work.
    password.connect_activate({
        let username = username.clone();
        let password = password.clone();
        let log = log.clone();
        let tx = tx.clone();
        move |_| {
            let user = username.text().trim().to_string();
            log_clear(&log);
            if user.is_empty() {
                log_line(&log, "Enter a username", true);
                username.grab_focus();
                return;
            }
            let pass = password.text().to_string();

            // Lock the inputs until the worker reports back (error re-enables).
            username.set_sensitive(false);
            password.set_sensitive(false);

            let tx = tx.clone();
            let session_command = session_command.clone();
            let state_file = state_file.clone();
            std::thread::spawn(move || {
                let send = |event| {
                    let _ = tx.send_blocking(event);
                };
                send(SessionEvent::Log("Connecting to greetd…".into()));
                let mut greetd = match Greetd::connect() {
                    Ok(g) => g,
                    Err(e) => return send(SessionEvent::Error(e)),
                };

                send(SessionEvent::Log("Authenticating…".into()));
                let auth = greetd.authenticate(&user, &pass, |msg| {
                    let _ = tx.send_blocking(SessionEvent::Log(msg.to_string()));
                });
                if let Err(e) = auth {
                    return send(SessionEvent::Error(e));
                }
                send(SessionEvent::Log("Authenticated.".into()));

                // Record this login before greetd starts the session (and likely
                // kills us), so the next start can show it.
                State::save(&state_file, &user, &state::now_display());

                send(SessionEvent::Log("Starting session…".into()));
                match greetd.start(&session_command) {
                    Ok(()) => send(SessionEvent::Started),
                    Err(e) => send(SessionEvent::Error(e)),
                }
            });
        }
    });

    // Fullscreen for real use; SOSO_WINDOWED gives a normal window for testing
    // the UI inside an existing desktop without taking over the screen.
    if std::env::var_os("SOSO_WINDOWED").is_some() {
        window.set_default_size(960, 600);
    } else {
        window.fullscreen();
    }
    window.present();
    // Focus the right field depending on whether a username is pre-filled.
    if prefill.is_empty() {
        username.grab_focus();
    } else {
        password.grab_focus();
        // Presenting the window briefly focuses the username entry first, which
        // select-alls its prefilled text; GtkText keeps drawing that selection
        // even after focus moves away. Collapse it so only the password reads as
        // active. (-1 = end of text, so both bounds land past the last char.)
        username.select_region(-1, -1);
    }
}

/// Append a line to the in-card log, styled as info or error, and trim the box
/// back to the most recent [`LOG_MAX_LINES`] so the card can't grow unbounded.
fn log_line(log: &GtkBox, text: &str, error: bool) {
    let line = Label::builder()
        .label(text)
        .halign(Align::Start)
        .xalign(0.0)
        .wrap(true)
        .build();
    line.add_css_class("log-line");
    if error {
        line.add_css_class("log-error");
    }
    log.append(&line);

    let mut count = 0;
    let mut child = log.first_child();
    while let Some(c) = child {
        count += 1;
        child = c.next_sibling();
    }
    while count > LOG_MAX_LINES {
        match log.first_child() {
            Some(first) => {
                log.remove(&first);
                count -= 1;
            }
            None => break,
        }
    }
}

/// Drop every line from the log (used when a fresh attempt begins).
fn log_clear(log: &GtkBox) {
    while let Some(child) = log.first_child() {
        log.remove(&child);
    }
}

/// Build a bordered field group: a small, upper-left label above the input.
fn labeled_field(label: &str, entry: &Entry) -> GtkBox {
    let caption = Label::builder()
        .label(label)
        .halign(Align::End)
        .css_classes(["field-label"])
        .build();
    let group = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .css_classes(["field"])
        .build();
    group.append(&caption);
    group.append(entry);
    group
}

/// Append a value line to the info panel and return its label so the caller can
/// keep updating it (used for the live clock and battery).
fn info_value(panel: &GtkBox, value: &str) -> Label {
    let label = Label::builder()
        .label(value)
        .halign(Align::Start)
        .xalign(0.0)
        .css_classes(["info-value"])
        .build();
    panel.append(&label);
    label
}

/// Logical size of the first monitor, used to size the card relative to the
/// screen. Returns `None` before any monitor is known (the card then keeps its
/// content-driven size).
fn monitor_size() -> Option<(i32, i32)> {
    let monitor = Display::default()?
        .monitors()
        .item(0)?
        .downcast::<gtk::gdk::Monitor>()
        .ok()?;
    let geo = monitor.geometry();
    Some((geo.width(), geo.height()))
}
