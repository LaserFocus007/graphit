//! Optionale Helfer: Formeln (pdflatex und pandoc) und Claude Code.
//! Unter Windows lassen sie sich aus Graphit heraus installieren, Claude Code auch anmelden:
//! Formeln über winget, Claude Code über den offiziellen Installer, die Anmeldung im Browser.
//! Unter Linux kommen sie aus den Paketquellen, dort wird nur geprüft, ob sie da sind.

#[cfg(windows)]
use std::process::Stdio;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

use crate::platform;

/// pdflatex und pandoc vorhanden: Formeln werden gesetzt.
pub fn formulas_ready() -> bool {
    platform::has_tool("pdflatex") && platform::has_tool("pandoc")
}

#[cfg(windows)]
pub fn claude_installed() -> bool {
    crate::claude::claude_binary().exists()
}

/// Bei Claude Code angemeldet? Fragt Claude Code selbst; blockiert, also nicht im UI-Thread.
#[cfg(windows)]
pub fn claude_signed_in() -> bool {
    let out = platform::command(crate::claude::claude_binary()).args(["auth", "status", "--json"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.ok()
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
        .and_then(|v| v["loggedIn"].as_bool())
        .unwrap_or(false)
}

/// Läuft gerade eine Installation oder Anmeldung? Je Helfer eine, auch über Fenster hinweg.
#[cfg(windows)]
static FORMULAS_BUSY: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static CLAUDE_BUSY: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Helper {
    Formulas,
    Claude,
}

#[cfg(windows)]
impl Helper {
    fn flag(self) -> &'static AtomicBool {
        match self {
            Helper::Formulas => &FORMULAS_BUSY,
            Helper::Claude => &CLAUDE_BUSY,
        }
    }

    pub fn busy(self) -> bool {
        self.flag().load(Ordering::Relaxed)
    }
}

/// Arbeit für einen Helfer im Hintergrund, `done` bekommt das Ergebnis im UI-Thread.
/// Läuft für diesen Helfer schon etwas, passiert nichts.
#[cfg(windows)]
pub fn run(helper: Helper, work: impl FnOnce() -> bool + Send + 'static, done: impl FnOnce(bool) + 'static) {
    if helper.flag().swap(true, Ordering::Relaxed) {
        return;
    }
    gtk::glib::spawn_future_local(async move {
        let ok = gtk::gio::spawn_blocking(work).await.unwrap_or(false);
        helper.flag().store(false, Ordering::Relaxed);
        done(ok);
    });
}

/// Ein Paket über winget installieren, für diesen Benutzer und ohne Rückfragen.
#[cfg(windows)]
fn winget(id: &str) {
    let _ = platform::command("winget")
        .args(["install", "--id", id, "--exact", "--scope", "user", "--silent"])
        .args(["--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Gibt es winget (ab Windows 10 1809 mit dem App Installer)?
#[cfg(windows)]
pub fn has_winget() -> bool {
    gtk::glib::find_program_in_path("winget").is_some()
}

/// MiKTeX und pandoc installieren und MiKTeX einmal aufwärmen. Blockiert mehrere Minuten.
/// Erfolg heißt: danach setzt Graphit Formeln.
#[cfg(windows)]
pub fn install_formulas() -> bool {
    if !platform::has_tool("pdflatex") {
        winget("MiKTeX.MiKTeX");
    }
    if !platform::has_tool("pandoc") {
        winget("JohnMacFarlane.Pandoc");
    }
    formulas_ready() && crate::latex::warm_up()
}

/// Claude Code mit dem offiziellen Installer von claude.ai, der claude.exe nach
/// %USERPROFILE%\.local\bin legt. Blockiert, bis er fertig ist.
#[cfg(windows)]
pub fn install_claude() -> bool {
    if !claude_installed() {
        let _ = platform::command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", "irm https://claude.ai/install.ps1 | iex"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    claude_installed()
}

/// Anmeldung bei Claude Code in einem eigenen Konsolenfenster: Claude Code öffnet den
/// Browser, dort meldet man sich mit seinem Claude-Konto an. Blockiert, bis das Fenster
/// geschlossen ist; Erfolg heißt danach angemeldet.
#[cfg(windows)]
pub fn sign_in_claude() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let started = std::process::Command::new(crate::claude::claude_binary()).args(["auth", "login"]).creation_flags(CREATE_NEW_CONSOLE).spawn();
    if let Ok(mut child) = started {
        let _ = child.wait();
    }
    claude_signed_in()
}

/// Für den Installer: `graphit --install-helper formulas|claude`, ohne Fenster.
/// Rückgabe 0 bei Erfolg.
#[cfg(windows)]
pub fn install_from_command_line(what: &str) -> i32 {
    let ok = match what {
        "formulas" => install_formulas(),
        "claude" => install_claude(),
        _ => false,
    };
    if ok { 0 } else { 1 }
}

/// Zeile für Willkommensdialog und Einstellungen: Stand des Helfers und der passende Knopf
/// (Installieren, Anmelden), während der Arbeit ein Spinner.
#[cfg(windows)]
pub fn row(helper: Helper) -> adw::ActionRow {
    use adw::prelude::*;
    let title = match helper {
        Helper::Formulas => crate::i18n::tl("Formeln (LaTeX und Pandoc)"),
        Helper::Claude => "Claude Code",
    };
    let row = adw::ActionRow::builder().title(title).subtitle_lines(3).build();
    let spinner = gtk::Spinner::new();
    let ready = gtk::Image::from_icon_name("object-select-symbolic");
    let button = gtk::Button::builder().valign(gtk::Align::Center).build();
    button.add_css_class("suggested-action");
    row.add_suffix(&spinner);
    row.add_suffix(&ready);
    row.add_suffix(&button);
    let ui = std::rc::Rc::new(RowUi { helper, row: row.clone(), spinner, ready, button: button.clone(), action: std::cell::Cell::new(Action::None) });
    let u = ui.clone();
    button.connect_clicked(move |_| u.clicked());
    ui.check();
    row
}

#[cfg(windows)]
#[derive(Clone, Copy)]
enum Action {
    None,
    Install,
    SignIn,
    Instructions,
}

#[cfg(windows)]
struct RowUi {
    helper: Helper,
    row: adw::ActionRow,
    spinner: gtk::Spinner,
    ready: gtk::Image,
    button: gtk::Button,
    action: std::cell::Cell<Action>,
}

#[cfg(windows)]
impl RowUi {
    /// Zustand anzeigen: Text, und je nach Aktion Knopf, Häkchen oder Spinner.
    fn show(&self, text: &str, action: Action, done: bool) {
        use adw::prelude::*;
        use crate::i18n::tl;
        let busy = !done && matches!(action, Action::None);
        self.row.set_subtitle(text);
        self.spinner.set_visible(busy);
        self.spinner.set_spinning(busy);
        self.ready.set_visible(done);
        self.action.set(action);
        let label = match action {
            Action::Install => Some(tl("Installieren")),
            Action::SignIn => Some(tl("Anmelden")),
            Action::Instructions => Some(tl("Anleitung")),
            Action::None => None,
        };
        self.button.set_visible(label.is_some());
        if let Some(l) = label {
            self.button.set_label(l);
        }
    }

    fn busy(&self, text: &str) {
        self.show(text, Action::None, false);
    }

    /// Stand ermitteln, ohne den UI-Thread zu blockieren.
    fn check(self: &std::rc::Rc<Self>) {
        use crate::i18n::tl;
        if self.helper.busy() {
            // Läuft schon, etwa aus dem anderen Fenster: bis zum Ende nachsehen
            self.busy(tl("Wird installiert, das dauert einige Minuten …"));
            let ui = self.clone();
            gtk::glib::timeout_add_seconds_local_once(2, move || ui.check());
            return;
        }
        match self.helper {
            Helper::Formulas if formulas_ready() => self.show(tl("Bereit: Formeln in Claudes Antworten werden sauber gesetzt"), Action::None, true),
            Helper::Formulas if !has_winget() => self.show(tl("Nicht installiert. Ohne winget bitte MiKTeX und pandoc von Hand installieren."), Action::Instructions, false),
            Helper::Formulas => self.show(tl("Nicht installiert: Formeln erscheinen als Rohtext. Etwa 250 MB, dauert einige Minuten."), Action::Install, false),
            Helper::Claude if !claude_installed() => self.show(tl("Nicht installiert: ohne Claude Code fehlen die KI-Funktionen"), Action::Install, false),
            Helper::Claude => {
                self.busy(tl("Prüfe die Anmeldung …"));
                let ui = self.clone();
                gtk::glib::spawn_future_local(async move {
                    let signed_in = gtk::gio::spawn_blocking(claude_signed_in).await.unwrap_or(false);
                    ui.after_sign_in_check(signed_in, false);
                });
            }
        }
    }

    fn after_sign_in_check(&self, signed_in: bool, tried: bool) {
        use crate::i18n::tl;
        if signed_in {
            self.show(tl("Bereit: angemeldet, die KI-Funktionen sind da"), Action::None, true);
        } else if tried {
            self.show(tl("Nicht angemeldet. Noch einmal versuchen?"), Action::SignIn, false);
        } else {
            self.show(tl("Installiert. Melde dich mit deinem Claude-Konto an, das geht im Browser."), Action::SignIn, false);
        }
    }

    fn failed(&self) {
        self.show(crate::i18n::tl("Installation fehlgeschlagen. Internetverbindung prüfen und erneut versuchen."), Action::Install, false);
    }

    fn clicked(self: &std::rc::Rc<Self>) {
        use adw::prelude::*;
        use crate::i18n::tl;
        let ui = self.clone();
        match (self.action.get(), self.helper) {
            (Action::Install, Helper::Formulas) => {
                self.busy(tl("Wird installiert, das dauert einige Minuten …"));
                run(Helper::Formulas, install_formulas, move |ok| if ok { ui.check() } else { ui.failed() });
            }
            (Action::Install, Helper::Claude) => {
                self.busy(tl("Wird installiert …"));
                run(Helper::Claude, install_claude, move |ok| if ok { ui.check() } else { ui.failed() });
            }
            (Action::SignIn, _) => {
                self.busy(tl("Im Browser anmelden, danach schließt sich das Fenster …"));
                run(Helper::Claude, sign_in_claude, move |ok| ui.after_sign_in_check(ok, true));
            }
            (Action::Instructions, _) => {
                let root = self.row.root().and_downcast::<gtk::Window>();
                gtk::UriLauncher::new(HELP_URL).launch(root.as_ref(), gtk::gio::Cancellable::NONE, |_| {});
            }
            (Action::None, _) => {}
        }
    }
}

/// Anleitung für die Helfer unter Windows im README.
#[cfg(windows)]
const HELP_URL: &str = "https://github.com/LaserFocus007/graphit#windows-beta";
