//! The rules for the words of the interface. They come from
//! `docs/design/guidelines/writing.md` and
//! `docs/design/guidelines/menu-structure.md`.
//!
//! [`violations`] compares words. It does not know the grammar or the meaning of a
//! sentence. Thus it accepts some incorrect texts, for example `Close Notes`, because
//! it does not know that `Notes` is an application. It also refuses some correct
//! texts, for example `The menu has 3 options.`

use std::fmt;
use std::ops::{Range, RangeInclusive};

use muffin_settings::{Choice, Modifier, NamedKey};

use crate::{fonts, format};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextKind {
    MenuTitle,
    /// A menu item that starts a command or opens a submenu, for example
    /// `Rename` or `Sort by`.
    MenuCommand,
    /// An item of a submenu that starts a command. It completes the label of the
    /// submenu, so it needs no verb, for example `Date` in `Sort by`.
    SubmenuCommand,
    /// A menu item that opens a view, for example `Settings`.
    MenuView,
    /// A menu item that is on or off, for example `Sidebar`.
    MenuSwitch,
    Button,
    Toggle,
    Checkbox,
    RadioButton,
    Tab,
    DialogTitle,
    /// One or more full sentences.
    Message,
    NotificationTitle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Violation<'a> {
    NoCapitalAtStart {
        word: &'a str,
    },
    UnexpectedCapital {
        word: &'a str,
    },
    AllCapitals {
        word: &'a str,
    },
    PeriodAtEnd,
    /// A message ends without a period or a question mark. A message that ends with
    /// an exclamation mark does not have this error, unless the mark is a part of a
    /// name.
    MissingPeriod,
    ExclamationMark,
    MisplacedEllipsis,
    /// If `use_instead` has more than one entry, the meaning of the text decides
    /// which entry is correct.
    RefusedWord {
        found: &'a str,
        use_instead: &'static [&'static str],
    },
    Courtesy {
        word: &'a str,
    },
    MenuTitleWithoutObject,
    /// The label of a button starts with an answer, for example `OK` or `Yes`.
    AnswerAsButton {
        word: &'a str,
    },
    CommandWithoutWord,
    NoVerbAtStart {
        word: &'a str,
    },
    /// A menu title or a tab starts with a word that is only a verb, for example
    /// `Rename`.
    VerbAtStart {
        word: &'a str,
    },
    /// The label of a toggle or a checkbox starts with a negative phrase, for example
    /// `Do not` or `Without`.
    NegativeStatement {
        found: &'a str,
    },
    NoInformation {
        found: &'a str,
    },
    UnexplainedErrorCode,
    NotificationTitleTooLong {
        character_count: usize,
    },
}

impl fmt::Display for Violation<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCapitalAtStart { word } => {
                write!(f, "the first word `{word}` has no capital letter")
            }
            Self::UnexpectedCapital { word } => write!(
                f,
                "`{word}` has a capital letter, but it is not the first word and not a name"
            ),
            Self::AllCapitals { word } => write!(f, "`{word}` is in capital letters only"),
            Self::PeriodAtEnd => f.write_str("the label has a period at its end"),
            Self::MissingPeriod => f.write_str("the message has no period at its end"),
            Self::ExclamationMark => f.write_str("the text has an exclamation mark"),
            Self::MisplacedEllipsis => {
                f.write_str("the text has `...`, or it has `…` that is not at the end of a command")
            }
            Self::RefusedWord { found, use_instead } => {
                write!(f, "use `{}`, not `{found}`", use_instead.join("` or `"))
            }
            Self::Courtesy { word } => write!(f, "do not write `{word}`"),
            Self::MenuTitleWithoutObject => f.write_str("the menu title names no object"),
            Self::AnswerAsButton { word } => {
                write!(f, "a button names the action, and `{word}` is an answer")
            }
            Self::CommandWithoutWord => {
                f.write_str("a command starts with a verb, but the label has no word")
            }
            Self::NoVerbAtStart { word } => {
                write!(
                    f,
                    "a command starts with a verb, but `{word}` is not a verb"
                )
            }
            Self::VerbAtStart { word } => {
                write!(f, "the label is a noun, but `{word}` is a verb")
            }
            Self::NegativeStatement { found } => {
                write!(f, "the label is a positive statement, but it has `{found}`")
            }
            Self::NoInformation { found } => {
                write!(f, "`{found}` does not say what occurs or what occurred")
            }
            Self::UnexplainedErrorCode => {
                f.write_str("the text has an error code without an explanation")
            }
            Self::NotificationTitleTooLong { character_count } => write!(
                f,
                "the title of a notification has {character_count} characters, \
                 but it can have a maximum of {MAX_NOTIFICATION_TITLE_CHARACTERS}"
            ),
        }
    }
}

/// `names` has the names that can occur in the text, for example the name of
/// the application. This module knows the names that all applications share, for
/// example the names of days, months, units, and typefaces. It knows the names of
/// keys in a message. In a label or a title, it knows a name such as `Enter` or
/// `Page Up` only in a shortcut, for example `Alt+Page Up`. In other cases, the
/// caller gives the name of the key.
///
/// These words never cause the errors `NoCapitalAtStart`, `UnexpectedCapital`,
/// `AllCapitals`, `RefusedWord`, `Courtesy`, `VerbAtStart`, `NegativeStatement`,
/// or `NoInformation`:
/// - a name
/// - a text between two `"` or between `“` and `”`
/// - a word next to a `+`, because it can be a key of a shortcut
#[must_use]
pub fn violations<'a>(kind: TextKind, text: &'a str, names: &[&str]) -> Vec<Violation<'a>> {
    let text = Text::new(kind, text, names);
    let mut violations = Vec::new();
    text.check_capitals(&mut violations);
    text.check_punctuation(&mut violations);
    text.check_words(&mut violations);
    text.check_rules_of_kind(&mut violations);
    violations
}

const MAX_NOTIFICATION_TITLE_CHARACTERS: usize = 39;

const ELLIPSIS: &str = "…";

const COMMON_NAMES: [&[&str]; 10] = [
    PROPER_NAMES,
    TYPEFACES,
    PRONOUNS,
    UNITS,
    HALVES_OF_DAY,
    KEYS_THAT_ARE_NOT_WORDS,
    FULL_WEEKDAYS,
    FULL_MONTHS,
    &format::ABBREVIATED_WEEKDAYS,
    &format::ABBREVIATED_MONTHS,
];

const PROPER_NAMES: &[&str] = &["muffin", "Bluetooth", "Wi-Fi", "PDF", "EN", "US", "Dvorak"];

const TYPEFACES: &[&str] = &[fonts::INTER.family, fonts::JETBRAINS_MONO.family];

const PRONOUNS: &[&str] = &["I"];

const UNITS: &[&str] = &[
    "KB", "MB", "GB", "TB", "KiB", "MiB", "GiB", "TiB", "Hz", "kHz", "MHz", "GHz",
];

const HALVES_OF_DAY: &[&str] = &["AM", "PM"];

const KEYS_THAT_ARE_NOT_WORDS: &[&str] = &["Super", "Ctrl", "Alt", "Esc", "Caps Lock"];

