//! Was sich zwischen Linux und Windows unterscheidet: Hilfsprogramme starten und beenden.
//! Alles Windows-Spezifische steht hinter `cfg(windows)`, der Linux-Weg bleibt unverändert.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Kommandozeilenprogramm vorbereiten. Unter Windows ohne aufblitzendes Konsolenfenster.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Prozess beenden, unter Windows samt seinen Kindprozessen.
pub fn kill(pid: u32) {
    #[cfg(windows)]
    let _ = command("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
    #[cfg(not(windows))]
    let _ = Command::new("kill").arg(pid.to_string()).status();
}

/// Absoluter, aufgelöster Pfad; bei einem Fehler der Pfad selbst. Unter Windows ohne das
/// Präfix `\\?\`, das `canonicalize` liefert: Xournal++ und andere Programme verstehen es
/// nicht, und es landete sonst in gespeicherten .xopp-Dateien.
pub fn canonical(p: &Path) -> PathBuf {
    let c = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    #[cfg(windows)]
    {
        let s = c.to_string_lossy();
        if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    c
}

/// Name einer ausführbaren Datei auf diesem System.
pub fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// Hilfsprogramm (pdflatex, pandoc …) zum Starten. Unter Windows auch dort, wohin die
/// Installer es legen: ein gerade installiertes Programm steht für das laufende Graphit
/// noch nicht im PATH. Unter Linux der Name selbst, gesucht wird wie bisher im PATH.
pub fn tool(name: &str) -> PathBuf {
    #[cfg(windows)]
    if gtk::glib::find_program_in_path(name).is_none()
        && let Some(p) = install_dirs(name).into_iter().map(|d| d.join(exe(name))).find(|p| p.is_file())
    {
        return p;
    }
    PathBuf::from(name)
}

/// Ist das Hilfsprogramm vorhanden?
pub fn has_tool(name: &str) -> bool {
    gtk::glib::find_program_in_path(tool(name)).is_some()
}

/// Wohin MiKTeX und pandoc sich installieren, für einen Benutzer oder für alle.
#[cfg(windows)]
fn install_dirs(name: &str) -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (local, all) = (env("LOCALAPPDATA"), env("ProgramFiles"));
    // Ordner für einen Benutzer (unter %LOCALAPPDATA%) und für alle (unter Programme)
    let (user, machine): (&[&str], &[&str]) = match name {
        "pandoc" => (&["Pandoc"], &["Pandoc"]),
        "pdflatex" | "initexmf" => (&["Programs", "MiKTeX", "miktex", "bin", "x64"], &["MiKTeX", "miktex", "bin", "x64"]),
        _ => return Vec::new(),
    };
    let under = |base: PathBuf, sub: &[&str]| sub.iter().fold(base, |p, s| p.join(s));
    [local.map(|l| under(l, user)), all.map(|a| under(a, machine))].into_iter().flatten().collect()
}

/// Zusätzliche Optionen für pdflatex. MiKTeX fragt sonst nach, bevor es ein fehlendes Paket
/// lädt, und diese Frage sieht niemand: pdflatex hinge bis zum Zeitlimit. So lädt es ohne
/// Rückfrage, und die eigene Einstellung des Nutzers in MiKTeX bleibt unberührt.
pub fn latex_flags() -> &'static [&'static str] {
    #[cfg(windows)]
    if gtk::glib::find_program_in_path(tool("pdflatex")).is_some_and(|p| p.with_file_name(exe("initexmf")).is_file()) {
        return &["-enable-installer"];
    }
    &[]
}
