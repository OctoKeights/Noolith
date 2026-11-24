//! Info portions, dialogs and the talk. The port of
//! `Converter/NoolithData/src/Game/Dialog.cpp` (OpenXRay xrGame:
//! `CInfoPortion`, `CPhrase`, `CDialogScriptHelper`, `CPhraseDialog`,
//! `CPhraseDialogManager` with the actor's and the AI's, and `CUITalkWnd`'s
//! running of a talk).
//!
//! It has what an info portion brings, a dialog's phrases from its file or its
//! init function, a dialog between two speakers, and a talk between the actor
//! and a person.
//!
//! The C++ `Talk` keeps references to the library and the host, and here they
//! are handed to each call. A host that wants to end the talk, have its
//! questions found again or add a message from inside one of its own functions
//! (the C++ host calls the talk right there) leaves a signal for the talk
//! (`Talk::signals`), which takes it up as soon as the host's function is back.

use crate::ini::{Ini, get_item, item_count};
use crate::text::{strtol, trim};
use crate::ui::xml::{XmlNode, XmlReader};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::rc::Rc;

pub const NO_SPEAKER: u16 = 0xFFFF;
/// A phrase without <goodwill>.
pub const NO_GOODWILL: i32 = -10000;

/// Reads a file relative to the configs folder, such as "gameplay/dialogs.xml".
pub type ReadConfig<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// Returns the files a system.ltx line names ("a, b, c"), without ".xml".
fn listed_files(system: &Ini, section: &str, line: &str) -> Vec<String> {
    let mut files = Vec::new();
    if let Some(names) = system.read_string(section, line) {
        for i in 0..item_count(names, ',') {
            let item = get_item(names, i, ',');
            let name = trim(&item);
            if !name.is_empty() {
                files.push(name.to_string());
            }
        }
    }
    files
}

fn child_text(node: &XmlNode, name: &str) -> String {
    node.child(name, 0)
        .map_or_else(String::new, |child| child.text.clone())
}

fn child_int(node: &XmlNode, name: &str, fallback: i32) -> i32 {
    node.child(name, 0)
        .filter(|child| !child.text.is_empty())
        .map_or(fallback, |child| strtol(&child.text).0)
}

/// `LoadSequence`: returns every child of that name's text, in file order.
fn load_sequence(node: &XmlNode, name: &str) -> Vec<String> {
    node.children
        .iter()
        .filter(|child| child.name == name)
        .map(|child| child.text.clone())
        .collect()
}

/// `CInfoPortion`: what an info portion brings besides being known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InfoPortion {
    pub id: String,
    /// The actor dialogs it opens.
    pub dialogs: Vec<String>,
    /// The info portions it takes away.
    pub disables: Vec<String>,
    /// Shadow of Chernobyl's tasks it gives.
    pub tasks: Vec<String>,
    /// The encyclopedia and diary articles it adds.
    pub articles: Vec<String>,
    /// And takes away.
    pub articles_disable: Vec<String>,
    /// Script functions run as it's received.
    pub actions: Vec<String>,
}

/// The info portions of the files system.ltx's [info_portions] names
/// (gameplay\).
#[derive(Clone, Debug, Default)]
pub struct InfoPortionLibrary {
    portions: Vec<InfoPortion>,
    by_id: BTreeMap<String, usize>,
}

impl InfoPortionLibrary {
    pub fn load(&mut self, system: &Ini, read: &ReadConfig) -> bool {
        self.portions.clear();
        self.by_id.clear();
        let xml_read = |path: &str| read(path.strip_prefix("configs/").unwrap_or(path));
        for file in listed_files(system, "info_portions", "files") {
            let mut xml = XmlReader::new();
            if !xml.load(&xml_read, "gameplay", &file, false) {
                continue;
            }
            let Some(root) = xml.root() else {
                continue;
            };
            for node in &root.children {
                if node.name != "info_portion" {
                    continue;
                }
                let Some(id) = node
                    .attribute("id")
                    .filter(|id| !id.is_empty() && !self.by_id.contains_key(*id))
                else {
                    continue;
                };
                // `CInfoPortion::load_shared`.
                let portion = InfoPortion {
                    id: id.to_string(),
                    dialogs: load_sequence(node, "dialog"),
                    disables: load_sequence(node, "disable"),
                    articles: load_sequence(node, "article"),
                    articles_disable: load_sequence(node, "article_disable"),
                    tasks: load_sequence(node, "task"),
                    actions: load_sequence(node, "action"),
                };
                self.by_id.insert(portion.id.clone(), self.portions.len());
                self.portions.push(portion);
            }
        }
        !self.portions.is_empty()
    }

    /// Returns an info portion, or `None` for one no file describes (the scripts
    /// give plenty of those: they are only known).
    pub fn find(&self, id: &str) -> Option<&InfoPortion> {
        self.by_id.get(id).map(|&index| &self.portions[index])
    }

    pub fn count(&self) -> usize {
        self.portions.len()
    }
}

/// Shadow of Chernobyl's `ARTICLE_DATA::EArticleType` (`callback.article_info`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArticleType {
    #[default]
    Encyclopedia = 0,
    Journal = 1,
    Task = 2,
    Info = 3,
}

/// One encyclopedia or diary article from `[encyclopedia] files`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Article {
    pub id: String,
    pub name: String,
    pub group: String,
    pub kind: ArticleType,
    pub text: String,
    pub texture: String,
    pub texture_rect: [f32; 4],
    pub ltx_section: String,
}

/// Encyclopedia and diary articles loaded from `system.ltx`'s `[encyclopedia]`.
#[derive(Clone, Debug, Default)]
pub struct ArticleLibrary {
    articles: Vec<Article>,
    by_id: BTreeMap<String, usize>,
}

impl ArticleLibrary {
    pub fn load(&mut self, system: &Ini, read: &ReadConfig) -> bool {
        self.articles.clear();
        self.by_id.clear();
        let xml_read = |path: &str| read(path.strip_prefix("configs/").unwrap_or(path));
        for file in listed_files(system, "encyclopedia", "files") {
            let mut xml = XmlReader::new();
            if !xml.load(&xml_read, "gameplay", &file, false) {
                continue;
            }
            let Some(root) = xml.root() else {
                continue;
            };
            for node in root.children.iter().filter(|n| n.name == "article") {
                if let Some(article) = parse_article_node(node, &self.by_id) {
                    self.by_id.insert(article.id.clone(), self.articles.len());
                    self.articles.push(article);
                }
            }
        }
        !self.articles.is_empty()
    }

    pub fn find(&self, id: &str) -> Option<&Article> {
        self.by_id.get(id).map(|&idx| &self.articles[idx])
    }