const FULL_WEEKDAYS: &[&str] = &[
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const FULL_MONTHS: &[&str] = &[
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const MENU_TITLES_WITHOUT_OBJECT: &[&str] = &[
    "File", "Edit", "View", "Tools", "Options", "More", "Other", "Advanced",
];

const ANSWERS: &[&str] = &["OK", "Okay", "Yes", "No"];

const COURTESIES: &[&str] = &["please", "sorry"];

const STARTS_OF_NEGATIVE_STATEMENTS: &[&str] = &[
    "do not", "don't", "don’t", "not", "no", "never", "without", "disable",
];

const PHRASES_WITHOUT_INFORMATION: &[&str] = &[
    "are you sure",
    "invalid input",
    "operation completed successfully",
];

const WORDS_THAT_INDICATE_ERROR_CODE: &str = "code errno error failed failure status";

const WORDS_THAT_DO_NOT_EXPLAIN_ERROR_CODE: &str = "
    a an and code errno error exit failed failure fatal has internal is number
    occurred operation returned status system the there this unexpected unknown
    was with";

const VERBS_ONLY: &str = "
    abort accept activate add adjust align allow announce append apply arrange
    ask assign attach authenticate begin bring browse calculate calibrate
    cancel choose compare compose configure confirm connect continue create
    decrypt define delete deny deselect detach detect disable dismiss do don't
    don’t eject enable encrypt enlarge enter erase examine exclude expand
    explain follow forget generate get give ignore include install invert learn
    let manage maximize minimize modify notify obey prefer prepare prevent
    protect put quit receive reconnect recover reduce remove rename renumber
    reopen replace resend resize restore revert rotate see send simplify submit
    subtract suspend synchronize tell translate undo unfold ungroup uninstall
    unlink unlock unmount unmute unpin unzip verify";

const VERBS_THAT_ARE_ALSO_NOUNS_OR_ADJECTIVES: &str = "
    act answer archive block bookmark build call capture center change charge
    check clean clear clone close collapse combine comment complete compress
    control convert copy correct count crop cut decrease discard disconnect
    divide download drag draw drop duplicate edit empty exit export extract
    fill filter find finish fit fix flag flip focus fold format forward free go
    group help hide highlight hold import increase insert invite join jump keep
    kill launch leave limit link list load lock log look mail make mark measure
    merge mirror mount move mute name open order paint pair paste pause pick
    pin place play post press preview print pull push queue quote raise rate
    read record redo refresh refuse reload reorder repair repeat reply report
    request reset restart resume retry return reveal review run save scale scan
    schedule scroll search select separate set share shift show shrink shuffle
    shut sign skip sleep snap sort split start step stop store stretch swap
    switch sync tag take test tile track trash trim try turn type update
    upgrade upload use view visit wait wake watch work wrap write zoom";

const COMMANDS_WITHOUT_VERB: &[&str] = &["New", "Back"];

struct WordRule {
    // In a phrase, `a|b` matches the word `a` or the word `b`, and `GAP` matches
    // `MAX_GAP_ITEMS` or fewer items in one clause. An item is a word, a name, or a
    // quotation.
    refused_phrases: &'static [&'static str],
    use_instead: &'static [&'static str],
}

const WORD_RULES: &[WordRule] = &[
    WordRule {
        refused_phrases: &["preference|preferences|option|options"],
        use_instead: &["Settings"],
    },
    WordRule {
        refused_phrases: &["erase|erases|erased|erasing"],
        use_instead: &["Delete"],
    },
    WordRule {
        refused_phrases: &["trash|trashes|trashed|trashing"],
        use_instead: &["Delete", "Bin"],
    },
    WordRule {
        refused_phrases: &["exit|exits|exited|exiting"],
        use_instead: &["Close", "Quit"],
    },
    WordRule {
        refused_phrases: &[
            "abort|aborts|aborted|aborting",
            "dismiss|dismisses|dismissed|dismissing",
        ],
        use_instead: &["Cancel"],
    },
    WordRule {
        refused_phrases: &["recycle bin|bins"],
        use_instead: &["Bin"],
    },
    WordRule {
        refused_phrases: &["directory|directories"],
        use_instead: &["Folder"],
    },
    WordRule {
        refused_phrases: &["app|apps|program|programs"],
        use_instead: &["Application"],
    },
    WordRule {
        refused_phrases: &["sign|signs|signed|signing in|ins", "signin|signins"],
        use_instead: &["Log in"],
    },
    WordRule {
        refused_phrases: &["sign|signs|signed|signing out|outs", "signout|signouts"],
        use_instead: &["Log out"],
    },
];

// These verbs are correct with a different object. Thus the last word of the phrase
// must also be the last word of the object: the rule refuses `Close the application`,
// but it accepts `Close the application window`.
const OBJECT_RULES: &[WordRule] = &[
    WordRule {
        refused_phrases: &["delete|deletes|deleted|deleting … from a|the|this list|lists"],
        use_instead: &["Remove"],
    },
    WordRule {
        refused_phrases: &[
            "close|closes|closed|closing application|applications",
            "close|closes|closed|closing all|an|each|the|these|this application|applications",
        ],
        use_instead: &["Quit"],
    },
];

const GAP: &str = "…";

const MAX_GAP_ITEMS: usize = 3;

const WORDS_THAT_CAN_FOLLOW_OBJECT: &str = "
    after again and are as at automatically because before but by can cannot
    does during first for from has if immediately in is must now of on or so
    that then to until was when which while will with without";

const WORDS_THAT_START_CLAUSE: &str = "
    after because before if that until when which while who";

const APOSTROPHES: [char; 2] = ['\'', '’'];

struct Word<'a> {
    text: &'a str,
    begin: usize,
    text_after_previous_word: &'a str,
    role: WordRole,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordRole {
    Plain,
    StartsLiteral,
    ContinuesLiteral,
}

impl Word<'_> {
    fn end(&self) -> usize {
        self.begin + self.text.len()
    }

    fn is_literal(&self) -> bool {
        self.role != WordRole::Plain
    }

    fn continues_literal(&self) -> bool {
        self.role == WordRole::ContinuesLiteral
    }

    fn is_one_of(&self, words: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
        words
            .into_iter()
            .any(|word| self.text.eq_ignore_ascii_case(word.as_ref()))
    }

    fn is_in_word_list(&self, words: &str) -> bool {
        self.is_one_of(words.split_ascii_whitespace())
    }

    fn letters(&self) -> impl Iterator<Item = char> {
        self.text.chars().filter(|c| c.is_alphabetic())
    }

    fn is_in_capitals(&self) -> bool {
        self.letters().count() >= 2 && self.letters().all(char::is_uppercase)
    }

    fn has_digit(&self) -> bool {
        self.text.contains(|c: char| c.is_ascii_digit())
    }

    fn is_designation_with_one_letter(&self, kind: TextKind) -> bool {
        // A digit makes the word a designation, for example the key `F2` or the paper
        // size `A4`. A letter alone can be a key only in a message. In a label, `A` is
        // the article.
        self.letters().count() == 1 && (self.has_digit() || kind == TextKind::Message)
    }

    fn can_be_error_code(&self) -> bool {
        self.has_digit() || self.is_in_capitals()
    }

    fn has_form_of_error_code(&self) -> bool {
        let is_hexadecimal_number = self.text.starts_with("0x");
        let digits = self.text.trim_start_matches(char::is_alphabetic);
        let is_letter_with_number = digits.len() >= 3
            && digits.len() + 1 == self.text.len()
            && digits.chars().all(|c| c.is_ascii_digit());
        is_hexadecimal_number
            || !self.is_literal() && (self.is_in_capitals() || is_letter_with_number)
    }

    fn starts_later_sentence(&self) -> bool {
        !self.continues_literal()
            && self
                .text_after_previous_word
                .split_once(['.', '?', '!'])
                .is_some_and(|(_, rest)| rest.contains(char::is_whitespace))
    }

    fn starts_clause(&self) -> bool {
        !self.continues_literal() && self.text_after_previous_word.contains([',', ':', ';'])
            || !self.is_literal() && self.is_in_word_list(WORDS_THAT_START_CLAUSE)
    }

    fn follows_without_punctuation(&self) -> bool {
        self.text_after_previous_word
            .chars()
            .all(|c| c.is_whitespace() || c == '-')
    }
}

struct Text<'a> {
    kind: TextKind,
    text: &'a str,
    name_and_quote_ranges: Vec<Range<usize>>,
    words: Vec<Word<'a>>,
}

impl<'a> Text<'a> {
    fn new(kind: TextKind, text: &'a str, names: &[&str]) -> Self {
        let name_and_quote_ranges = name_and_quote_ranges(kind, text, names);
        let bytes = text.as_bytes();
        let mut previous_end = 0;
        let words = word_ranges(text)
            .map(|range| {
                let text_after_previous_word = &text[previous_end..range.start];
                let continues_literal = previous_end > 0
                    && name_and_quote_ranges.iter().any(|name_or_quote| {
                        name_or_quote.contains(&(previous_end - 1))
                            && name_or_quote.contains(&range.start)
                    });
                previous_end = range.end;
                let is_next_to_plus = bytes.get(range.end) == Some(&b'+')
                    || range.start > 0 && bytes[range.start - 1] == b'+';
                let role = if continues_literal {
                    WordRole::ContinuesLiteral
                } else if is_next_to_plus || is_in_ranges(&name_and_quote_ranges, range.start) {
                    WordRole::StartsLiteral
                } else {
                    WordRole::Plain
                };
                Word {
                    text: &text[range.clone()],
                    begin: range.start,
                    text_after_previous_word,
                    role,
                }
            })
            .collect();
        Self {
            kind,
            text,
            name_and_quote_ranges,
            words,
        }
    }

