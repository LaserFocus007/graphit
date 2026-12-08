//! Seite übersetzen: Die Textblöcke einer PDF-Seite werden einmal von Claude übersetzt, mit
//! LaTeX in dieselben Kästen gesetzt und über die Seite gelegt (`render::Overlay`). Bilder,
//! Diagramme und abgesetzte Formeln bleiben, wie sie sind. Das Ergebnis liegt dauerhaft im
//! Datenordner: erneutes Umschalten kostet weder Zeit noch Kontingent.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use gtk::glib;
use serde_json::{json, Value};

use crate::geom::Rect;
use crate::pdftext::{FontRun, PageText};
use crate::render::{Overlay, Patch};

/// Zielsprache, so wie sie im Auftrag an Claude steht.
const TARGET: &str = "Deutsch";
/// Modell und Aufwand: Übersetzen ist leichte Arbeit, das günstigste Gespann reicht.
const MODEL: &str = "sonnet";
const EFFORT: &str = "low";
/// TeX-Punkt in PDF-Punkten.
const PT: f64 = 72.0 / 72.27;
/// Kleiner darf der Satz nicht werden, um in seinen Kasten zu passen.
const SMALLEST: f64 = 0.55;
/// Schrift unter diesem Anteil der Grundschrift ist eine Kennung am Rand („Box :: 3.154“),
/// keine Hoch- oder Tiefstellung.
const SMALL: f64 = 0.62;
/// So weit schrumpft eine einzelne Zeile, bevor sie lieber umbricht.
const ONE_LINE: f64 = 0.72;
/// Stand des Verfahrens: Ältere Ablagen werden neu übersetzt.
const VERSION: u64 = 2;

/// Ein Absatz, eine Überschrift oder eine Beschriftung der Seite, in PDF-Punkten.
#[derive(Clone, Debug)]
struct Block {
    /// alles, was der Block im Original belegt: wird abgedeckt
    cover: Rect,
    /// Text für Claude: Abweichungen von der Grundschrift stehen in Marken wie `<b>…</b>`
    text: String,
    /// derselbe Text ohne Marken
    plain: String,
    size: f64,
    /// Abstand der Grundlinien
    pitch: f64,
    /// erste Grundlinie
    baseline: f64,
    left: f64,
    sans: bool,
    bold: bool,
    italic: bool,
    color: (f64, f64, f64),
    justified: bool,
    indent: f64,
    /// Folgezeilen stehen um so viel weiter rechts als die erste („(a) Text …“)
    hang: f64,
    /// Breite und Höhe, die der neue Satz höchstens einnehmen darf
    room: (f64, f64),
    /// Mitte, wenn der Block mittig steht
    centre: Option<f64>,
    /// rechter Rand, wenn der Block rechtsbündig steht (Kopf- und Fußzeilen)
    flush: Option<f64>,
    /// Punkt einer Aufzählung
    item: bool,
    /// die letzte Zeile steht mittig (Bildunterschrift)
    tail: bool,
    /// eine einzelne Zeile
    single: bool,
    /// Marke `<s>`: Größe im Verhältnis zur Grundschrift und Farbe
    small: (f64, (f64, f64, f64)),
    /// Marken `<c>`, `<d>`, `<e>`: abweichende Farben
    tints: Vec<(f64, f64, f64)>,
    /// Zeichen der Seite, die zum Block gehören
    glyphs: Vec<usize>,
}

/// Schrift eines Zeichens.
#[derive(Clone, Copy)]
struct Face {
    size: f64,
    sans: bool,
    bold: bool,
    italic: bool,
    /// Formelschrift: sagt nichts über die Schrift des Fließtexts
    math: bool,
    color: (f64, f64, f64),
}

/// Schrift je Zeichen der Seite, aus den Schriftnamen des PDFs gelesen.
fn faces(n: usize, runs: &[FontRun]) -> Vec<Face> {
    let mut out = vec![Face { size: 10.0, sans: false, bold: false, italic: false, math: false, color: (0.0, 0.0, 0.0) }; n];
    for r in runs {
        let name = r.font.to_lowercase();
        let has = |keys: &[&str]| keys.iter().any(|k| name.contains(k));
        let f = Face {
            size: r.size.max(1.0),
            sans: has(&["sans", "cmss", "lmss", "helvet", "arial", "fira", "calibri", "roboto", "lato", "verdana", "tahoma", "segoe", "inter", "source", "dejavusans", "liberationsans", "noto"])
                && !has(&["serif"]),
            bold: has(&["bold", "cmbx", "lmbx", "cmssbx", "black", "heavy", "semibold", "-bd", "demi"]),
            italic: has(&["ital", "obli", "slant", "cmti", "lmri", "cmsl", "lmsl"]),
            math: has(&["math", "msbm", "msam", "cmmi", "cmsy", "cmex", "symbol", "euler", "rsfs", "esint", "stmary", "wasy"]),
            color: r.color,
        };
        for slot in out.iter_mut().take(r.end.saturating_add(1)).skip(r.start) {
            *slot = f;
        }
    }
    out
}

struct Line {
    /// Zeichen in Leserichtung
    idx: Vec<usize>,
    rect: Rect,
    /// erstes Zeichen: Maß für Zeilenhöhe und Lage, unabhängig von Hoch- und Tiefstellungen
    base: Rect,
    /// vor der Zeile stand eine Zeilennummer („5:“), die nicht zum Text gehört
    numbered: bool,
}

/// Zeichen der Seite zu Zeilen fassen. Eine große Lücke trennt, so bleiben Spalten und
/// Tabellenzellen eigene Stücke. Das PDF liefert die Zeichen nicht immer in Leserichtung
/// (eine Formel dazwischen), deshalb darf ein Zeichen auch an eine der letzten Zeilen anschließen.
fn lines(t: &PageText) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for i in 0..t.chars.len() {
        if !t.is_glyph(i) {
            continue;
        }
        let r = t.rects[i];
        let fits = |l: &Line| {
            let h = l.base.height().max(1.0);
            (r.center().y - l.base.center().y).abs() < 0.55 * h && r.x0 > l.rect.x1 - h && r.x0 - l.rect.x1 < 2.0 * h
        };
        let n = out.len();
        match (n.saturating_sub(6)..n).rev().find(|&k| fits(&out[k])) {
            Some(k) => {
                out[k].idx.push(i);
                out[k].rect = out[k].rect.union(&r);
            }
            None => out.push(Line { idx: vec![i], rect: r, base: r, numbered: false }),
        }
    }
    out
}