    pub fn all(&self) -> &[Article] {
        &self.articles
    }

    pub fn count(&self) -> usize {
        self.articles.len()
    }
}

fn parse_article_node(node: &XmlNode, seen: &BTreeMap<String, usize>) -> Option<Article> {
    let id = node
        .attribute("id")
        .filter(|id| !id.is_empty() && !seen.contains_key(*id))?;
    let kind = match node.attribute("article_type").unwrap_or("encyclopedia") {
        "journal" => ArticleType::Journal,
        "task" => ArticleType::Task,
        "info" => ArticleType::Info,
        _ => ArticleType::Encyclopedia,
    };
    let mut texture = String::new();
    let mut texture_rect = [0.0f32; 4];
    if let Some(tex) = node.child("texture", 0) {
        texture = tex.text.clone();
        let f = |attr: &str| {
            tex.attribute(attr)
                .map_or(0.0, |v| crate::text::atof(v) as f32)
        };
        let (x, y, w, h) = (f("x"), f("y"), f("width"), f("height"));
        if w > 0.0 && h > 0.0 {
            texture_rect = [x, y, x + w, y + h];
        }
    }
    let mut text = child_text(node, "text");
    if text.is_empty() {
        text = node.text.clone();
    }
    Some(Article {
        id: id.to_string(),
        name: node.attribute("name").unwrap_or(id).to_string(),
        group: node.attribute("group").unwrap_or("").to_string(),
        kind,
        text,
        texture,
        texture_rect,
        ltx_section: child_text(node, "ltx"),
    })
}

/// `CDialogScriptHelper` ("CPhraseScript" to the scripts): a phrase's or a
/// dialog's conditions and actions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DialogScript {
    /// Script functions, all of which must hold.
    pub preconditions: Vec<String>,
    /// Script functions run as the phrase is said.
    pub actions: Vec<String>,
    pub has_info: Vec<String>,
    pub dont_has_info: Vec<String>,
    pub give_info: Vec<String>,
    pub disable_info: Vec<String>,
    /// `SetScriptText`: a function giving the phrase's text.
    pub script_text: String,
}

impl DialogScript {
    pub fn add_precondition(&mut self, s: &str) {
        self.preconditions.push(s.to_string());
    }

    pub fn add_action(&mut self, s: &str) {
        self.actions.push(s.to_string());
    }

    pub fn add_has_info(&mut self, s: &str) {
        self.has_info.push(s.to_string());
    }

    pub fn add_dont_has_info(&mut self, s: &str) {
        self.dont_has_info.push(s.to_string());
    }

    pub fn add_give_info(&mut self, s: &str) {
        self.give_info.push(s.to_string());
    }

    pub fn add_disable_info(&mut self, s: &str) {
        self.disable_info.push(s.to_string());
    }

    pub fn set_script_text(&mut self, s: &str) {
        self.script_text = s.to_string();
    }

    /// `CDialogScriptHelper::Load`.
    fn load(&mut self, node: &XmlNode) {
        self.preconditions = load_sequence(node, "precondition");
        self.actions = load_sequence(node, "action");
        self.has_info = load_sequence(node, "has_info");
        self.dont_has_info = load_sequence(node, "dont_has_info");
        self.give_info = load_sequence(node, "give_info");
        self.disable_info = load_sequence(node, "disable_info");
    }
}

/// `CPhrase`.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub id: String,
    /// A string table id, or the text itself.
    pub text: String,
    /// <script_text>: a function giving the text.
    pub script_text_id: String,
    pub goodwill: i32,
    pub finalizer: bool,
    pub script: DialogScript,
    /// The phrases the other speaker may answer with, in file order.
    pub next: Vec<String>,
}

impl Default for Phrase {
    fn default() -> Self {
        Phrase {
            id: String::new(),
            text: String::new(),
            script_text_id: String::new(),
            goodwill: NO_GOODWILL,
            finalizer: false,
            script: DialogScript::default(),
            next: Vec::new(),
        }
    }
}

impl Phrase {
    /// `CPhrase::IsDummy`: returns whether there is nothing to show (the player
    /// isn't asked: it is said by itself).
    pub fn is_dummy(&self) -> bool {
        self.text.is_empty() && self.script_text_id.is_empty()
    }
}

/// `SPhraseDialogData`: a dialog as its file (or its init function) describes
/// it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DialogData {
    pub id: String,
    pub caption: String,
    pub priority: i32,
    /// The conditions for the dialog to be offered at all.
    pub script: DialogScript,
    phrases: Vec<Phrase>,
    by_id: BTreeMap<String, usize>,
}

impl DialogData {
    /// `CPhraseDialog::AddPhrase`: adds the phrase (`None` if one with this id is
    /// there already: the first stays) and, either way, the link from the previous
    /// phrase to it ("" for no previous phrase).
    pub fn add_phrase(
        &mut self,
        text: &str,
        phrase_id: &str,
        previous_id: &str,
        goodwill_level: i32,
    ) -> Option<&mut Phrase> {
        let mut added = None;
        if !self.by_id.contains_key(phrase_id) {
            added = Some(self.phrases.len());
            self.by_id.insert(phrase_id.to_string(), self.phrases.len());
            self.phrases.push(Phrase {
                id: phrase_id.to_string(),
                text: text.to_string(),
                goodwill: goodwill_level,
                ..Phrase::default()
            });
        }
        if !previous_id.is_empty()
            && let Some(previous) = self.find_mut(previous_id)
            && !previous.next.iter().any(|next| next == phrase_id)
        {
            previous.next.push(phrase_id.to_string());
        }
        added.map(|index| &mut self.phrases[index])
    }

    pub fn find(&self, phrase_id: &str) -> Option<&Phrase> {
        self.by_id.get(phrase_id).map(|&index| &self.phrases[index])
    }

    pub fn find_mut(&mut self, phrase_id: &str) -> Option<&mut Phrase> {
        self.by_id
            .get(phrase_id)
            .map(|&index| &mut self.phrases[index])
    }

    fn index_of(&self, phrase_id: &str) -> Option<usize> {
        self.by_id.get(phrase_id).copied()
    }

    pub fn phrase_count(&self) -> usize {
        self.phrases.len()
    }

    pub fn phrase_at(&self, index: usize) -> &Phrase {
        &self.phrases[index]
    }
}