    fn check_capitals(&self, violations: &mut Vec<Violation<'a>>) {
        for (index, word) in self.words.iter().enumerate() {
            if word.is_literal() {
                continue;
            }
            let is_first = index == 0;
            let can_have_capital =
                is_first || self.kind == TextKind::Message && word.starts_later_sentence();
            let text = word.text;
            if is_first && text.starts_with(char::is_lowercase) {
                violations.push(Violation::NoCapitalAtStart { word: text });
            }
            if word.is_in_capitals() {
                violations.push(Violation::AllCapitals { word: text });
            } else if !word.is_designation_with_one_letter(self.kind)
                && text
                    .chars()
                    .skip(usize::from(can_have_capital))
                    .any(char::is_uppercase)
            {
                violations.push(Violation::UnexpectedCapital { word: text });
            }
        }
    }

    fn check_punctuation(&self, violations: &mut Vec<Violation<'a>>) {
        if self.contains_outside_names_and_quotes("!") {
            violations.push(Violation::ExclamationMark);
        }

        let has_misplaced_ellipsis = match self.kind {
            TextKind::Message => false,
            TextKind::MenuCommand | TextKind::SubmenuCommand | TextKind::Button => self
                .match_begins_outside_names_and_quotes(ELLIPSIS)
                .any(|begin| begin + ELLIPSIS.len() != self.text.len()),
            _ => self.contains_outside_names_and_quotes(ELLIPSIS),
        };
        if has_misplaced_ellipsis || self.contains_outside_names_and_quotes("...") {
            violations.push(Violation::MisplacedEllipsis);
        }

        if self.kind == TextKind::Message {
            let ends_with_exclamation_mark = self
                .match_begins_outside_names_and_quotes("!")
                .any(|begin| begin + 1 == self.text.len());
            if !self.text.ends_with(['.', '?']) && !ends_with_exclamation_mark {
                violations.push(Violation::MissingPeriod);
            }
        } else if self.text.ends_with('.')
            && !self.text.ends_with("...")
            && !is_in_ranges(&self.name_and_quote_ranges, self.text.len() - 1)
        {
            violations.push(Violation::PeriodAtEnd);
        }
    }

    fn check_words(&self, violations: &mut Vec<Violation<'a>>) {
        for (index, word) in self.words.iter().enumerate() {
            if !word.is_literal() && word.is_one_of(COURTESIES) {
                violations.push(Violation::Courtesy { word: word.text });
            }
            let first_match = |rule: &WordRule| {
                let matched_words = self.first_match_at(index, rule.refused_phrases)?;
                Some((matched_words, rule.use_instead))
            };
            let refused_words = WORD_RULES.iter().filter_map(first_match);
            let refused_verbs = OBJECT_RULES
                .iter()
                .filter_map(first_match)
                .filter(|(matched_words, _)| self.is_end_of_object(*matched_words.end()));
            for (matched_words, use_instead) in refused_words.chain(refused_verbs) {
                violations.push(Violation::RefusedWord {
                    found: self.words_as_text(matched_words),
                    use_instead,
                });
            }
            if let Some(matched_words) = self.first_match_at(index, PHRASES_WITHOUT_INFORMATION) {
                violations.push(Violation::NoInformation {
                    found: self.words_as_text(matched_words),
                });
            }
        }
    }

    fn check_rules_of_kind(&self, violations: &mut Vec<Violation<'a>>) {
        match self.kind {
            TextKind::MenuTitle => {
                if MENU_TITLES_WITHOUT_OBJECT
                    .iter()
                    .any(|title| title.eq_ignore_ascii_case(self.text))
                {
                    violations.push(Violation::MenuTitleWithoutObject);
                }
                self.check_noun_at_start(violations);
            }
            TextKind::Tab => self.check_noun_at_start(violations),
            TextKind::MenuCommand => self.check_verb_at_start(violations),
            TextKind::Button => match self.words.first() {
                Some(word) if word.is_one_of(ANSWERS) => {
                    violations.push(Violation::AnswerAsButton { word: word.text });
                }
                _ => self.check_verb_at_start(violations),
            },
            TextKind::Toggle | TextKind::Checkbox => {
                if let Some(matched_words) = self.first_match_at(0, STARTS_OF_NEGATIVE_STATEMENTS) {
                    violations.push(Violation::NegativeStatement {
                        found: self.words_as_text(matched_words),
                    });
                }
            }
            TextKind::Message | TextKind::DialogTitle => self.check_error_code(violations),
            TextKind::NotificationTitle => {
                self.check_error_code(violations);
                let character_count = self.text.chars().count();
                if character_count > MAX_NOTIFICATION_TITLE_CHARACTERS {
                    violations.push(Violation::NotificationTitleTooLong { character_count });
                }
            }
            TextKind::SubmenuCommand
            | TextKind::MenuView
            | TextKind::MenuSwitch
            | TextKind::RadioButton => {}
        }
    }

    fn check_verb_at_start(&self, violations: &mut Vec<Violation<'a>>) {
        let Some(word) = self.words.first() else {
            violations.push(Violation::CommandWithoutWord);
            return;
        };
        let is_command = word.is_in_word_list(VERBS_ONLY)
            || word.is_in_word_list(VERBS_THAT_ARE_ALSO_NOUNS_OR_ADJECTIVES)
            || word.is_one_of(COMMANDS_WITHOUT_VERB);
        if !is_command {
            violations.push(Violation::NoVerbAtStart { word: word.text });
        }
    }

    fn check_noun_at_start(&self, violations: &mut Vec<Violation<'a>>) {
        if let Some(word) = self.words.first()
            && !word.is_literal()
            && word.is_in_word_list(VERBS_ONLY)
        {
            violations.push(Violation::VerbAtStart { word: word.text });
        }
    }

    fn check_error_code(&self, violations: &mut Vec<Violation<'a>>) {
        let has_code = self.words.iter().any(Word::can_be_error_code);
        let is_about_error = self.words.iter().any(|word| {
            word.has_form_of_error_code() || word.is_in_word_list(WORDS_THAT_INDICATE_ERROR_CODE)
        });
        let is_unexplained = self.words.iter().all(|word| {
            word.can_be_error_code() || word.is_in_word_list(WORDS_THAT_DO_NOT_EXPLAIN_ERROR_CODE)
        });
        if has_code && is_about_error && is_unexplained {
            violations.push(Violation::UnexplainedErrorCode);
        }
    }

    fn first_match_at(&self, word_index: usize, phrases: &[&str]) -> Option<RangeInclusive<usize>> {
        let sentence_end = (word_index + 1..self.words.len())
            .find(|later| self.words[*later].starts_later_sentence())
            .unwrap_or(self.words.len());
        let rest_of_sentence = &self.words[word_index..sentence_end];
        phrases.iter().find_map(|phrase| {
            let word_count = matched_word_count(phrase.split_ascii_whitespace(), rest_of_sentence)?;
            Some(word_index..=word_index + word_count - 1)
        })
    }

    fn words_as_text(&self, word_indexes: RangeInclusive<usize>) -> &'a str {
        let first = &self.words[*word_indexes.start()];
        let last = &self.words[*word_indexes.end()];
        &self.text[first.begin..last.end()]
    }

    fn is_end_of_object(&self, word_index: usize) -> bool {
        // `application` is not the end of the object in `the application's window` and
        // in `the application menu`.
        let object_end = self.words[word_index].end();
        let has_possessive_ending = self.text[object_end..].starts_with(APOSTROPHES);
        !has_possessive_ending
            && self.words.get(word_index + 1).is_none_or(|next| {
                next.is_literal()
                    || !next.follows_without_punctuation()
                    || next.is_in_word_list(WORDS_THAT_CAN_FOLLOW_OBJECT)
            })
    }

    fn contains_outside_names_and_quotes(&self, pattern: &str) -> bool {
        self.match_begins_outside_names_and_quotes(pattern)
            .next()
            .is_some()
    }

    fn match_begins_outside_names_and_quotes(&self, pattern: &str) -> impl Iterator<Item = usize> {
        self.text
            .match_indices(pattern)
            .map(|(begin, _)| begin)
            .filter(|begin| !is_in_ranges(&self.name_and_quote_ranges, *begin))
    }
}

