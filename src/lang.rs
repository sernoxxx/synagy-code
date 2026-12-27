//! Every word the window shows, in English, and in German for those who set it.

#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    En,
    De,
}

/// English, unless the settings say otherwise.
pub fn pick(set: &str) -> Lang {
    if set.starts_with("de") { Lang::De } else { Lang::En }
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
    voice: "Voice input", "Spracheingabe";
    voice_how: "Turn speech into text with", "Sprache in Text umwandeln mit";
    this_computer: "A model on this computer", "Modell auf diesem Computer";
    voice_local: "Free, private, works offline", "Kostenlos, privat, auch ohne Internet";
    voice_get: "Free and private. Click to load 530 MB", "Kostenlos, privat. Klick lädt 530 MB";
    voice_loading: "Loading. Click to stop", "Wird geladen. Klick bricht ab";
    voice_unpacking: "Almost there, unpacking", "Gleich fertig, wird entpackt";
    by_key: "Or with your API key", "Oder mit deinem API-Key";
    per_minute: "Paid per minute", "Kostet pro Minute";
    needs_key: "Key missing", "Key fehlt";
    other_key: "Click again to change the key", "Nochmal klicken ändert den Key";
    key_for: "API key for", "API-Key für";
    key_get: "Get a key", "Key holen";
    key_paste: "Paste the copied key", "Kopierten Key einfügen";
    key_stays: "Copy the key, then click here. It stays on this computer.", "Kopier den Key und klick dann hier. Er bleibt auf diesem Computer.";
    key_saved: "Key saved. Click the microphone and speak", "Key gespeichert. Klick aufs Mikrofon und sprich";
    key_none: "There is no key in the clipboard", "In der Zwischenablage ist kein Key";
    key_wrong: "This key was not accepted", "Der Key wurde nicht angenommen";
    voice_ready: "Voice input is ready. Click the microphone and speak", "Spracheingabe ist bereit. Klick aufs Mikrofon und sprich";
    voice_failed: "The local model could not be installed", "Das lokale Modell konnte nicht installiert werden";
    listening: "Listening", "Hört zu";
    writes: "Writing it down", "Schreibt mit";
    heard_nothing: "Nothing heard. Is the microphone on?", "Nichts gehört. Ist das Mikrofon an?";
    not_heard: "Not written down. The microphone tries again", "Nicht mitgeschrieben. Das Mikrofon versucht es nochmal";
    no_mic: "No recorder found (parec, pw-record or arecord)", "Kein Aufnahmeprogramm gefunden (parec, pw-record oder arecord)";
}
