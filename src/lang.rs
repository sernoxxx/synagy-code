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
    left: "left", "übrig";
    looks: "Appearance", "Aussehen";
    general: "General", "Allgemein";
    motion: "Motion", "Animation";
    agents: "Agents", "Agents";
    limits_tab: "Limits", "Limits";
    language: "Language", "Sprache";
    copy_select: "Copy what the mouse selects", "Mit der Maus Ausgewähltes sofort kopieren";
    accent: "Accent", "Akzent";
    background: "Background", "Hintergrund";
    writing: "Text", "Text";
    cards: "Cards", "Karten";
    terminal_colors: "Terminal colours", "Terminalfarben";
    plain: "Reset the colours", "Farben zurücksetzen";
    speed: "Speed", "Tempo";
    strength: "Strength", "Stärke";
    move_windows: "Windows glide", "Fenster gleiten";
    move_field: "Light follows your typing", "Licht folgt beim Tippen";
    move_hover: "Buttons light up softly", "Buttons leuchten weich auf";
    agent_colors: "A colour for every agent", "Jeder Agent hat seine Farbe";
    installed: "Installed", "Installiert";
    own_agents: "Your own", "Eigene";
    new_agent: "New agent", "Neuer Agent";
    add_agent: "Add an agent", "Agent hinzufügen";
    remove_agent: "Remove this agent", "Agent entfernen";
    remove_sure: "Really remove? Click again", "Wirklich entfernen? Nochmal klicken";
    offer: "Offer for new sessions", "Für neue Sessions anbieten";
    name: "Name", "Name";
    command: "Command", "Befehl";
    color: "Colour", "Farbe";
    limits_of: "Show the limits of", "Limits anzeigen von";
    none: "None", "Keine";
    own_command: "A command of your own", "Eigener Befehl";
    no_numbers: "The command printed no limits", "Der Befehl hat keine Limits ausgegeben";
    install_it: "{} is not installed", "{} ist nicht installiert";
    sign_in: "Sign in once in the terminal with {}", "Melde dich einmal im Terminal mit {} an";
    no_answer: "No answer. Trying again.", "Keine Antwort. Neuer Versuch läuft.";
    key_kept: "Key saved", "Key gespeichert";
    week: "Week", "Woche";
    month: "Month", "Monat";
    tools: "Tools", "Tools";
    glow: "Light", "Leuchten";
    glass: "Glass", "Glas";
    glass_on: "Liquid glass", "Liquid Glass";
    glass_blur: "Blur", "Unschärfe";
    glass_bend: "Refraction", "Lichtbrechung";
    glass_tint: "Tint", "Tönung";
    glass_shine: "Shine", "Glanz";
    glass_back: "Light behind it", "Licht dahinter";
    glass_wander: "The light moves slowly", "Das Licht zieht langsam";
    glass_plain: "Reset the glass", "Glas zurücksetzen";
    glow_words: "New text lights up", "Neuer Text leuchtet";
    size: "Text size", "Schrift";
    new_in: "New session in", "Neue Session in";
    runs: "Running now", "Läuft gerade";
    model: "Model", "Modell";
    effort: "Effort", "Effort";
    search: "Type to search", "Tippen zum Suchen";
    no_model: "Not found", "Nicht gefunden";
    models_loading: "Loading", "Lädt";
    answer_first: "Answer its question first", "Beantworte zuerst seine Frage";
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
    update: "Update", "Update";
    updating: "Updating", "Läuft";
    no_update: "The update did not work", "Das Update hat nicht geklappt";
    no_mic: "No recorder found (parec, pw-record or arecord)", "Kein Aufnahmeprogramm gefunden (parec, pw-record oder arecord)";
}
