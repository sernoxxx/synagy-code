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
    pause: "Dopamine break", "Dopaminpause";
    pause_needs: "The break needs Chrome, Edge, Brave or Chromium", "Die Pause braucht Chrome, Edge, Brave oder Chromium";
    pause_sign: "Sign in", "Anmelden";
    pause_signing: "Sign in in the browser window, then close it", "Melde dich im Browserfenster an und schließ es dann";
    pause_over: "The browser of the break has ended", "Der Browser der Pause wurde beendet";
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
    show_context: "Show how full the context is", "Zeigen, wie voll der Kontext ist";
    notify: "Notifications while the window is not in front", "Benachrichtigungen, wenn das Fenster nicht vorne ist";
    asks_you: "{} asks you something", "{} fragt dich etwas";
    is_done: "{} is done", "{} ist fertig";
    ctrl: "Ctrl", "Strg";
    open: "Open", "Öffnen";
    quick: "Quick commands", "Schnellbefehle";
    quick_none: "Buttons above the text field that send a message with one click, or with Ctrl 1 to 9.", "Buttons über dem Textfeld, die mit einem Klick oder Strg 1 bis 9 eine Nachricht senden.";
    quick_how: "Hover shows what a button sends, Shift and a click puts it into the text field, a right click changes it. Drag the buttons to sort them.", "Drüberfahren zeigt, was ein Button sendet, Umschalt und Klick legt es ins Textfeld, ein Rechtsklick ändert ihn. Zum Sortieren die Buttons ziehen.";
    quick_slot: "Write {} where the text from the text field belongs, for example: Explain {} in simple words.", "Schreib {} dorthin, wo der Text aus dem Textfeld hingehört, zum Beispiel: Erklär {} in einfachen Worten.";
    quick_keep: "Save as quick command", "Als Schnellbefehl merken";
    quick_yours: "Yours", "Deine";
    quick_new: "New quick command", "Neuer Schnellbefehl";
    quick_add: "Add a quick command", "Schnellbefehl hinzufügen";
    quick_text: "Message", "Nachricht";
    quick_name: "Button", "Button";
    quick_send: "Send it right away", "Sofort senden";
    quick_remove: "Remove this quick command", "Schnellbefehl entfernen";
    q_check: "Check that again", "Prüf das nochmal";
    q_check_2: "Check your last change again. Look for mistakes, and fix what you find.", "Prüf deine letzte Änderung nochmal. Such nach Fehlern und behebe, was du findest.";
    q_tests: "Run the tests", "Tests laufen lassen";
    q_tests_2: "Run the tests that belong to this change and fix what fails.", "Lass die passenden Tests laufen und behebe, was scheitert.";
    q_simple: "Explain it simply", "Erklär es einfach";
    q_simple_2: "Explain in simple words what you just did and what I should look at.", "Erklär in einfachen Worten, was du gerade gemacht hast und was ich mir ansehen soll.";
    q_go: "Go on", "Mach weiter";
    q_go_2: "Go on until it is finished.", "Mach weiter, bis es fertig ist.";
    q_plan: "Plan first", "Erst planen";
    q_plan_2: "Make a short plan for this and wait for my yes before you change anything: {}", "Mach dafür einen kurzen Plan und warte auf mein Ja, bevor du etwas änderst: {}";
    q_open: "What is left?", "Was ist offen?";
    q_open_2: "What is still open? List it briefly, the most important first.", "Was ist noch offen? Liste es kurz auf, das Wichtigste zuerst.";
    q_commit: "Commit", "Commit";
    q_commit_2: "Commit this with a short, clear message.", "Committe das mit einer kurzen, klaren Nachricht.";
    q_compact: "Free up context", "Kontext freimachen";
    q_compact_2: "/compact", "/compact";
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
    follow: "It follows the mouse", "Es folgt der Maus";
    sway: "How far", "Wie weit";
    pace: "How fast", "Wie schnell";
    light_field: "Light of the text field", "Licht im Textfeld";
    light_behind: "Light behind the glass", "Licht hinter dem Glas";
    light_asks: "An agent asks", "Agent fragt etwas";
    quiet: "Quiet text", "Leiser Text";
    ready_made: "Ready-made", "Vorschläge";
    sets: "Sets", "Sets";
    single: "Single colours", "Einzelne Farben";
    single_reset: "Reset the single colours", "Einzelne Farben zurücksetzen";
    c_black: "Black", "Schwarz";
    c_red: "Red", "Rot";
    c_green: "Green", "Grün";
    c_yellow: "Yellow", "Gelb";
    c_blue: "Blue", "Blau";
    c_magenta: "Magenta", "Magenta";
    c_cyan: "Cyan", "Cyan";
    c_white: "White", "Weiß";
    bright: "bright", "hell";
    sounds: "Sounds", "Sounds";
    sounds_on: "Sounds", "Sounds";
    volume: "Volume", "Lautstärke";
    sound_done: "An agent is done", "Agent ist fertig";
    sound_asks: "An agent asks something", "Agent fragt etwas";
    sound_sent: "Message sent", "Nachricht abgeschickt";
    sound_voice: "Recording starts and stops", "Aufnahme an und aus";
    sound_error: "API error", "API-Fehler";
    sound_limit: "Limit reached", "Limit erreicht";
    sound_picture: "Picture finished", "Bild fertig";
    sound_session: "Session changes its place", "Session wechselt den Platz";
    sound_window: "Menus open", "Menüs öffnen sich";
    sound_button: "Buttons", "Buttons";
    sound_typing: "Typing", "Tippen";
    boost: "Prompt Boost", "Prompt Boost";
    boost_on: "Rewrite my messages", "Meine Nachrichten umschreiben";
    boost_itself: "{} already does this with your own hook, so its messages stay as they are.", "{} macht das schon mit deinem eigenen Hook, darum bleiben Nachrichten dort unverändert.";
    boost_which: "Which ones", "Welche";
    gate_model: "A model decides", "Modell entscheidet";
    gate_rule: "Only long ones", "Nur lange";
    gate_all: "All", "Alle";
    decider: "Deciding model", "Modell dafür";
    from: "Has to be sure", "Muss sicher sein";
    decider_key: "Without an OpenRouter key only long messages are rewritten.", "Ohne OpenRouter-Key werden nur lange Nachrichten umgeschrieben.";
    writer: "Rewrite with", "Umschreiben mit";
    by_plan: "With your plan", "Über dein Abo";
    by_api: "With an API key", "Über einen API-Key";
    model_id: "Model ID", "Modell-ID";
    effort_own: "Auto", "Auto";
    how: "How", "Art";
    mode_english: "Clear English", "Klares Englisch";
    mode_english_2: "The same request, cleaned up and well laid out", "Gleicher Auftrag, sauber formuliert und gegliedert";
    mode_precise: "Precise", "Präzise";
    mode_precise_2: "Names the target and the result", "Nennt Ziel und Ergebnis";
    mode_brief: "Brief", "Briefing";
    mode_brief_2: "Goal, done, assume, not", "Ziel, fertig wenn, Annahmen, nicht";
    mode_context: "Spelled out", "Ausführlich";
    mode_context_2: "Says what you left unsaid", "Ergänzt, was du nur meinst";
    mode_grammar: "Grammar only", "Nur Grammatik";
    mode_grammar_2: "Fixes mistakes, changes nothing else", "Behebt Fehler, ändert sonst nichts";
    level: "How far", "Wie stark";
    level_lite: "A little", "Wenig";
    level_full: "More", "Mehr";
    level_ultra: "Most", "Am meisten";
    write_in: "Language", "Sprache";
    as_typed: "As typed", "Wie getippt";
    wishes: "Your wishes", "Deine Wünsche";
    wishes_hint: "Prefer the smallest change", "Lieber die kleinste Änderung";
    names: "Names", "Namen";
    boost_context: "It sees the end of the conversation", "Es sieht das Ende der Unterhaltung";
    boost_review: "Let me read it before it is sent", "Vor dem Senden zeigen";
    boost_look: "Read it, then press Enter", "Lies es und drück dann Enter";
    boost_undo: "Take my own words", "Meine Worte nehmen";
    boost_failed: "Sent as you typed it", "So gesendet, wie du es getippt hast";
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
    offline: "The server does not answer. Trying again", "Der Server antwortet nicht. Neuer Versuch läuft";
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