fn matched_word_count<'p>(
    mut phrase: impl Iterator<Item = &'p str> + Clone,
    rest_of_sentence: &[Word],
) -> Option<usize> {
    let Some(expected) = phrase.next() else {
        return Some(0);
    };
    if expected == GAP {
        let mut gap_item_count = 0;
        for (index, word) in rest_of_sentence.iter().enumerate() {
            if word.starts_clause() {
                return None;
            }
            if let Some(word_count) = matched_word_count(phrase.clone(), &rest_of_sentence[index..])
            {
                return Some(index + word_count);
            }
            // The object can have a long name, for example `Delete "The 3 hens of
            // Mr. Fox" from the list`.
            gap_item_count += usize::from(!word.continues_literal());
            if gap_item_count > MAX_GAP_ITEMS {
                return None;
            }
        }
        return None;
    }
    let (word, rest) = rest_of_sentence.split_first()?;
    if word.is_literal() || !word.is_one_of(expected.split('|')) {
        return None;
    }
    let mut following = phrase.clone();
    let has_next_word = following.next().is_some_and(|next| next != GAP);
    if has_next_word && !rest.first()?.follows_without_punctuation() {
        return None;
    }
    Some(1 + matched_word_count(phrase, rest)?)
}

fn name_and_quote_ranges(kind: TextKind, text: &str, names: &[&str]) -> Vec<Range<usize>> {
    let common_names = COMMON_NAMES.into_iter().flatten();
    let mut ranges = quote_ranges(text);
    for name in names.iter().chain(common_names) {
        ranges.extend(name_ranges(text, name));
    }
    ranges.extend(key_name_ranges(kind, text));
    ranges
}

fn quote_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    for (opening, closing) in [('"', '"'), ('“', '”')] {
        let mut search_begin = 0;
        while let Some(range) = next_quote_range(text, search_begin, opening, closing) {
            search_begin = range.end;
            ranges.push(range);
        }
    }
    ranges
}

fn next_quote_range(
    text: &str,
    search_begin: usize,
    opening: char,
    closing: char,
) -> Option<Range<usize>> {
    let begin = search_begin + text[search_begin..].find(opening)?;
    let content_begin = begin + opening.len_utf8();
    let end = content_begin + text[content_begin..].find(closing)? + closing.len_utf8();
    Some(begin..end)
}

fn name_ranges(text: &str, name: &str) -> impl Iterator<Item = Range<usize>> {
    ranges_at_word_start(text, name).filter(|range| {
        let rest = &text[range.end..];
        // A name can have a plural, for example `Mondays`. But `Is` is not
        // the plural of `I`.
        let rest = match rest.strip_prefix('s') {
            Some(rest) if range.len() > 1 => rest,
            _ => rest,
        };
        !rest.starts_with(char::is_alphanumeric)
    })
}

fn key_name_ranges(kind: TextKind, text: &str) -> Vec<Range<usize>> {
    // Many names of keys are also normal words, for example `Tab` and `Home`.
    // Thus a label can have such a name only in a shortcut.
    let is_key = |range: &Range<usize>| {
        let can_be_key = kind == TextKind::Message || text[..range.start].ends_with('+');
        can_be_key && !text[range.end..].starts_with(char::is_alphanumeric)
    };
    let modifiers = Modifier::ALL.iter().map(|modifier| modifier.label());
    let keys = NamedKey::ALL.iter().map(|key| key.label());
    let mut ranges = Vec::new();
    for name in modifiers.chain(keys) {
        ranges.extend(ranges_at_word_start(text, name).filter(is_key));
    }
    ranges
}

fn ranges_at_word_start(text: &str, name: &str) -> impl Iterator<Item = Range<usize>> {
    text.match_indices(name)
        .map(|(begin, name)| begin..begin + name.len())
        .filter(|range| !text[..range.start].ends_with(char::is_alphanumeric))
}

fn is_in_ranges(ranges: &[Range<usize>], byte_index: usize) -> bool {
    ranges.iter().any(|range| range.contains(&byte_index))
}

fn word_ranges(text: &str) -> impl Iterator<Item = Range<usize>> {
    let is_in_word = |c: char| c.is_alphanumeric() || APOSTROPHES.contains(&c);
    let mut search_begin = 0;
    std::iter::from_fn(move || {
        let begin = search_begin + text[search_begin..].find(char::is_alphanumeric)?;
        let len_bytes = text[begin..].find(|c| !is_in_word(c));
        search_begin = len_bytes.map_or(text.len(), |len_bytes| begin + len_bytes);
        let word = text[begin..search_begin].trim_end_matches(APOSTROPHES);
        // The rules for `app` also apply to `app's`.
        let without_possessive = ["'s", "’s", "'S", "’S"]
            .iter()
            .find_map(|ending| word.strip_suffix(ending));
        Some(begin..begin + without_possessive.unwrap_or(word).len())
    })
}

#[cfg(test)]
mod tests {
    use TextKind::*;
    use muffin_settings::{Action, Key, KeyCharacter, Modifiers, Shortcut};

    use super::*;

    const NAMES_OF_MOCKS: &[&str] = &["Notes", "Sam Rivera"];

    fn assert_accepted(kind: TextKind, texts: &[&str]) {
        for text in texts {
            assert_eq!(
                violations(kind, text, NAMES_OF_MOCKS),
                [],
                "{kind:?}: {text}"
            );
        }
    }

    fn assert_refused(kind: TextKind, text: &str, expected: &[Violation]) {
        assert_eq!(violations(kind, text, &[]), expected, "{kind:?}: {text}");
    }

    #[test]
    fn given_label_of_design_when_examined_then_accepted() {
        assert_accepted(
            MenuTitle,
            &[
                "Notes",
                "Note",
                "Image",
                "Folder",
                "Session",
                "Message",
                "Selection",
                "Window",
                "Go",
                "Layer",
                "Table",
                "Account",
            ],
        );
        assert_accepted(
            MenuCommand,
            &[
                "Quit",
                "New",
                "Open…",
                "Rename",
                "Duplicate",
                "Export…",
                "Print…",
                "Undo",
                "Undo typing",
                "Redo",
                "Delete",
                "Save",
                "Cut",
                "Copy",
                "Paste",
                "Select all",
                "Find…",
                "Zoom in",
                "Zoom out",
                "Sort by",
                "Move to",
                "Pin to the top",
                "Restore a version…",
                "Reset",
                "Sleep",
                "Restart",
                "Shut down",
            ],
        );
        assert_accepted(
            MenuView,
            &["Settings", "Keyboard shortcuts", "About", "About Notes"],
        );
        assert_accepted(MenuSwitch, &["Sidebar"]);
        assert_accepted(
            Button,
            &[
                "Rename",
                "Delete 3 notes",
                "Export",
                "Cancel",
                "Save",
                "Add",
                "Apply",
                "Back",
                "New",
                "Undo",
                "Reply",
                "Log in",
                "Unlock",
                "Switch user",
            ],
        );
        assert_accepted(Toggle, &["Quiet mode", "Bluetooth", "Reduce motion"]);
        assert_accepted(Checkbox, &["Include the completed items"]);
        assert_accepted(RadioButton, &["Large", "No color", "Sort by name"]);
        assert_accepted(Tab, &["Recent", "Shared"]);
        assert_accepted(
            DialogTitle,
            &["Export the note", "Delete 3 notes permanently?"],
        );
        assert_accepted(
            Message,
            &[
                "You have no permission to change this folder.",
                "The name must not contain \"/\".",
                "The note is in the bin.",
                "The password is not correct.",
                "You cannot undo this action.",
                "This note has no older version.",
                "Connect the charger now.",
                "Do you have the muffin recipe?",
                "Use no spaces.",
            ],
        );
        assert_accepted(
            NotificationTitle,
            &[
                "The battery is at 5 %",
                "The note is in the bin",
                "3 notes are in the bin",
                "Sam Rivera",
            ],
        );
    }

