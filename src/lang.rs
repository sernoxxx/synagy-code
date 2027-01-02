//! Every word the window shows: here in English and German, in assets/lang in every other language.

use std::collections::HashMap;
use std::sync::OnceLock;

/// A language of the window, by its place in the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lang(usize);

/// Its code, its own name, and its English name for a computer that has no font for it.
pub const ALL: [(&str, &str, &str); 31] = [
    ("en", "English", "English"),
    ("de", "Deutsch", "German"),
    ("es", "Español", "Spanish"),
    ("fr", "Français", "French"),
    ("it", "Italiano", "Italian"),
    ("pt", "Português (Brasil)", "Portuguese (Brazil)"),
    ("nl", "Nederlands", "Dutch"),
    ("pl", "Polski", "Polish"),
    ("cs", "Čeština", "Czech"),
    ("sv", "Svenska", "Swedish"),
    ("da", "Dansk", "Danish"),
    ("nb", "Norsk bokmål", "Norwegian"),
    ("fi", "Suomi", "Finnish"),
    ("ro", "Română", "Romanian"),
    ("hu", "Magyar", "Hungarian"),
    ("el", "Ελληνικά", "Greek"),
    ("uk", "Українська", "Ukrainian"),
    ("ru", "Русский", "Russian"),
    ("tr", "Türkçe", "Turkish"),
    ("ar", "العربية", "Arabic"),
    ("fa", "فارسی", "Persian"),
    ("he", "עברית", "Hebrew"),
    ("hi", "हिन्दी", "Hindi"),
    ("bn", "বাংলা", "Bengali"),
    ("th", "ไทย", "Thai"),
    ("vi", "Tiếng Việt", "Vietnamese"),
    ("id", "Bahasa Indonesia", "Indonesian"),
    ("ja", "日本語", "Japanese"),
    ("ko", "한국어", "Korean"),
    ("zh-Hans", "简体中文", "Chinese (Simplified)"),
    ("zh-Hant", "繁體中文", "Chinese (Traditional)"),
];
macro_rules! files {
    ($($code:literal)*) => { [$(include_str!(concat!("../assets/lang/", $code, ".toml"))),*] };
}
/// In the order of the list, without the first two.
const FILES: [&str; ALL.len() - 2] = files!("es" "fr" "it" "pt" "nl" "pl" "cs" "sv" "da" "nb" "fi" "ro" "hu" "el" "uk" "ru" "tr" "ar" "fa" "he" "hi" "bn" "th" "vi" "id" "ja" "ko" "zh-Hans" "zh-Hant");

/// The language of the settings, or without one that of the computer. English for one that is not in the list.
pub fn pick(set: &str) -> Lang {
    if set.trim().is_empty() { sys_locale::get_locales().find_map(|l| find(&l)).unwrap_or(Lang::En) } else { find(set).unwrap_or(Lang::En) }
}

/// The languages of the computer, the most important one first. Nobody speaks more than a few of a long list.
pub fn of_computer() -> &'static [Lang] {
    static OWN: OnceLock<Vec<Lang>> = OnceLock::new();
    OWN.get_or_init(|| sys_locale::get_locales().filter_map(|l| find(&l)).take(2).collect())
}

/// The language that is spoken, if one was chosen.
pub fn spoken(set: &str) -> Option<Lang> {
    find(set)
}

/// Understands the ways systems write it: "de", "de_DE.UTF-8", "zh-TW", "nn-NO".
fn find(code: &str) -> Option<Lang> {
    let code = code.trim().split(['.', '@']).next()?.replace('_', "-").to_lowercase();
    let mut parts = code.split('-');
    let own = match parts.next()? {
        "zh" | "yue" => if parts.any(|p| matches!(p, "hant" | "tw" | "hk" | "mo")) || code.starts_with("yue") { "zh-Hant" } else { "zh-Hans" },
        "no" | "nn" => "nb",
        "iw" => "he",
        "in" => "id",
        c => return ALL.iter().position(|l| l.0 == c).map(Lang),
    };
    ALL.iter().position(|l| l.0 == own).map(Lang)
}

#[allow(non_upper_case_globals)]
impl Lang {
    pub const En: Lang = Lang(0);
    pub const De: Lang = Lang(1);

