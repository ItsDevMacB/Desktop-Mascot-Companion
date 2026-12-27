//! Whether Claude is answering in its chat, in a browser or in its own program. It asks Windows, as screen
//! readers do, for one thing only: the button that stops the answer, or the line that tells them that there is
//! one on its way. It never reads what you talk about, and keeps nothing of the titles of your windows.
//!
//! What to ask, and that the button blinks, are known from Islandy, by lijnati (MIT licence).

use super::others::{process_of, program_of, windows_in_sight, Window};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// How often it looks while there is an answer on its way, and while there is not.
const NAP_ANSWERING: Duration = Duration::from_millis(1200);
const NAP: Duration = Duration::from_secs(2);
/// For how long a chat that is no longer in front is still asked, in case it has just been told something.
const LINGER: Duration = Duration::from_secs(10);
/// How long a window gets to answer, in milliseconds.
const PATIENCE: u32 = 1500;

#[derive(Default)]
pub struct Chat {
    /// Of the thread that is looking, if there is one: it leaves as soon as this is off.
    is_on: Option<Arc<AtomicBool>>,
}

impl Chat {
    /// Whether there is a way to know here.
    pub const CAN_SEE: bool = true;

    /// Starts or stops looking. `tell` is called, from a thread of its own, when Claude starts or finishes an
    /// answer, and with nothing once there is no chat in sight.
    pub fn listen(&mut self, wants: bool, tell: impl Fn(Option<bool>) + Send + 'static) {
        if wants == self.is_on.is_some() {
            return;
        }
        if let Some(is_on) = self.is_on.take() {
            is_on.store(false, Ordering::Relaxed);
            return;
        }
        let is_on = Arc::new(AtomicBool::new(true));
        self.is_on = Some(is_on.clone());
        let follow = move || follow(&is_on, &tell);
        if let Err(error) =
            std::thread::Builder::new().name("chat".into()).stack_size(256 * 1024).spawn(follow)
        {
            crate::log(&format!("cannot look at the chat: {error}"));
        }
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        self.listen(false, |_| {});
    }
}

fn follow(is_on: &AtomicBool, tell: &dyn Fn(Option<bool>)) {
    // SAFETY: COM is started and stopped on the same thread, and nothing made with it outlives `look`.
    let has_com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    if let Err(error) = look(is_on, tell) {
        crate::log(&format!("cannot look at the chat: {error}"));
    }
    if has_com {
        // SAFETY: it undoes what was done above, on the same thread.
        unsafe { CoUninitialize() };
    }
}

/// Looks until it is told to stop.
fn look(is_on: &AtomicBool, tell: &dyn Fn(Option<bool>)) -> Result<()> {
    let question = Question::new()?;
    let mut watch = Watch::default();
    let mut told = None;
    while is_on.load(Ordering::Relaxed) {
        let chats: Vec<_> =
            windows_in_sight().iter().filter(|it| is_chat(it)).map(|it| it.handle).collect();
        // SAFETY: it only gives a handle, or none.
        let front = unsafe { GetForegroundWindow() };
        watch.see(&chats, front, Instant::now());
        for chat in watch.worth_asking(Instant::now()) {
            watch.hear(chat, question.ask(chat));
        }
        let news = watch.news();
        // Asking takes a while, and by now it may have been told to stop.
        if news != told && is_on.load(Ordering::Relaxed) {
            tell(news);
            told = news;
        }
        std::thread::sleep(if news == Some(true) { NAP_ANSWERING } else { NAP });
    }
    Ok(())
}

// ── Which windows are the chat ───────────────────────────────────────────────

/// Chrome, Edge and the rest of its family, and also programs made with it, as that of Claude.
const CHROMIUM: &str = "Chrome_WidgetWin_1";
const FIREFOX: &str = "MozillaWindowClass";
/// What the browsers call themselves at the end of their titles, among other words.
const BROWSERS: &[&str] = &[
    EDGE,
    "Google Chrome",
    "Chromium",
    "Firefox",
    "Brave",
    "Opera",
    "Vivaldi",
    "Zen Browser",
    "LibreWolf",
    "Waterfox",
];
const EDGE: &str = "Microsoft Edge";
/// "And", in "Claude and 2 more pages", as Edge says it.
const ANDS: &[&str] = &["and ", "y ", "e ", "et ", "und ", "dan ", "および", "외", "및", "और "];
/// Between a page and its site, between it and the browser…
const DASHES: [&str; 3] = [" - ", " – ", " — "];

