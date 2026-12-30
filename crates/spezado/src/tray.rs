// SPDX-License-Identifier: AGPL-3.0-or-later
//! `spezado tray`: the server on this device with an icon in the menu bar (macOS) or the system tray (Windows,
//! Linux) – to open the web app, pair a device, start at login and quit. The server runs on a thread of its own.

use std::{net::SocketAddr, path::PathBuf, sync::mpsc::channel};

use kernoid_desktop::{Icon, Item, Look, Tray, View};
use kernoid_runtime::error::Result;
use spezado_api::Pairing;
use spezado_service::Workspace;

use crate::{autostart, start};

/// What the server and the menu tell the program.
#[derive(Clone)]
enum Message {
    Ready { address: SocketAddr, pairing: Pairing },
    Failed(String),
    Stopped,
    Open,
    Pair,
    Login,
    Quit,
}

/// What the menu shows.
struct Shown {
    status: String,
    /// Whether the server answers: only then there is something to open.
    serving: bool,
    /// The newest pairing code, once one was asked for.
    code: String,
    login: bool,
}

impl Shown {
    fn view(&self) -> View<Message> {
        View {
            tooltip: "spezado".into(),
            menu: vec![
                Item::note(&self.status),
                Item::separator(),
                Item::new("Open spezado", Message::Open).enabled(self.serving),
                Item::new("Pair a device …", Message::Pair).enabled(self.serving),
                Item::note(&self.code),
                Item::separator(),
                Item::check("Start at login", self.login, Message::Login),
                Item::separator(),
                Item::new("Quit spezado", Message::Quit),
            ],
        }
    }
}

/// Runs the server and the icon until "Quit" is chosen. `again` is the program and the arguments that start this
/// again at login. To be called on the main thread, which macOS wants for the icon.
pub fn run(
    workspace: Workspace,
    listen: SocketAddr,
    pairing: Option<String>,
    again: (PathBuf, Vec<String>),
) -> Result<()> {
    Ok(kernoid_desktop::run(|| serve_with_icon(workspace, listen, pairing, again))?)
}

fn serve_with_icon(workspace: Workspace, listen: SocketAddr, pairing: Option<String>, again: (PathBuf, Vec<String>)) {
    let (program, again) = again;
    let (sender, messages) = channel();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let from_server = sender.clone();
    let server = std::thread::spawn(move || {
        let ready = from_server.clone();
        let result = spezado_api::serve(
            workspace,
            listen,
            &start::host_name(),
            pairing,
            move |serving| {
                let address = serving.link.trim_start_matches("http://").split('/').next().unwrap_or_default();
                let address = address.parse().unwrap_or(listen);
                let _ = ready.send(Message::Ready { address, pairing: serving.pairing.clone() });
            },
            // "Quit" in the menu, Ctrl-C, or the system ending the session.
            || {
                let told = spezado_api::shutdown_signal();
                async move {
                    tokio::select! {
                        _ = stopped => {}
                        () = told => {}
                    }
                }
            },
        );
        let _ = from_server.send(match result {
            Ok(()) => Message::Stopped,
            Err(error) => Message::Failed(error.to_string()),
        });
    });

    let mut shown = Shown {
        status: "spezado – starting …".into(),
        serving: false,
        code: String::new(),
        login: autostart::enabled().unwrap_or(false),
    };
    // Without a place for the icon the server runs all the same.
    let mut tray = icon()
        .and_then(|icon| {
            // On macOS a template, which the menu bar colours itself.
            let look = Look::new("spezado", vec![icon]).template(cfg!(target_os = "macos"));
            Tray::start(look, shown.view(), move |message| {
                let _ = sender.send(message);
            })
        })
        .map_err(|error| eprintln!("spezado tray: {error}"))
        .ok();
    let mut serving: Option<(SocketAddr, Pairing)> = None;
    let mut stop = Some(stop);
    for message in messages {
        match message {
            Message::Ready { address, pairing } => {
                shown.status = format!("spezado at {address}");
                shown.serving = true;
                if !tray.as_ref().is_some_and(Tray::visible) {
                    eprintln!("spezado tray: this desktop shows no icon now; spezado is at http://{address}/");
                }
                serving = Some((address, pairing));
            }
            Message::Failed(error) => {
                eprintln!("spezado tray: {error}");
                shown.status = format!("spezado could not start: {error}");
                shown.serving = false;
                serving = None;
                if tray.is_none() {
                    break;
                }
            }
            Message::Stopped => break,
            Message::Open => {
                if let Some((address, _)) = &serving {
                    browse(&format!("http://{address}/"));
                }
            }
            Message::Pair => {
                if let Some((address, pairing)) = &serving {
                    let new = pairing.new_code();
                    shown.code = format!("Code {new} – valid for 15 minutes");
                    browse(&format!("http://{address}/#pair={new}"));
                }
            }
            Message::Login => {
                let wanted = !shown.login;
                match if wanted { autostart::enable(&program, &again) } else { autostart::disable() } {
                    Ok(()) => shown.login = wanted,
                    Err(error) => eprintln!("spezado tray: {error}"),
                }
            }
            Message::Quit => {
                tray = None;
                match stop.take() {
                    // The server stops gracefully, then says so.
                    Some(stop) if serving.is_some() => {
                        let _ = stop.send(());
                    }
                    _ => break,
                }
            }
        }
        if let Some(tray) = &tray {
            tray.set(shown.view());
        }
    }
    drop((tray, stop));
    let _ = server.join();
}

/// The icon as plain pixels: on macOS the mark in black, a template the menu bar colours itself; elsewhere the small icon
/// in colour. Made from the pictures in brand/png, as brand/README.md says.
fn icon() -> Result<Icon, kernoid_desktop::Error> {
    if cfg!(target_os = "macos") {
        Icon::rgba(36, 36, &include_bytes!("../assets/spezado-mark-black-36.rgba")[..])
    } else {
        Icon::rgba(32, 32, &include_bytes!("../assets/spezado-icon-small-32.rgba")[..])
    }
}

/// Opens an address in the default browser.
fn browse(address: &str) {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(address).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd").args(["/C", "start", "", address]).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open").arg(address).spawn();
    if let Err(error) = result {
        eprintln!("spezado tray: {address}: {error}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_has_its_pixels() {
        assert!(super::icon().is_ok());
    }
}