    #[test]
    fn given_command_of_shortcut_table_when_examined_then_accepted() {
        for action in Action::all() {
            assert_accepted(MenuCommand, &[&action.label()]);
        }
    }

    #[test]
    fn given_text_of_column_do_not_write_when_examined_then_refused() {
        assert_refused(
            Message,
            "Error 13: EACCES",
            &[
                Violation::AllCapitals { word: "EACCES" },
                Violation::MissingPeriod,
                Violation::UnexplainedErrorCode,
            ],
        );
        assert_refused(
            Message,
            "Invalid input!",
            &[
                Violation::ExclamationMark,
                Violation::NoInformation {
                    found: "Invalid input",
                },
            ],
        );
        assert_refused(
            DialogTitle,
            "Are you sure?",
            &[Violation::NoInformation {
                found: "Are you sure",
            }],
        );
        assert_refused(
            Message,
            "Operation completed successfully.",
            &[Violation::NoInformation {
                found: "Operation completed successfully",
            }],
        );
    }

    #[test]
    fn given_word_of_column_do_not_use_when_examined_then_word_to_use() {
        let cases: &[(&str, &str, &[&str])] = &[
            ("Preferences", "Preferences", &["Settings"]),
            ("Options", "Options", &["Settings"]),
            ("Erase the note", "Erase", &["Delete"]),
            ("Trash the note", "Trash", &["Delete", "Bin"]),
            (
                "Delete Milk from the list",
                "Delete Milk from the list",
                &["Remove"],
            ),
            ("Exit the view", "Exit", &["Close", "Quit"]),
            ("Close the application", "Close the application", &["Quit"]),
            ("Abort the export", "Abort", &["Cancel"]),
            ("Dismiss the dialog", "Dismiss", &["Cancel"]),
            ("Show the trash", "trash", &["Delete", "Bin"]),
            ("Empty the recycle bin", "recycle bin", &["Bin"]),
            ("Open the directory", "directory", &["Folder"]),
            ("Open the app", "app", &["Application"]),
            ("Start the program", "program", &["Application"]),
            ("Sign in", "Sign in", &["Log in"]),
            ("Sign out", "Sign out", &["Log out"]),
        ];
        for &(text, found, use_instead) in cases {
            let expected = Violation::RefusedWord { found, use_instead };

            assert_eq!(violations(MenuView, text, &["Milk"]), [expected], "{text}");
        }
    }

    #[test]
    fn given_refused_word_with_two_words_to_use_when_written_then_text_names_both() {
        let violation = Violation::RefusedWord {
            found: "Exit",
            use_instead: &["Close", "Quit"],
        };

        assert_eq!(violation.to_string(), "use `Close` or `Quit`, not `Exit`");
    }

    #[test]
    fn given_word_of_column_use_when_examined_then_accepted() {
        assert_accepted(
            MenuCommand,
            &[
                "Open the settings",
                "Delete the note",
                "Remove the note from the list",
                "Close the window",
                "Quit Notes",
                "Cancel",
                "Open the bin",
                "Open the folder",
                "Quit the application",
                "Log in",
                "Log out",
            ],
        );
    }

    #[test]
    fn given_refused_word_in_other_form_when_examined_then_refused() {
        assert_refused(
            Message,
            "You signed out, and the APP exited.",
            &[
                Violation::AllCapitals { word: "APP" },
                Violation::RefusedWord {
                    found: "signed out",
                    use_instead: &["Log out"],
                },
                Violation::RefusedWord {
                    found: "APP",
                    use_instead: &["Application"],
                },
                Violation::RefusedWord {
                    found: "exited",
                    use_instead: &["Close", "Quit"],
                },
            ],
        );
    }

    #[test]
    fn given_refused_word_with_possessive_ending_when_examined_then_refused() {
        for (text, found, use_instead) in [
            ("The app's settings are saved.", "app", &["Application"]),
            ("The app’s settings are saved.", "app", &["Application"]),
            ("The apps' settings are saved.", "apps", &["Application"]),
            ("The directory's name is long.", "directory", &["Folder"]),
            ("The program's window is open.", "program", &["Application"]),
        ] {
            assert_refused(
                Message,
                text,
                &[Violation::RefusedWord { found, use_instead }],
            );
        }
        for text in ["The APP'S window is open.", "The APP’S window is open."] {
            assert_refused(
                Message,
                text,
                &[
                    Violation::AllCapitals { word: "APP" },
                    Violation::RefusedWord {
                        found: "APP",
                        use_instead: &["Application"],
                    },
                ],
            );
        }
        assert_accepted(
            Message,
            &["The folder's name is long.", "It's the user’s note."],
        );
    }

    #[test]
    fn given_phrase_across_punctuation_when_examined_then_accepted() {
        assert_accepted(
            Message,
            &[
                "You can delete the note. The item then disappears from the list.",
                "Follow the sign. In the next step, select a note.",
                "Follow the sign, in the next step, to the note.",
                "The note uses invalid. Input is not possible.",
            ],
        );
    }

    #[test]
    fn given_phrase_in_one_sentence_when_examined_then_refused() {
        assert_refused(
            Message,
            "The note is old. Delete the note from the list.",
            &[Violation::RefusedWord {
                found: "Delete the note from the list",
                use_instead: &["Remove"],
            }],
        );
        assert_refused(
            Message,
            "The note is deleted from the list.",
            &[Violation::RefusedWord {
                found: "deleted from the list",
                use_instead: &["Remove"],
            }],
        );
        assert_refused(
            Message,
            "The session is closed. The sign-in failed.",
            &[Violation::RefusedWord {
                found: "sign-in",
                use_instead: &["Log in"],
            }],
        );
    }

    #[test]
    fn given_application_as_object_of_close_when_examined_then_refused() {
        for (text, found) in [
            ("Close the application.", "Close the application"),
            ("This closes the application.", "closes the application"),
            ("You closed this application.", "closed this application"),
            (
                "Closing the application is not possible.",
                "Closing the application",
            ),
            (
                "Save the note, and close the application, or go back.",
                "close the application",
            ),
            (
                "Close the application before you start the export.",
                "Close the application",
            ),
            ("Close the application \"Notes\".", "Close the application"),
            (
                "Close the application. The export stops.",
                "Close the application",
            ),
            ("Close the application Notes.", "Close the application"),
            ("Close an application.", "Close an application"),
            ("Close each application.", "Close each application"),
            ("Close these applications.", "Close these applications"),
            ("Close all applications.", "Close all applications"),
            ("Close application.", "Close application"),
            ("Close applications.", "Close applications"),
            ("This closes applications.", "closes applications"),
            ("You closed applications.", "closed applications"),
            (
                "Closing applications is not possible.",
                "Closing applications",
            ),
        ] {
            assert_eq!(
                violations(Message, text, &["Notes"]),
                [Violation::RefusedWord {
                    found,
                    use_instead: &["Quit"],
                }],
                "{text}"
            );
        }
        for next in [
            "after",
            "again",
            "and",
            "are",
            "as",
            "at",
            "automatically",
            "because",
            "before",
            "but",
            "by",
            "can",
            "cannot",
            "does",
            "during",
            "first",
            "for",
            "from",
            "has",
            "if",
            "immediately",
            "in",
            "is",
            "must",
            "now",
            "of",
            "on",
            "or",
            "so",
            "that",
            "then",
            "to",
            "until",
            "was",
            "when",
            "which",
            "while",
            "will",
            "with",
            "without",
        ] {
            assert_refused(
                Message,
                &format!("Close the application {next} the export."),
                &[Violation::RefusedWord {
                    found: "Close the application",
                    use_instead: &["Quit"],
                }],
            );
        }
        assert_accepted(
            Message,
            &[
                "Press Super+Q to close the application's window.",
                "Close the application’s menu.",
                "Close the applications' windows.",
                "Close the application menu.",
                "You can close the application window.",
                "Close all application windows.",
                "This closes the window of the application.",
            ],
        );
    }

