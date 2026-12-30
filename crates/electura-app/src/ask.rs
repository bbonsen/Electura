//! Questions the user answers before something is lost.

use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

/// Ask a question and wait for the answer: true for OK, false for Cancel. The page cannot use
/// `window.confirm` for this: the dialog plugin replaces it by a function that returns a promise,
/// and a promise always counts as yes.
#[tauri::command]
pub async fn confirm(window: tauri::WebviewWindow, message: String) -> bool {
    window.dialog().message(message).title("Electura").kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancel).parent(&window).blocking_show()
}