    pub fn all() -> impl Iterator<Item = Lang> {
        (0..ALL.len()).map(Lang)
    }
    pub fn code(self) -> &'static str {
        ALL[self.0].0
    }
    pub fn name(self) -> &'static str {
        ALL[self.0].1
    }
    pub fn english(self) -> &'static str {
        ALL[self.0].2
    }
    /// What stands before the tenths of a number.
    pub fn point(self) -> char {
        if ["en", "ar", "fa", "he", "hi", "bn", "th", "ja", "ko", "zh-Hans", "zh-Hant"].contains(&self.code()) { '.' } else { ',' }
    }
    /// Short names of the days. The world began on a Thursday.
    pub fn day(self, i: usize) -> &'static str {
        self.t(T::days).split(' ').nth(i).unwrap_or("")
    }
    pub fn t(self, t: T) -> &'static str {
        self.words()[t as usize]
    }
    pub fn words(self) -> &'static [&'static str] {
        static READ: [OnceLock<Vec<&'static str>>; ALL.len()] = [const { OnceLock::new() }; ALL.len()];
        match self {
            Lang::En => EN,
            Lang::De => DE,
            // What nobody has translated yet stays English.
            l => READ[l.0].get_or_init(|| {
                let own = read(FILES[l.0 - 2]);
                KEYS.iter().zip(EN).map(|(k, en)| own.get(*k).map_or(*en, |t| t.clone().leak())).collect()
            }),
        }
    }
}

fn read(file: &str) -> HashMap<String, String> {
    toml::from_str(file).unwrap_or_default()
}

macro_rules! words {
    ($($name:ident: $en:literal, $de:literal;)*) => {
        #[allow(non_camel_case_types, dead_code)]
        #[derive(Clone, Copy, PartialEq)]
        pub enum T { $($name),* }
        const KEYS: &[&str] = &[$(stringify!($name)),*];
        const EN: &[&str] = &[$($en),*];
        const DE: &[&str] = &[$($de),*];
    };
}