/// What a dialog asks of the game and its scripts. Speakers are object ids
/// (`NO_SPEAKER` for none).
pub trait DialogHost {
    /// Returns whether the actor has an info portion (`CDialogScriptHelper` checks
    /// and gives the actor's, whoever speaks).
    fn has_info(&mut self, info: &str) -> bool;
    fn transfer_info(&mut self, info: &str, give: bool);
    /// A condition `function(speaker1, speaker2, dialog, phrase, next)`. One that
    /// can't be found holds.
    fn precondition(
        &mut self,
        function: &str,
        speaker1: u16,
        speaker2: u16,
        dialog: &str,
        phrase: &str,
        next: &str,
    ) -> bool;
    /// An action `function(speaker1, speaker2, dialog, phrase)`.
    fn action(&mut self, function: &str, speaker1: u16, speaker2: u16, dialog: &str, phrase: &str);
    /// A phrase's <script_text> `function(speaker, dialog, phrase)`, where
    /// `speaker` is the one who isn't the actor.
    fn phrase_text(&mut self, function: &str, speaker: u16, dialog: &str, phrase: &str) -> String;
    /// A phrase script's `SetScriptText` `function(speaker1, speaker2, dialog,
    /// phrase)`.
    fn script_text(
        &mut self,
        function: &str,
        speaker1: u16,
        speaker2: u16,
        dialog: &str,
        phrase: &str,
    ) -> String;
    /// A dialog's <init_func>(dialog): the scripts add its phrases.
    fn init_dialog(&mut self, function: &str, dialog: &mut DialogData);
    /// Returns the dialogs the actor's known info portions open, in the order they
    /// became known.
    fn actor_info_dialogs(&mut self) -> Vec<String>;
    /// `RELATION_REGISTRY().GetAttitude(from, to)`.
    fn attitude(&mut self, from: u16, to: u16) -> i32;
    /// Returns 0..n-1.
    fn random(&mut self, n: i32) -> i32;
    /// Something X-Ray would stop on (a dialog without phrases, an unknown dialog).
    fn error(&mut self, _message: &str) {}
}

/// `CDialogScriptHelper::Precondition` (the two speakers' form): the info
/// portions, then every function.
fn holds(
    script: &DialogScript,
    host: &mut dyn DialogHost,
    speaker1: u16,
    speaker2: u16,
    dialog: &str,
    phrase: &str,
    next: &str,
) -> bool {
    for info in &script.has_info {
        if !host.has_info(info) {
            return false;
        }
    }
    for info in &script.dont_has_info {
        if host.has_info(info) {
            return false;
        }
    }
    for function in &script.preconditions {
        if function.is_empty() {
            continue;
        }
        if !host.precondition(function, speaker1, speaker2, dialog, phrase, next) {
            return false;
        }
    }
    true
}

/// `CDialogScriptHelper::Action` (the two speakers' form): the info portions
/// first, then the functions.
fn act(
    script: &DialogScript,
    host: &mut dyn DialogHost,
    speaker1: u16,
    speaker2: u16,
    dialog: &str,
    phrase: &str,
) {
    for info in &script.give_info {
        host.transfer_info(info, true);
    }
    for info in &script.disable_info {
        host.transfer_info(info, false);
    }
    for function in &script.actions {
        if !function.is_empty() {
            host.action(function, speaker1, speaker2, dialog, phrase);
        }
    }
}

/// `CPhraseDialog::AddPhrase` (from the file): the phrase, then the ones linked
/// from it.
fn add_phrase_from_xml(
    data: &mut DialogData,
    nodes: &BTreeMap<&str, &XmlNode>,
    node: &XmlNode,
    phrase_id: &str,
    previous_id: &str,
    host: &mut dyn DialogHost,
) {
    let Some(phrase) = data.add_phrase(
        &child_text(node, "text"),
        phrase_id,
        previous_id,
        child_int(node, "goodwill", NO_GOODWILL),
    ) else {
        return; // there already: only the link was added
    };
    phrase.finalizer = child_int(node, "is_final", 0) == 1;
    phrase.script_text_id = child_text(node, "script_text");
    phrase.script.load(node);
    for child in &node.children {
        if child.name != "next" {
            continue;
        }
        let next_id = trim(&child.text);
        let Some(next) = nodes.get(next_id) else {
            host.error(&format!(
                "dialog {}: phrase {} leads to phrase {}, which isn't there",
                data.id, phrase_id, next_id
            ));
            continue;
        };
        add_phrase_from_xml(data, nodes, next, next_id, phrase_id, host);
    }
}

struct DialogFile {
    xml: XmlReader,
    /// Which of the root's children are dialogs.
    dialogs: Vec<usize>,
}

/// The dialogs of the files system.ltx's [dialogs] names (gameplay\), each
/// built on first use.
#[derive(Default)]
pub struct DialogLibrary {
    files: Vec<DialogFile>,
    /// Id to (file, dialog of the file).
    index: BTreeMap<String, (usize, usize)>,
    order: Vec<String>,
    built: BTreeMap<String, Rc<RefCell<DialogData>>>,
}

impl DialogLibrary {
    pub fn load(&mut self, system: &Ini, read: &ReadConfig) -> bool {
        self.files.clear();
        self.index.clear();
        self.order.clear();
        self.built.clear();
        let xml_read = |path: &str| read(path.strip_prefix("configs/").unwrap_or(path));
        for name in listed_files(system, "dialogs", "files") {
            let mut file = DialogFile {
                xml: XmlReader::new(),
                dialogs: Vec::new(),
            };
            if !file.xml.load(&xml_read, "gameplay", &name, false) {
                continue;
            }
            let Some(root) = file.xml.root() else {
                continue;
            };
            for (at, node) in root.children.iter().enumerate() {
                if node.name != "dialog" {
                    continue;
                }
                if let Some(id) = node
                    .attribute("id")
                    .filter(|id| !id.is_empty() && !self.index.contains_key(*id))
                {
                    self.index
                        .insert(id.to_string(), (self.files.len(), file.dialogs.len()));
                    self.order.push(id.to_string());
                }
                file.dialogs.push(at);
            }
            self.files.push(file);
        }
        !self.index.is_empty()
    }

    pub fn has(&self, id: &str) -> bool {
        self.index.contains_key(id)
    }

    pub fn ids(&self) -> Vec<String> {
        self.order.clone()
    }

    pub fn count(&self) -> usize {
        self.index.len()
    }

    /// Forgets the built dialogs. In a new game, the init functions run again.
    pub fn reset(&mut self) {
        self.built.clear();
    }