    #[test]
    fn given_delete_from_list_when_examined_then_refused() {
        for (text, found) in [
            ("Delete it from the list.", "Delete it from the list"),
            (
                "This deletes the note from the list.",
                "deletes the note from the list",
            ),
            (
                "The note is deleted from this list.",
                "deleted from this list",
            ),
            (
                "Deleting a note from this list has no effect.",
                "Deleting a note from this list",
            ),
            (
                "Delete all old notes from a list.",
                "Delete all old notes from a list",
            ),
            (
                "Delete the note from the lists.",
                "Delete the note from the lists",
            ),
            (
                "Delete \"Mr. Fox, and the 3 hens\" from the list.",
                "Delete \"Mr. Fox, and the 3 hens\" from the list",
            ),
            (
                "Delete \"When it rains\" from the list.",
                "Delete \"When it rains\" from the list",
            ),
            (
                "Delete milk.txt from the list.",
                "Delete milk.txt from the list",
            ),
        ] {
            assert_refused(
                Message,
                text,
                &[Violation::RefusedWord {
                    found,
                    use_instead: &["Remove"],
                }],
            );
        }
        assert_accepted(
            Message,
            &[
                "If you delete the note, it disappears from the list.",
                "Delete the note: it disappears from the list.",
                "Delete the note; it disappears from the list.",
                "You deleted 3 notes, and 2 of them came from the list.",
                "Delete the notes that came from the list.",
                "Delete the text of the note from the list.",
                "Delete the note from the folder.",
                "Delete the icon from the list view.",
                "Delete the text from the lists' titles.",
                "If you delete \"Milk\", it disappears from the list.",
                "If you delete \"Milk\", \"Eggs\" disappears from the list.",
                "Delete all notes about \"Milk\" from the list.",
                "Delete \"Milk\" and 3 notes from the list.",
            ],
        );
        assert_refused(
            Message,
            "The note is deleted! Select it from the list.",
            &[Violation::ExclamationMark],
        );
    }

    #[test]
    fn given_delete_and_list_in_different_clauses_when_examined_then_accepted() {
        // The check also accepts one clause that has more than `MAX_GAP_ITEMS` items
        // between the form of `delete` and `from the list`. Thus each of these texts
        // has `MAX_GAP_ITEMS` items or fewer there.
        assert_accepted(
            Message,
            &[
                "The note is deleted. Select it from the list.",
                "Is the note deleted? Select it from the list.",
                "To delete it, select it from the list.",
                "To delete: select from the list.",
                "You can delete it; select it from the list.",
                "Delete it after selecting from the list.",
                "The note is deleted because it came from the list.",
                "Delete nothing before selecting from the list.",
                "Delete it if selected from the list.",
                "Delete notes that came from the list.",
                "Nothing is deleted until selected from the list.",
                "Delete it when selected from the list.",
                "Delete notes which came from the list.",
                "Delete nothing while selecting from the list.",
                "Delete users who came from the list.",
            ],
        );
    }

    #[test]
    fn given_each_form_of_refused_word_when_examined_then_refused() {
        let cases: &[(&[&str], &[&str])] = &[
            (
                &["preference", "preferences", "option", "options"],
                &["Settings"],
            ),
            (&["erase", "erases", "erased", "erasing"], &["Delete"]),
            (
                &["trash", "trashes", "trashed", "trashing"],
                &["Delete", "Bin"],
            ),
            (&["exit", "exits", "exited", "exiting"], &["Close", "Quit"]),
            (&["abort", "aborts", "aborted", "aborting"], &["Cancel"]),
            (
                &["dismiss", "dismisses", "dismissed", "dismissing"],
                &["Cancel"],
            ),
            (&["recycle bin", "recycle bins"], &["Bin"]),
            (&["directory", "directories"], &["Folder"]),
            (&["app", "apps", "program", "programs"], &["Application"]),
            (
                &[
                    "sign in",
                    "signs in",
                    "signed in",
                    "signing in",
                    "sign-in",
                    "sign-ins",
                    "signin",
                    "signins",
                ],
                &["Log in"],
            ),
            (
                &[
                    "sign out",
                    "signs out",
                    "signed out",
                    "signing out",
                    "sign-out",
                    "sign-outs",
                    "signout",
                    "signouts",
                ],
                &["Log out"],
            ),
        ];
        for &(forms, use_instead) in cases {
            for found in forms {
                assert_refused(
                    Message,
                    &format!("The text has {found} in it."),
                    &[Violation::RefusedWord { found, use_instead }],
                );
            }
        }
    }

    #[test]
    fn given_each_form_of_word_to_use_when_examined_then_accepted() {
        assert_accepted(
            Message,
            &[
                "The settings' names are long.",
                "This deletes the note. The note is deleted. Deleting it is not possible.",
                "This removes the note from the list. The note is removed from this list.",
                "Removing the note from the list deletes no data.",
                "This closes the view. The window is closed. Closing it takes 1 min.",
                "This quits the application. Quitting the application is possible.",
                "This cancels the export. The export is canceled. Canceling it is possible.",
                "The bin's notes are old. The bins are empty.",
                "The folder's name is long. The folders are empty.",
                "The application's name is long. The applications are open.",
                "The user logs in. You are logged in. The log-in is complete. Logging in takes 1 min.",
                "The user logs out. You are logged out. Logging out takes 1 min.",
            ],
        );
    }

    #[test]
    fn given_text_whose_rule_needs_grammar_or_meaning_when_examined_then_incorrect_result() {
        for (kind, text) in [
            (MenuCommand, "Delete the note"),
            (MenuCommand, "Delete the 3 selected notes from the list"),
            (MenuCommand, "Close Notes"),
            (Message, "The application is closed."),
            (Message, "Closing the application stops the export."),
            (Message, "Close your application."),
            (Message, "Close the Notes application."),
            (Message, "Delete the note from your list."),
            (Message, "Sign into the session."),
            (MenuCommand, "Export"),
            (MenuTitle, "Quickly"),
            (Message, "Go Home."),
            (Message, "Error 13 in the file manager."),
        ] {
            assert_accepted(kind, &[text]);
        }
        assert_refused(
            Message,
            "Press the sign in the corner.",
            &[Violation::RefusedWord {
                found: "sign in",
                use_instead: &["Log in"],
            }],
        );
        assert_refused(
            Message,
            "Deleted notes disappear from the list.",
            &[Violation::RefusedWord {
                found: "Deleted notes disappear from the list",
                use_instead: &["Remove"],
            }],
        );
        assert_refused(
            Message,
            "The menu has 3 options.",
            &[Violation::RefusedWord {
                found: "options",
                use_instead: &["Settings"],
            }],
        );
        assert_refused(
            MenuCommand,
            "Approve the request",
            &[Violation::NoVerbAtStart { word: "Approve" }],
        );
        for text in [
            "The status is 82 %.",
            "The code is 1234.",
            "The PDF failed.",
        ] {
            assert_refused(Message, text, &[Violation::UnexplainedErrorCode]);
        }
    }

    #[test]
    fn given_refused_word_in_longer_word_when_examined_then_accepted() {
        assert_accepted(Message, &["The happy cook has an appetite."]);
    }

    #[test]
    fn given_capital_letter_when_examined_then_only_first_word_and_names() {
        let unexpected = |word| Violation::UnexpectedCapital { word };

        assert_refused(MenuCommand, "Select All", &[unexpected("All")]);
        assert_refused(MenuView, "About Notes", &[unexpected("Notes")]);
        assert_refused(Button, "Close Tab", &[unexpected("Tab")]);
        assert_refused(Button, "ReName", &[unexpected("ReName")]);
        assert_refused(
            Button,
            "rename",
            &[Violation::NoCapitalAtStart { word: "rename" }],
        );
        assert_refused(
            Button,
            "DELETE",
            &[Violation::AllCapitals { word: "DELETE" }],
        );
        assert_refused(
            Button,
            "Export as MP3",
            &[Violation::AllCapitals { word: "MP3" }],
        );
        assert_refused(
            DialogTitle,
            "Delete the note? The data stays",
            &[unexpected("The")],
        );
        assert_refused(
            Message,
            "The note is saved. Now it is In the bin.",
            &[unexpected("In")],
        );
    }

    #[test]
    fn given_word_of_one_letter_when_examined_then_capital_only_for_key() {
        assert_refused(
            Button,
            "Create A folder",
            &[Violation::UnexpectedCapital { word: "A" }],
        );
        assert_accepted(
            Button,
            &[
                "Create a folder",
                "Print on A4 paper",
                "Do not save",
                "Don't save",
            ],
        );
        assert_accepted(DialogTitle, &["A note is open"]);
        assert_accepted(Message, &["Press Q or F2.", "Press A to select a note."]);
    }

