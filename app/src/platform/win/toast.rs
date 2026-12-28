//! Notices of Windows, with buttons. Windows wants to know who is talking: a program without a package is
//! told apart by a name that its installer leaves in the registry. Each button opens a link of ours, like
//! "deskbuddy:update", and Windows starts the program with it, which passes it on to the one that is running.

use crate::event::Notice;
use windows::core::{w, Error, Result, HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_READ};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager,
};

/// Its name for Windows. The installer gives the same one to its shortcut.
const OWN_NAME: PCWSTR = w!("ItsDevMacB.DeskBuddy");
/// What the installer writes for the notices to have a name and a picture, and for the links to open.
const KEYS: [PCWSTR; 2] = [
    w!(r"Software\Classes\AppUserModelId\ItsDevMacB.DeskBuddy"),
    w!(r"Software\Classes\deskbuddy\shell\open\command"),
];
/// A new notice takes the place of the one before with the same tag, and all of them have this one.
const TAG: PCWSTR = w!("notice");
/// How the links that it understands start: see app/orders.rs.
const LINK: &str = "deskbuddy:";
/// What a click outside of the buttons asks for.
const BODY_ORDER: &str = "open";

/// Tells Windows who it is, before there is any window.
pub fn introduce() {
    // SAFETY: the text is a constant.
    if let Err(error) = unsafe { SetCurrentProcessExplicitAppUserModelID(OWN_NAME) } {
        crate::log(&format!("Windows does not take its name: {error}"));
    }
}

/// Whether it has been installed, and so Windows knows it and its links.
pub fn is_known() -> bool {
    KEYS.into_iter().all(is_in_registry)
}

fn is_in_registry(key: PCWSTR) -> bool {
    let mut found = Default::default();
    // SAFETY: the text is a constant, and the key is closed if it has been opened.
    unsafe {
        let is_there = RegOpenKeyExW(HKEY_CURRENT_USER, key, None, KEY_READ, &mut found).is_ok();
        if is_there {
            let _ = RegCloseKey(found);
        }
        is_there
    }
}

/// Fails, among other things, if you have turned its notices off.
pub fn show(notice: &Notice) -> Result<()> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(written(notice)))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    // SAFETY: both texts are constants.
    let (tag, name) = unsafe { (TAG.to_hstring(), OWN_NAME.to_hstring()) };
    toast.SetTag(&tag)?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&name)?;
    // Until the first one, Windows may not have an answer, which is not a no.
    if notifier.Setting().is_ok_and(|it| it != NotificationSetting::Enabled) {
        return Err(Error::from(E_ACCESSDENIED));
    }
    notifier.Show(&toast)
}

/// The notice as Windows wants it.
fn written(notice: &Notice) -> String {
    let button = |(order, label): &(&str, String)| {
        let label = escaped(label);
        format!(
            r#"<action content="{label}" activationType="protocol" arguments="{LINK}{order}"/>"#
        )
    };
    let buttons: String = notice.offers.iter().map(button).collect();
    let (title, body) = (escaped(&notice.title), escaped(&notice.body));
    [
        &format!(r#"<toast activationType="protocol" launch="{LINK}{BODY_ORDER}">"#),
        r#"<visual><binding template="ToastGeneric">"#,
        &format!("<text>{title}</text><text>{body}</text>"),
        "</binding></visual>",
        &format!("<actions>{buttons}</actions></toast>"),
    ]
    .concat()
}

/// A text that cannot be taken for anything else in XML, which does not admit control characters at all.
fn escaped(text: &str) -> String {
    let mut all = String::with_capacity(text.len());
    for letter in text.chars().filter(|it| !it.is_control() || *it == '\n') {
        match letter {
            '&' => all.push_str("&amp;"),
            '<' => all.push_str("&lt;"),
            '>' => all.push_str("&gt;"),
            '"' => all.push_str("&quot;"),
            _ => all.push(letter),
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(title: &str, body: &str, offers: &[(&'static str, &str)]) -> Notice {
        let offers = offers.iter().map(|(order, label)| (*order, label.to_string())).collect();
        Notice { title: title.into(), body: body.into(), offers }
    }

    #[test]
    fn every_button_and_the_body_open_a_link() {
        let xml = written(&notice("Hi", "There", &[("update", "Now"), ("later", "Later")]));
        assert!(xml.starts_with(r#"<toast activationType="protocol" launch="deskbuddy:open">"#));
        for (label, order) in [("Now", "update"), ("Later", "later")] {
            assert!(xml.contains(&format!(
                r#"<action content="{label}" activationType="protocol" arguments="deskbuddy:{order}"/>"#
            )));
        }
    }

    #[test]
    fn no_text_can_be_taken_for_xml() {
        let xml = written(&notice("¿Más <rápido>?", "\"A\" & B\n\u{1b}C", &[("show", "\"/><x")]));
        assert!(xml.contains("<text>¿Más &lt;rápido&gt;?</text>"));
        assert!(xml.contains("<text>&quot;A&quot; &amp; B\nC</text>"));
        assert!(xml.contains(r#"content="&quot;/&gt;&lt;x""#));
    }
}