    /// `CPhraseDialog::load_shared`: returns the dialog, its phrases read from the
    /// file from phrase "0" on, or added by its init function, and kept from then
    /// on. Returns `None` if there is no such dialog.
    pub fn get(&mut self, id: &str, host: &mut dyn DialogHost) -> Option<Rc<RefCell<DialogData>>> {
        if let Some(done) = self.built.get(id) {
            return Some(done.clone());
        }
        let &(file, dialog) = self.index.get(id)?;
        let file = &self.files[file];
        let node = &file.xml.root()?.children[file.dialogs[dialog]];

        let mut data = DialogData {
            id: id.to_string(),
            ..DialogData::default()
        };
        if let Some(priority) = node.attribute("priority") {
            data.priority = strtol(priority).0;
        }
        data.caption = child_text(node, "caption");
        data.script.load(node);
        let data = Rc::new(RefCell::new(data));
        self.built.insert(id.to_string(), data.clone());

        let Some(list) = node.child("phrase_list", 0) else {
            // No phrases in the file, so the scripts add them.
            let function = child_text(node, "init_func");
            if function.is_empty() {
                host.error(&format!(
                    "dialog {id} has neither phrases nor an init function"
                ));
            } else {
                host.init_dialog(&function, &mut data.borrow_mut());
            }
            return Some(data);
        };
        let mut nodes: BTreeMap<&str, &XmlNode> = BTreeMap::new();
        for child in &list.children {
            if child.name == "phrase"
                && let Some(phrase_id) = child.attribute("id")
            {
                // The first with an id, as `NavigateToNodeWithAttribute` finds it.
                nodes.entry(phrase_id).or_insert(child);
            }
        }
        let Some(start) = nodes.get("0") else {
            host.error(&format!("dialog {id} has no phrase 0"));
            return Some(data);
        };
        add_phrase_from_xml(&mut data.borrow_mut(), &nodes, start, "0", "", host);
        Some(data)
    }
}

/// `CPhraseDialog`: a dialog between two speakers. The first speaker says
/// phrase "0", and after each phrase the other one speaks, choosing among the
/// phrases linked from it whose conditions hold.
pub struct PhraseDialog {
    data: Rc<RefCell<DialogData>>,
    said_phrase: String,
    /// Which of the data's phrases can be said now.
    phrase_list: Vec<usize>,
    first: u16,
    second: u16,
    first_is_speaking: bool,
    finished: bool,
}

impl PhraseDialog {
    pub fn new(data: Rc<RefCell<DialogData>>) -> PhraseDialog {
        PhraseDialog {
            data,
            said_phrase: String::new(),
            phrase_list: Vec::new(),
            first: NO_SPEAKER,
            second: NO_SPEAKER,
            first_is_speaking: true,
            finished: false,
        }
    }

    pub fn id(&self) -> String {
        self.data.borrow().id.clone()
    }

    pub fn data(&self) -> &Rc<RefCell<DialogData>> {
        &self.data
    }

    pub fn priority(&self) -> i32 {
        self.data.borrow().priority
    }

    /// Returns the dialog's own conditions, for `speaker1` offering it to
    /// `speaker2`.
    pub fn precondition(&self, host: &mut dyn DialogHost, speaker1: u16, speaker2: u16) -> bool {
        let (script, id) = {
            let data = self.data.borrow();
            (data.script.clone(), data.id.clone())
        };
        holds(&script, host, speaker1, speaker2, &id, "", "")
    }

    pub fn init(&mut self, first_speaker: u16, second_speaker: u16) {
        self.first = first_speaker;
        self.second = second_speaker;
        self.said_phrase.clear();
        self.phrase_list.clear();
        if let Some(start) = self.data.borrow().index_of("0") {
            self.phrase_list.push(start);
        }
        self.finished = false;
        self.first_is_speaking = true;
    }

    pub fn is_inited(&self) -> bool {
        self.first != NO_SPEAKER && self.second != NO_SPEAKER
    }

    /// `CPhraseDialog::SayPhrase`: the current speaker says the phrase. Its info
    /// portions are given, its actions run, and the phrases the other may answer
    /// with are found (the highest goodwill first). Returns false once the dialog
    /// is over.
    pub fn say_phrase(&mut self, host: &mut dyn DialogHost, phrase_id: &str) -> bool {
        self.said_phrase = phrase_id.to_string();
        let first_was_speaking = self.first_is_speaking;
        self.first_is_speaking = !self.first_is_speaking;
        // The one saying the phrase, then the one hearing it.
        let speaker = if first_was_speaking {
            self.first
        } else {
            self.second
        };
        let listener = if first_was_speaking {
            self.second
        } else {
            self.first
        };

        self.phrase_list.clear();
        let (dialog, said) = {
            let data = self.data.borrow();
            (data.id.clone(), data.find(phrase_id).cloned())
        };
        let Some(said) = said else {
            host.error(&format!("dialog {dialog} has no phrase {phrase_id}"));
            self.finished = true;
            return false;
        };
        act(&said.script, host, speaker, listener, &dialog, phrase_id);

        if said.next.is_empty() {
            self.finished = true;
            return false;
        }
        // What the listener can answer with now.
        let mut answers: Vec<(usize, i32)> = Vec::new();
        for next_id in &said.next {
            let next = {
                let data = self.data.borrow();
                data.index_of(next_id).map(|index| {
                    (
                        index,
                        data.phrases[index].script.clone(),
                        data.phrases[index].goodwill,
                    )
                })
            };
            if let Some((index, script, goodwill)) = next
                && holds(
                    &script, host, listener, speaker, &dialog, phrase_id, next_id,
                )
            {
                answers.push((index, goodwill));
            }
        }
        if answers.is_empty() {
            // X-Ray stops the game here ("No available phrase to say"), and the dialog just
            // ends.
            host.error(&format!(
                "No available phrase to say, dialog[{dialog}] after phrase {phrase_id}"
            ));
            self.finished = true;
            return false;
        }
        answers.sort_by_key(|answer| Reverse(answer.1));
        self.phrase_list = answers.into_iter().map(|(index, _)| index).collect();
        self.finished = false;
        true
    }

    /// `GetPhraseText`: returns the text as written (a string table id usually), or
    /// what its function gives.
    pub fn phrase_text(&self, host: &mut dyn DialogHost, phrase_id: &str, actor: u16) -> String {
        let (dialog, phrase) = {
            let data = self.data.borrow();
            (data.id.clone(), data.find(phrase_id).cloned())
        };
        let Some(phrase) = phrase else {
            return String::new();
        };
        if !phrase.script_text_id.is_empty() {
            return host.phrase_text(
                &phrase.script_text_id,
                if self.first == actor {
                    self.second
                } else {
                    self.first
                },
                &dialog,
                phrase_id,
            );
        }
        if phrase.script.script_text.is_empty() {
            return phrase.text;
        }
        host.script_text(
            &phrase.script.script_text,
            self.first,
            self.second,
            &dialog,
            phrase_id,
        )
    }

    /// Returns the caption, or else phrase "0"'s text.
    pub fn caption(&self, host: &mut dyn DialogHost, actor: u16) -> String {
        let caption = self.data.borrow().caption.clone();
        if !caption.is_empty() {
            caption
        } else {
            self.phrase_text(host, "0", actor)
        }
    }