    #[test]
    fn given_name_of_key_when_in_message_then_accepted() {
        assert_accepted(
            Message,
            &[
                "Press Del to delete the note.",
                "Press Page Up or Page Down to scroll.",
                "Press Home to go to the start, or End to go to the end.",
                "Press Backspace.",
                "Press Left, Right, Up, or Down.",
                "Press Alt+Page Up to scroll.",
                "Hold Shift, and press Space, Enter, or Tab.",
                "Esc closes the menu.",
            ],
        );
        assert_accepted(
            MenuView,
            &[
                "Shortcut Alt+Page Up",
                "Shortcut Shift+Del",
                "Shortcut Ctrl+Z",
            ],
        );
        assert_eq!(
            violations(Toggle, "Send with Enter", &["Enter"]),
            [],
            "the caller gives the name of the key"
        );
        assert_refused(
            Toggle,
            "Send with Enter",
            &[Violation::UnexpectedCapital { word: "Enter" }],
        );
        assert_refused(
            Button,
            "Go Home",
            &[Violation::UnexpectedCapital { word: "Home" }],
        );
        // The interface writes the name `Del` for this key.
        assert_refused(
            Message,
            "Press Delete.",
            &[Violation::UnexpectedCapital { word: "Delete" }],
        );
        assert_refused(
            Message,
            "The window has 2 Tabs.",
            &[Violation::UnexpectedCapital { word: "Tabs" }],
        );
    }

    #[test]
    fn given_each_key_and_shortcut_when_in_message_then_accepted() {
        let characters = ('!'..='~')
            .filter_map(KeyCharacter::new)
            .map(Key::Character);
        let named = NamedKey::ALL.iter().copied().map(Key::Named);
        let modifiers = [
            Modifiers::NONE,
            Modifiers::one(Modifier::Super),
            Modifiers::one(Modifier::Alt),
            Modifiers::one(Modifier::Shift),
            Modifiers::one(Modifier::Ctrl)
                .with(Modifier::Shift)
                .unwrap(),
        ];
        for key in characters.chain(named) {
            let name = format::key(key);
            let shortcuts =
                modifiers.map(|modifiers| format::shortcut(Shortcut { modifiers, key }));
            for keys in shortcuts.iter().map(String::as_str).chain([&*name]) {
                assert_accepted(
                    Message,
                    &[
                        &format!("Press {keys} to open the note."),
                        &format!("The keys are {keys}."),
                        &format!("The note is open. {keys} closes it."),
                    ],
                );
            }
        }
    }

    #[test]
    fn given_plural_of_name_when_examined_then_accepted() {
        assert_accepted(
            Message,
            &["The export runs on Mondays.", "The PDFs are in the folder."],
        );
        assert_refused(
            Button,
            "Open the Folders",
            &[Violation::UnexpectedCapital { word: "Folders" }],
        );
        assert_refused(
            Button,
            "Export as PDF2",
            &[Violation::AllCapitals { word: "PDF2" }],
        );
        assert_refused(
            DialogTitle,
            "The note Is open",
            &[Violation::UnexpectedCapital { word: "Is" }],
        );
    }

    #[test]
    fn given_number_with_unit_when_examined_then_accepted() {
        assert_accepted(
            Message,
            &[
                "The file has 212 KB, and the disk has 1.5 GB.",
                "The battery is at 5 %.",
                "The display uses 60 Hz.",
                "The display has 1920 x 1080 pixels.",
                "The export ends in 3 min.",
            ],
        );
        assert_accepted(Button, &["Delete 3 notes", "Zoom to 125 %"]);
        assert_refused(
            Button,
            "Delete 3 Notes",
            &[Violation::UnexpectedCapital { word: "Notes" }],
        );
    }

    #[test]
    fn given_text_in_quotation_marks_when_examined_then_no_rule_for_words() {
        assert_accepted(
            Message,
            &[
                "The note \"My Programs\" is in the bin.",
                "The note “My Programs!” is in the bin.",
                "Rename \"A B\" or \"C D\".",
                "The name must not contain \".\" or \"!\".",
                "The name must not contain \"...\" at its end.",
                "The note \"Please wait\" is in the bin.",
            ],
        );
        assert_accepted(MenuCommand, &["Open \"Milk…\" in a window"]);
        assert_accepted(DialogTitle, &["Export the note \"Milk…\""]);
        assert_refused(
            Message,
            "Open \"My Note\" in the Folder.",
            &[Violation::UnexpectedCapital { word: "Folder" }],
        );
        assert_refused(
            Message,
            "Move \"My Note\" to the Folder \"Old Notes\".",
            &[Violation::UnexpectedCapital { word: "Folder" }],
        );
        assert_refused(
            Message,
            "The size is 5\" in the App.",
            &[
                Violation::UnexpectedCapital { word: "App" },
                Violation::RefusedWord {
                    found: "App",
                    use_instead: &["Application"],
                },
            ],
        );
    }

    #[test]
    fn given_name_when_examined_then_no_rule_for_words() {
        assert_accepted(
            Message,
            &[
                "Press Super+Shift+Left or Tab to move the focus.",
                "Press Q or F2.",
                "The meeting is on Wed 23 Dec at 2:32 PM.",
                "The meeting is on Wednesday in December.",
                "The file has 212 KB.",
                "The theme \"App OPTIONS!\" is not correct.",
                "Wi-Fi is off.",
                "I found Sam Rivera's note, and I'm done.",
            ],
        );
        assert_eq!(
            violations(MenuView, "About Yahoo!", &["Yahoo!"]),
            [],
            "the name has an exclamation mark"
        );
        assert_eq!(
            violations(Button, "Search the notes", &["Search"]),
            [],
            "the name of the application is also a verb"
        );
        assert_eq!(violations(MenuTitle, "Compare", &["Compare"]), []);
        assert_eq!(
            violations(MenuView, "About Fox Inc.", &["Fox Inc."]),
            [],
            "the period is a part of the name"
        );
        assert_eq!(
            violations(MenuView, "About MyCloud Notes", &["Cloud Notes"]),
            [
                Violation::UnexpectedCapital { word: "MyCloud" },
                Violation::UnexpectedCapital { word: "Notes" },
            ],
            "the check finds no name that starts inside a longer word"
        );
        assert_refused(
            DialogTitle,
            "Export for Samuel",
            &[Violation::UnexpectedCapital { word: "Samuel" }],
        );
    }

    #[test]
    fn given_each_name_that_applications_share_when_examined_then_accepted() {
        assert_accepted(Message, &["muffin has a new version."]);
        assert_accepted(
            MenuView,
            &[
                "Devices with Bluetooth",
                "Networks with Wi-Fi",
                "Typeface Inter",
                "Typeface JetBrains Mono",
                "Export as PDF",
                "Layout EN",
                "Layout US",
                "Layout Dvorak",
                "Notes that I share",
                "Size in KB",
                "Size in MB",
                "Size in GB",
                "Size in TB",
                "Size in KiB",
                "Size in MiB",
                "Size in GiB",
                "Size in TiB",
                "Rate in Hz",
                "Rate in kHz",
                "Rate in MHz",
                "Rate in GHz",
                "Alarm at 9:00 AM",
                "Alarm at 2:32 PM",
                "Shortcuts with Super",
                "Shortcuts with Ctrl",
                "Shortcuts with Alt",
                "Close with Esc",
                "State of Caps Lock",
                "Notes from Monday",
                "Notes from Tuesday",
                "Notes from Wednesday",
                "Notes from Thursday",
                "Notes from Friday",
                "Notes from Saturday",
                "Notes from Sunday",
                "Notes from January",
                "Notes from February",
                "Notes from March",
                "Notes from April",
                "Notes from May",
                "Notes from June",
                "Notes from July",
                "Notes from August",
                "Notes from September",
                "Notes from October",
                "Notes from November",
                "Notes from December",
            ],
        );
    }

