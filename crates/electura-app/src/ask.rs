//! Questions the user answers before something is lost, and leaving the app.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

/// What is being asked right now. There is one question at a time.
#[derive(Default)]
pub struct Asking {
    question: AtomicBool,
    leaving: AtomicBool,
    page: Mutex<Option<Sender<Option<String>>>>,
}

/// Ask a question and wait for the answer: true for OK, false for Cancel. While another question is
/// open the answer is no.
fn ask(window: &WebviewWindow, message: String) -> bool {
    let asking = window.state::<Asking>();
    if asking.question.swap(true, Ordering::SeqCst) {
        return false;
    }
    let yes =
        window.dialog().message(message).title("Electura").kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancel).parent(window).blocking_show();
    asking.question.store(false, Ordering::SeqCst);
    yes
}

/// The page cannot use `window.confirm`: the dialog plugin replaces it by a function that returns a
/// promise, and a promise always counts as yes.
#[tauri::command]
pub async fn confirm(window: WebviewWindow, message: String) -> bool {
    ask(&window, message)
}

/// Close the app, after the page has saved what it can and the user has agreed to lose the rest.
pub fn leave(app: &AppHandle) {
    if app.state::<Asking>().leaving.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    // Not on the main thread: it has to draw the question.
    std::thread::spawn(move || {
        let asking = app.state::<Asking>();
        let (tx, rx) = channel();
        if let Ok(mut page) = asking.page.lock() {
            *page = Some(tx);
        }
        let _ = app.emit("leave", ());
        let question = rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap_or_else(|_| Some("Electura does not respond. Quit anyway? Your last changes may be lost.".to_string()));
        let go = match (question, app.get_webview_window("main")) {
            (Some(question), Some(window)) => ask(&window, question),
            _ => true,
        };
        if go {
            app.exit(0);
        }
        asking.leaving.store(false, Ordering::SeqCst);
    });
}

/// The page's answer to `leave`: what to ask the user, or nothing when all is saved.
#[tauri::command]
pub fn ready_to_leave(asking: State<'_, Asking>, question: Option<String>) {
    if let Some(page) = asking.page.lock().ok().and_then(|mut page| page.take()) {
        let _ = page.send(question);
    }
}

/// The system's own Quit item ends the app at once, without a word to it. Put one in its place that
/// goes through `leave`.
#[cfg(target_os = "macos")]
pub fn quit_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::default(app)?;
    if let Some(first) = menu.items()?.first().and_then(|item| item.as_submenu().cloned()) {
        first.remove_at(first.items()?.len() - 1)?;
        first.append(&MenuItem::with_id(app, "quit", "Quit Electura", true, Some("Cmd+Q"))?)?;
    }
    Ok(menu)
}