    /// Returns the phrases that can be said now.
    pub fn phrase_list(&self) -> Vec<Phrase> {
        let data = self.data.borrow();
        self.phrase_list
            .iter()
            .map(|&index| data.phrases[index].clone())
            .collect()
    }

    pub fn all_is_dummy(&self) -> bool {
        let data = self.data.borrow();
        self.phrase_list
            .iter()
            .all(|&index| data.phrases[index].is_dummy())
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn first_speaker(&self) -> u16 {
        self.first
    }

    pub fn second_speaker(&self) -> u16 {
        self.second
    }

    pub fn current_speaker(&self) -> u16 {
        if self.first_is_speaking {
            self.first
        } else {
            self.second
        }
    }

    pub fn last_phrase(&self) -> &str {
        &self.said_phrase
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Question {
    /// A dialog's id in topic mode, or else a phrase's.
    pub id: String,
    /// A string table id usually, which the window translates.
    pub text: String,
    pub number: i32,
    pub finalizer: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub speaker: u16,
    pub actor: bool,
    /// A message the scripts put into the talk (`give_talk_message`: an item or
    /// money changing hands), drawn with its icon by the window's template instead
    /// of as someone's words.
    pub iconed: bool,
    pub caption: String,
    pub texture: String,
    pub template_name: String,
    /// Left, top, right and bottom, or all 0 for the texture's own.
    pub texture_rect: [f32; 4],
}

impl Default for Answer {
    fn default() -> Self {
        Answer {
            text: String::new(),
            speaker: NO_SPEAKER,
            actor: false,
            iconed: false,
            caption: String::new(),
            texture: String::new(),
            template_name: String::new(),
            texture_rect: [0.0; 4],
        }
    }
}

/// What a host asks of the talk from inside one of its own functions.
#[derive(Clone, Debug, PartialEq)]
pub enum TalkSignal {
    /// `Talk::stop`.
    Stop,
    /// `Talk::need_update_questions`.
    NeedUpdateQuestions,
    /// `Talk::add_iconed_message`.
    IconedMessage {
        caption: String,
        text: String,
        texture: String,
        texture_rect: Option<[f32; 4]>,
        template_name: String,
    },
}

pub type TalkSignals = Rc<RefCell<Vec<TalkSignal>>>;

type SharedDialog = Rc<RefCell<PhraseDialog>>;

/// A talk between the actor and a person, as `CUITalkWnd` runs it with the two
/// dialog managers. The person opens with their start dialog. Then the actor
/// picks a topic among the dialogs open to them (those their info portions
/// open, and the person's own actor dialogs) or, inside a dialog, a phrase, and
/// the person answers by themselves.
pub struct Talk {
    signals: TalkSignals,
    active: bool,
    need_update: bool,
    actor: u16,
    partner: u16,
    partner_start_dialog: String,
    partner_actor_dialogs: Vec<String>,
    actor_available: Vec<SharedDialog>,
    partner_available: Vec<SharedDialog>,
    current: Option<SharedDialog>,
    questions: Vec<Question>,
    answers: Vec<Answer>,
}

impl Default for Talk {
    fn default() -> Self {
        Talk {
            signals: Rc::new(RefCell::new(Vec::new())),
            active: false,
            need_update: false,
            actor: NO_SPEAKER,
            partner: NO_SPEAKER,
            partner_start_dialog: String::new(),
            partner_actor_dialogs: Vec::new(),
            actor_available: Vec::new(),
            partner_available: Vec::new(),
            current: None,
            questions: Vec::new(),
            answers: Vec::new(),
        }
    }
}

impl Talk {
    pub fn new() -> Talk {
        Talk::default()
    }

    /// Returns where a host leaves what it wants of the talk while one of its
    /// functions runs.
    pub fn signals(&self) -> TalkSignals {
        self.signals.clone()
    }

    /// Takes what the host asked for meanwhile, in the order it asked.
    fn take_signals(&mut self) {
        let signals: Vec<TalkSignal> = self.signals.borrow_mut().drain(..).collect();
        for signal in signals {
            match signal {
                TalkSignal::Stop => self.stop(),
                TalkSignal::NeedUpdateQuestions => self.need_update = true,
                TalkSignal::IconedMessage {
                    caption,
                    text,
                    texture,
                    texture_rect,
                    template_name,
                } => self.add_iconed_message(
                    &caption,
                    &text,
                    &texture,
                    texture_rect.as_ref(),
                    &template_name,
                ),
            }
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn actor(&self) -> u16 {
        self.actor
    }

    pub fn partner(&self) -> u16 {
        self.partner
    }

    /// The questions are found again at the next update (an info portion changed, a
    /// phrase came).
    pub fn need_update_questions(&mut self) {
        self.need_update = true;
    }

    pub fn topic_mode(&self) -> bool {
        self.current.is_none()
    }

    pub fn questions(&self) -> &[Question] {
        &self.questions
    }

    /// Returns everything said since the talk started, in order.
    pub fn answers(&self) -> &[Answer] {
        &self.answers
    }

    /// Returns the dialog being spoken, or `None` in topic mode.
    pub fn current(&self) -> Option<&SharedDialog> {
        self.current.as_ref()
    }

    fn add_answer(&mut self, text: String, speaker: u16) {
        if text.is_empty() {
            return; // nothing is shown for an empty phrase
        }
        self.answers.push(Answer {
            text,
            speaker,
            actor: speaker == self.actor,
            ..Answer::default()
        });
    }

    /// `CUITalkWnd::AddIconedMessage`, which does nothing when no talk is on. An
    /// empty template is "iconed_answer_item".
    pub fn add_iconed_message(
        &mut self,
        caption: &str,
        text: &str,
        texture: &str,
        texture_rect: Option<&[f32; 4]>,
        template_name: &str,
    ) {
        if !self.active {
            return;
        }
        self.answers.push(Answer {
            text: text.to_string(),
            iconed: true,
            caption: caption.to_string(),
            texture: texture.to_string(),
            template_name: if template_name.is_empty() {
                "iconed_answer_item"
            } else {
                template_name
            }
            .to_string(),
            texture_rect: texture_rect.copied().unwrap_or([0.0; 4]),
            ..Answer::default()
        });
    }

    /// `CPhraseDialogManager::AddAvailableDialog`.
    fn add_available(
        library: &mut DialogLibrary,
        host: &mut dyn DialogHost,
        list: &mut Vec<SharedDialog>,
        checked: &mut Vec<String>,
        id: &str,
        owner: u16,
        other: u16,
    ) {
        if id.is_empty() || checked.iter().any(|done| done == id) {
            return;
        }
        checked.push(id.to_string());
        let Some(data) = library.get(id, host) else {
            host.error(&format!("there is no dialog {id}"));
            return;
        };
        if data.borrow().find("0").is_none() {
            return;
        }
        let dialog = PhraseDialog::new(data);
        if dialog.precondition(host, owner, other) {
            list.push(Rc::new(RefCell::new(dialog)));
        }
    }

    fn update_available(
        &mut self,
        library: &mut DialogLibrary,
        host: &mut dyn DialogHost,
        for_actor: bool,
    ) {
        let mut checked: Vec<String> = Vec::new();
        let mut list: Vec<SharedDialog> = Vec::new();
        if for_actor {
            // `CActor::UpdateAvailableDialogs`.
            for id in host.actor_info_dialogs() {
                Self::add_available(
                    library,
                    host,
                    &mut list,
                    &mut checked,
                    &id,
                    self.actor,
                    self.partner,
                );
            }
            for id in &self.partner_actor_dialogs {
                Self::add_available(
                    library,
                    host,
                    &mut list,
                    &mut checked,
                    id,
                    self.actor,
                    self.partner,
                );
            }
        } else {
            // `CAI_PhraseDialogManager::UpdateAvailableDialogs`.
            Self::add_available(
                library,
                host,
                &mut list,
                &mut checked,
                &self.partner_start_dialog,
                self.partner,
                self.actor,
            );
            Self::add_available(
                library,
                host,
                &mut list,
                &mut checked,
                "hello_dialog",
                self.partner,
                self.actor,
            );
        }
        list.sort_by_key(|dialog| Reverse(dialog.borrow().priority()));
        self.take_signals();
        // A talk the host ended meanwhile has its lists emptied, and gets these all the
        // same.
        if for_actor {
            self.actor_available = list;
        } else {
            self.partner_available = list;
        }
    }

    /// `CUITalkWnd::InitTalkDialog`. `start_dialog` is the person's (as the scripts
    /// set it, or else their character's; it may be empty), tried before
    /// "hello_dialog". `actor_dialogs` are their character's.
    pub fn start(
        &mut self,
        library: &mut DialogLibrary,
        host: &mut dyn DialogHost,
        actor_id: u16,
        partner_id: u16,
        start_dialog: &str,
        actor_dialogs: Vec<String>,
    ) {
        self.stop();
        self.active = true;
        self.actor = actor_id;
        self.partner = partner_id;
        self.partner_start_dialog = start_dialog.to_string();
        self.partner_actor_dialogs = actor_dialogs;
        self.answers.clear();

        // `CUITalkWnd::InitOthersStartDialog`: the person speaks first.
        self.update_available(library, host, false);
        if self.active && !self.partner_available.is_empty() {
            let dialog = self.partner_available[0].clone();
            self.current = Some(dialog.clone());
            dialog.borrow_mut().init(self.partner, self.actor);
            let text = dialog.borrow().phrase_text(host, "0", self.actor);
            self.take_signals();
            self.add_answer(text, self.partner);
            dialog.borrow_mut().say_phrase(host, "0");
            self.take_signals();
            if !self.active {
                return;
            }
            if dialog.borrow().is_finished() {
                self.current = None; // to choosing a topic
            }
        }
        if !self.active {
            return;
        }
        self.need_update = true;
        self.update(library, host);
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.need_update = false;
        self.current = None;
        self.questions.clear();
        self.actor_available.clear();
        self.partner_available.clear();
    }

    pub fn update(&mut self, library: &mut DialogLibrary, host: &mut dyn DialogHost) {
        if self.active && self.need_update {
            self.update_questions(library, host, 0);
        }
    }

    /// `CAI_PhraseDialogManager::AnswerPhrase`.
    fn partner_answers(&mut self, host: &mut dyn DialogHost) {
        let Some(dialog) = self.current.clone() else {
            return;
        };
        let list = dialog.borrow().phrase_list();
        if dialog.borrow().is_finished() || list.is_empty() {
            return;
        }
        let attitude = host.attitude(self.actor, self.partner);
        // Sic: the goodwill compared is always the last phrase's (the rudest). The
        // first phrase if the attitude reaches it, or else the last, then any phrase
        // when the two have the same goodwill.
        let mut number = list.len() as i32 - 1;
        let goodwill = list[number as usize].goodwill;
        if attitude >= goodwill {
            number = 0;
        }
        if goodwill == list[number as usize].goodwill {
            number = host.random(list.len() as i32);
        }
        number = number.max(0).min(list.len() as i32 - 1);
        let phrase_id = list[number as usize].id.clone();
        let text = dialog.borrow().phrase_text(host, &phrase_id, self.actor);
        self.take_signals();
        self.add_answer(text, self.partner);
        dialog.borrow_mut().say_phrase(host, &phrase_id);
        self.take_signals();
    }

    /// `CUITalkWnd::SayPhrase`: the actor says it, and the person answers by
    /// themselves.
    fn say(&mut self, host: &mut dyn DialogHost, phrase_id: &str) {
        let Some(dialog) = self.current.clone() else {
            return;
        };
        let text = dialog.borrow().phrase_text(host, phrase_id, self.actor);
        self.take_signals();
        self.add_answer(text, self.actor);
        let goes_on = dialog.borrow_mut().say_phrase(host, phrase_id);
        self.take_signals();
        if !self.active {
            return; // an action ended the talk
        }
        if goes_on {
            self.partner_answers(host);
        }
        if !self.active {
            return;
        }
        if self
            .current
            .as_ref()
            .is_some_and(|current| Rc::ptr_eq(current, &dialog))
            && dialog.borrow().is_finished()
        {
            self.current = None;
        }
    }

    /// `CUITalkWnd::AskQuestion`: the actor picks a question by its id. Returns
    /// false if it isn't offered.
    pub fn ask(&mut self, host: &mut dyn DialogHost, question_id: &str) -> bool {
        if !self.active || self.need_update {
            return false; // the questions shown are stale (a quick double click)
        }
        if !self.questions.iter().any(|q| q.id == question_id) {
            return false;
        }
        let mut phrase_id = question_id.to_string();
        if self.topic_mode() {
            let Some(topic) = self
                .actor_available
                .iter()
                .find(|d| d.borrow().id() == question_id)
                .cloned()
            else {
                return false;
            };
            topic.borrow_mut().init(self.actor, self.partner);
            self.current = Some(topic);
            phrase_id = "0".to_string();
        }
        self.say(host, &phrase_id);
        if self.active {
            self.need_update = true;
        }
        true
    }

    /// `CUITalkWnd::UpdateQuestions`.
    fn update_questions(
        &mut self,
        library: &mut DialogLibrary,
        host: &mut dyn DialogHost,
        depth: i32,
    ) {
        self.questions.clear();
        match self.current.clone() {
            None => {
                self.update_available(library, host, true);
                if !self.active {
                    return;
                }
                for (number, dialog) in (0..).zip(self.actor_available.clone()) {
                    let finalizer = dialog
                        .borrow()
                        .data()
                        .borrow()
                        .find("0")
                        .is_some_and(|start| start.finalizer);
                    let text = dialog.borrow().caption(host, self.actor);
                    self.take_signals();
                    if !text.is_empty() {
                        let id = dialog.borrow().id();
                        self.questions.push(Question {
                            id,
                            text,
                            number,
                            finalizer,
                        });
                    }
                }
            }
            Some(current) if current.borrow().current_speaker() == self.actor => {
                // Only phrases with nothing to show, so one is said without asking the player.
                let list = current.borrow().phrase_list();
                if !list.is_empty() && current.borrow().all_is_dummy() {
                    let pick = host
                        .random(list.len() as i32)
                        .max(0)
                        .min(list.len() as i32 - 1);
                    let phrase_id = list[pick as usize].id.clone();
                    self.say(host, &phrase_id);
                    if !self.active {
                        return;
                    }
                }
                match self.current.clone() {
                    Some(current) if !current.borrow().all_is_dummy() => {
                        for (number, phrase) in (0..).zip(current.borrow().phrase_list()) {
                            let text = current.borrow().phrase_text(host, &phrase.id, self.actor);
                            self.take_signals();
                            if !text.is_empty() {
                                self.questions.push(Question {
                                    id: phrase.id.clone(),
                                    text,
                                    number,
                                    finalizer: phrase.finalizer,
                                });
                            }
                        }
                    }
                    current => {
                        if depth < 64
                            && current
                                .is_none_or(|current| !current.borrow().phrase_list.is_empty())
                        {
                            self.update_questions(library, host, depth + 1);
                            return;
                        }
                    }
                }
            }
            Some(_) => {}
        }
        self.need_update = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;
    use std::collections::BTreeSet;

    struct Host {
        known: BTreeSet<String>,
        log: Vec<String>,
        portions: InfoPortionLibrary,
        stop_on_action: Option<TalkSignals>,
        inits: i32,
        trader: bool,
    }

    impl DialogHost for Host {
        fn has_info(&mut self, info: &str) -> bool {
            self.known.contains(info)
        }

        fn transfer_info(&mut self, info: &str, give: bool) {
            if give {
                self.known.insert(info.to_string());
            } else {
                self.known.remove(info);
            }
        }

        fn precondition(
            &mut self,
            function: &str,
            _: u16,
            _: u16,
            _: &str,
            _: &str,
            _: &str,
        ) -> bool {
            if function == "scripts.is_trader" {
                self.trader
            } else {
                true
            }
        }

        fn action(
            &mut self,
            function: &str,
            speaker1: u16,
            speaker2: u16,
            dialog: &str,
            phrase: &str,
        ) {
            self.log.push(format!(
                "{function} {speaker1} {speaker2} {dialog} {phrase}"
            ));
            if let Some(signals) = &self.stop_on_action {
                signals.borrow_mut().push(TalkSignal::Stop);
            }
        }

        fn phrase_text(&mut self, function: &str, speaker: u16, _: &str, phrase: &str) -> String {
            format!("{function}:{speaker}:{phrase}")
        }

        fn script_text(&mut self, function: &str, _: u16, _: u16, _: &str, _: &str) -> String {
            function.to_string()
        }

        fn init_dialog(&mut self, function: &str, dialog: &mut DialogData) {
            self.inits += 1;
            self.log.push(format!("init {function}"));
            dialog.add_phrase("s_0", "0", "", NO_GOODWILL);
            if let Some(answer) = dialog.add_phrase("s_1", "1", "0", NO_GOODWILL) {
                answer.script.add_has_info("plain");
            }
            dialog.add_phrase("again", "1", "0", NO_GOODWILL);
        }

        fn actor_info_dialogs(&mut self) -> Vec<String> {
            let mut out = Vec::new();
            for info in &self.known {
                if let Some(p) = self.portions.find(info) {
                    out.extend(p.dialogs.iter().cloned());
                }
            }
            out
        }

        fn attitude(&mut self, _: u16, _: u16) -> i32 {
            0
        }

        fn random(&mut self, _: i32) -> i32 {
            0
        }
    }

    /// The C++ `TestDialogs`.
    #[test]
    fn dialogs() {
        let files: BTreeMap<&str, &str> = [
            ("gameplay/infos.xml", "<xml><info_portion id=\"knows_job\"><dialog>job_dialog</dialog><disable>old_news</disable><task>t1</task></info_portion><info_portion id=\"plain\"/></xml>"),
            (
                "gameplay/talks.xml",
                concat!(
                    "<xml>",
                    "<dialog id=\"hello_dialog\"><phrase_list><phrase id=\"0\"><text>hello_0</text><next>1</next></phrase>",
                    "<phrase id=\"1\"><text></text></phrase></phrase_list></dialog>",
                    "<dialog id=\"trader_start\"><precondition>scripts.is_trader</precondition><phrase_list>",
                    "<phrase id=\"0\"><text>trader_0</text></phrase></phrase_list></dialog>",
                    "<dialog id=\"job_dialog\" priority=\"5\"><has_info>knows_job</has_info><phrase_list>",
                    "<phrase id=\"0\"><text>job_0</text><next>1</next></phrase>",
                    "<phrase id=\"1\"><text>job_1</text><give_info>job_offered</give_info><next>2</next><next>3</next><next>4</next></phrase>",
                    "<phrase id=\"2\"><text>job_2_yes</text><action>scripts.take_job</action><next>5</next></phrase>",
                    "<phrase id=\"3\"><text>job_3_no</text><is_final>1</is_final></phrase>",
                    "<phrase id=\"4\"><text>job_4_hidden</text><dont_has_info>knows_job</dont_has_info></phrase>",
                    "<phrase id=\"5\"><script_text>scripts.thanks</script_text></phrase></phrase_list></dialog>",
                    "<dialog id=\"chat\"><phrase_list><phrase id=\"0\"><text>chat_0</text><next>1</next></phrase>",
                    "<phrase id=\"1\"><text>chat_1</text><next>0</next></phrase></phrase_list></dialog>",
                    "<dialog id=\"scripted\"><init_func>scripts.init</init_func></dialog>",
                    "</xml>"
                ),
            ),
        ]
        .into_iter()
        .collect();
        let read = |path: &str| files.get(path).map(|text| text.to_string());
        let system = Ini::parse(
            "[dialogs]\nfiles = talks\n[info_portions]\nfiles = infos\n",
            "",
            &NoFiles,
        );

        let mut infos = InfoPortionLibrary::default();
        assert!(
            infos.load(&system, &read) && infos.count() == 2,
            "the info portions load"
        );
        let job = infos.find("knows_job").expect("an info portion");
        assert!(
            job.dialogs == ["job_dialog"]
                && job.disables == ["old_news"]
                && job.tasks == ["t1"]
                && infos.find("nobody_wrote_this").is_none(),
            "an info portion's dialogs, disabled portions and tasks"
        );

        let mut host = Host {
            known: BTreeSet::new(),
            log: Vec::new(),
            portions: infos,
            stop_on_action: None,
            inits: 0,
            trader: false,
        };
        let mut library = DialogLibrary::default();
        assert!(
            library.load(&system, &read)
                && library.count() == 5
                && library.has("chat")
                && !library.has("nope"),
            "the dialog files load"
        );
        let chat = library.get("chat", &mut host).expect("a dialog");
        assert!(
            chat.borrow().phrase_count() == 2
                && chat.borrow().find("1").is_some_and(|p| p.next == ["0"]),
            "phrases that lead back to an earlier one are read once"
        );
        let scripted = library.get("scripted", &mut host).expect("a dialog");
        library.get("scripted", &mut host);
        assert!(
            host.inits == 1
                && scripted.borrow().phrase_count() == 2
                && scripted
                    .borrow()
                    .find("0")
                    .is_some_and(|p| p.next.len() == 1)
                && scripted
                    .borrow()
                    .find("1")
                    .is_some_and(|p| p.script.has_info == ["plain"]),
            "a dialog without phrases is filled by its init function, once"
        );
        assert!(
            library.get("nope", &mut host).is_none(),
            "no dialog for an unknown id"
        );

        let (actor, person) = (0u16, 7u16);
        let mut talk = Talk::new();
        talk.start(
            &mut library,
            &mut host,
            actor,
            person,
            "trader_start",
            vec!["chat".to_string(), "job_dialog".to_string()],
        );
        assert!(
            talk.active()
                && talk.topic_mode()
                && talk.answers().len() == 1
                && talk.answers()[0].text == "hello_0"
                && talk.answers()[0].speaker == person
                && !talk.answers()[0].actor,
            "the person opens with hello_dialog when their start dialog's condition fails, and an empty reply is said by itself"
        );
        assert!(
            talk.questions().len() == 1
                && talk.questions()[0].id == "chat"
                && talk.questions()[0].text == "chat_0",
            "the topics are the dialogs whose conditions hold, by their first phrase"
        );

        host.known.insert("knows_job".to_string());
        talk.need_update_questions();
        assert!(
            !talk.ask(&mut host, "chat"),
            "nothing can be asked while the questions are stale"
        );
        talk.update(&mut library, &mut host);
        assert!(
            talk.questions().len() == 2
                && talk.questions()[0].id == "job_dialog"
                && talk.questions()[1].id == "chat",
            "an info portion opens a dialog, the higher priority first, listed once"
        );

        assert!(
            talk.ask(&mut host, "job_dialog") && !talk.topic_mode(),
            "picking a topic starts its dialog"
        );
        talk.update(&mut library, &mut host);
        assert!(
            host.known.contains("job_offered")
                && talk.questions().len() == 2
                && talk.questions()[0].id == "2"
                && !talk.questions()[0].finalizer
                && talk.questions()[1].id == "3"
                && talk.questions()[1].finalizer,
            "the person answers by themselves, their phrase gives its info portion, and the actor's phrases are those whose conditions hold"
        );
        assert!(
            !talk.ask(&mut host, "4"),
            "a phrase that isn't offered can't be said"
        );
        assert!(talk.ask(&mut host, "2"), "a phrase is said");
        talk.update(&mut library, &mut host);
        assert_eq!(
            host.log.last().map(String::as_str),
            Some("scripts.take_job 0 7 job_dialog 2"),
            "a phrase's action gets the speaker, the listener, the dialog and the phrase"
        );
        assert!(
            talk.topic_mode()
                && talk.answers().len() == 5
                && talk.answers()[3].text == "job_2_yes"
                && talk.answers()[3].actor
                && talk.answers()[4].text == "scripts.thanks:7:5",
            "a phrase's text function is asked for the person's words, and the dialog's end goes back to the topics"
        );

        talk.add_iconed_message(
            "",
            "st_item_given",
            "ui_icon",
            Some(&[1.0, 2.0, 3.0, 4.0]),
            "",
        );
        assert!(
            talk.answers().len() == 6
                && talk.answers()[5].iconed
                && talk.answers()[5].template_name == "iconed_answer_item"
                && talk.answers()[5].texture_rect[2] == 3.0,
            "a script's message joins the talk with its icon"
        );
        host.stop_on_action = Some(talk.signals());
        assert!(
            talk.ask(&mut host, "job_dialog"),
            "the topic can be picked again"
        );
        talk.update(&mut library, &mut host);
        assert!(
            talk.ask(&mut host, "2") && !talk.active() && talk.questions().is_empty(),
            "an action may end the talk"
        );
        host.stop_on_action = None;

        host.trader = true;
        talk.start(
            &mut library,
            &mut host,
            actor,
            person,
            "trader_start",
            Vec::new(),
        );
        assert!(
            talk.answers().len() == 1 && talk.answers()[0].text == "trader_0" && talk.topic_mode(),
            "the person's start dialog is said when its condition holds"
        );
        assert!(
            talk.questions().len() == 1 && talk.questions()[0].id == "job_dialog",
            "the actor's info portions open their dialogs with anyone"
        );
    }

    #[test]
    fn encyclopedia_and_journal_articles_load_from_gameplay_xml() {
        let system = Ini::parse("[encyclopedia]\nfiles = enc_test\n", "", &NoFiles);
        let xml = "<xml>\
            <article id=\"art_zone\" name=\"Zone\" group=\"Anomalies\" article_type=\"encyclopedia\"><text>enc_zone_text</text></article>\
            <article id=\"art_diary\" name=\"Strelok Note\" group=\"Diary\" article_type=\"journal\">diary_body</article>\
            </xml>";
        let mut lib = ArticleLibrary::default();
        assert!(lib.load(&system, &|path| {
            (path == "gameplay/enc_test.xml").then(|| xml.to_string())
        }));
        assert_eq!(lib.count(), 2);
        let a = lib.find("art_zone").unwrap();
        assert_eq!(a.kind, ArticleType::Encyclopedia);
        assert_eq!(a.text, "enc_zone_text");
        let j = lib.find("art_diary").unwrap();
        assert_eq!(j.kind, ArticleType::Journal);
        assert_eq!(j.text, "diary_body");
    }
}