    #[test]
    fn given_end_of_text_when_examined_then_period_only_in_message() {
        for kind in [
            MenuTitle,
            MenuCommand,
            SubmenuCommand,
            MenuView,
            MenuSwitch,
            Button,
            Toggle,
            Checkbox,
            RadioButton,
            Tab,
            DialogTitle,
            NotificationTitle,
        ] {
            assert_refused(kind, "Copy.", &[Violation::PeriodAtEnd]);
        }
        assert_refused(
            Message,
            "The note is in the bin",
            &[Violation::MissingPeriod],
        );
        assert_refused(
            Message,
            "The disk is full! Delete a note",
            &[Violation::ExclamationMark, Violation::MissingPeriod],
        );
        assert_accepted(Message, &["Is the note in the bin?"]);
        assert_eq!(
            violations(Message, "Open the page of Yahoo!", &["Yahoo!"]),
            [Violation::MissingPeriod],
            "the exclamation mark is a part of the name"
        );
    }

    #[test]
    fn given_ellipsis_when_examined_then_only_at_end_of_command() {
        let misplaced = [Violation::MisplacedEllipsis];

        assert_accepted(Button, &["Export…"]);
        assert_accepted(Message, &["The note is long… and old."]);
        assert_refused(MenuView, "Settings…", &misplaced);
        assert_refused(MenuSwitch, "Sidebar…", &misplaced);
        assert_refused(MenuTitle, "Note…", &misplaced);
        assert_refused(DialogTitle, "Export the note…", &misplaced);
        assert_refused(MenuCommand, "Export… the note", &misplaced);
        assert_refused(MenuCommand, "Export...", &misplaced);
        assert_refused(Message, "The export runs...", &misplaced);
    }

    #[test]
    fn given_courtesy_or_exclamation_mark_when_examined_then_refused() {
        assert_refused(
            Message,
            "Sorry, the folder is full. Please delete a note.",
            &[
                Violation::Courtesy { word: "Sorry" },
                Violation::Courtesy { word: "Please" },
            ],
        );
        assert_refused(
            NotificationTitle,
            "The export is complete!",
            &[Violation::ExclamationMark],
        );
    }

    #[test]
    fn given_answer_as_button_when_examined_then_refused() {
        for word in ["Yes", "No", "Okay"] {
            assert_refused(Button, word, &[Violation::AnswerAsButton { word }]);
        }
        assert_refused(
            Button,
            "OK",
            &[
                Violation::AllCapitals { word: "OK" },
                Violation::AnswerAsButton { word: "OK" },
            ],
        );
        assert_refused(
            Button,
            "Yes, delete the note",
            &[Violation::AnswerAsButton { word: "Yes" }],
        );
    }

    #[test]
    fn given_menu_title_without_object_when_examined_then_refused() {
        for title in [
            "File", "Edit", "View", "Tools", "Options", "More", "Other", "Advanced",
        ] {
            let found = violations(MenuTitle, title, &[]);

            assert!(
                found.contains(&Violation::MenuTitleWithoutObject),
                "{title}: {found:?}"
            );
        }
        assert_refused(
            MenuTitle,
            "file",
            &[
                Violation::NoCapitalAtStart { word: "file" },
                Violation::MenuTitleWithoutObject,
            ],
        );
    }

    #[test]
    fn given_command_without_verb_when_examined_then_refused() {
        assert_accepted(MenuCommand, &["Bring to the front"]);
        for kind in [MenuCommand, Button] {
            for word in ["Settings", "Sidebar", "Selection"] {
                assert_refused(kind, word, &[Violation::NoVerbAtStart { word }]);
            }
            assert_refused(kind, "", &[Violation::CommandWithoutWord]);
        }
    }

    #[test]
    fn given_item_of_submenu_when_examined_then_only_the_submenu_needs_a_verb() {
        assert_accepted(MenuCommand, &["Sort by", "Move to"]);
        for noun in ["Date", "Garden"] {
            assert_accepted(SubmenuCommand, &[noun]);
            let no_verb = Violation::NoVerbAtStart { word: noun };
            assert_refused(MenuCommand, noun, &[no_verb]);
        }
    }

    #[test]
    fn given_item_of_submenu_when_examined_then_all_other_rules_of_a_command() {
        assert_accepted(SubmenuCommand, &["Copy the link", "New folder…"]);
        for kind in [MenuCommand, SubmenuCommand] {
            assert_refused(
                kind,
                "sort by Date!",
                &[
                    Violation::NoCapitalAtStart { word: "sort" },
                    Violation::UnexpectedCapital { word: "Date" },
                    Violation::ExclamationMark,
                ],
            );
            assert_refused(kind, "Copy… the link", &[Violation::MisplacedEllipsis]);
        }
    }

    #[test]
    fn given_verb_as_name_of_object_when_examined_then_refused() {
        for kind in [MenuTitle, Tab] {
            assert_refused(kind, "Rename", &[Violation::VerbAtStart { word: "Rename" }]);
        }
    }

    #[test]
    fn given_verb_that_is_also_noun_when_menu_title_or_command_then_accepted() {
        for kind in [MenuTitle, Tab, MenuCommand] {
            assert_accepted(
                kind,
                &[
                    "Measure", "Share", "Shift", "Increase", "Decrease", "Extract", "Finish",
                    "Paste", "Show", "Select", "Find", "Insert", "Merge", "Format", "Search",
                ],
            );
        }
    }

    #[test]
    fn given_negative_statement_when_examined_then_refused() {
        for (text, found) in [
            ("Do not disturb", "Do not"),
            ("Don't lock the screen", "Don't"),
            ("Don’t lock the screen", "Don’t"),
            ("Not visible", "Not"),
            ("No sound", "No"),
            ("Never lock the screen", "Never"),
            ("Without sound", "Without"),
            ("Disable the sound", "Disable"),
        ] {
            for kind in [Toggle, Checkbox] {
                assert_refused(kind, text, &[Violation::NegativeStatement { found }]);
            }
        }
        assert_refused(
            Checkbox,
            "Do not include…",
            &[
                Violation::MisplacedEllipsis,
                Violation::NegativeStatement { found: "Do not" },
            ],
        );
    }

    #[test]
    fn given_error_code_when_examined_then_text_must_explain_it() {
        for text in [
            "Error 13.",
            "Error E1234.",
            "Status 500.",
            "The system returned E1234.",
            "Error \"13\".",
            "The error code is 13.",
            "An error occurred: 0x80070005.",
            "There was an unexpected error (5).",
            "The system returned 0x80070005.",
            "The system returned \"0x80070005\".",
            "The system returned E100.",
            "A fatal error occurred: 13.",
            "An unknown error with the number 13 occurred.",
            "The internal system error is 13.",
            "This operation has returned the status 13.",
            "There was an unexpected failure: 13.",
            "The operation failed and returned 13.",
            "The errno is 13.",
        ] {
            assert_refused(Message, text, &[Violation::UnexplainedErrorCode]);
        }
        assert_refused(
            Message,
            "The system returned EACCES.",
            &[
                Violation::AllCapitals { word: "EACCES" },
                Violation::UnexplainedErrorCode,
            ],
        );
        assert_refused(
            Message,
            "The exit code is 13.",
            &[
                Violation::RefusedWord {
                    found: "exit",
                    use_instead: &["Close", "Quit"],
                },
                Violation::UnexplainedErrorCode,
            ],
        );
        for title in ["Error 13", "Error E1234"] {
            assert_refused(NotificationTitle, title, &[Violation::UnexplainedErrorCode]);
            assert_refused(DialogTitle, title, &[Violation::UnexplainedErrorCode]);
        }
        assert_accepted(
            Message,
            &[
                "You have no permission to change this folder. The error code is 13.",
                "The disk is full (error E1234).",
                "The number is 13.",
                "The number is 1234.",
                "The number is a12b.",
                "The number is ab123.",
                "The key is F2.",
                "This is A4.",
                "This is B12.",
                "The system has the PDF.",
                "An unexpected error occurred.",
                "The operation failed.",
            ],
        );
        assert_accepted(NotificationTitle, &["The disk is full (error 13)"]);
    }

    #[test]
    fn given_notification_title_when_40_characters_then_too_long() {
        let title_with_39_characters = "The export of the note “ä” is complete1";
        let title_with_40_characters = "The export of the note “ä” is complete12";

        assert_accepted(NotificationTitle, &[title_with_39_characters]);
        assert_refused(
            NotificationTitle,
            title_with_40_characters,
            &[Violation::NotificationTitleTooLong {
                character_count: 40,
            }],
        );
    }
}