/// Beginnt die Zeile mit einem Aufzählungszeichen oder einer Nummer wie „2.“ oder „a)“?
fn starts_item(s: &str) -> bool {
    let s = s.trim_start();
    let Some(first) = s.chars().next() else { return false };
    // ein einzelnes Zeichen vor dem Text: Punkt, Strich, Kästchen. Aus LaTeX-PDFs kommt der
    // Punkt oft als Steuerzeichen an, deshalb zählt alles, was kein Buchstabe und keine Klammer ist
    if !first.is_alphanumeric() && !"\"'([{„“«$=+<>".contains(first) {
        return s.chars().nth(1).is_some_and(|c| c.is_whitespace());
    }
    // Zeilennummer eines Algorithmus: „5:“, auch ohne Abstand zum Text
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    if (1..=3).contains(&digits) && s[digits..].starts_with(':') {
        return true;
    }
    let head: String = s.chars().take_while(|c| !c.is_whitespace()).collect();
    let body = head.trim_start_matches('(');
    let core = body.trim_end_matches(['.', ')']);
    core.len() < body.len() && !core.is_empty() && core.chars().count() <= 3 && core.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Zeichen einer Zeile mit Leerzeichen dazwischen; jedes mit seiner Stelle auf der Seite.
fn line_chars(t: &PageText, l: &Line) -> Vec<(char, Option<usize>)> {
    let mut out = Vec::with_capacity(l.idx.len() + 8);
    for (k, &i) in l.idx.iter().enumerate() {
        if k > 0 && l.idx[k - 1] + 1 != i {
            out.push((' ', None));
        }
        out.push((t.chars[i], Some(i)));
    }
    out
}

/// Hochgestellte Zeichen im Fließtext (Fußnotenzeichen, Exponenten) als `$^{…}$` schreiben:
/// Im rohen Text stünden sie sonst wie ein angehängter Buchstabe.
fn raise(t: &PageText, fs: &[Face], chars: Vec<(char, Option<usize>)>, base: &Face) -> Vec<(char, Option<usize>)> {
    let full = |c: &(char, Option<usize>)| c.1.filter(|&i| !fs[i].math && fs[i].size > 0.85 * base.size && t.chars[i].is_alphanumeric());
    let raised = |k: usize| {
        let Some(i) = chars[k].1 else { return false };
        let f = &fs[i];
        if f.math || f.size >= 0.85 * base.size || f.size <= SMALL * base.size || !(t.chars[i].is_alphanumeric() || "*†‡".contains(t.chars[i])) {
            return false;
        }
        // Vergleich mit dem nächsten Zeichen in voller Größe, davor oder dahinter
        let before = chars[k.saturating_sub(4)..k].iter().rev().find_map(full);
        let after = || chars[k + 1..(k + 6).min(chars.len())].iter().find_map(full);
        before.or_else(after).is_some_and(|r| t.rects[i].y1 < t.rects[r].y1 - 0.12 * base.size && (t.rects[i].center().y - t.rects[r].center().y).abs() < base.size)
    };
    let mut out = Vec::with_capacity(chars.len() + 8);
    let mut open = false;
    for k in 0..chars.len() {
        let up = raised(k);
        if up != open {
            out.extend((if up { "$^{" } else { "}$" }).chars().map(|c| (c, None)));
            open = up;
        }
        out.push(if up { (chars[k].0, None) } else { chars[k] });
    }
    if open {
        out.extend("}$".chars().map(|c| (c, None)));
    }
    out
}

/// Häufigster Wert.
fn most<T: Copy + PartialEq>(values: impl Iterator<Item = T>) -> Option<T> {
    let mut seen: Vec<(T, usize)> = Vec::new();
    for v in values {
        match seen.iter_mut().find(|s| s.0 == v) {
            Some(s) => s.1 += 1,
            None => seen.push((v, 1)),
        }
    }
    seen.into_iter().max_by_key(|s| s.1).map(|s| s.0)
}

/// Grundschrift eines Zeichenbereichs: was die Mehrheit der Buchstaben trägt. Formelzeichen
/// und kleine Kennungen zählen nicht mit.
fn base_face(t: &PageText, fs: &[Face], idx: impl Iterator<Item = usize> + Clone) -> Face {
    let letters = idx.clone().filter(|&i| t.chars[i].is_alphanumeric() && !fs[i].math);
    let size = most(letters.clone().map(|i| (fs[i].size * 10.0).round() as i64)).map(|s| s as f64 / 10.0);
    let size = size.or_else(|| idx.clone().next().map(|i| fs[i].size)).unwrap_or(10.0);
    let body: Vec<usize> = letters.filter(|&i| fs[i].size > SMALL * size).collect();
    let share = |f: fn(&Face) -> bool| 2 * body.iter().filter(|&&i| f(&fs[i])).count() > body.len();
    let quant = |c: (f64, f64, f64)| ((c.0 * 255.0) as u8, (c.1 * 255.0) as u8, (c.2 * 255.0) as u8);
    let color = most(body.iter().map(|&i| quant(fs[i].color))).map_or((0.0, 0.0, 0.0), |c| (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0));
    Face { size, sans: share(|f| f.sans), bold: share(|f| f.bold), italic: share(|f| f.italic), math: false, color }
}

fn differs(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
    (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs() > 0.3
}

/// Text eines Blocks mit Marken für alles, was von der Grundschrift abweicht, dazu derselbe
/// Text ohne Marken und ob etwas unterstrichen ist. `underlined` prüft im Seitenbild, ob unter
/// einem Stück eine Linie liegt.
fn marked(t: &PageText, fs: &[Face], chars: &[(char, Option<usize>)], base: &Face, tints: &[(f64, f64, f64)], underlined: &dyn Fn(&Rect) -> bool) -> (String, String, bool) {
    // unterstrichen sind in Skripten die fetten Überschriften („Definition 3.33“): jedes fette
    // Stück prüfen, das in einer Zeile steht
    let fat = |c: &(char, Option<usize>)| c.1.is_none_or(|i| fs[i].bold && !fs[i].math && fs[i].size > SMALL * base.size);
    let mut under = vec![false; chars.len()];
    let mut k = 0;
    while k < chars.len() {
        if chars[k].1.is_none() || !fat(&chars[k]) {
            k += 1;
            continue;
        }
        let start = k;
        while k < chars.len() && fat(&chars[k]) {
            k += 1;
        }
        let spots: Vec<usize> = chars[start..k].iter().filter_map(|c| c.1).collect();
        let y = t.rects[spots[0]].center().y;
        let one_line = spots.iter().all(|&i| (t.rects[i].center().y - y).abs() < base.size);
        if spots.len() >= 3 && one_line && underlined(&spots.iter().map(|&i| t.rects[i]).reduce(|a, b| a.union(&b)).unwrap()) {
            under[start..k].fill(true);
        }
    }
    // Marke je Zeichen; Leerzeichen erben die ihres Vorgängers
    let mut marks: Vec<&'static str> = Vec::with_capacity(chars.len());
    for (k, (_, at)) in chars.iter().enumerate() {
        let m = match at {
            None => marks.last().copied().unwrap_or(""),
            Some(i) => {
                let f = &fs[*i];
                if f.math {
                    ""
                } else if f.size <= SMALL * base.size {
                    "s"
                } else {
                    if base.bold && !f.bold && !under[k] {
                        marks.push(if f.italic != base.italic { "mi" } else { "m" });
                        continue;
                    }
                    match (under[k], f.bold && !base.bold, f.italic != base.italic, differs(f.color, base.color)) {
                        (false, true, true, _) => "bi",
                        (false, true, false, _) => "b",
                        (false, false, true, _) => "i",
                        (false, false, false, true) => ["c", "d", "e"][tints.iter().position(|c| !differs(*c, f.color)).unwrap_or(0).min(2)],
                        (true, true, true, _) => "ubi",
                        (true, true, false, _) => "ub",
                        (true, false, true, _) => "ui",
                        (true, false, false, _) => "u",
                        _ => "",
                    }
                }
            }
        };
        marks.push(m);
    }
    // Stücke gleicher Marke; einzelne Zeichen (Formelzeichen, Indizes) verlieren ihre
    let mut pieces: Vec<(&'static str, usize, usize)> = Vec::new();
    for (k, m) in marks.iter().enumerate() {
        match pieces.last_mut().filter(|p| p.0 == *m) {
            Some(p) => p.2 = k + 1,
            None => pieces.push((m, k, k + 1)),
        }
    }
    for p in pieces.iter_mut() {
        if chars[p.1..p.2].iter().filter(|c| c.0.is_alphanumeric()).count() < 2 {
            p.0 = "";
        }
    }
    let mut merged: Vec<(&'static str, usize, usize)> = Vec::new();
    for p in pieces {
        match merged.last_mut().filter(|q| q.0 == p.0) {
            Some(q) => q.2 = p.2,
            None => merged.push(p),
        }
    }
    let (mut text, mut plain) = (String::new(), String::new());
    for (tag, a, b) in merged {
        let piece: String = chars[a..b].iter().map(|c| c.0).collect();
        plain.push_str(&piece);
        if tag.is_empty() {
            text.push_str(&piece);
            continue;
        }
        // Leerraum gehört vor und hinter die Marke, nicht hinein
        let inner = piece.trim();
        let lead = &piece[..piece.len() - piece.trim_start().len()];
        let trail = &piece[piece.trim_end().len()..];
        text.push_str(&format!("{lead}<{tag}>{inner}</{tag}>{trail}"));
    }
    let tidy = |s: String| s.split_whitespace().collect::<Vec<_>>().join(" ");
    (tidy(text), tidy(plain), under.contains(&true))
}

/// Steht `l` als kürzere, mittige Schlusszeile unter `prev` (Bildunterschriften)?
fn centred_under(prev: &Line, l: &Line, size: f64) -> bool {
    l.rect.x0 > prev.rect.x0 + size && l.rect.x1 < prev.rect.x1 - size && (l.rect.center().x - prev.rect.center().x).abs() < size
}

/// Zeilen zu Blöcken fassen und für jeden den Platz bestimmen, den sein neuer Satz haben darf.
fn blocks(t: &PageText, runs: &[FontRun], page: (f64, f64), underlined: &dyn Fn(&Rect) -> bool) -> Vec<Block> {
    let mut ls = lines(t);
    let fs = faces(t.chars.len(), runs);
    // Formelzeichen melden oft viel zu hohe Rechtecke (ein Pfeil reicht bis in die nächste Zeile):
    // In der Höhe zählt die Schrift der Zeile, Formelzeichen nur in der Breite
    for l in ls.iter_mut() {
        // Zeilennummer eines Algorithmus: bleibt stehen, wie sie ist, der Text beginnt dahinter
        let digits = l.idx.iter().take_while(|&&i| t.chars[i].is_ascii_digit()).count();
        if (1..=3).contains(&digits) && l.idx.get(digits).is_some_and(|&i| t.chars[i] == ':') && l.idx.len() > digits + 1 {
            l.idx.drain(..=digits);
            l.numbered = true;
            l.base = t.rects[l.idx[0]];
            l.rect = l.idx.iter().map(|&i| t.rects[i]).reduce(|a, b| a.union(&b)).unwrap();
        }
        let band = l.idx.iter().filter(|&&i| !fs[i].math).map(|&i| (t.rects[i].y0, t.rects[i].y1)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        if let Some((y0, y1)) = band {
            l.rect = Rect::new(l.rect.x0, l.rect.y0.max(y0), l.rect.x1, l.rect.y1.min(y1));
        }
    }
    let text_of = |l: &Line| line_chars(t, l).iter().map(|c| c.0).collect::<String>();
    let styles: Vec<Face> = ls.iter().map(|l| base_face(t, &fs, l.idx.iter().copied())).collect();
    // durchgehend fett: eine Überschrift. Einzelne fette Wörter im Satz zählen nicht
    let all_bold = |l: &Line| {
        let body: Vec<usize> = l.idx.iter().copied().filter(|&i| t.chars[i].is_alphanumeric() && !fs[i].math).collect();
        !body.is_empty() && body.iter().all(|&i| fs[i].bold)
    };
    // steht die Nummer weit links, ist sie eine eigene Zeile: Was auf ihrer Höhe folgt, ist nummeriert
    let alone: Vec<Rect> = ls
        .iter()
        .filter(|l| l.idx.len() <= 4 && l.idx.last().is_some_and(|&i| t.chars[i] == ':') && l.idx[..l.idx.len() - 1].iter().all(|&i| t.chars[i].is_ascii_digit()))
        .map(|l| l.rect)
        .collect();
    for l in ls.iter_mut() {
        l.numbered |= alone.iter().any(|n| l.rect.x0 > n.x1 && (l.rect.center().y - n.center().y).abs() < 0.4 * n.height());
    }
    // beginnt bei `x` ein Wort der Zeile? Dann hängen Folgezeilen dort (Bildunterschrift hinter „Abbildung 3:“)
    let aligned = |a: &Line, x: f64, size: f64| x > a.rect.x0 + size && a.idx.iter().any(|&i| (t.rects[i].x0 - x).abs() < 0.7 && i > 0 && t.chars[i - 1].is_whitespace());
    // Schriftfarbe der Seite
    let quant = |c: (f64, f64, f64)| ((c.0 * 255.0) as u8, (c.1 * 255.0) as u8, (c.2 * 255.0) as u8);
    let page_color = most((0..t.chars.len()).filter(|&i| t.chars[i].is_alphanumeric() && !fs[i].math).map(|i| quant(fs[i].color)));
    // Gruppen aufeinanderfolgender Zeilen
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, l) in ls.iter().enumerate() {
        let joins = groups.last().is_some_and(|g| {
            let (first, prev) = (&ls[g[0]], &ls[*g.last().unwrap()]);
            let (s, ps) = (&styles[i], &styles[g[0]]);
            let step = l.base.y0 - prev.base.y0;
            // eingerückte Zeile mitten im Block: Dort beginnt ein neuer Absatz
            let body_left = g.get(1).map(|&j| ls[j].rect.x0);
            let ended = text_of(prev).trim_end().ends_with(['.', ':', '?', '!', ';']);
            // nur nach einem Satzende: Sonst rückt bloß ein Rahmen am Zeilenanfang den Text ein
            let new_paragraph = ended && body_left.is_some_and(|x| l.rect.x0 > x + 0.8 * s.size);
            // Satzende am Zeilenende und Großbuchstabe danach: meist ein neuer Punkt einer Liste,
            // deren Zeichen Grafiken sind. Getrennt übersetzt behält jede Zeile ihren Platz
            let new_sentence = ended && text_of(l).chars().next().is_some_and(char::is_uppercase);
            // nach einer fetten Überschrift beginnt der Text; fett mitten im Absatz trennt nicht
            let after_heading = g.iter().all(|&j| all_bold(&ls[j])) && !all_bold(l);
            // Rahmen im Text spreizen die Zeilen: Ein Satz, der klein weitergeht, bleibt trotzdem einer
            let goes_on = !ended && text_of(l).chars().next().is_some_and(char::is_lowercase);
            let tail = centred_under(prev, l, s.size);
            // eine kurze Zeile beendet ihren Absatz: Was groß darunter beginnt, ist ein neuer
            let upper = text_of(l).chars().next().is_some_and(char::is_uppercase);
            let short_end = prev.rect.x1 < l.rect.x1 - 3.0 * s.size && upper;
            // eine fette Zeile, die groß beginnt, ist eine eigene Überschrift („Require:“)
            let heading = all_bold(l) && !all_bold(prev) && upper;
            let body = g.get(1).map_or(first.rect.x0, |&j| ls[j].rect.x0);
            let lined_up = (l.rect.x0 - first.rect.x0).abs() < 3.5 * s.size || (l.rect.x0 - body).abs() < 1.0 || (g.len() == 1 && aligned(first, l.rect.x0, s.size));
            (s.size - ps.size).abs() < 0.6
                && s.sans == ps.sans
                && !after_heading
                && step > 0.6 * s.size
                && step < if goes_on { 2.3 } else { 1.75 } * s.size
                && l.rect.x0 < prev.rect.x1
                && (tail || (lined_up && !new_paragraph))
                && !heading
                && !l.numbered
                && !new_sentence
                && !short_end
                && !starts_item(&text_of(l))
        });
        match groups.last_mut().filter(|_| joins) {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    let (left_edge, right_edge) = ls.iter().fold((page.0, 0.0f64), |(a, b), l| (a.min(l.rect.x0), b.max(l.rect.x1)));
    let covers: Vec<Rect> = groups.iter().map(|g| g.iter().map(|&i| ls[i].rect).reduce(|a, b| a.union(&b)).unwrap()).collect();
    groups
        .iter()
        .enumerate()
        .map(|(k, g)| {
            let first = &ls[g[0]];
            let cover = covers[k];
            let glyphs: Vec<usize> = g.iter().flat_map(|&i| ls[i].idx.iter().copied()).collect();
            let mut st = base_face(t, &fs, glyphs.iter().copied());
            // steht im Block auch die Schriftfarbe der Seite, ist sie die Grundfarbe und das Bunte die Abweichung
            if let Some(pc) = page_color.filter(|pc| glyphs.iter().filter(|&&i| !fs[i].math && t.chars[i].is_alphanumeric() && quant(fs[i].color) == *pc).count() >= 3) {
                st.color = (pc.0 as f64 / 255.0, pc.1 as f64 / 255.0, pc.2 as f64 / 255.0);
            }
            // Zeichen des Blocks: Trennstriche am Zeilenende wieder zusammenziehen
            let mut chars: Vec<(char, Option<usize>)> = Vec::new();
            for &i in g {
                let part = line_chars(t, &ls[i]);
                if chars.last().is_some_and(|c| c.0 == '-') && part.first().is_some_and(|c| c.0.is_lowercase()) {
                    chars.pop();
                } else if !chars.is_empty() {
                    chars.push((' ', None));
                }
                chars.extend(part);
            }
            let chars = raise(t, &fs, chars, &st);
            let mut tints: Vec<(f64, f64, f64)> = Vec::new();
            for f in glyphs.iter().map(|&i| &fs[i]).filter(|f| !f.math && f.size > SMALL * st.size && differs(f.color, st.color)) {
                if tints.len() < 3 && tints.iter().all(|c| differs(*c, f.color)) {
                    tints.push(f.color);
                }
            }
            let (text, plain, under) = marked(t, &fs, &chars, &st, &tints, underlined);
            let tiny = glyphs.iter().map(|&i| &fs[i]).find(|f| !f.math && f.size <= SMALL * st.size);
            let pitch = if g.len() > 1 { (ls[*g.last().unwrap()].base.y0 - first.base.y0) / (g.len() - 1) as f64 } else { 1.2 * st.size };
            let tail = g.len() > 1 && centred_under(&ls[g[g.len() - 2]], &ls[g[g.len() - 1]], st.size);
            let rest_left = g.iter().skip(1).map(|&i| ls[i].rect.x0).fold(f64::INFINITY, f64::min);
            let shift = if g.len() > 1 { first.rect.x0 - rest_left } else { 0.0 };
            let left = if g.len() > 1 { rest_left.min(first.rect.x0) } else { first.rect.x0 };
            let indent = if shift > 0.5 * st.size { shift } else { 0.0 };
            // hängender Einzug nur bei Listenpunkten: Sonst steht bloß ein Rahmen am Zeilenanfang
            let item = starts_item(&text_of(first));
            let hung = item || (g.len() > 1 && aligned(first, rest_left, st.size));
            let hang = if hung && -shift > 0.5 * st.size { -shift } else { 0.0 };
            let left = if hang > 0.0 { first.rect.x0 } else { left.min(first.rect.x0) };
            let column = |x: f64| ls.iter().enumerate().filter(|(j, l)| !g.contains(j) && (l.rect.x1 - x).abs() < 1.5).count() >= 2;
            let justified = match g.len() {
                1 => false,
                _ if tail => true,
                // zwei Zeilen: Blocksatz, wenn die erste am rechten Rand ihrer Spalte endet
                2 => column(first.rect.x1),
                // die meisten Zeilen enden am selben Rand; einzelne mit Rahmen am Ende dürfen abweichen
                n => {
                    let mut ends: Vec<f64> = g[..n - 1].iter().map(|&i| ls[i].rect.x1).collect();
                    ends.sort_by(f64::total_cmp);
                    let mid = ends[ends.len() / 2];
                    10 * ends.iter().filter(|x| (*x - mid).abs() < 0.012 * page.0 + 1.0).count() >= 7 * ends.len()
                }
            };
            // Platz nach rechts: bis zum nächsten Block auf gleicher Höhe, sonst bis zum Satzspiegel
            let beside = covers
                .iter()
                .enumerate()
                // nur, was wirklich in derselben Zeile steht: Die Klammer einer Formel darüber streift bloß
                .filter(|(j, o)| *j != k && o.x0 > cover.x1 - 1.0 && o.y1.min(cover.y1) - o.y0.max(cover.y0) > 0.5 * o.height().min(cover.height()))
                .map(|(_, o)| o.x0 - 0.8 * st.size)
                .fold(right_edge.max(cover.x1), f64::min);
            // Platz nach unten: höchstens gut eine Zeile, und nur, wo nichts steht
            let below = covers
                .iter()
                .enumerate()
                .filter(|(j, o)| *j != k && o.center().y > cover.center().y && o.y1 > cover.y1 && o.x0 < cover.x1 && o.x1 > cover.x0)
                .map(|(_, o)| o.y0)
                .fold(page.1 - 0.04 * page.1, f64::min);
            let spare = (below - cover.y1 - 0.35 * st.size).clamp(0.0, 1.3 * pitch);
            let single = g.len() == 1;
            let mid = cover.center().x;
            let centre = (single && (mid - page.0 / 2.0).abs() < 0.02 * page.0 && cover.x0 > left_edge + 0.08 * page.0).then_some(mid);
            // rechtsbündig am Satzspiegel: wächst nach links, bis zum Nachbarn auf gleicher Höhe
            let flush = (single && centre.is_none() && (cover.x1 - right_edge).abs() < 2.0 && cover.x0 > page.0 / 2.0).then_some(cover.x1);
            let before = covers
                .iter()
                .enumerate()
                .filter(|(j, o)| *j != k && o.x1 < cover.x0 + 1.0 && o.y1.min(cover.y1) - o.y0.max(cover.y0) > 0.5 * o.height().min(cover.height()))
                .map(|(_, o)| o.x1 + 0.8 * st.size)
                .fold(left_edge, f64::max);
            let width = match centre {
                _ if flush.is_some() => (cover.x1 - before).min(1.6 * cover.width()).max(cover.width()),
                Some(c) => 2.0 * (c - left_edge).min(right_edge - c),
                // eine einzelne Zeile darf ein Stück in den freien rechten Rand laufen, bevor sie schrumpft
                None if single => {
                    let margin = if beside >= right_edge - 0.5 { 0.35 * (page.0 - right_edge).max(0.0) } else { 0.0 };
                    // eingerückt (in einem Kasten): rechts denselben Abstand halten wie links
                    let inset = left - left_edge;
                    let limit = if inset > 1.5 * st.size && inset < 0.2 * page.0 { (right_edge - inset).max(cover.x1) } else { beside + margin };
                    (limit.min(beside + margin) - left).max(cover.width())
                }
                None => cover.x1 - left,
            };
            Block {
                // rechts mehr: Kursive ragen über ihr Rechteck. Unten mehr, wenn dort eine Linie liegt
                cover: Rect::new(cover.x0 - 0.6, cover.y0 - 0.6, cover.x1 + 1.6, cover.y1 + if under { 2.0 } else { 0.6 }),
                text,
                plain,
                size: st.size,
                pitch,
                baseline: first.base.y1 - 0.21 * first.base.height(),
                left,
                sans: st.sans,
                bold: st.bold,
                italic: st.italic,
                color: st.color,
                justified,
                indent,
                hang,
                room: (width, g.len() as f64 * pitch + spare),
                centre,
                flush,
                item,
                tail,
                single,
                small: tiny.map_or((0.6, (0.5, 0.5, 0.5)), |f| (f.size / st.size, f.color)),
                tints,
                glyphs,
            }
        })
        .collect()
}

/// Lohnt es, den Block zu übersetzen? Reine Formeln und Zahlen haben kein Wort: Dort stehen
/// höchstens kurze Stücke wie „sin“ oder „max“ und griechische Zeichen.
fn wordy(text: &str) -> bool {
    let latin = |c: char| c.is_ascii_alphabetic() || "äöüßÄÖÜéèêáàâíóôúçñ".contains(c);
    let words: Vec<usize> = text.split(|c: char| !latin(c)).map(|w| w.chars().count()).filter(|n| *n >= 3).collect();
    words.len() >= 2 || words.iter().any(|n| *n >= 4)
}

// ------------------------------------------------------------------------ Auftrag an Claude

fn prompt(blocks: &[(usize, &Block)]) -> String {
    let mut p = format!(
        "Übersetze die Textblöcke einer Vorlesungs- oder Übungsseite nach {TARGET}. Das Bild der Seite liegt in seite.png in deinem Arbeitsordner: Lies es zuerst, damit du Formeln und Zusammenhang richtig siehst.\n\n\
         Regeln:\n\
         - Gib für jeden Block genau eine Zeile aus: ⟦Nummer⟧ und dahinter die Übersetzung. Sonst nichts, keine Einleitung, kein Markdown.\n\
         - Der Blocktext stammt aus dem PDF, Formeln sind darin verstümmelt (x2 statt x_2). Schreibe jede Formel und jedes Formelzeichen im Fließtext als LaTeX in $…$, so wie es im Bild steht.\n\
         - Marken wie <b>…</b>, <i>…</i>, <bi>…</bi>, <u>…</u>, <m>…</m>, <c>…</c>, <d>…</d> oder <s>…</s> kennzeichnen Schrift (fett, kursiv, unterstrichen, nicht fett, farbig, andere Farbe, klein). Übernimm jede Marke genau so und setze sie um die Wörter, die in der Übersetzung dem markierten Stück entsprechen. Text in <s>…</s> ist eine Kennung und bleibt wörtlich. Erfinde keine Marken und nimm kein \\textbf oder \\emph: kein LaTeX außerhalb von $…$.\n\
         - Aufzählungszeichen und Nummern am Blockanfang bleiben (•, 1., a)).\n\
         - Übersetze fachlich richtig in der üblichen Fachsprache und knapp: Die Übersetzung soll möglichst nicht länger sein als das Original. Eigennamen, Code, Einheiten und Formeln bleiben. Abkürzungen schreibst du nie aus: Nimm die übliche deutsche Abkürzung oder lass sie stehen (ODE bleibt ODE). Schlüsselwörter von Pseudocode (for, while, do, if, then, else, end, return, Require, Ensure) bleiben englisch.\n\
         - Besteht ein Block nur aus Formel, Zahl oder Name, oder steht er schon in der Zielsprache, bleibt er, wie er ist: Schreibe dann hinter die Nummer nur ein Gleichheitszeichen, zum Beispiel ⟦7⟧ =\n\nBlöcke:\n"
    );
    for (n, b) in blocks {
        p.push_str(&format!("⟦{n}⟧ {}\n", b.text));
    }
    p
}

/// Antwort lesen: Nummer → Übersetzung. Unveränderte Blöcke („=“) fehlen.
/// Text ohne Schriftmarken.
fn unmarked(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (String::with_capacity(s.len()), 0);
    while i < cs.len() {
        match tag_at(&cs[i..]) {
            Some((_, _, len)) => i += len,
            None => {
                out.push(cs[i]);
                i += 1;
            }
        }
    }
    out
}

/// Steht hier eine Schriftmarke? Liefert, ob sie schließt, ihre Buchstaben und ihre Länge.
fn tag_at(cs: &[char]) -> Option<(bool, &[char], usize)> {
    if cs.first() != Some(&'<') {
        return None;
    }
    let close = cs.get(1) == Some(&'/');
    let from = 1 + close as usize;
    let n = cs[from..].iter().take_while(|c| "bisucmde".contains(**c)).count();
    ((1..=4).contains(&n) && cs.get(from + n) == Some(&'>')).then(|| (close, &cs[from..from + n], from + n + 1))
}

fn parse_answer(answer: &str) -> HashMap<usize, String> {
    let mut out = HashMap::new();
    for part in answer.split('⟦').skip(1) {
        let Some((n, text)) = part.split_once('⟧') else { continue };
        let Ok(n) = n.trim().parse::<usize>() else { continue };
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        // „=“ heißt unverändert
        if !text.is_empty() && !text.starts_with('=') {
            out.insert(n, text);
        }
    }
    out
}

fn ask_claude(work: &Path, prompt: &str) -> Result<String, String> {
    let out = crate::platform::command(crate::claude::claude_binary())
        .current_dir(work)
        .arg("-p")
        .arg(prompt)
        .args(["--model", MODEL, "--effort", EFFORT, "--output-format", "text"])
        .args(["--tools", "Read", "--allowedTools", "Read", "--strict-mcp-config", "--disable-slash-commands"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| crate::tr!("Claude Code ließ sich nicht starten: {e}", "Claude Code could not be started: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() || text.trim().is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        let why = err.lines().chain(text.lines()).find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
        return Err(crate::tr!("Claude hat nicht geantwortet: {why}", "Claude did not answer: {why}"));
    }
    Ok(text)
}

// ------------------------------------------------------------------------ Satz

/// Claudes Zeile zu LaTeX für den Fließtext: Sonderzeichen außerhalb von Formeln entschärfen.
/// `None`, wenn etwas darin steht, das den gemeinsamen Lauf stören oder Dateien anfassen könnte.
fn to_tex(s: &str) -> Option<String> {
    const FORBIDDEN: [&str; 20] = [
        "\\input", "\\include", "\\write", "\\openout", "\\openin", "\\read", "\\immediate", "\\csname", "\\catcode", "\\def", "\\let", "\\newcommand", "\\renewcommand",
        "\\usepackage", "\\special", "\\pdf", "\\directlua", "\\loop", "\\begin", "\\end",
    ];
    if FORBIDDEN.iter().any(|f| s.contains(f)) {
        return None;
    }
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 16);
    let (mut math, mut depth, mut prev) = (false, 0i32, ' ');
    // je offener Marke die Zahl ihrer Klammern
    let mut open: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        let escaped = prev == '\\';
        if let Some((close, letters, len)) = tag_at(&cs[i..]).filter(|_| !escaped) {
            if math {
                // in einer Formel hat eine Schriftmarke nichts verloren
            } else if close {
                out.push_str(&"}".repeat(open.pop()?));
            } else {
                if letters == ['s'] && out.ends_with(' ') {
                    // die Kennung bleibt bei ihrem Wort
                    out.pop();
                    out.push('~');
                }
                for l in letters {
                    out.push_str(match l {
                        'b' => "\\textbf{",
                        'i' => "\\emph{",
                        'u' => "\\underline{",
                        'm' => "\\textmd{",
                        's' => "\\gs{",
                        'd' => "\\gcb{",
                        'e' => "\\gcc{",
                        _ => "\\gca{",
                    });
                }
                open.push(letters.len());
            }
            i += len;
            prev = ' ';
            continue;
        }
        i += 1;
        match c {
            '$' if !escaped => math = !math,
            '{' if !escaped => depth += 1,
            '}' if !escaped => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
        match c {
            '%' | '&' | '#' if !escaped => {
                out.push('\\');
                out.push(c);
            }
            '_' if !math && !escaped => out.push_str("\\_"),
            '^' if !math && !escaped => out.push_str("\\^{}"),
            '~' if !math => out.push_str("\\textasciitilde{}"),
            '"' if !math => out.push_str("{\\textquotedbl}"),
            '<' if !math => out.push_str("{\\textless}"),
            '>' if !math => out.push_str("{\\textgreater}"),
            _ => out.push(c),
        }
        prev = if escaped && c == '\\' { ' ' } else { c };
    }
    (!math && depth == 0 && open.is_empty()).then_some(out)
}

/// Ein Block im LaTeX-Lauf: Kasten in den Maßen des Originals, Schrift um `k` verkleinert.
fn tex_item(n: usize, b: &Block, tex: &str, k: f64) -> String {
    // Formelzeichen im Fließtext folgen der Schrift, wie auf Folien üblich
    let family = if b.sans { "\\sffamily\\sansmath" } else { "\\rmfamily" };
    let series = if b.bold { "\\bfseries" } else { "" };
    let shape = if b.italic { "\\itshape" } else { "" };
    let align = match (b.centre, b.justified, b.tail) {
        _ if b.flush.is_some() => "\\raggedleft",
        (Some(_), ..) => "\\centering",
        (None, _, true) => "\\leftskip=0pt plus 1fil\\rightskip=0pt plus -1fil\\parfillskip=0pt plus 2fil",
        (None, true, false) => "",
        (None, false, false) => "\\raggedright",
    };
    let (r, g, bl) = b.color;
    let (sr, sc) = b.small;
    // Marken <s> und <c>, <d>, <e>: kleine Kennung und abweichende Farben, wie im Original
    let mut marks = format!(
        "\\def\\gs#1{{\\mbox{{\\fontsize{{{ss:.3}bp}}{{{p:.3}bp}}\\selectfont\\color[rgb]{{{:.3},{:.3},{:.3}}}#1}}}}",
        sc.0,
        sc.1,
        sc.2,
        ss = b.size * k * sr,
        p = b.pitch * k,
    );
    for (n, name) in ["gca", "gcb", "gcc"].iter().enumerate() {
        let c = b.tints.get(n).copied().unwrap_or(b.color);
        marks.push_str(&format!("\\def\\{name}#1{{{{\\color[rgb]{{{:.3},{:.3},{:.3}}}#1}}}}", c.0, c.1, c.2));
    }
    let font = format!("\\fontsize{{{s:.3}bp}}{{{p:.3}bp}}\\selectfont{family}{series}{shape}\\color[rgb]{{{r:.3},{g:.3},{bl:.3}}}{marks}", s = b.size * k, p = b.pitch * k);
    // erst die Breite auf einer einzigen Zeile messen, dann in den Kasten setzen
    format!(
        "\\typeout{{GRAPHITSTART {n}}}\n\\setbox\\fb\\hbox{{{font}{tex}}}\\typeout{{GRAPHITWIDE {n} \\the\\wd\\fb}}\n\
         \\setbox\\fb\\vbox{{\\hsize={w:.3}bp{font}{align}\
         \\parindent={i:.3}bp\\hangindent={hg:.3}bp\\hangafter=1\\parskip=0pt\\emergencystretch=3em\\tolerance=3000\\hbadness=10000\\leavevmode\\strut {tex}\\strut\\par}}\n\
         \\typeout{{GRAPHITBOX {n} \\the\\wd\\fb\\space\\the\\ht\\fb\\space\\the\\dp\\fb}}\n\
         \\pdfpagewidth=\\dimexpr\\wd\\fb+2bp\\relax\n\\pdfpageheight=\\dimexpr\\ht\\fb+\\dp\\fb+2bp\\relax\n\
         \\shipout\\vbox{{\\kern1bp\\hbox{{\\kern1bp\\box\\fb}}}}\n",
        w = b.room.0,
        i = b.indent * k,
        hg = b.hang,
    )
}

fn tex_document(items: &[(usize, &Block, &str, f64)]) -> String {
    let mut d = crate::latex::preamble();
    d.push_str(
        "\\IfFileExists{lmodern.sty}{\\usepackage{lmodern}}{}\n\\IfFileExists{ngerman.ldf}{\\usepackage[ngerman]{babel}}{}\n\
         \\IfFileExists{sansmath.sty}{\\usepackage{sansmath}}{\\let\\sansmath\\relax}\n\
         \\newsavebox\\fb\n\\hoffset=-1in\n\\voffset=-1in\n\\begin{document}\n",
    );
    for (n, b, tex, k) in items {
        d.push_str(&tex_item(*n, b, tex, *k));
    }
    d.push_str("\\end{document}\n");
    d
}

/// Maße eines Laufs je Block: Höhe des gesetzten Kastens und Breite auf einer einzigen Zeile.
#[derive(Default)]
struct Sizes {
    high: HashMap<usize, f64>,
    wide: HashMap<usize, f64>,
}

/// Einen Lauf setzen. Liefert den Ordner mit `f.pdf` und die Maße der Blöcke.
fn set_run(items: &[(usize, &Block, &str, f64)]) -> Option<(PathBuf, Sizes)> {
    let dir = crate::latex::work_dir()?;
    std::fs::write(dir.join("f.tex"), tex_document(items)).ok()?;
    if !crate::latex::run_latex(&dir, true) {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    let log = String::from_utf8_lossy(&std::fs::read(dir.join("f.log")).ok()?).into_owned();
    let mut sizes = Sizes::default();
    for l in log.lines() {
        let mut f = l.split(' ');
        let (Some(kind), Some(n)) = (f.next(), f.next().and_then(|n| n.parse::<usize>().ok())) else { continue };
        let mut dim = || f.next().and_then(crate::latex::points).map(|v| v * PT);
        match kind {
            "GRAPHITWIDE" => {
                if let Some(w) = dim() {
                    sizes.wide.insert(n, w);
                }
            }
            "GRAPHITBOX" => {
                if let (Some(_), Some(h), Some(d)) = (dim(), dim(), dim()) {
                    sizes.high.insert(n, h + d);
                }
            }
            _ => {}
        }
    }
    Some((dir, sizes))
}

fn view<'a>(blocks: &'a [Block], items: &'a [(usize, String, f64)]) -> Vec<(usize, &'a Block, &'a str, f64)> {
    items.iter().map(|(n, t, k)| (*n, &blocks[*n], t.as_str(), *k)).collect()
}

/// Alle Blöcke setzen und so weit verkleinern, dass jeder in seinen Kasten passt. Schreibt
/// die Satz-Datei nach `dest` und liefert je Block, wo seine Seite hingehört.
fn typeset(blocks: &[Block], texts: &HashMap<usize, String>, fills: &[(f64, f64, f64)], dest: &Path) -> Option<Vec<Patch>> {
    // der Punkt einer Aufzählung wie in LaTeX, nicht das kleinere Zeichen der Textschrift
    let bullet = |t: String| match t.strip_prefix('•') {
        Some(rest) => format!("$\\bullet$~{}", rest.trim_start()),
        None => t,
    };
    let mut items: Vec<(usize, String, f64)> = texts.iter().filter_map(|(n, t)| Some((*n, bullet(to_tex(t).or_else(|| to_tex(&unmarked(t)))?), 1.0))).filter(|(n, ..)| *n < blocks.len()).collect();
    items.sort_by_key(|i| i.0);
    let mut done = set_run(&view(blocks, &items));
    if done.is_none() {
        // ein Block verdirbt den Lauf: jeden einzeln prüfen und die schlechten weglassen
        items.retain(|i| set_run(&view(blocks, std::slice::from_ref(i))).map(|(d, _)| std::fs::remove_dir_all(d)).is_some());
        done = set_run(&view(blocks, &items));
    }
    let (mut dir, mut sizes) = done?;
    // eine einzelne Zeile bleibt eine: so weit verkleinern, dass sie in ihre Breite passt.
    // Erst wenn das zu klein würde, darf sie umbrechen
    let mut narrowed = false;
    for (n, _, k) in items.iter_mut().filter(|i| blocks[i.0].single) {
        let (Some(w), room) = (sizes.wide.get(n), blocks[*n].room.0) else { continue };
        let fit = 0.985 * room / w;
        if *w > room && fit >= ONE_LINE {
            *k = fit;
            narrowed = true;
        }
    }
    if narrowed {
        let _ = std::fs::remove_dir_all(&dir);
        (dir, sizes) = set_run(&view(blocks, &items))?;
    }
    for _ in 0..4 {
        let mut again = false;
        for (n, _, k) in items.iter_mut() {
            let (Some(h), room) = (sizes.high.get(n), blocks[*n].room.1) else { continue };
            if *h > room + 0.5 && *k > SMALLEST + 0.01 {
                // kleinere Schrift braucht weniger Zeilen und niedrigere: Wurzel reicht meist
                *k = (*k * (room / h).sqrt().clamp(0.72, 0.97)).max(SMALLEST);
                again = true;
            }
        }
        if !again {
            break;
        }
        let _ = std::fs::remove_dir_all(&dir);
        (dir, sizes) = set_run(&view(blocks, &items))?;
    }
    // Punkte einer Aufzählung bekommen dieselbe Größe, sonst wirkt die Liste unruhig
    let mut even = false;
    let mut start = 0;
    while start < items.len() {
        let same = |a: usize, b: usize| blocks[a].item && blocks[b].item && b == a + 1 && (blocks[a].size - blocks[b].size).abs() < 0.3;
        let mut end = start;
        while end + 1 < items.len() && same(items[end].0, items[end + 1].0) {
            end += 1;
        }
        let k = items[start..=end].iter().map(|i| i.2).fold(1.0, f64::min);
        for i in &mut items[start..=end] {
            even |= i.2 > k + 1e-6;
            i.2 = k;
        }
        start = end + 1;
    }
    if even {
        let _ = std::fs::remove_dir_all(&dir);
        (dir, sizes) = set_run(&view(blocks, &items))?;
    }
    std::fs::copy(dir.join("f.pdf"), dest).ok()?;
    let _ = std::fs::remove_dir_all(&dir);
    Some(
        items
            .iter()
            .enumerate()
            .map(|(page, (n, _, k))| {
                let b = &blocks[*n];
                let x = match (b.flush, b.centre) {
                    (Some(right), _) => right - b.room.0,
                    (None, Some(c)) => c - b.room.0 / 2.0,
                    (None, None) => b.left,
                };
                // der Kasten beginnt mit einer Stütze: 0,7 Zeilenabstände über der ersten Grundlinie
                let height = sizes.high.get(n).copied().unwrap_or(b.room.1);
                Patch { cover: b.cover, fill: fills[*n], page, at: (x - 1.0, b.baseline - 0.7 * b.pitch * k - 1.0), size: (b.room.0 + 2.0, height + 2.0) }
            })
            .collect(),
    )
}

// ------------------------------------------------------------------------ Ablage

fn store(pdf: &Path) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    pdf.hash(&mut h);
    if let Ok(m) = std::fs::metadata(pdf) {
        m.len().hash(&mut h);
        m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).hash(&mut h);
    }
    glib::user_data_dir().join("graphit").join("uebersetzung").join(format!("{:016x}", h.finish()))
}

fn meta_file(pdf: &Path, idx: usize) -> PathBuf {
    store(pdf).join(format!("s{}.json", idx + 1))
}

fn save(pdf: &Path, idx: usize, name: &str, patches: &[Patch], texts: &HashMap<usize, String>) {
    let rows: Vec<Value> = patches
        .iter()
        .map(|p| json!({"cover": [p.cover.x0, p.cover.y0, p.cover.x1, p.cover.y1], "fill": [p.fill.0, p.fill.1, p.fill.2], "page": p.page, "at": [p.at.0, p.at.1], "size": [p.size.0, p.size.1]}))
        .collect();
    let mut text: Vec<(&usize, &String)> = texts.iter().collect();
    text.sort();
    let text: Vec<Value> = text.into_iter().map(|(n, t)| json!([n, t])).collect();
    let _ = std::fs::write(meta_file(pdf, idx), json!({"stand": VERSION, "sprache": TARGET, "pdf": name, "patches": rows, "text": text}).to_string());
}

/// Schon übersetzte Seite aus der Ablage holen.
pub fn cached(pdf: &Path, idx: usize) -> Option<Arc<Overlay>> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(meta_file(pdf, idx)).ok()?).ok()?;
    if v["sprache"].as_str() != Some(TARGET) || v["stand"].as_u64() != Some(VERSION) {
        return None;
    }
    let file = store(pdf).join(v["pdf"].as_str()?);
    if !file.exists() {
        return None;
    }
    let num = |v: &Value, i: usize| v[i].as_f64();
    let patches = v["patches"]
        .as_array()?
        .iter()
        .filter_map(|p| {
            let (c, f, a, s) = (&p["cover"], &p["fill"], &p["at"], &p["size"]);
            Some(Patch {
                cover: Rect::new(num(c, 0)?, num(c, 1)?, num(c, 2)?, num(c, 3)?),
                fill: (num(f, 0)?, num(f, 1)?, num(f, 2)?),
                page: p["page"].as_u64()? as usize,
                at: (num(a, 0)?, num(a, 1)?),
                size: (num(s, 0)?, num(s, 1)?),
            })
        })
        .collect();
    Some(Arc::new(Overlay { pdf: file, patches }))
}

// ------------------------------------------------------------------------ Ablauf

/// Alles, was der Hintergrund-Thread zum Übersetzen einer Seite braucht.
pub struct Job {
    pdf: PathBuf,
    idx: usize,
    blocks: Vec<Block>,
    fills: Vec<(f64, f64, f64)>,
    work: PathBuf,
}

/// Das Seitenbild: Aus ihm kommen die Farbe hinter jedem Block und alles, was das PDF nicht
/// als Text führt, also Linien unter Überschriften und Rahmen um Begriffe.
struct Pixels {
    data: Vec<u8>,
    stride: usize,
    size: (i32, i32),
    scale: f64,
}

impl Pixels {
    fn px(&self, v: f64, max: i32) -> i32 {
        ((v * self.scale).round() as i32).clamp(0, max - 1)
    }

    fn rgb(&self, x: i32, y: i32) -> (u8, u8, u8) {
        let i = y as usize * self.stride + x as usize * 4;
        // Cairo: BGRA
        (self.data[i + 2], self.data[i + 1], self.data[i])
    }

    /// Liegt hier etwas auf der Fläche der Farbe `fill`?
    fn ink(&self, x: i32, y: i32, fill: (u8, u8, u8)) -> bool {
        if x < 0 || y < 0 || x >= self.size.0 || y >= self.size.1 {
            return false;
        }
        let c = self.rgb(x, y);
        c.0.abs_diff(fill.0).max(c.1.abs_diff(fill.1)).max(c.2.abs_diff(fill.2)) > 48
    }

    /// Häufigste Farbe der Bildpunkte.
    fn common(&self, spots: impl Iterator<Item = (i32, i32)>) -> (f64, f64, f64) {
        // erst der größte Topf grob gerundeter Farben, darin der häufigste genaue Wert:
        // Ein Mittel verschöbe sich durch Kantenglättung und angeschnittenes Papier
        let mut exact: HashMap<(u8, u8, u8), u32> = HashMap::new();
        for (x, y) in spots.filter(|&(x, y)| x >= 0 && y >= 0 && x < self.size.0 && y < self.size.1) {
            *exact.entry(self.rgb(x, y)).or_default() += 1;
        }
        let rough = |c: &(u8, u8, u8)| (c.0 & 0xf0, c.1 & 0xf0, c.2 & 0xf0);
        let mut pots: HashMap<(u8, u8, u8), u32> = HashMap::new();
        for (c, n) in &exact {
            *pots.entry(rough(c)).or_default() += n;
        }
        let Some(best) = pots.into_iter().max_by_key(|p| p.1).map(|p| p.0) else { return (1.0, 1.0, 1.0) };
        let c = exact.into_iter().filter(|(c, _)| rough(c) == best).max_by_key(|p| p.1).map_or((255, 255, 255), |p| p.0);
        (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0)
    }

    fn span(&self, r: &Rect) -> (i32, i32, i32, i32) {
        let (w, h) = self.size;
        (self.px(r.x0, w), self.px(r.y0, h), self.px(r.x1, w), self.px(r.y1, h))
    }

    /// Häufigste Farbe innerhalb von `r`: die Fläche hinter dem Text. Die Schrift selbst belegt
    /// nur einen kleinen Teil. Gemessen wird innen, weil schmale Balken (Fußzeilen) kaum höher
    /// sind als ihr Text und ein Rand außen schon das Papier träfe.
    fn fill(&self, r: &Rect) -> (f64, f64, f64) {
        let (x0, y0, x1, y1) = self.span(r);
        self.common((y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))))
    }

    /// Häufigste Farbe knapp außerhalb von `r`: die Fläche, auf der ein abgedeckter Rahmen lag.
    fn around(&self, r: &Rect) -> (f64, f64, f64) {
        let (x0, y0, x1, y1) = self.span(r);
        let (x0, y0, x1, y1) = (x0 - 2, y0 - 2, x1 + 2, y1 + 2);
        self.common((x0..=x1).flat_map(|x| [(x, y0), (x, y1)]).chain((y0..=y1).flat_map(|y| [(x0, y), (x1, y)])))
    }

    /// Läuft unter dem Textstück `r` eine Linie, die mit ihm beginnt und endet?
    fn underlined(&self, r: &Rect) -> bool {
        let fill = bytes(self.fill(r));
        let (x0, _, x1, _) = self.span(r);
        if x1 - x0 < 8 {
            return false;
        }
        // zwischen Grundlinie und knapp unter den Unterlängen
        let (y0, y1) = (self.px(r.y1 - 0.2 * r.height(), self.size.1), self.px(r.y1 + 0.12 * r.height(), self.size.1));
        (y0..=y1).any(|y| {
            let (mut best, mut run) = (0, 0);
            for x in x0..=x1 {
                run = if self.ink(x, y, fill) { run + 1 } else { 0 };
                best = best.max(run);
            }
            // die Linie endet mit dem Text: Ein Rahmen läuft links weiter
            let beyond = (1.5 * self.scale) as i32 + 1;
            best as f64 >= 0.9 * (x1 - x0) as f64 && !self.ink(x0 - beyond, y, fill) && !self.ink(x1 + beyond, y, fill)
        })
    }

    /// Wie weit muss die Abdeckung an einer Kante wachsen, damit ein Rahmen, dessen Linie die
    /// Kante kreuzt oder auf ihr liegt, ganz verschwindet? `lo..=hi` läuft entlang der Kante,
    /// `out` zeigt nach außen, `max` ist die Grenze. 0, wenn dort kein Rahmen ist oder er nicht endet.
    fn frame_reach(&self, lo: i32, hi: i32, edge: i32, out: i32, max: i32, level: bool, fill: (u8, u8, u8)) -> i32 {
        let ink = |along: i32, across: i32| if level { self.ink(along, across, fill) } else { self.ink(across, along, fill) };
        let thin = (2.5 * self.scale) as i32 + 1;
        let deep = (2.0 * self.scale) as i32;
        let long = (12.0 * self.scale) as i32;
        // runde Ecken: Die Linie darf beim Weiterlaufen etwas zur Seite wandern
        let near = |a: i32, b: i32, across: i32| (a - thin..b + thin).any(|p| ink(p, across));
        let (mut crossing, mut a) = (false, lo);
        while a <= hi && !crossing {
            if !ink(a, edge) {
                a += 1;
                continue;
            }
            let start = a;
            while a <= hi && ink(a, edge) {
                a += 1;
            }
            crossing = if a - start <= thin {
                // eine dünne Linie, die innen wie außen weiterläuft: kein Buchstabe von nebenan
                near(start, a, edge - out * deep) && near(start, a, edge + out)
            } else {
                // eine Linie, die genau auf der Kante liegt
                let count = |across: i32| (start..a).filter(|&p| ink(p, across)).count() as i32;
                // ein Rahmen endet im Bereich mit einer Ecke; eine bloße Linie (Tabelle, Fußnote) ist keiner
                let corner = (a < hi - thin && near(a - 1, a, edge - out * deep)) || (start > lo + thin && near(start, start + 1, edge - out * deep));
                a - start >= long && corner && 2 * count(edge - out * deep) < a - start && 2 * count(edge + out * deep) < a - start
            };
        }
        if !crossing {
            return 0;
        }
        let Some(g) = (1..=max).find(|g| !(lo..=hi).any(|p| ink(p, edge + out * g))) else { return 0 };
        // ein Rahmen endet mit einer langen Linie; die Unterlänge eines Buchstabens nicht
        let longest = |across: i32| {
            let (mut best, mut run) = (0, 0);
            for p in lo..=hi {
                run = if ink(p, across) { run + 1 } else { 0 };
                best = best.max(run);
            }
            best
        };
        // seitlich endet er mit runden Ecken: Das gerade Stück ist kürzer
        let need = if level { long } else { ((hi - lo) / 6).max((4.0 * self.scale) as i32) };
        if (1..=3).any(|back| longest(edge + out * (g - back).max(0)) >= need) { g } else { 0 }
    }

    /// Abdeckung an Linien und Rahmen anpassen. Ein Rahmen, den sie anschneidet, verschwindet
    /// ganz darunter; eine durchlaufende Linie am Rand (Tabelle, Fußnotenstrich) bleibt frei.
    /// `caps`: freier Platz oben, unten, links, rechts bis zum nächsten fremden Zeichen.
    /// Liefert auch, ob ein Rahmen abgedeckt wurde.
    fn grow(&self, cover: Rect, fill: (f64, f64, f64), reach: (f64, f64), caps: [f64; 4]) -> (Rect, bool) {
        let fill = bytes(fill);
        let max = |cap: f64, reach: f64| (cap.min(reach).max(0.0) * self.scale) as i32;
        let (x0, mut y0, x1, mut y1) = self.span(&cover);
        let pt = |v: i32| v as f64 / self.scale;
        let up = self.frame_reach(x0, x1, y0, -1, max(caps[0], reach.0), true, fill);
        let down = self.frame_reach(x0, x1, y1, 1, max(caps[1], reach.0), true, fill);
        if up + down == 0 {
            // kein Rahmen: Linien, die oben oder unten hereinragen und seitlich weiterlaufen, aussparen
            let through = |y: i32| {
                let (mut best, mut run) = (0, 0);
                for x in x0..=x1 {
                    run = if self.ink(x, y, fill) { run + 1 } else { 0 };
                    best = best.max(run);
                }
                5 * best >= 3 * (x1 - x0 + 1) && (self.ink(x0 - 3, y, fill) || self.ink(x1 + 3, y, fill))
            };
            let band = ((y1 - y0) / 4).max((2.0 * self.scale) as i32);
            let mut top = (y0..y0 + band).rev().find(|&y| through(y)).map_or(y0, |y| y + 2);
            let mut bottom = (y1 - band + 1..=y1).find(|&y| through(y)).map_or(y1, |y| y - 2);
            // ragt die Abdeckung über ihre Fläche hinaus (Kasten auf Papier), dort zurücknehmen
            let foreign = |y: i32| {
                let off = (x0..=x1).filter(|&x| {
                    let c = self.rgb(x.clamp(0, self.size.0 - 1), y.clamp(0, self.size.1 - 1));
                    c.0.abs_diff(fill.0).max(c.1.abs_diff(fill.1)).max(c.2.abs_diff(fill.2)) > 5
                });
                2 * off.count() as i32 > x1 - x0
            };
            while top < y0 + band && foreign(top) {
                top += 1;
            }
            while bottom > y1 - band && foreign(bottom) {
                bottom -= 1;
            }
            let (top, bottom) = (if top > y0 { pt(top) } else { cover.y0 }, if bottom < y1 { pt(bottom) } else { cover.y1 });
            // ein Rahmen in der Zeilenhöhe kann seitlich trotzdem herausragen
            let (left, right) = self.sideways(y0, y1, x0, x1, [max(caps[2], reach.1), max(caps[3], reach.1)], fill);
            return (Rect::new(cover.x0.min(pt(x0 - left)), top, cover.x1.max(pt(x1 + right)), bottom), left + right > 0);
        }
        // zwei Bildpunkte Zugabe: Die geglättete Kante der Linie reicht weiter als ihre Farbe
        let more = |g: i32| if g > 0 { g + 2 } else { 0 };
        y0 -= more(up);
        y1 += more(down);
        // erst jetzt kreuzen die waagrechten Linien des Rahmens die Seitenkanten
        let (left, right) = self.sideways(y0, y1, x0, x1, [max(caps[2], reach.1), max(caps[3], reach.1)], fill);
        (Rect::new(cover.x0.min(pt(x0 - left)), cover.y0.min(pt(y0)), cover.x1.max(pt(x1 + right)), cover.y1.max(pt(y1))), true)
    }

    /// Wachstum nach links und rechts, mit Zugabe für die geglättete Kante.
    fn sideways(&self, y0: i32, y1: i32, x0: i32, x1: i32, max: [i32; 2], fill: (u8, u8, u8)) -> (i32, i32) {
        let more = |g: i32| if g > 0 { g + 2 } else { 0 };
        (more(self.frame_reach(y0, y1, x0, -1, max[0], false, fill)), more(self.frame_reach(y0, y1, x1, 1, max[1], false, fill)))
    }
}

fn bytes(c: (f64, f64, f64)) -> (u8, u8, u8) {
    ((c.0 * 255.0).round() as u8, (c.1 * 255.0).round() as u8, (c.2 * 255.0).round() as u8)
}

/// Auf dem Haupt-Thread: Blöcke der Seite bestimmen und das Seitenbild für Claude ablegen.
/// Fehler als Meldung für den Nutzer.
pub fn prepare(pdf: &Path, idx: usize, text: &PageText) -> Result<Job, String> {
    let nothing = || crate::i18n::tl("Auf dieser Seite steht kein Text, der sich übersetzen lässt").to_string();
    let size = crate::render::with_pdf(pdf, |d| d.page(idx as i32).map(|p| p.size())).flatten().ok_or_else(nothing)?;
    let work = glib::user_cache_dir().join("graphit").join("uebersetzung").join(format!("{}-{}", std::process::id(), idx + 1));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    // Seitenbild: breit genug, dass Indizes in Formeln lesbar sind
    let scale = (1500.0 / size.0).clamp(1.0, 3.0);
    let (w, h) = ((size.0 * scale).ceil() as i32, (size.1 * scale).ceil() as i32);
    let mut surf = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).map_err(|e| e.to_string())?;
    {
        let cr = cairo::Context::new(&surf).map_err(|e| e.to_string())?;
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let _ = cr.paint();
        cr.scale(scale, scale);
        // das Original, auch wenn gerade eine Übersetzung darüber liegt
        crate::render::with_pdf(pdf, |d| d.page(idx as i32).map(|p| p.render(&cr)));
    }
    let mut png = std::fs::File::create(work.join("seite.png")).map_err(|e| e.to_string())?;
    surf.write_to_png(&mut png).map_err(|e| e.to_string())?;
    surf.flush();
    let stride = surf.stride() as usize;
    let pixels = Pixels { data: surf.data().map_err(|e| e.to_string())?.to_vec(), stride, size: (w, h), scale };
    let mut blocks = blocks(text, &crate::pdftext::load_fonts(pdf, idx), size, &|r| pixels.underlined(r));
    if !blocks.iter().any(|b| wordy(&b.plain)) {
        let _ = std::fs::remove_dir_all(&work);
        return Err(nothing());
    }
    let mut fills: Vec<(f64, f64, f64)> = blocks.iter().map(|b| pixels.fill(&b.cover)).collect();
    // wem gehört welches Zeichen: Die Abdeckung darf nicht in fremden Text wachsen
    let mut owner = vec![usize::MAX; text.chars.len()];
    for (n, b) in blocks.iter().enumerate() {
        for &i in &b.glyphs {
            owner[i] = n;
        }
    }
    for (n, b) in blocks.iter_mut().enumerate().filter(|(_, b)| wordy(&b.plain)) {
        let c = b.cover;
        let mut caps = [f64::INFINITY; 4];
        for i in (0..text.chars.len()).filter(|&i| owner[i] != n && text.is_glyph(i)) {
            let r = text.rects[i];
            let (beside, stacked) = (r.y0 < c.y1 && r.y1 > c.y0, r.x0 < c.x1 && r.x1 > c.x0);
            if stacked && r.y1 <= c.y0 + 1.0 {
                caps[0] = caps[0].min(c.y0 - r.y1);
            } else if stacked && r.y0 >= c.y1 - 1.0 {
                caps[1] = caps[1].min(r.y0 - c.y1);
            } else if beside && r.x1 <= c.x0 + 1.0 {
                caps[2] = caps[2].min(c.x0 - r.x1);
            } else if beside && r.x0 >= c.x1 - 1.0 {
                caps[3] = caps[3].min(r.x0 - c.x1);
            }
        }
        let framed;
        (b.cover, framed) = pixels.grow(c, fills[n], (0.65 * b.size, size.0), caps);
        if framed {
            // das Innere eines Rahmens ist oft heller als die Fläche, auf der er liegt
            fills[n] = pixels.around(&b.cover);
        }
    }
    Ok(Job { pdf: pdf.to_path_buf(), idx, blocks, fills, work })
}

