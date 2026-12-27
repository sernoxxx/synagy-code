//! Every word the window shows, in English and German.

#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    En,
    De,
}

pub fn pick(set: &str) -> Lang {
    let from = |v: &str| std::env::var(v).ok().filter(|s| !s.is_empty());
    let l = if set.is_empty() { from("LC_ALL").or_else(|| from("LC_MESSAGES")).or_else(|| from("LANG")).unwrap_or_default() } else { set.into() };
    if l.starts_with("de") { Lang::De } else { Lang::En }
}

macro_rules! words {
    ($($name:ident: $en:literal, $de:literal;)*) => {
        #[allow(non_camel_case_types, dead_code)]
        #[derive(Clone, Copy, PartialEq)]
        pub enum T { $($name),* }
        impl Lang {
            pub fn t(self, t: T) -> &'static str {
                match (t, self) { $((T::$name, Lang::En) => $en, (T::$name, Lang::De) => $de,)* }
            }
        }
    };
}

words! {
    ready: "Ready", "Bereit";
    done: "Done", "Fertig";
    working: "Working", "Arbeitet";
    asks: "Asks you something", "Fragt dich etwas";
    shell: "Terminal", "Terminal";
    edits: "Editing", "Ändert";
    reads: "Reading", "Liest";
    searches: "Searching", "Sucht";
    message: "Message", "Nachricht";
    describe: "Describe the picture", "Bild beschreiben";
    change_it: "What should be different?", "Was soll am Bild anders sein?";
    attach: "Attach a picture", "Bild anhängen";
    make: "Make a picture", "Bild erzeugen";
    wide: "Wide", "Quer";
    square: "Square", "Quadrat";
    tall: "Tall", "Hoch";
    included: "Part of your plan", "Im Abo enthalten";
    per_picture: "Paid per picture", "Kostet pro Bild";
    not_there: "Not set up", "Nicht eingerichtet";
    limits: "Used so far, and when it starts again", "Verbraucht und wann es neu startet";
    no_limits: "Set limits_command in config.toml to see your limits here.", "Mit limits_command in config.toml siehst du hier deine Limits.";
    left: "left", "übrig";
    show_limits: "Show limits", "Limits anzeigen";
    looks: "Appearance", "Aussehen";
    glow: "Light", "Leuchten";
    off: "Off", "Aus";
    calm: "Calm", "Dezent";
    strong: "Strong", "Kräftig";
    glow_words: "New text lights up", "Neuer Text leuchtet";
    size: "Text size", "Schrift";
    small: "Small", "Klein";
    normal: "Normal", "Normal";
    large: "Large", "Groß";
    new_in: "New session in", "Neue Session in";
    other_folder: "Another folder…", "Anderer Ordner …";
    home: "Home", "Persönlicher Ordner";
    beside: "New session beside it", "Neue Session daneben";
    below: "New session below it", "Neue Session darunter";
    only: "Show only this one", "Nur diese zeigen";
    all: "Show all", "Alle zeigen";
    away: "Put away", "Weglegen";
    direct: "Type straight into the terminal", "Direkt ins Terminal tippen";
    field: "Use the text field", "Textfeld benutzen";
    close: "Close session", "Session schließen";
    close_sure: "Really close? It stops right away", "Wirklich schließen? Sie endet sofort";
    insert: "Insert", "Einfügen";
    change: "Change", "Ändern";
    copied: "Copied", "Kopiert";
    empty: "No session yet", "Noch keine Session";
    empty_2: "Alt N opens one", "Alt N öffnet eine";
    no_herdr: "herdr is not installed", "herdr ist nicht installiert";
    no_herdr_2: "Synagy Code shows your herdr sessions. Get it at herdr.dev and start again.", "Synagy Code zeigt deine herdr-Sessions. Hol es dir auf herdr.dev und starte neu.";
    offline: "herdr does not answer. Trying again", "herdr antwortet nicht. Neuer Versuch läuft";
    no_dialog: "No file dialog found (zenity or kdialog)", "Kein Dateidialog gefunden (zenity oder kdialog)";
    no_picture: "The picture could not be made", "Das Bild konnte nicht erzeugt werden";
}