fn is_chat(window: &Window) -> bool {
    match window.class.as_str() {
        FIREFOX => is_chat_title(&window.title),
        CHROMIUM => {
            is_chat_title(&window.title)
                || program_of(process_of(window.handle)).is_some_and(|it| is_own_program(&it))
        }
        _ => false,
    }
}

/// Whether a title is the one of claude.ai: "Claude", or something that ends like " - Claude", before
/// whatever the browser adds.
fn is_chat_title(title: &str) -> bool {
    // Edge has a space of no width in its own name.
    let title: String = title.chars().filter(|it| !matches!(it, '\u{200b}'..='\u{200f}')).collect();
    let title = DASHES.iter().fold(title, |it, dash| it.replace(dash, "\n"));
    let parts: Vec<&str> = title.split('\n').collect();
    let is_claude = |place: Option<usize>| place.is_some_and(|it| parts[it] == "Claude");
    // Installed as a program, or in a browser that does not sign.
    if is_claude(parts.len().checked_sub(1)) {
        return true;
    }
    let is_browser = |part: &&str| BROWSERS.iter().any(|it| part.contains(it));
    let Some(browser) = parts.iter().rposition(|it| is_browser(&it)) else { return false };
    // After it there may be a profile, and nothing else.
    if parts.len() - browser > 2 {
        return false;
    }
    let page = browser.checked_sub(1);
    if !parts[browser].contains(EDGE) {
        return is_claude(page);
    }
    // Edge puts the profile before its name, as one more part or, in some languages, in the same one.
    let has_room = parts[browser] == EDGE;
    let pages = [page, browser.checked_sub(2).filter(|_| has_room)];
    pages.into_iter().any(|it| is_claude(it) || it.is_some_and(|it| is_with_others(parts[it])))
}

/// Whether it is "Claude and 2 more pages", which is how Edge calls a window with several tabs.
fn is_with_others(part: &str) -> bool {
    part.strip_prefix("Claude ").is_some_and(|rest| {
        ANDS.iter().any(|it| rest.starts_with(it)) && rest.contains(|it: char| it.is_ascii_digit())
    })
}

/// Whether that is the desktop program of Claude, by where it is installed. Claude Code is also called
/// "claude.exe", and that of the desktop one keeps a copy of it.
fn is_own_program(path: &Path) -> bool {
    let path = path.to_string_lossy().to_lowercase();
    let parts: Vec<&str> = path.split('\\').collect();
    let from_store =
        parts.windows(2).any(|it| it[0] == "windowsapps" && it[1].starts_with("claude_"));
    parts.last() == Some(&"claude.exe")
        && (from_store || parts.contains(&"anthropicclaude"))
        && !parts.contains(&"claude-code")
}

// ── What it remembers of them ────────────────────────────────────────────────

/// An answer is over once this much has built up without a sign of it: two plain noes in a row, as the button
/// blinks between one step and the next, or a window that has not replied for much longer.
const DOUBT_IS_OVER: u8 = 8;
const DOUBT_NO: u8 = 4;
const DOUBT_SILENCE: u8 = 1;

struct Seen {
    window: HWND,
    front_at: Option<Instant>,
    is_answering: bool,
    doubt: u8,
}

/// The chats in sight.
#[derive(Default)]
struct Watch(Vec<Seen>);

impl Watch {
    /// These are the ones there are now, and the one in front of everything.
    fn see(&mut self, chats: &[HWND], front: HWND, now: Instant) {
        self.0.retain(|it| chats.contains(&it.window));
        for &window in chats {
            if !self.0.iter().any(|it| it.window == window) {
                self.0.push(Seen { window, front_at: None, is_answering: false, doubt: 0 });
            }
        }
        for seen in self.0.iter_mut().filter(|it| it.window == front) {
            seen.front_at = Some(now);
        }
    }

    /// Asking has a cost for a browser: only where you are or have just been, or until the answer that was on
    /// its way is over.
    fn worth_asking(&self, now: Instant) -> Vec<HWND> {
        let is_recent = |it: &Seen| it.front_at.is_some_and(|at| now - at < LINGER);
        self.0.iter().filter(|it| it.is_answering || is_recent(it)).map(|it| it.window).collect()
    }

    /// Whether there is a sign of an answer in a window, or nothing if it has not replied.
    fn hear(&mut self, window: HWND, reply: Option<bool>) {
        let Some(seen) = self.0.iter_mut().find(|it| it.window == window) else { return };
        seen.doubt = match reply {
            Some(true) => 0,
            Some(false) => seen.doubt + DOUBT_NO,
            None => seen.doubt + DOUBT_SILENCE,
        }
        .min(DOUBT_IS_OVER);
        seen.is_answering = reply == Some(true) || seen.is_answering && seen.doubt < DOUBT_IS_OVER;
    }