words! {
    days: "Thu Fri Sat Sun Mon Tue Wed", "Do Fr Sa So Mo Di Mi";
    ready: "Ready", "Bereit";
    done: "Done", "Fertig";
    working: "Working", "Arbeitet";
    asks: "Asks you something", "Fragt dich etwas";
    shell: "Terminal", "Terminal";
    check: "Visual check", "Sichtcheck";
    check_ref: "Reference", "Vorlage";
    check_out: "Result", "Ergebnis";
    check_ref_sub: "How it should look", "So soll es aussehen";
    check_out_sub: "What you want to check", "Das willst du prüfen";
    check_drop: "Drop a picture or a video here, or click", "Bild oder Video hierher ziehen oder klicken";
    check_add: "Add to compare", "Zum Vergleichen";
    check_pair: "Side by side", "Nebeneinander";
    check_slide: "Slider", "Schieber";
    check_over: "Overlay", "Übereinander";
    check_differ: "Difference", "Unterschied";
    check_same: "looks the same", "sieht gleich aus";
    check_places: "Places", "Stellen";
    check_moments: "Moments", "Momente";
    check_none: "Nothing stands out", "Nichts Auffälliges";
    check_3: "Obvious", "Deutlich";
    check_2: "Visible", "Sichtbar";
    check_1: "Detail", "Kleinigkeit";
    check_still: "Stands still", "Steht still";
    check_double: "Doubled pictures", "Doppelte Bilder";
    check_flash: "A picture flashes up", "Ein Bild blitzt auf";
    check_flicker: "Flickers", "Flackert";
    check_black: "Black", "Schwarz";
    check_cut: "Cut", "Schnitt";
    check_differs: "Looks different", "Sieht anders aus";
    check_lighter: "lighter", "heller";
    check_darker: "darker", "dunkler";
    check_warmer: "warmer", "wärmer";
    check_cooler: "cooler", "kühler";
    check_right: "further right", "weiter rechts";
    check_left: "further left", "weiter links";
    check_lower: "lower", "tiefer";
    check_higher: "higher", "höher";
    check_later: "later", "später";
    check_earlier: "earlier", "früher";
    check_format: "Other proportions", "Anderes Seitenverhältnis";
    check_frame: "Picture", "Bild";
    check_looking: "Looking through the video", "Sieht das Video durch";
    check_give: "Put into the message", "In die Nachricht";
    check_copy: "Copy what was found", "Befunde kopieren";
    check_needs: "Videos need ffmpeg", "Videos brauchen ffmpeg";
    check_bad: "This file cannot be shown", "Diese Datei lässt sich nicht zeigen";
    compare: "Compare", "Vergleichen";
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
    limits_show: "Show in bar", "In der Leiste";
    highest: "Highest", "Höchstes";
    pace_until: "Too fast, lasts only until {}", "Zu schnell, reicht nur bis {}";
    pace_fits: "At this pace it lasts just right", "Bei diesem Tempo reicht es genau";
    pace_spare: "Room to spare, about {} % will be left", "Noch Luft, etwa {} % bleiben übrig";
    left: "left", "übrig";
    spent: "used this month", "diesen Monat verbraucht";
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
    feel: "User experience", "User Experience";
    features: "Features", "Funktionen";
    toolbar: "Toolbar", "Leiste";
    tools_how: "Drag the buttons in the bar at the bottom right to sort them. The one for the settings always stays there.", "Zum Sortieren die Buttons in der Leiste unten rechts ziehen. Der für die Einstellungen bleibt immer da.";
    tool_size: "Window size", "Fenstergröße";
    tool_new: "New session", "Neue Session";
    looks: "Appearance", "Aussehen";
    general: "General", "Allgemein";
    motion: "Motion", "Animation";
    agents: "Agents", "Agents";
    limits_tab: "Limits", "Limits";
    language: "Language", "Sprache";
    as_computer: "Like the computer", "Wie der Computer";
    no_font: "Needs a font that this computer does not have", "Braucht eine Schrift, die auf diesem Computer fehlt";
    copy_select: "Copy what the mouse selects", "Mit der Maus Ausgewähltes sofort kopieren";
    programs_ask: "Programs may ask in their session", "Programme dürfen in ihrer Sitzung nachfragen";
    accent: "Accent", "Akzent";
    background: "Background", "Hintergrund";
    walls: "Background pictures", "Hintergrundbilder";
    wall_none: "No picture", "Kein Bild";
    wall_add: "Add a picture", "Bild hinzufügen";
    wall_how: "Add pictures of your own with the plus. Each one keeps its own settings.", "Mit dem Plus fügst du eigene Bilder hinzu. Jedes behält seine eigenen Einstellungen.";
    wall_this: "This picture", "Dieses Bild";
    wall_size: "Size", "Größe";
    wall_fill: "Fill the window", "Fenster füllen";
    wall_whole: "Whole picture", "Ganzes Bild";
    wall_zoom: "Zoom", "Zoom";
    wall_x: "Left or right", "Links oder rechts";
    wall_y: "Up or down", "Oben oder unten";
    wall_opacity: "Opacity", "Deckkraft";
    wall_colour: "Saturation", "Sättigung";
    wall_cover: "Cover behind text", "Abdeckung hinter Text";
    wall_light: "Light over it", "Licht darüber";
    wall_reset: "Reset this picture", "Bild zurücksetzen";
    wall_remove: "Remove this picture", "Bild entfernen";
    wall_bad: "This picture could not be read", "Dieses Bild konnte nicht gelesen werden";
    links: "Links", "Links";
    link_opened: "Opened {}", "{} geöffnet";
    link_gone: "This file is not there any more", "Diese Datei gibt es nicht mehr";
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
    missing: "Agent missing?", "Fehlt ein Agent?";
    missing_why: "An agent is offered as soon as its command is found, the one you would type in a terminal. A desktop app alone is not enough.", "Ein Agent wird angeboten, sobald sein Befehl gefunden wird, also der, den du im Terminal eintippst. Eine Desktop-App allein reicht nicht.";
    missing_wsl: "Agents inside WSL are not found. Install them on Windows itself.", "Agents in WSL werden nicht gefunden. Installiere sie unter Windows selbst.";
    missing_list: "Not found, and the command looked for", "Nicht gefunden, und der gesuchte Befehl";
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
    corners: "Round corners", "Runde Ecken";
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
    text_field: "Text field", "Textfeld";
    field_frame: "Frame of its own", "Eigener Rahmen";
    field_fade: "Soft transition", "Weicher Übergang";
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
    ultracode: "Several agents work on every task. Uses much more of your limit.", "Mehrere Agents arbeiten an jeder Aufgabe. Verbraucht viel mehr von deinem Limit.";
    fast: "Answers faster. Uses more of your limit.", "Antwortet schneller. Verbraucht mehr von deinem Limit.";
    persistent: "Keeps working on long tasks by itself, until you turn it off.", "Arbeitet an langen Aufgaben von selbst weiter, bis du es ausschaltest.";
    search: "Type to search", "Tippen zum Suchen";
    no_model: "Not found", "Nicht gefunden";
    models_loading: "Loading", "Lädt";
    answer_first: "Answer its question first", "Beantworte zuerst seine Frage";
    ask_next: "Next", "Weiter";
    ask_send: "Send answer", "Antwort senden";
    ask_more: "More answers", "Weitere Antworten";
    ask_ready: "Send these answers?", "Diese Antworten senden?";
    ask_own: "Or write your own answer", "Oder schreib eine eigene Antwort";
    ask_instead: "No, and what to do instead", "Nein, und was stattdessen";
    secret_ask: "{} is needed", "{} wird gebraucht";
    secret_type: "Type or paste it here", "Hier eintippen oder einfügen";
    secret_safe: "It goes straight into the file, not into the chat.", "Der Wert geht direkt in die Datei, nicht in den Chat.";
    secret_save: "Save", "Speichern";
    vault: "Vault", "Vault";
    vault_why: "Keys and passwords lie here encrypted, on this computer only. Agents can use them after you said yes, but they never see a key of an API or for SSH, and nobody can have them shown.", "Schlüssel und Passwörter liegen hier verschlüsselt, nur auf diesem Computer. Agenten dürfen sie nach deinem Ja benutzen, sehen API- und SSH-Schlüssel aber nie. Auch du kannst sie nicht anzeigen lassen.";
    vault_password: "Password", "Passwort";
    vault_again: "Once more", "Nochmal";
    vault_make: "Create the vault", "Vault anlegen";
    vault_short: "It needs at least 8 characters, and both have to be the same", "Mindestens 8 Zeichen, und beide müssen gleich sein";
    vault_wrong: "That is not right", "Das stimmt nicht";
    vault_ask: "The vault is locked", "Der Vault ist gesperrt";
    vault_open: "Unlock", "Entsperren";
    vault_phone: "Unlock with the phone", "Mit dem Handy entsperren";
    vault_connect: "Connect a phone or security key", "Handy oder Sicherheitsschlüssel verbinden";
    vault_normal: "Normal", "Normal";
    vault_auto: "Use without asking", "Ohne Nachfrage benutzen";
    vault_deep: "Deep", "Tief";
    vault_deep_why: "For the keys of APIs. Only your phone or a security key opens it, so there is no password to forget.", "Für API-Schlüssel. Nur dein Handy oder ein Sicherheitsschlüssel öffnet sie, also kannst du kein Passwort vergessen.";
    vault_code: "Emergency code", "Notfallcode";
    vault_lock: "Lock now", "Jetzt sperren";
    vault_change: "Another password", "Anderes Passwort";
    vault_api: "Add an API key", "API-Schlüssel hinzufügen";
    vault_ssh: "Add an SSH key", "SSH-Schlüssel hinzufügen";
    vault_pass: "Add a password", "Passwort hinzufügen";
    vault_host: "Only for this server", "Nur für diesen Server";
    vault_key: "Key", "Schlüssel";
    vault_new: "New value", "Neuer Wert";
    vault_drop: "Remove from the vault", "Aus dem Vault entfernen";
    vault_kept: "Saved", "Gespeichert";
    vault_bad: "The vault cannot take it like this. Look at the name, the server and the key", "So kann der Vault das nicht nehmen. Prüf Name, Server und Schlüssel";
    vault_key_locked: "This key has a password of its own. Create a new one here instead", "Dieser Schlüssel hat ein eigenes Passwort. Leg hier lieber einen neuen an";
    vault_hint: "Copy a hint for your agents", "Hinweis für deine Agenten kopieren";
    vault_use: "Use {} from the vault?", "{} aus dem Vault benutzen?";
    vault_sign: "Sign in with the SSH key {}?", "Mit dem SSH-Schlüssel {} anmelden?";
    vault_is_for: "Is {} a key for {}?", "Ist {} ein Schlüssel für {}?";
    vault_only: "Only goes to {}", "Geht nur an {}";
    vault_real: "The program gets the real value, and could show it.", "Das Programm bekommt den echten Wert und könnte ihn anzeigen.";
    vault_stay: "For this session", "Für diese Sitzung";
    vault_safe: "It goes into the vault, not into the chat.", "Der Wert geht in den Vault, nicht in den Chat.";
    vault_twice: "Something else opened this page too, so it no longer counts. Begin again in Synagy Code", "Diese Seite wurde noch einmal geöffnet und gilt nicht mehr. Fang in Synagy Code neu an";
    vault_import: "Take over your keys", "Deine Schlüssel übernehmen";
    vault_import_why: "Finds the keys that you have in files such as .env, in ~/.ssh and in exports of password managers. You see names and places, but no value.", "Findet die Schlüssel, die du in Dateien wie .env, in ~/.ssh und in Exporten von Passwortmanagern hast. Du siehst Namen und Orte, aber keine Werte.";
    vault_import_what: "The tick puts a key into the vault, the cross takes it out again. The files stay as they are.", "Mit dem Haken kommt ein Schlüssel in den Vault, mit dem Kreuz wieder heraus. Die Dateien bleiben, wie sie sind.";
    vault_find_ask: "Look for the keys that you have in files?", "Nach den Schlüsseln suchen, die du in Dateien hast?";
    vault_find: "Search", "Suchen";
    vault_finding: "Searching …", "Sucht …";
    vault_none: "There is nothing here that is not in the vault already", "Hier ist nichts, was nicht schon im Vault liegt";
    vault_no_host: "Which server?", "Welcher Server?";
    vault_later: "For a key without a server, the vault asks you as soon as an agent uses it for the first time.", "Bei Schlüsseln ohne Server fragt dich der Vault, sobald ein Agent sie zum ersten Mal benutzt.";
    vault_guess: "This server is only a proposal, perhaps from an agent. Take it only if you know it.", "Dieser Server ist nur ein Vorschlag, vielleicht von einem Agenten. Nimm ihn nur, wenn du ihn kennst.";
    vault_choose: "Choose it", "Auswählen";
    vault_is_pass: "It has no server", "Er hat keinen Server";
    vault_web: "Passwords for websites", "Passwörter für Webseiten";
    vault_all: "Take over everything ({})", "Alles übernehmen ({})";
    vault_in: "In the vault", "Im Vault";
    vault_fits: "Found in the vault. The tick uses it", "Im Vault gefunden. Mit dem Haken verwenden";
    vault_used: "From the vault", "Aus dem Vault";
    vault_shut: "The vault is closed. Click to open it", "Der Vault ist zu. Ein Klick öffnet ihn";
    vault_unused: "Do not use it any more", "Nicht mehr verwenden";
    vault_leave: "Take nothing over", "Nichts übernehmen";
    vault_took: "In the vault now: {}", "Jetzt im Vault: {}";
    vault_seen: "Make these new at their provider, because they stood in a conversation or in what a shell remembers: {}", "Erneuere diese beim Anbieter, denn sie standen in einem Chat oder im Verlauf einer Shell: {}";
    vault_old: "Old files", "Alte Dateien";
    vault_old_why: "As long as the values stand there, every program can read them. But whatever runs without you still needs its file.", "Solange die Werte dort stehen, kann jedes Programm sie lesen. Was ohne dich läuft, braucht seine Datei aber noch.";
    vault_clean: "Take the values out of {}", "Werte aus {} entfernen";
    vault_delete: "Delete all of {}", "{} ganz löschen";
    vault_left: "One of the values still stands somewhere in there. Have a look yourself", "Einer der Werte steht dort noch an anderer Stelle. Sieh selbst nach";
    ssh_new: "Create a new key", "Neuen Schlüssel erstellen";
    ssh_copy: "Copy the public key", "Öffentlichen Schlüssel kopieren";
    ssh_stays: "The file stays where it is. Delete it once the key works from the vault.", "Die Datei bleibt liegen. Lösch sie, sobald der Schlüssel aus dem Vault funktioniert.";
    phone_title: "Confirm with your phone", "Bestätige mit deinem Handy";
    phone_text: "Choose the phone, scan the code and confirm. A security key works too. It may ask twice.", "Wähl das Handy, scann den Code und bestätige. Ein Sicherheitsschlüssel geht auch. Es kann zweimal fragen.";
    phone_go: "Continue", "Weiter";
    phone_done: "The vault is open", "Der Vault ist offen";
    phone_close: "You can close this page.", "Du kannst diese Seite schließen.";
    phone_cannot: "That did not work. Try again, or with another phone, browser or security key.", "Das hat nicht geklappt. Versuch es nochmal oder mit einem anderen Handy, Browser oder Sicherheitsschlüssel.";
    phone_code: "Print this code", "Druck diesen Code aus";
    phone_code_text: "It opens the vault if you lose your phone. It is shown only now, and an older one no longer works.", "Er öffnet den Vault, falls du dein Handy verlierst. Er steht nur jetzt hier, und ein älterer gilt nicht mehr.";
    phone_print: "Print", "Drucken";
    secret_failed: "It could not be saved", "Speichern hat nicht geklappt";
    yes: "Yes", "Ja";
    no: "No", "Nein";
    ask_words: "Write your answer", "Schreib deine Antwort";
    queue_waits: "Waits", "Wartet";
    queue_now: "Send now", "Jetzt senden";
    queue_back: "Edit", "Ändern";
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
    whats_new: "New in version {}", "Neu in Version {}";
    got_it: "Got it", "Alles klar";
    all_versions: "All versions", "Alle Versionen";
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
    spoken: "You speak", "Du sprichst";
    spoken_any: "Any language", "Jede Sprache";
    spoken_why: "Without a choice the language is recognised by itself. If that goes wrong, choose yours here.", "Ohne Auswahl wird die Sprache von selbst erkannt. Klappt das nicht, wähl hier deine aus.";
    voice_how: "Turn speech into text with", "Sprache in Text umwandeln mit";
    voice_local: "Free, private, works offline", "Kostenlos, privat, auch ohne Internet";
    voice_get: "Free and private. Click to load {} MB", "Kostenlos, privat. Klick lädt {} MB";
    voice_older: "The model you had before", "Dein bisheriges Modell";
    voice_newer: "TinyASR is new", "TinyASR ist neu";
    voice_newer_why: "You still have {}. TinyASR is much smaller, and you see every word while you speak. Do you want to switch?", "Du hast noch {}. TinyASR ist viel kleiner, und du siehst jedes Wort schon beim Sprechen. Möchtest du wechseln?";
    voice_newer_yes: "Yes, use TinyASR", "Ja, TinyASR benutzen";
    voice_newer_get: "Loads {} MB", "Lädt {} MB";
    voice_newer_no: "No, keep {}", "Nein, {} behalten";
    voice_newer_later: "You can still switch in the settings", "Wechseln geht später in den Einstellungen";
    voice_learns: "Loading this language once: {}", "Diese Sprache wird einmal geladen: {}";
    voice_loading: "Loading. It is used as soon as it is there", "Wird geladen. Sobald es da ist, wird es benutzt";
    voice_stop: "Stop loading", "Laden abbrechen";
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
    version: "Version", "Version";
    internal: "Internal", "Intern";
    public: "Public", "Öffentlich";
    no_mic: "No recorder found (parec, pw-record or arecord)", "Kein Aufnahmeprogramm gefunden (parec, pw-record oder arecord)";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_language_of_a_computer() {
        let of = |s: &str| find(s).map(Lang::code);
        assert_eq!([of("de"), of("de_DE.UTF-8"), of("en-GB"), of("pt_PT"), of("nn_NO"), of("iw")], [Some("de"), Some("de"), Some("en"), Some("pt"), Some("nb"), Some("he")]);
        assert_eq!([of("zh_CN.UTF-8"), of("zh-TW"), of("zh-Hant-HK"), of("zh")], [Some("zh-Hans"), Some("zh-Hant"), Some("zh-Hant"), Some("zh-Hans")]);
        assert_eq!([of("C"), of("POSIX"), of("tlh"), of("")], [None; 4]);
        assert!(pick("nonsense") == Lang::En && pick("de") == Lang::De);
        assert!(Lang::all().all(|l| find(l.code()) == Some(l)));
    }

    #[test]
    fn every_translation_fits() {
        for (l, file) in Lang::all().skip(2).zip(FILES) {
            let own: HashMap<String, String> = toml::from_str(file).unwrap_or_else(|e| panic!("{}: {e}", l.code()));
            for (k, t) in &own {
                let i = KEYS.iter().position(|n| n == k).unwrap_or_else(|| panic!("{}: nothing is called {k}", l.code()));
                assert!(!t.trim().is_empty() && t.matches("{}").count() == EN[i].matches("{}").count(), "{}: {k}", l.code());
            }
        }
        assert!(Lang::all().all(|l| l.t(T::days).split(' ').count() == 7));
        assert!(KEYS.iter().zip(EN).zip(DE).all(|((_, e), d)| e.matches("{}").count() == d.matches("{}").count()));
    }

    /// Before a release: cargo test every_word -- --ignored
    #[test]
    #[ignore]
    fn every_word_is_translated() {
        let gaps: Vec<String> = Lang::all().skip(2).zip(FILES).flat_map(|(l, f)| { let own = read(f); KEYS.iter().filter(move |k| !own.contains_key(**k)).map(move |k| format!("{} {k}", l.code())) }).collect();
        assert!(gaps.is_empty(), "{gaps:?}");
    }
}
