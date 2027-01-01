//! The menu bar of a Mac: the menus the page has under its own buttons, and a Quit that asks first.
//! Other systems have no bar of their own; there the buttons in the window are the menus.

use serde::Deserialize;

/// What stands in a menu. The page makes these, see `systemMenus` in `ui/src/shell.js`.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(untagged)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Entry {
    Menu {
        id: Option<String>,
        label: String,
        items: Vec<Entry>,
    },
    Item {
        id: String,
        label: String,
        key: Option<String>,
    },
    Heading {
        heading: String,
    },
    Divider {
        #[serde(rename = "divider")]
        _divider: bool,
    },
}

/// Put the page's menus in the menu bar: the first in the place of File, Help in that of
/// the system's own, the others before Window.
#[tauri::command]
pub fn set_menus(app: tauri::AppHandle, menus: Vec<Entry>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    mac::build(&app, &menus).and_then(|menu| app.set_menu(menu)).map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "macos"))]
    let _ = (app, menus);
    Ok(())
}

#[cfg(target_os = "macos")]
pub mod mac {
    use super::Entry;
    use crate::ask;
    use tauri::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu, HELP_SUBMENU_ID, WINDOW_SUBMENU_ID};
    use tauri::{AppHandle, Emitter, Result, Wry};

    /// Before the name the page has for an entry, so that it cannot be taken for one of our own.
    const PAGE: &str = "page:";

    /// The menu bar until the page is there.
    pub fn first(app: &AppHandle) -> Result<Menu<Wry>> {
        build(app, &[])
    }

    pub fn picked(app: &AppHandle, event: MenuEvent) {
        match event.id().as_ref() {
            "quit" => ask::leave(app),
            id => {
                if let Some(id) = id.strip_prefix(PAGE) {
                    let _ = app.emit("menu", id);
                }
            }
        }
    }

    pub fn build(app: &AppHandle, menus: &[Entry]) -> Result<Menu<Wry>> {
        let menu = Menu::default(app)?;
        // The system's own Quit item ends the app at once, without a word to it.
        if let Some(own) = menu.items()?.first().and_then(|item| item.as_submenu().cloned()) {
            own.remove_at(own.items()?.len() - 1)?;
            own.append(&MenuItem::with_id(app, "quit", "Quit Electura", true, Some("Cmd+Q"))?)?;
        }
        let Some((file, others)) = menus.split_first() else {
            return Ok(menu);
        };
        menu.remove_at(1)?;
        menu.insert(entry(app, file)?.as_ref(), 1)?;
        if let Some(window) = menu.get(WINDOW_SUBMENU_ID).and_then(|item| item.as_submenu().cloned()) {
            // Cmd+W closes a project now, not the only window there is.
            window.remove_at(window.items()?.len() - 1)?;
            window.remove_at(window.items()?.len() - 1)?;
        }
        let before = menu.items()?.iter().position(|item| item.id() == WINDOW_SUBMENU_ID).unwrap_or(1);
        let (help, others): (Vec<&Entry>, Vec<&Entry>) = others.iter().partition(|e| is_help(e));
        for (i, other) in others.iter().enumerate() {
            menu.insert(entry(app, other)?.as_ref(), before + i)?;
        }
        if let Some(help) = help.first() {
            // One Help menu, not two: the system's is empty.
            if let Some(own) = menu.get(HELP_SUBMENU_ID).and_then(|item| item.as_submenu().cloned()) {
                menu.remove(&own)?;
            }
            menu.append(entry(app, help)?.as_ref())?;
        }
        Ok(menu)
    }

    fn is_help(e: &Entry) -> bool {
        matches!(e, Entry::Menu { id: Some(id), .. } if id == "help")
    }

    fn entry(app: &AppHandle, e: &Entry) -> Result<Box<dyn IsMenuItem<Wry>>> {
        Ok(match e {
            Entry::Menu { label, items, .. } => {
                // By this name the system knows it, and puts its search field in it.
                let menu = if is_help(e) { Submenu::with_id(app, HELP_SUBMENU_ID, label, true)? } else { Submenu::new(app, label, true)? };
                for item in items {
                    menu.append(entry(app, item)?.as_ref())?;
                }
                Box::new(menu)
            }
            Entry::Item { id, label, key } => {
                let (id, key) = (format!("{PAGE}{id}"), key.as_deref().map(system_key));
                // An entry without its key is better than no menu.
                Box::new(MenuItem::with_id(app, &id, label, true, key).or_else(|_| MenuItem::with_id(app, &id, label, true, None::<&str>))?)
            }
            Entry::Heading { heading } => Box::new(MenuItem::new(app, heading, false, None::<&str>)?),
            Entry::Divider { .. } => Box::new(PredefinedMenuItem::separator(app)?),
        })
    }

    /// The page writes `Ctrl` for the key that is Cmd here.
    pub fn system_key(key: &str) -> String {
        key.replace("Ctrl+", "Cmd+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menus_of_the_page_are_understood() {
        let text = r#"[{"id":"file","label":"File","items":[{"id":"file/project/Save","label":"Save","key":"Ctrl+S"},{"divider":true},
            {"label":"Import","items":[{"id":"x","label":"KiCad"}]},{"heading":"Board"}]}]"#;
        let menus: Vec<Entry> = serde_json::from_str(text).unwrap();
        let item = |id: &str, label: &str, key: Option<&str>| Entry::Item { id: id.into(), label: label.into(), key: key.map(String::from) };
        let items = vec![
            item("file/project/Save", "Save", Some("Ctrl+S")),
            Entry::Divider { _divider: true },
            Entry::Menu { id: None, label: "Import".into(), items: vec![item("x", "KiCad", None)] },
            Entry::Heading { heading: "Board".into() },
        ];
        assert_eq!(menus, [Entry::Menu { id: Some("file".into()), label: "File".into(), items }]);
        assert!(serde_json::from_str::<Vec<Entry>>(r#"[{"label":"no id"}]"#).is_err());
        #[cfg(target_os = "macos")]
        assert_eq!(mac::system_key("Ctrl+Shift+S"), "Cmd+Shift+S");
    }
}