    fn news(&self) -> Option<bool> {
        (!self.0.is_empty()).then(|| self.0.iter().any(|it| it.is_answering))
    }
}

// ── What it asks ─────────────────────────────────────────────────────────────

/// The names of the button that stops an answer, in every language of claude.ai and of its program. Two
/// places call it differently in some of them.
const BUTTONS: &[&str] = &[
    "Stop response",
    "Detener respuesta",
    "Interromper resposta",
    "Arrêter la réponse",
    "Antwort stoppen",
    "Interrompi la risposta",
    "Interrompi risposta",
    "応答を停止",
    "응답 중지",
    "응답 중단",
    "जवाब को रोकें",
    "Hentikan respons",
];

/// What it tells screen readers meanwhile, also while you are writing and there is no such button: that it is
/// answering, and that it is thinking.
const LINES: &[&str] = &[
    "Claude is responding",
    "Claude is thinking",
    "Claude está respondiendo",
    "Claude está pensando",
    "O Claude está respondendo",
    "O Claude está pensando",
    "Claude répond",
    "Claude réfléchit",
    "Claude antwortet",
    "Claude denkt nach",
    "Claude sta rispondendo",
    "Claude sta pensando",
    "Claude が応答中です",
    "Claude が思考中です",
    "Claude가 응답 중입니다",
    "Claude가 생각하는 중",
    "Claude जवाब दे रहा है",
    "Claude सोच रहा है",
    "Claude sedang merespons",
    "Claude sedang berpikir",
];

/// The one thing that it asks of a window, ready to be asked.
struct Question {
    automation: IUIAutomation2,
    sign: IUIAutomationCondition,
    /// Of what is found it wants to know nothing: that it is there is enough.
    nothing: IUIAutomationCacheRequest,
}

impl Question {
    fn new() -> Result<Self> {
        // SAFETY: plain COM calls, on a thread that has started it.
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(PATIENCE)?;
            automation.SetTransactionTimeout(PATIENCE)?;
            let button = named(&automation, UIA_ButtonControlTypeId, BUTTONS)?;
            let line = named(&automation, UIA_TextControlTypeId, LINES)?;
            let sign = automation.CreateOrCondition(&button, &line)?;
            let nothing = automation.CreateCacheRequest()?;
            nothing.SetAutomationElementMode(AutomationElementMode_None)?;
            Ok(Self { automation, sign, nothing })
        }
    }

    /// Whether there is a sign of an answer in that window, or nothing if it does not reply.
    fn ask(&self, window: HWND) -> Option<bool> {
        // SAFETY: plain COM calls. If the window has just been closed, they only fail.
        let found = unsafe {
            self.automation.ElementFromHandle(window).and_then(|root| {
                root.FindFirstBuildCache(TreeScope_Descendants, &self.sign, &self.nothing)
            })
        };
        match found {
            Ok(_) => Some(true),
            // Everything went well, and there is none.
            Err(error) if error.code().is_ok() => Some(false),
            Err(_) => None,
        }
    }
}