/// Im Hintergrund: übersetzen lassen, setzen, ablegen.
pub fn run(job: Job) -> Result<Arc<Overlay>, String> {
    let wanted: Vec<(usize, &Block)> = job.blocks.iter().enumerate().filter(|(_, b)| wordy(&b.plain)).collect();
    let answer = ask_claude(&job.work, &prompt(&wanted));
    let _ = std::fs::remove_dir_all(&job.work);
    let mut texts = parse_answer(&answer?);
    // unverändert zurückgegeben (Titel, Namen): Das Original bleibt stehen
    texts.retain(|n, t| job.blocks.get(*n).is_some_and(|b| unmarked(t) != b.plain));
    if texts.is_empty() {
        return Err(crate::i18n::tl("Die Seite ist schon in der Zielsprache oder enthält nur Formeln").to_string());
    }
    let dir = store(&job.pdf);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let name = format!("s{}-{stamp}.pdf", job.idx + 1);
    let failed = || crate::i18n::tl("Der übersetzte Text ließ sich nicht setzen (fehlt pdflatex?)").to_string();
    let patches = typeset(&job.blocks, &texts, &job.fills, &dir.join(&name)).ok_or_else(failed)?;
    if patches.is_empty() {
        return Err(failed());
    }
    save(&job.pdf, job.idx, &name, &patches, &texts);
    Ok(Arc::new(Overlay { pdf: dir.join(name), patches }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_and_words() {
        assert!(starts_item("• Druck"));
        assert!(starts_item("\u{88} Determine"));
        assert!(!starts_item("(see above)"));
        assert!(!starts_item("= 5 bar"));
        assert!(starts_item("2. Aufgabe"));
        assert!(starts_item("a) Teil"));
        assert!(starts_item("(b) Teil"));
        assert!(starts_item("14:Solution update:"));
        assert!(!starts_item("2026: ein Jahr"));
        assert!(!starts_item("Die Aufgabe"));
        assert!(!starts_item("e.g. this"));
        assert!(wordy("the pressure"));
        assert!(!wordy("p(x2) = −ρgx2 + C"));
        assert!(!wordy("sin α = 0"));
        assert!(wordy("Hint:"));
    }

    #[test]
    fn reads_answer() {
        let a = parse_answer("⟦0⟧ Der Druck $p$ steigt.\n⟦1⟧ =\n⟦2⟧ = aus\n⟦3⟧  Zweite\n   Zeile \n");
        assert_eq!(a.len(), 2);
        assert_eq!(a[&0], "Der Druck $p$ steigt.");
        assert_eq!(a[&3], "Zweite Zeile");
    }

    #[test]
    fn marks_become_tex() {
        assert_eq!(to_tex("<ub>Satz 3</ub> <i>Sei</i> $a<b$ <s>Box :: 3.1</s>").unwrap(), "\\underline{\\textbf{Satz 3}} \\emph{Sei} $a<b$~\\gs{Box :: 3.1}");
        assert!(to_tex("<b>offen").is_none());
        assert!(to_tex("zu</b>").is_none());
        assert_eq!(to_tex("a < b <x>").unwrap(), "a {\\textless} b {\\textless}x{\\textgreater}");
        assert_eq!(unmarked("<bi>Runge</bi>-<c>Kutta</c> a<b"), "Runge-Kutta a<b");
    }

    /// Handprobe an einem echten PDF, ohne Fenster:
    /// `GRAPHIT_T_PDF=… GRAPHIT_T_PAGE=37 GRAPHIT_T_OUT=ordner cargo test --release probe -- --ignored --nocapture`
    /// Mit `GRAPHIT_T_RUN=1` wird wirklich übersetzt und das Ergebnis als Bild abgelegt.
    #[test]
    #[ignore]
    fn probe() {
        let pdf = PathBuf::from(std::env::var("GRAPHIT_T_PDF").unwrap());
        let out = PathBuf::from(std::env::var("GRAPHIT_T_OUT").unwrap());
        for page in std::env::var("GRAPHIT_T_PAGE").unwrap().split(',') {
            let idx = page.trim().parse::<usize>().unwrap() - 1;
            let text = crate::pdftext::load(&pdf, idx).unwrap();
            let job = prepare(&pdf, idx, &text).unwrap();
            for (n, b) in job.blocks.iter().enumerate() {
                let kind = format!("{}{}{}{}", if b.bold { "b" } else { "" }, if b.italic { "i" } else { "" }, if b.sans { "s" } else { "" }, if b.justified { "j" } else { "" });
                println!("{n:3} {} {:5.1} [{kind}] x{:.0} y{:.0} w{:.0} h{:.0} hang{:.0} ind{:.0} | {}", if wordy(&b.plain) { "T" } else { "-" }, b.size, b.left, b.cover.y0, b.room.0, b.room.1, b.hang, b.indent, b.text);
            }
            if std::env::var("GRAPHIT_T_RUN").is_err() {
                continue;
            }
            let blocks = job.blocks.clone();
            let o = run(job).unwrap();
            assert!(cached(&pdf, idx).is_some());
            let size = crate::render::with_pdf(&pdf, |d| d.page(idx as i32).unwrap().size()).unwrap();
            let k = 2.0;
            let surf = cairo::ImageSurface::create(cairo::Format::Rgb24, (size.0 * k) as i32, (size.1 * k) as i32).unwrap();
            let cr = cairo::Context::new(&surf).unwrap();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.paint().unwrap();
            cr.scale(k, k);
            crate::render::set_overlay(&pdf, idx, Some(o));
            crate::render::draw_pdf_page(&cr, &pdf, idx, false);
            if std::env::var("GRAPHIT_T_BOXES").is_ok() {
                cr.set_source_rgba(1.0, 0.0, 0.0, 0.5);
                cr.set_line_width(0.4);
                for b in blocks.iter().filter(|b| wordy(&b.plain)) {
                    cr.rectangle(b.cover.x0, b.cover.y0, b.cover.width(), b.cover.height());
                    cr.stroke().unwrap();
                }
            }
            drop(cr);
            surf.write_to_png(&mut std::fs::File::create(out.join(format!("s{page}.png"))).unwrap()).unwrap();
        }
    }

    #[test]
    fn makes_safe_tex() {
        assert_eq!(to_tex("50 % von a_b & $x_2$").unwrap(), "50 \\% von a\\_b \\& $x_2$");
        assert_eq!(to_tex("\\textbf{Druck} $\\rho g$").unwrap(), "\\textbf{Druck} $\\rho g$");
        assert!(to_tex("offen $x").is_none());
        assert!(to_tex("zu } viel").is_none());
        assert!(to_tex("\\input{x}").is_none());
    }
}