/// Something of that kind with any of those names.
///
/// # Safety
/// COM has to be started on this thread.
unsafe fn named(
    automation: &IUIAutomation2,
    kind: UIA_CONTROLTYPE_ID,
    names: &[&str],
) -> Result<IUIAutomationCondition> {
    let is = |what, value: VARIANT| automation.CreatePropertyCondition(what, &value);
    let names = names.iter().map(|name| is(UIA_NamePropertyId, VARIANT::from(*name)).map(Some));
    let names = names.collect::<Result<Vec<_>>>()?;
    let any_name = automation.CreateOrConditionFromNativeArray(&names)?;
    let kind = is(UIA_ControlTypePropertyId, VARIANT::from(kind.0))?;
    automation.CreateAndCondition(&kind, &any_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_chat_by_its_title_in_every_browser() {
        for title in [
            "Claude",
            "Some chat - Claude",
            "Projects – Claude",
            "Some chat — Claude",
            "Claude - Google Chrome",
            "A - B - Claude - Google Chrome",
            "Why Firefox is slow - Claude",
            "Some chat - Claude - Google Chrome (Incognito)",
            "Some chat - Claude - Google Chrome - Somebody",
            "Some chat - Claude — Mozilla Firefox",
            "Some chat - Claude — Navegación privada de Mozilla Firefox",
            "Some chat - Claude - Microsoft\u{200b} Edge",
            "Some chat - Claude - Personal - Microsoft\u{200b} Edge",
            "Some chat - Claude and 2 more pages - Personal - Microsoft\u{200b} Edge",
            "Projects – Claude y 1 página más - Personal: Microsoft\u{200b} Edge",
        ] {
            assert!(is_chat_title(title), "{title}");
        }
    }

    #[test]
    fn a_page_about_claude_is_not_the_chat() {
        for title in [
            "",
            "Claude Code docs - Google Chrome",
            "Claude - Wikipedia - Google Chrome",
            "Claude Monet — Mozilla Firefox",
            "Claude Debussy - Wikipedia - Personal - Microsoft\u{200b} Edge",
            "Claude - Wikipedia - Personal - Microsoft\u{200b} Edge",
            "Claude 3 is here - Personal - Microsoft\u{200b} Edge",
            "Is it Claude? - Google Chrome",
            "claude - Google Chrome",
            "Claude - Google Chrome - Help - Google Search - Brave",
        ] {
            assert!(!is_chat_title(title), "{title}");
        }
    }

    #[test]
    fn tells_the_desktop_program_from_claude_code() {
        let is_own = |path: &str| is_own_program(Path::new(path));
        assert!(is_own(
            r"C:\Program Files\WindowsApps\Claude_1.2.3.0_x64__pzs8sxrjxfjjc\app\Claude.exe"
        ));
        assert!(is_own(r"C:\Users\Me\AppData\Local\AnthropicClaude\app-1.2.3\claude.exe"));
        for path in [
            r"C:\Users\Me\.local\bin\claude.exe",
            r"C:\Users\Me\AppData\Roaming\Claude\claude-code\2.0.1\claude.exe",
            r"C:\Users\Me\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Roaming\Claude\claude-code\2.0.1\claude.exe",
            r"C:\Users\Me\AppData\Local\AnthropicClaude\Update.exe",
            r"C:\Program Files\WindowsApps\Other_1.0_x64__abc\claude.exe",
        ] {
            assert!(!is_own(path), "{path}");
        }
    }

    fn window(number: usize) -> HWND {
        HWND(number as _)
    }

    /// One chat, in front.
    fn watch(now: Instant) -> Watch {
        let mut watch = Watch::default();
        watch.see(&[window(1)], window(1), now);
        watch
    }

    #[test]
    fn an_answer_is_over_after_two_misses_in_a_row() {
        let mut watch = watch(Instant::now());
        assert_eq!(watch.news(), Some(false));
        let news = [true, false, true, false, false].map(|reply| {
            watch.hear(window(1), Some(reply));
            watch.news() == Some(true)
        });
        assert_eq!(news, [true, true, true, true, false]);
    }

    #[test]
    fn a_window_that_does_not_reply_gets_more_time_but_not_forever() {
        let mut watch = watch(Instant::now());
        watch.hear(window(1), None);
        assert_eq!(watch.news(), Some(false));
        watch.hear(window(1), Some(true));
        (1..DOUBT_IS_OVER).for_each(|_| watch.hear(window(1), None));
        assert_eq!(watch.news(), Some(true));
        watch.hear(window(1), None);
        assert_eq!(watch.news(), Some(false));
    }

    #[test]
    fn asks_only_a_chat_that_is_or_has_just_been_in_front() {
        let start = Instant::now();
        let mut watch = Watch::default();
        watch.see(&[window(1), window(2)], window(2), start);
        assert_eq!(watch.worth_asking(start), [window(2)]);
        watch.see(&[window(1), window(2)], window(3), start + LINGER / 2);
        assert_eq!(watch.worth_asking(start + LINGER / 2), [window(2)]);
        assert!(watch.worth_asking(start + LINGER).is_empty());
    }

    #[test]
    fn follows_an_answer_behind_other_windows_until_it_ends() {
        let start = Instant::now();
        let mut watch = watch(start);
        watch.hear(window(1), Some(true));
        let later = start + LINGER * 5;
        watch.see(&[window(1)], window(9), later);
        assert_eq!(watch.worth_asking(later), [window(1)]);
        watch.hear(window(1), Some(false));
        watch.hear(window(1), Some(false));
        assert!(watch.worth_asking(later).is_empty());
    }

    #[test]
    fn without_a_chat_in_sight_there_is_nothing_to_say() {
        let now = Instant::now();
        let mut watch = watch(now);
        watch.hear(window(1), Some(true));
        watch.see(&[], window(9), now);
        assert_eq!(watch.news(), None);
    }
}
